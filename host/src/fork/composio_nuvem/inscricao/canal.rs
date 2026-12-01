use super::{Confianca, Desafio, Inscricao, Pendente, RegistroAparelho, Vinculo, chave_local, conferir_titular};
use crate::api::devices::{Caller, Forbidden};
use crate::fork::autoridade::Autoridade;
use crate::hub::Hub;
use crate::remote::crypto;
use anyhow::{Context, Result, ensure};
use ed25519_dalek::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Envelope {
    challenge: DesafioWire,
    worker_signature: String,
    pairing_record: RegistroWire,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DesafioWire {
    environment: String,
    owner_ref: String,
    hub_key: String,
    device_key: String,
    anchor_generation: i64,
    pairing_generation: i64,
    operation: String,
    revoked_generation: Option<i64>,
    nonce: String,
    issued_at: i64,
    expires_at: i64,
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RegistroWire {
    environment: String,
    owner_ref: String,
    paired_device_key: String,
    device_key: String,
    owner_digest: String,
    anchor_generation: i64,
    pairing_generation: i64,
    expires_at: i64,
    signature: String,
}

impl RegistroWire {
    pub(super) fn registro(&self) -> Result<RegistroAparelho> {
        Ok(RegistroAparelho {
            vinculo: Vinculo {
                ambiente: self.environment.clone(),
                titular: self.owner_ref.clone(),
                aparelho: crypto::unb64_n(&self.device_key)?,
                geracao_ancora: self.anchor_generation,
                epoca_pareamento: self.pairing_generation,
            },
            chave_pareada: crypto::unb64_n(&self.paired_device_key)?,
            dono: crypto::unb64_n(&self.owner_digest)?,
            vence: self.expires_at,
            assinatura: crypto::unb64_n(&self.signature)?,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ContextoWire {
    pub(super) deployment_id: String,
    pub(super) manifest_hash: String,
    pub(super) computer_id: String,
    pub(super) grant_id: String,
    pub(super) host_transport_key: String,
    pub(super) hub_key: String,
    worker_root: String,
    context_signature: String,
    pub(super) pairing_record: RegistroWire,
}

impl ContextoWire {
    fn conferir(
        &self,
        tx: &rusqlite::Connection,
        hub: &Hub,
        ambiente: &str,
        (admin, worker): (&[u8; 32], &[u8; 32]),
        (wire, registro): (&Envelope, &RegistroAparelho),
    ) -> Result<()> {
        ensure!(
            self.pairing_record == wire.pairing_record && self.hub_key == wire.challenge.hub_key,
            "contexto de inscrição divergente"
        );
        self.conferir_instalacao(tx, hub, ambiente, (admin, worker), registro)
    }

    pub(super) fn conferir_instalacao(
        &self,
        tx: &rusqlite::Connection,
        hub: &Hub,
        ambiente: &str,
        (admin, worker): (&[u8; 32], &[u8; 32]),
        registro: &RegistroAparelho,
    ) -> Result<()> {
        let cfg = crate::store::bootstrap::config(tx)?.context("implantação não instalada")?;
        let dispositivo =
            crate::store::device_on(tx, &self.pairing_record.paired_device_key)?.context("aparelho sem concessão")?;
        let transporte = hub.identity.sign_pub();
        let chave_hub = crypto::unb64_n(&self.hub_key)?;
        let chaves = [*admin, *worker, transporte, registro.chave_pareada, registro.vinculo.aparelho, chave_hub];
        ensure!(
            cfg.env == ambiente
                && cfg.deployment_id == self.deployment_id
                && cfg.manifest_hash == self.manifest_hash
                && cfg.computer_id == self.computer_id
                && cfg.sign_key == self.host_transport_key
                && hub.identity.computer_id() == self.computer_id
                && crypto::b64(&transporte) == self.host_transport_key
                && crypto::b64(worker) == self.worker_root
                && crypto::b64(&chave_hub) == self.hub_key
                && dispositivo.source == crate::store::DeviceSource::Account
                && dispositivo.platform == "macos"
                && dispositivo.grant_id.as_deref() == Some(self.grant_id.as_str())
                && chaves.into_iter().collect::<std::collections::HashSet<_>>().len() == 6,
            "contexto de inscrição divergente"
        );
        let prefixo = [
            "mexerica-composio-context-v1",
            &self.deployment_id,
            &self.manifest_hash,
            &self.computer_id,
            &self.grant_id,
            &self.host_transport_key,
            &self.hub_key,
            &self.worker_root,
        ];
        let registro_bytes = registro.bytes();
        let campos =
            registro_bytes.strip_prefix(b"mexerica-composio-pairing-record-v2\0").context("registro inválido")?;
        let mut bytes = prefixo.join("\0").into_bytes();
        bytes.push(0);
        bytes.extend_from_slice(campos);
        crypto::verify(admin, &bytes, &crypto::unb64_n(&self.context_signature)?)
    }
}

struct Config {
    admin: [u8; 32],
    worker: [u8; 32],
    ambiente: String,
    modo: Inscricao,
    envelope: Envelope,
    contexto: Option<ContextoWire>,
}

pub(super) fn raiz(raw: &str) -> Option<[u8; 32]> {
    let bytes = crypto::unb64_n(raw).ok()?;
    let chave = VerifyingKey::from_bytes(&bytes).ok()?;
    (!chave.is_weak() && crypto::b64(&bytes) == raw).then_some(bytes)
}

impl Config {
    fn carregar(env: impl Fn(&str) -> Option<String>, envelope_a2: Option<&str>) -> Option<Self> {
        let admin = raiz(&env("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY")?)?;
        let worker = raiz(&env("MEXERICA_COMPOSIO_WORKER_ROOT_KEY")?)?;
        if admin == worker {
            return None;
        }
        let ambiente = env("MEXERICA_COMPOSIO_ENVIRONMENT")?;
        let modo = match env("MEXERICA_COMPOSIO_ENROLLMENT_MODE")?.as_str() {
            "create" => Inscricao::Criacao,
            s => Inscricao::Reinscricao { geracao_revogada: s.strip_prefix("replace:")?.parse().ok()? },
        };
        let legado;
        let raw = if let Some(raw) = envelope_a2 {
            raw
        } else {
            legado = env("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE")?;
            &legado
        };
        if raw.len() > 4096 {
            return None;
        }
        let contexto = env("MEXERICA_COMPOSIO_ENROLLMENT_CONTEXT")
            .filter(|raw| raw.len() <= 4096)
            .and_then(|raw| serde_json::from_str(&raw).ok());
        Some(Self { admin, worker, ambiente, modo, envelope: serde_json::from_str(raw).ok()?, contexto })
    }

    fn admitir(
        &self,
        hub: &Hub,
        caller: &Caller,
        obter_chave: impl FnOnce(&[u8; 32]) -> Result<SigningKey>,
    ) -> Result<(Pendente, RegistroAparelho)> {
        let wire = &self.envelope;
        let r = &wire.pairing_record;
        let c = &wire.challenge;
        let chave = crypto::unb64_n(caller.device_key())?;
        let registro = r.registro()?;
        conferir_titular(caller, &r.paired_device_key, &registro.dono)?;
        ensure!(registro.vinculo.ambiente == self.ambiente, "ambiente divergente");
        let desafio = Desafio {
            ambiente: c.environment.clone(),
            titular: c.owner_ref.clone(),
            hub: crypto::unb64_n(&c.hub_key)?,
            aparelho: crypto::unb64_n(&c.device_key)?,
            geracao_ancora: c.anchor_generation,
            epoca_pareamento: c.pairing_generation,
            inscricao: match (c.operation.as_str(), c.revoked_generation) {
                ("create", None | Some(0)) => Inscricao::Criacao,
                ("replace", Some(geracao_revogada)) => Inscricao::Reinscricao { geracao_revogada },
                _ => anyhow::bail!("operação inválida"),
            },
            nonce: crypto::unb64_n(&c.nonce)?,
            emitido: c.issued_at,
            vence: c.expires_at,
        };
        let chave_hub = obter_chave(&desafio.hub)?;
        let confianca = Confianca {
            admin: &self.admin,
            worker: &self.worker,
            chave_pareada: &chave,
            hub: &chave_hub,
            modo: self.modo,
        };
        let pendente = Pendente::aceitar_registrado(
            &registro,
            &confianca,
            registro.vinculo.clone(),
            desafio,
            &crypto::unb64_n(&wire.worker_signature)?,
            crate::store::now_ms(),
        )?;
        Autoridade::proprio_with_db(hub, caller, |tx, geracao| {
            ensure!(geracao == Some(pendente.vinculo.epoca_pareamento), "pareamento divergente");
            self.conferir_contexto(tx, hub, caller, &registro)
        })?;
        Ok((pendente, registro))
    }

    fn conferir_contexto(
        &self,
        tx: &rusqlite::Connection,
        hub: &Hub,
        caller: &Caller,
        registro: &RegistroAparelho,
    ) -> Result<()> {
        if Autoridade::de_requisicao(caller).is_some_and(Autoridade::inscricao_a2) {
            self.contexto.as_ref().context("contexto de inscrição ausente")?.conferir(
                tx,
                hub,
                &self.ambiente,
                (&self.admin, &self.worker),
                (&self.envelope, registro),
            )?;
        }
        Ok(())
    }
}

pub(crate) fn call(hub: &Hub, caller: &Caller, metodo: &str, b: &Value) -> Result<Value> {
    if Autoridade::de_requisicao(caller).is_some_and(Autoridade::inscricao_a2) {
        return Err(Forbidden.into());
    }
    call_env(hub, caller, metodo, b, None)
}

pub(crate) fn call_a2(hub: &Hub, caller: &Caller, metodo: &str, b: &Value) -> Result<Value> {
    if !Autoridade::de_requisicao(caller).is_some_and(Autoridade::inscricao_a2) {
        return Err(Forbidden.into());
    }
    let b = crate::fork::workspace::conferir_pedido(hub, crate::api::origem(caller), b.clone())?;
    let objeto = b.as_object().ok_or(Forbidden)?;
    let envelope = objeto.get("envelope").and_then(Value::as_str).ok_or(Forbidden)?;
    match metodo {
        "composioEnrollmentChallenge" if objeto.len() == 1 => {}
        "composioEnrollmentConfirm"
            if objeto.len() == 3 && objeto.contains_key("nonce") && objeto.contains_key("deviceSignature") => {}
        _ => return Err(Forbidden.into()),
    }
    call_env(hub, caller, metodo, &b, Some(envelope)).map_err(|_| Forbidden.into())
}

fn call_env(hub: &Hub, caller: &Caller, metodo: &str, b: &Value, envelope_a2: Option<&str>) -> Result<Value> {
    atender(
        hub,
        caller,
        metodo,
        b,
        || Config::carregar(|nome| std::env::var(nome).ok(), envelope_a2),
        |esperada| chave_local(hub, esperada),
    )
}

fn atender(
    hub: &Hub,
    caller: &Caller,
    metodo: &str,
    b: &Value,
    config: impl FnOnce() -> Option<Config>,
    obter_chave: impl Fn(&[u8; 32]) -> Result<SigningKey>,
) -> Result<Value> {
    if Autoridade::de_requisicao(caller).and_then(Autoridade::sessao).is_none() {
        return Err(Forbidden.into());
    }
    let conf = config().context("inscrição Composio indisponível")?;
    let (p, registro) = conf.admitir(hub, caller, &obter_chave).map_err(|_| Forbidden)?;
    if metodo == "composioEnrollmentChallenge" {
        return Ok(serde_json::to_value(conf.envelope)?);
    }
    ensure!(metodo == "composioEnrollmentConfirm", "método de inscrição desconhecido");
    let nonce = b["nonce"].as_str().filter(|s| s.len() == 43).context("nonce inválido")?;
    ensure!(crypto::b64(&p.desafio.nonce) == nonce, "nonce divergente");
    let sig = b["deviceSignature"].as_str().filter(|s| s.len() == 86).context("prova inválida")?;
    let prova = p
        .confirmar_pareado(hub, caller, obter_chave, &crypto::unb64_n(sig)?, |tx| {
            conf.conferir_contexto(tx, hub, caller, &registro)
        })
        .map_err(|_| Forbidden)?;
    Ok(json!({"hubSignature": crypto::b64(&prova)}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LockExt;
    use crate::fork::sessao_clerk::{
        prova::{DONO, aparelho_com_sessao, sessao_do_aparelho, vincular, vinculo_pessoal},
        vinculo::Papel,
    };
    use crate::remote::identity::Identity;
    use crate::store::{Device, DeviceSource, Scope, Store, now_ms};
    use std::sync::Arc;

    fn pedido(hub: &Hub, caller: Caller) -> Caller {
        let Caller::Device { key, scopes, autoridade: Some(original) } = caller else {
            panic!("aparelho sem autoridade");
        };
        let geracao = original.geracao_capturada().expect("geração do aparelho");
        let autoridade = original.para_requisicao(hub.workspace.atual(), geracao).expect("admissão do pedido");
        Caller::Device { key, scopes, autoridade: Some(Arc::new(autoridade)) }
    }

    #[test]
    fn contexto_independente_confere_assinatura_e_implantacao_local() {
        let dir = tempfile::tempdir().expect("pasta isolada");
        let store = Store::open(&dir.path().join("teste.db")).expect("SQLite isolado");
        let identity = Identity::load_or_create(dir.path()).expect("identidade fictícia");
        let hub = Hub::new(store, "hub-ficticio".into(), identity, "teste".into(), 0);
        let cenário = super::super::Cenario::novo();
        let admin = cenário.raiz;
        let worker = SigningKey::from_bytes(&crypto::random());
        let pareada = SigningKey::from_bytes(&crypto::random()).verifying_key().to_bytes();
        let cfg = crate::store::bootstrap::TrustedGeneration {
            generation: crypto::b64(&crypto::random::<32>()),
            issuer_key_id: "emissor-ficticio".into(),
            issuer_key: crypto::b64(admin.verifying_key().as_bytes()),
            issuer: "https://issuer.example.invalid".into(),
            deployment_id: "implantacao-ficticia".into(),
            env: cenário.vinculo.ambiente.clone(),
            manifest_hash: "a".repeat(64),
            resource_digest: "b".repeat(64),
            computer_id: hub.identity.computer_id(),
            sign_key: hub.identity.sign_pub_b64(),
            box_key: hub.identity.box_pub_b64(),
        };
        hub.store.bootstrap_install_generation(&cfg).expect("instalação isolada");
        let grant = "grt_ficticia";
        let device = Device {
            key: crypto::b64(&pareada),
            name: "Aparelho fictício".into(),
            platform: "macos".into(),
            source: DeviceSource::Account,
            grant_id: Some(grant.into()),
            scopes: vec![Scope::A2Session],
            lease_until: Some(now_ms() + 60_000),
            created_at: now_ms(),
            last_seen_at: None,
        };
        hub.store.put_device(&device).expect("concessão fictícia");
        let desafio = cenário.desafio;
        let mut registro = RegistroAparelho {
            vinculo: cenário.vinculo,
            chave_pareada: pareada,
            dono: [3; 32],
            vence: desafio.vence,
            assinatura: [0; 64],
        };
        registro.assinatura = crypto::sign(&admin, &registro.bytes());
        let hub_key = crypto::b64(cenário.hub.verifying_key().as_bytes());
        let worker_root = crypto::b64(worker.verifying_key().as_bytes());
        let record = json!({
            "environment": registro.vinculo.ambiente, "ownerRef": registro.vinculo.titular,
            "pairedDeviceKey": device.key, "deviceKey": crypto::b64(&registro.vinculo.aparelho),
            "ownerDigest": crypto::b64(&registro.dono), "anchorGeneration": registro.vinculo.geracao_ancora,
            "pairingGeneration": registro.vinculo.epoca_pareamento, "expiresAt": registro.vence,
            "signature": crypto::b64(&registro.assinatura)
        });
        let wire: Envelope = serde_json::from_value(json!({
            "challenge": {"environment": desafio.ambiente, "ownerRef": desafio.titular, "hubKey": hub_key,
                "deviceKey": crypto::b64(&desafio.aparelho), "anchorGeneration": desafio.geracao_ancora,
                "pairingGeneration": desafio.epoca_pareamento, "operation": "create", "revokedGeneration": 0,
                "nonce": crypto::b64(&desafio.nonce), "issuedAt": desafio.emitido, "expiresAt": desafio.vence},
            "workerSignature": "", "pairingRecord": record
        }))
        .expect("envelope sintético");
        let campos: [&str; 15] = [
            &cfg.deployment_id,
            &cfg.manifest_hash,
            &cfg.computer_id,
            grant,
            &cfg.sign_key,
            &hub_key,
            &worker_root,
            &cfg.env,
            &registro.vinculo.titular,
            &device.key,
            record["deviceKey"].as_str().unwrap(),
            record["ownerDigest"].as_str().unwrap(),
            &registro.vinculo.geracao_ancora.to_string(),
            &registro.vinculo.epoca_pareamento.to_string(),
            &registro.vence.to_string(),
        ];
        let mensagem = format!("mexerica-composio-context-v1\0{}", campos.join("\0"));
        let mut contexto: ContextoWire = serde_json::from_value(json!({
            "deploymentId": cfg.deployment_id, "manifestHash": cfg.manifest_hash, "computerId": cfg.computer_id,
            "grantId": grant, "hostTransportKey": cfg.sign_key, "hubKey": hub_key, "workerRoot": worker_root,
            "contextSignature": crypto::b64(&crypto::sign(&admin, mensagem.as_bytes())), "pairingRecord": record
        }))
        .expect("contexto sintético");
        let db = hub.store.db.locked();
        let validar = |ctx: &ContextoWire| {
            ctx.conferir(
                &db,
                &hub,
                &cfg.env,
                (admin.verifying_key().as_bytes(), worker.verifying_key().as_bytes()),
                (&wire, &registro),
            )
        };
        assert!(validar(&contexto).is_ok());
        let assinatura = std::mem::replace(&mut contexto.context_signature, crypto::b64(&registro.assinatura));
        assert!(validar(&contexto).is_err());
        contexto.context_signature = assinatura;
        contexto.grant_id = "grt_outra".into();
        assert!(validar(&contexto).is_err());
    }

    #[test]
    fn confirmacao_pareada_grava_antes_da_prova_e_nega_repeticao_apos_reabrir() {
        use super::super::{APARELHO, HUB, WORKER, chave_do_hub};

        let dir = tempfile::tempdir().expect("pasta isolada");
        let abrir = || {
            let store = Store::open(&dir.path().join("teste.db")).expect("SQLite isolado");
            let identity = Identity::load_or_create(dir.path()).expect("identidade de teste");
            Hub::new(store, "host-ficticio".into(), identity, "teste".into(), 0)
        };
        let hub = abrir();
        vincular(&hub, &vinculo_pessoal());
        let chave = || SigningKey::from_bytes(&crypto::random());
        let pareada = chave().verifying_key().to_bytes();
        let device = Device {
            key: crypto::b64(&pareada),
            name: "Aparelho fictício".into(),
            platform: "android".into(),
            source: DeviceSource::Local,
            grant_id: None,
            scopes: vec![Scope::Control],
            lease_until: None,
            created_at: now_ms(),
            last_seen_at: None,
        };
        let caller = pedido(&hub, aparelho_com_sessao(&hub, &device, DONO, Papel::Dono));
        let geracao = Autoridade::de_requisicao(&caller).and_then(Autoridade::geracao_capturada).expect("pareamento");
        let (admin, worker, aparelho, chave_hub) = (chave(), chave(), chave(), chave());
        let entry = keyring::Entry::new_with_credential(Box::new(keyring::mock::MockCredential::default()));
        let agora = now_ms();
        let desafio = Desafio {
            ambiente: "isolado".into(),
            titular: "titular_ficticio".into(),
            hub: chave_hub.verifying_key().to_bytes(),
            aparelho: aparelho.verifying_key().to_bytes(),
            geracao_ancora: 1,
            epoca_pareamento: geracao,
            inscricao: Inscricao::Criacao,
            nonce: crypto::random(),
            emitido: agora,
            vence: agora + 90_000,
        };
        let registro = RegistroAparelho {
            vinculo: Vinculo {
                ambiente: desafio.ambiente.clone(),
                titular: desafio.titular.clone(),
                aparelho: desafio.aparelho,
                geracao_ancora: desafio.geracao_ancora,
                epoca_pareamento: geracao,
            },
            chave_pareada: pareada,
            dono: crypto::sha256(&[b"mexerica-composio-owner-v2\0", DONO.as_bytes()]),
            vence: desafio.vence,
            assinatura: [0; 64],
        };
        let envelope = |d: &Desafio| {
            json!({
                "challenge": {
                    "environment": d.ambiente, "ownerRef": d.titular,
                    "hubKey": crypto::b64(&d.hub), "deviceKey": crypto::b64(&d.aparelho),
                    "anchorGeneration": d.geracao_ancora, "pairingGeneration": geracao,
                    "operation": "create", "revokedGeneration": null, "nonce": crypto::b64(&d.nonce),
                    "issuedAt": d.emitido, "expiresAt": d.vence
                },
                "workerSignature": crypto::b64(&crypto::sign(&worker, &d.bytes(WORKER))),
                "pairingRecord": {
                    "environment": d.ambiente, "ownerRef": d.titular, "pairedDeviceKey": device.key,
                    "deviceKey": crypto::b64(&d.aparelho), "ownerDigest": crypto::b64(&registro.dono),
                    "anchorGeneration": d.geracao_ancora, "pairingGeneration": geracao, "expiresAt": registro.vence,
                    "signature": crypto::b64(&crypto::sign(&admin, &registro.bytes()))
                }
            })
        };
        let chamar = |hub: &Hub, caller: &Caller, d: &Desafio, metodo, corpo: &Value| {
            let env = std::collections::HashMap::from([
                ("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY", crypto::b64(admin.verifying_key().as_bytes())),
                ("MEXERICA_COMPOSIO_WORKER_ROOT_KEY", crypto::b64(worker.verifying_key().as_bytes())),
                ("MEXERICA_COMPOSIO_ENVIRONMENT", d.ambiente.clone()),
                ("MEXERICA_COMPOSIO_ENROLLMENT_MODE", "create".into()),
                ("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE", envelope(d).to_string()),
            ]);
            atender(
                hub,
                caller,
                metodo,
                corpo,
                || Config::carregar(|k| env.get(k).cloned(), None),
                |key| chave_do_hub(&entry, key),
            )
        };
        let consultar = "composioEnrollmentChallenge";
        let confirmar = "composioEnrollmentConfirm";
        let consulta = |hub: &Hub| json!({"workspaceEpoch": hub.workspace.atual()});
        let confirmacao = |hub: &Hub, d: &Desafio, assinatura: &SigningKey| {
            json!({
                "workspaceEpoch": hub.workspace.atual(),
                "nonce": crypto::b64(&d.nonce),
                "deviceSignature": crypto::b64(&crypto::sign(assinatura, &d.bytes(APARELHO)))
            })
        };

        assert!(chamar(&hub, &caller, &desafio, consultar, &consulta(&hub)).is_err());
        entry.set_secret(chave_hub.as_bytes()).expect("chaveiro de teste");
        assert!(chamar(&hub, &Caller::Local, &desafio, consultar, &consulta(&hub)).is_err());
        let recebido = chamar(&hub, &caller, &desafio, consultar, &consulta(&hub)).expect("desafio admitido");
        assert_eq!(recebido, envelope(&desafio));
        assert!(chamar(&hub, &caller, &desafio, confirmar, &confirmacao(&hub, &desafio, &admin)).is_err());
        let corpo = confirmacao(&hub, &desafio, &aparelho);
        let (_, sem_sessao) = crate::fork::autoridade::autenticar(&hub, &device.key).expect("aparelho pareado");
        let sem_sessao = pedido(&hub, sem_sessao);
        let erro = chamar(&hub, &sem_sessao, &desafio, confirmar, &corpo).expect_err("aparelho sem sessão");
        assert!(erro.is::<Forbidden>());
        {
            let db = hub.store.db.locked();
            db.execute_batch(
                "PRAGMA foreign_keys = ON;
                 CREATE TABLE teste_pai(id INTEGER PRIMARY KEY);
                 CREATE TABLE teste_filho(id INTEGER REFERENCES teste_pai(id) DEFERRABLE INITIALLY DEFERRED);
                 CREATE TABLE IF NOT EXISTS fork_composio_desafios_consumidos(nonce BLOB PRIMARY KEY NOT NULL CHECK(length(nonce) = 32)) STRICT;
                 CREATE TRIGGER teste_falhar_commit AFTER INSERT ON fork_composio_desafios_consumidos
                 BEGIN INSERT INTO teste_filho VALUES(1); END;",
            )
            .expect("falha diferida no commit");
        }
        let erro = chamar(&hub, &caller, &desafio, confirmar, &corpo).expect_err("sem prova se o commit falhar");
        assert!(erro.is::<Forbidden>());
        {
            let db = hub.store.db.locked();
            let contagem: i64 = db
                .query_row("SELECT COUNT(*) FROM fork_composio_desafios_consumidos", [], |r| r.get(0))
                .expect("consumo revertido");
            assert_eq!(contagem, 0);
            db.execute_batch("DROP TRIGGER teste_falhar_commit;").expect("restaurar escrita");
        }
        let resposta = chamar(&hub, &caller, &desafio, confirmar, &corpo).expect("confirmação");
        let prova = crypto::unb64_n(resposta["hubSignature"].as_str().expect("prova do Hub")).expect("assinatura");
        crypto::verify(&desafio.hub, &desafio.bytes(HUB), &prova).expect("prova válida");
        drop(caller);
        drop(hub);

        let hub = abrir();
        let caller = pedido(&hub, sessao_do_aparelho(&hub, &device.key, DONO, Papel::Dono));
        assert_eq!(chamar(&hub, &caller, &desafio, consultar, &consulta(&hub)).expect("vínculo preservado"), recebido);
        assert!(chamar(&hub, &caller, &desafio, confirmar, &corpo).is_err());
        let contar = || -> i64 {
            hub.store
                .db
                .locked()
                .query_row("SELECT COUNT(*) FROM fork_composio_desafios_consumidos", [], |r| r.get(0))
                .expect("consumo no banco reaberto")
        };
        assert_eq!(contar(), 1);

        let novo = Desafio { nonce: crypto::random(), ..desafio };
        let hub_revogar = Arc::downgrade(&hub);
        let chave_revogar = device.key.clone();
        *hub.store.before_owner_write.locked() = Some(Box::new(move || {
            let hub = hub_revogar.upgrade().expect("Hub ativo");
            *hub.store.before_owner_write.locked() = Some(Box::new(move || {
                let hub = hub_revogar.upgrade().expect("Hub ativo");
                assert!(hub.revoke_device(&chave_revogar).expect("revogação"));
            }));
        }));
        assert!(chamar(&hub, &caller, &novo, confirmar, &confirmacao(&hub, &novo, &aparelho)).is_err());
        assert!(hub.store.device(&device.key).is_none());
        assert_eq!(contar(), 1);
    }

    #[test]
    fn configuracao_fechada_sem_raizes_distintas_e_envelope_v2() {
        let admin = crypto::b64(SigningKey::from_bytes(&[1; 32]).verifying_key().as_bytes());
        let worker = crypto::b64(SigningKey::from_bytes(&[2; 32]).verifying_key().as_bytes());
        let envelope = json!({
            "challenge": {
                "environment": "isolado", "ownerRef": "titular_ficticio", "hubKey": "", "deviceKey": "",
                "anchorGeneration": 1, "pairingGeneration": 2, "operation": "create", "revokedGeneration": null,
                "nonce": "", "issuedAt": 1, "expiresAt": 2
            },
            "workerSignature": "",
            "pairingRecord": {
                "environment": "isolado", "ownerRef": "titular_ficticio", "pairedDeviceKey": "", "deviceKey": "",
                "ownerDigest": "", "anchorGeneration": 1, "pairingGeneration": 2, "expiresAt": 2, "signature": ""
            }
        });
        let mut env = std::collections::HashMap::from([
            ("MEXERICA_COMPOSIO_WORKER_ROOT_KEY", worker),
            ("MEXERICA_COMPOSIO_ENVIRONMENT", "isolado".to_owned()),
            ("MEXERICA_COMPOSIO_ENROLLMENT_MODE", "create".to_owned()),
            ("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE", envelope.to_string()),
        ]);
        assert!(Config::carregar(|k| env.get(k).cloned(), None).is_none());
        env.insert("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY", env["MEXERICA_COMPOSIO_WORKER_ROOT_KEY"].clone());
        assert!(Config::carregar(|k| env.get(k).cloned(), None).is_none());
        env.insert("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY", admin);
        assert!(Config::carregar(|k| env.get(k).cloned(), None).is_some());
        for invalid in ["{}".to_owned(), " ".repeat(4097)] {
            env.insert("MEXERICA_COMPOSIO_ENROLLMENT_CONTEXT", invalid);
            assert!(Config::carregar(|k| env.get(k).cloned(), None).expect("configuração legada").contexto.is_none());
        }
        assert!(Config::carregar(|k| env.get(k).cloned(), Some("{}")).is_none());
        let raw = env.remove("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE").expect("envelope legado");
        assert!(Config::carregar(|k| env.get(k).cloned(), Some(&raw)).is_some());
        assert!(Config::carregar(|k| env.get(k).cloned(), None).is_none());
        let mut v1 = envelope;
        v1["challenge"].as_object_mut().expect("desafio").remove("pairingGeneration");
        env.insert("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE", v1.to_string());
        assert!(Config::carregar(|k| env.get(k).cloned(), None).is_none());
    }
}
