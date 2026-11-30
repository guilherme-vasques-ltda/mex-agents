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

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegistroWire {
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

struct Config {
    admin: [u8; 32],
    worker: [u8; 32],
    ambiente: String,
    modo: Inscricao,
    envelope: Envelope,
}

fn raiz(raw: &str) -> Option<[u8; 32]> {
    let bytes = crypto::unb64_n(raw).ok()?;
    let chave = VerifyingKey::from_bytes(&bytes).ok()?;
    (!chave.is_weak() && crypto::b64(&bytes) == raw).then_some(bytes)
}

impl Config {
    fn carregar(env: impl Fn(&str) -> Option<String>) -> Option<Self> {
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
        let raw = env("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE")?;
        if raw.len() > 4096 {
            return None;
        }
        Some(Self { admin, worker, ambiente, modo, envelope: serde_json::from_str(&raw).ok()? })
    }

    fn admitir(
        &self,
        hub: &Hub,
        caller: &Caller,
        obter_chave: impl FnOnce(&[u8; 32]) -> Result<SigningKey>,
    ) -> Result<Pendente> {
        let wire = &self.envelope;
        let r = &wire.pairing_record;
        let c = &wire.challenge;
        let chave = crypto::unb64_n(caller.device_key())?;
        let registro = RegistroAparelho {
            vinculo: Vinculo {
                ambiente: r.environment.clone(),
                titular: r.owner_ref.clone(),
                aparelho: crypto::unb64_n(&r.device_key)?,
                geracao_ancora: r.anchor_generation,
                epoca_pareamento: r.pairing_generation,
            },
            chave_pareada: crypto::unb64_n(&r.paired_device_key)?,
            dono: crypto::unb64_n(&r.owner_digest)?,
            vence: r.expires_at,
            assinatura: crypto::unb64_n(&r.signature)?,
        };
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
        Autoridade::proprio_with_db(hub, caller, |_, geracao| {
            ensure!(geracao == Some(pendente.vinculo.epoca_pareamento), "pareamento divergente");
            Ok(())
        })?;
        Ok(pendente)
    }
}

pub(crate) fn call(hub: &Hub, caller: &Caller, metodo: &str, b: &Value) -> Result<Value> {
    atender(
        hub,
        caller,
        metodo,
        b,
        || Config::carregar(|nome| std::env::var(nome).ok()),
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
    let p = conf.admitir(hub, caller, &obter_chave).map_err(|_| Forbidden)?;
    if metodo == "composioEnrollmentChallenge" {
        return Ok(serde_json::to_value(conf.envelope)?);
    }
    ensure!(metodo == "composioEnrollmentConfirm", "método de inscrição desconhecido");
    let nonce = b["nonce"].as_str().filter(|s| s.len() == 43).context("nonce inválido")?;
    ensure!(crypto::b64(&p.desafio.nonce) == nonce, "nonce divergente");
    let sig = b["deviceSignature"].as_str().filter(|s| s.len() == 86).context("prova inválida")?;
    let prova = p.confirmar_pareado(hub, caller, obter_chave, &crypto::unb64_n(sig)?).map_err(|_| Forbidden)?;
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
                || Config::carregar(|k| env.get(k).cloned()),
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
        assert!(Config::carregar(|k| env.get(k).cloned()).is_none());
        env.insert("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY", env["MEXERICA_COMPOSIO_WORKER_ROOT_KEY"].clone());
        assert!(Config::carregar(|k| env.get(k).cloned()).is_none());
        env.insert("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY", admin);
        assert!(Config::carregar(|k| env.get(k).cloned()).is_some());
        let mut v1 = envelope;
        v1["challenge"].as_object_mut().expect("desafio").remove("pairingGeneration");
        env.insert("MEXERICA_COMPOSIO_ENROLLMENT_CHALLENGE", v1.to_string());
        assert!(Config::carregar(|k| env.get(k).cloned()).is_none());
    }
}
