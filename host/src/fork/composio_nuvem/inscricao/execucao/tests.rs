use super::*;
use crate::LockExt;
use crate::fork::autoridade;
use crate::fork::sessao_clerk::prova::{DONO, vincular, vinculo_pessoal, vinculo_time};
use crate::remote::{cloud, identity::Identity};
use crate::store::{Device, DeviceSource, Scope, Store, bootstrap::TrustedGeneration};
use ed25519_dalek::SigningKey;
use serde_json::json;
use std::sync::atomic::Ordering;

const AMBIENTE: &str = "isolado";
const GRANT: &str = "grt_ficticia";

struct Cenario {
    _dir: tempfile::TempDir,
    hub: Arc<Hub>,
    caller: Caller,
    admin: SigningKey,
    worker: SigningKey,
    hub_key: SigningKey,
    mac: SigningKey,
    ancora: SigningKey,
    space: String,
}

fn pub_b64(chave: &SigningKey) -> String {
    crypto::b64(chave.verifying_key().as_bytes())
}

impl Cenario {
    fn novo() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("teste.db")).unwrap();
        let identity = Identity::load_or_create(dir.path()).unwrap();
        let hub = Hub::new(store, "hub-ficticio".into(), identity, "teste".into(), 0);
        let nova_chave = || SigningKey::from_bytes(&crypto::random());
        let (admin, worker, hub_key, mac, ancora) =
            (nova_chave(), nova_chave(), nova_chave(), nova_chave(), nova_chave());
        hub.store
            .bootstrap_install_generation(&TrustedGeneration {
                generation: crypto::b64(&crypto::random::<32>()),
                issuer_key_id: "emissor-ficticio".into(),
                issuer_key: pub_b64(&admin),
                issuer: "https://issuer.example.invalid".into(),
                deployment_id: "implantacao-ficticia".into(),
                env: AMBIENTE.into(),
                manifest_hash: "a".repeat(64),
                resource_digest: "b".repeat(64),
                computer_id: hub.identity.computer_id(),
                sign_key: hub.identity.sign_pub_b64(),
                box_key: hub.identity.box_pub_b64(),
            })
            .unwrap();
        let key = pub_b64(&mac);
        hub.store
            .put_device(&Device {
                key: key.clone(),
                name: "Mac fictício".into(),
                platform: "macos".into(),
                source: DeviceSource::Account,
                grant_id: Some(GRANT.into()),
                scopes: vec![Scope::A2Session],
                lease_until: Some(now_ms() + 60_000),
                created_at: now_ms(),
                last_seen_at: None,
            })
            .unwrap();
        vincular(&hub, &vinculo_pessoal());
        cloud::update_status(&hub, |s| s.owner = Some(cloud::Owner { user_id: DONO.into(), email: None }));
        hub.cloud_synced.store(true, Ordering::Release);
        let caller = autoridade::autenticar(&hub, &key).unwrap().1;
        let space = hub.store.spaces().unwrap().spaces[0].id.clone();
        Self { _dir: dir, hub, caller, admin, worker, hub_key, mac, ancora, space }
    }

    fn config(&self, modo: &str, alterar: impl FnOnce(&mut Value)) -> Option<Config> {
        let Caller::Device { autoridade: Some(a), .. } = &self.caller else { panic!("sem autoridade") };
        let record = &mut json!({
            "environment": AMBIENTE, "ownerRef": "dono_ficticio", "pairedDeviceKey": pub_b64(&self.mac),
            "deviceKey": pub_b64(&self.ancora),
            "ownerDigest": crypto::b64(&crypto::sha256(&[b"mexerica-composio-owner-v2\0", DONO.as_bytes()])),
            "anchorGeneration": 7, "pairingGeneration": a.geracao_capturada().unwrap(),
            "expiresAt": now_ms() + 90_000, "signature": ""
        });
        let campos = transcrito(
            record,
            &[
                "environment",
                "ownerRef",
                "pairedDeviceKey",
                "deviceKey",
                "ownerDigest",
                "anchorGeneration",
                "pairingGeneration",
                "expiresAt",
            ],
        );
        record["signature"] = crypto::b64(&crypto::sign(
            &self.admin,
            format!("mexerica-composio-pairing-record-v2\0{campos}").as_bytes(),
        ))
        .into();
        let mut contexto = json!({
            "deploymentId": "implantacao-ficticia", "manifestHash": "a".repeat(64),
            "computerId": self.hub.identity.computer_id(), "grantId": GRANT,
            "hostTransportKey": self.hub.identity.sign_pub_b64(), "hubKey": pub_b64(&self.hub_key),
            "workerRoot": pub_b64(&self.worker), "contextSignature": "", "pairingRecord": record
        });
        let prefixo = transcrito(
            &contexto,
            &["deploymentId", "manifestHash", "computerId", "grantId", "hostTransportKey", "hubKey", "workerRoot"],
        );
        contexto["contextSignature"] = crypto::b64(&crypto::sign(
            &self.admin,
            format!("mexerica-composio-context-v1\0{prefixo}\0{campos}").as_bytes(),
        ))
        .into();
        alterar(&mut contexto);
        Config::carregar(|nome| match nome {
            "MEXERICA_COMPOSIO_ADMIN_ROOT_KEY" => Some(pub_b64(&self.admin)),
            "MEXERICA_COMPOSIO_WORKER_ROOT_KEY" => Some(pub_b64(&self.worker)),
            "MEXERICA_COMPOSIO_ENVIRONMENT" => Some(AMBIENTE.into()),
            "MEXERICA_COMPOSIO_ENROLLMENT_MODE" => Some(modo.into()),
            "MEXERICA_COMPOSIO_ENROLLMENT_CONTEXT" => Some(contexto.to_string()),
            _ => None,
        })
    }

    fn pedido(&self) -> Value {
        json!({"localSpaceId": self.space})
    }

    fn iniciar(&self, config: Config, b: Value) -> Result<(Pendente, Value)> {
        self.iniciar_na_epoca(config, self.hub.workspace.atual(), b)
    }

    fn iniciar_na_epoca(&self, config: Config, epoch: u64, b: Value) -> Result<(Pendente, Value)> {
        Pendente::iniciar_com(&self.hub, &self.caller, epoch, now_ms() + TTL / 2, b, config, |esperada| {
            assert_eq!(esperada, self.hub_key.verifying_key().as_bytes());
            Ok(self.hub_key.clone())
        })
    }

    fn desafio(&self) -> (Pendente, Value) {
        self.iniciar(self.config("create", |_| {}).unwrap(), self.pedido()).unwrap()
    }

    fn prova(&self, pendente: &Pendente, alterar: impl FnOnce(&mut Value)) -> Value {
        let contexto = &pendente.config.contexto;
        let registro = &pendente.config.registro;
        let desafio = &pendente.desafio;
        let mut atestado = json!({
            "kind": "channel", "environment": AMBIENTE, "ownerRef": registro.vinculo.titular,
            "deploymentId": contexto.deployment_id, "manifestHash": contexto.manifest_hash, "computerId": contexto.computer_id,
            "grantId": GRANT, "hostTransportKey": contexto.host_transport_key, "hubKey": desafio.hub_key, "hubGeneration": desafio.hub_generation,
            "pairedDeviceKey": pub_b64(&self.mac), "anchorGeneration": registro.vinculo.geracao_ancora,
            "pairingGeneration": registro.vinculo.epoca_pareamento, "localSpaceKey": desafio.local_space_key, "spaceId": "",
            "challenge": desafio.challenge, "credentialDigest": "", "issuedAt": now_ms(), "expiresAt": desafio.deadline
        });
        alterar(&mut atestado);
        let campos = transcrito(
            &atestado,
            &[
                "kind",
                "environment",
                "ownerRef",
                "deploymentId",
                "manifestHash",
                "computerId",
                "grantId",
                "hostTransportKey",
                "hubKey",
                "hubGeneration",
                "pairedDeviceKey",
                "anchorGeneration",
                "pairingGeneration",
                "localSpaceKey",
                "spaceId",
                "challenge",
                "credentialDigest",
                "issuedAt",
                "expiresAt",
            ],
        );
        atestado["signature"] = crypto::b64(&crypto::sign(
            &self.worker,
            format!("mexerica-composio-execution-attestation-v1\0{campos}").as_bytes(),
        ))
        .into();
        json!({"attestation": atestado})
    }
}

fn transcrito(v: &Value, campos: &[&str]) -> String {
    campos
        .iter()
        .map(|campo| v[campo].as_str().map_or_else(|| v[campo].as_i64().unwrap().to_string(), str::to_owned))
        .collect::<Vec<_>>()
        .join("\0")
}

#[test]
fn prova_serve_so_ao_proprio_desafio_e_nao_carrega_sessao() {
    let c = Cenario::novo();
    let (p, d) = c.desafio();
    assert!(p.desafio.deadline - p.emitido <= TTL / 2);
    let (outro, d2) = c.desafio();
    assert_ne!(d["challenge"], d2["challenge"]);
    assert_eq!(d["localSpaceKey"], d2["localSpaceKey"]);
    assert_ne!(d["localSpaceKey"], c.space);
    assert!(p.autoridade.sessao().is_none());
    assert_eq!(d.as_object().unwrap().len(), 5);
    let prova = c.prova(&p, |_| {});
    assert!(outro.autorizar(&c.hub, prova.clone()).is_err());
    p.autorizar(&c.hub, prova.clone()).unwrap();
    let (novo, _) = c.desafio();
    assert!(novo.autorizar(&c.hub, prova).is_err());
    let (sem_prova, _) = c.desafio();
    assert!(sem_prova.autorizar(&c.hub, json!({})).is_err());
}

#[test]
fn atestado_assinado_nao_substitui_nenhum_campo_local() {
    let c = Cenario::novo();
    for (campo, divergente) in [
        ("kind", json!("space")),
        ("environment", json!("outro")),
        ("ownerRef", json!("outro")),
        ("deploymentId", json!("outra")),
        ("manifestHash", json!("c".repeat(64))),
        ("computerId", json!("outro")),
        ("grantId", json!("grt_invalida")),
        ("hostTransportKey", json!(pub_b64(&c.ancora))),
        ("hubKey", json!(pub_b64(&c.ancora))),
        ("hubGeneration", json!(2)),
        ("pairedDeviceKey", json!(pub_b64(&c.ancora))),
        ("anchorGeneration", json!(8)),
        ("pairingGeneration", json!(9)),
        ("localSpaceKey", json!(pub_b64(&c.ancora))),
        ("spaceId", json!("sp_ficticio")),
        ("challenge", json!(pub_b64(&c.ancora))),
        ("credentialDigest", json!(pub_b64(&c.ancora))),
        ("issuedAt", json!(0)),
        ("expiresAt", json!(1)),
    ] {
        let (p, _) = c.desafio();
        let prova = c.prova(&p, |a| a[campo] = divergente);
        assert!(p.autorizar(&c.hub, prova).is_err(), "{campo}");
    }
    let (p, _) = c.desafio();
    let mut prova = c.prova(&p, |_| {});
    prova["attestation"]["signature"] = crypto::b64(&[0u8; 64]).into();
    assert!(p.autorizar(&c.hub, prova).is_err());
}

#[test]
fn contexto_espaco_e_epoca_precisam_ser_locais_e_atuais() {
    let c = Cenario::novo();
    let modo = "replace:4";
    assert_eq!(c.iniciar(c.config(modo, |_| {}).unwrap(), c.pedido()).unwrap().1["hubGeneration"], 5);
    assert!(c.config("replace:0", |_| {}).is_none());
    let ctx = c.config(modo, |v| v["contextSignature"] = crypto::b64(&[0u8; 64]).into()).unwrap();
    assert!(c.iniciar(ctx, c.pedido()).is_err());
    let ctx = c.config(modo, |v| v["pairingRecord"]["signature"] = crypto::b64(&[0u8; 64]).into()).unwrap();
    assert!(c.iniciar(ctx, c.pedido()).is_err());
    let config = || c.config("create", |_| {}).unwrap();
    let mut b = c.pedido();
    b["localSpaceId"] = "space-inexistente".into();
    assert!(c.iniciar(config(), b).is_err());
    let mut b = c.pedido();
    b["workspaceEpoch"] = c.hub.workspace.atual().into();
    assert!(c.iniciar(config(), b).is_err());
    let (p, _) = c.desafio();
    let prova = c.prova(&p, |_| {});
    let epoca_original = c.hub.workspace.atual();
    {
        let db = c.hub.store.db.locked();
        workspace::bump_on(&db).unwrap();
    }
    assert!(c.iniciar_na_epoca(config(), epoca_original, c.pedido()).is_err());
    assert!(p.autorizar(&c.hub, prova).is_err());
    let time = Cenario::novo();
    vincular(&time.hub, &vinculo_time());
    assert!(time.iniciar(time.config("create", |_| {}).unwrap(), time.pedido()).is_err());
}

#[test]
fn canal_nao_sobrevive_a_revogacao_ou_troca_de_titular() {
    for trocar_titular in [false, true] {
        let c = Cenario::novo();
        let (p, _) = c.desafio();
        let prova = c.prova(&p, |_| {});
        if trocar_titular {
            cloud::update_status(&c.hub, |s| {
                s.owner = Some(cloud::Owner { user_id: "outro_ficticio".into(), email: None });
            });
        } else {
            assert!(c.hub.revoke_device(&pub_b64(&c.mac)).unwrap());
        }
        assert!(p.autorizar(&c.hub, prova).is_err());
    }
}

#[test]
fn reconexao_nao_renova_a_autoridade_da_prova_em_andamento() {
    let c = Cenario::novo();
    let (pendente, _) = c.desafio();
    let prova = c.prova(&pendente, |_| {});
    c.hub.cloud_synced.store(false, Ordering::Release);
    c.hub.cloud_synced.store(true, Ordering::Release);
    let (_, atual) = autoridade::autenticar(&c.hub, &pub_b64(&c.mac)).unwrap();
    assert!(matches!(atual, Caller::Device { autoridade: Some(a), .. } if a.inscricao_a2()));
    assert!(pendente.autorizar(&c.hub, prova).is_err());
}

#[test]
fn prazo_atual_menor_nao_substitui_o_original_do_canal() {
    let c = Cenario::novo();
    let (pendente, _) = c.desafio();
    let prova = c.prova(&pendente, |_| {});
    c.hub
        .store
        .db
        .locked()
        .execute(
            "UPDATE devices SET lease_until = ?1 WHERE key = ?2",
            rusqlite::params![now_ms() + 15_000, pub_b64(&c.mac)],
        )
        .unwrap();
    assert!(pendente.autorizar(&c.hub, prova).is_err());
}
