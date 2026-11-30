use super::{Confianca, Desafio, Inscricao, Pendente, RegistroAparelho, Vinculo, chave_local, conferir_titular};
use crate::api::devices::{Caller, Forbidden};
use crate::fork::autoridade::Autoridade;
use crate::hub::Hub;
use crate::remote::crypto;
use anyhow::{Context, Result, ensure};
use ed25519_dalek::VerifyingKey;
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

    fn admitir(&self, hub: &Hub, caller: &Caller) -> Result<Pendente> {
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
        let chave_hub = chave_local(hub, &desafio.hub)?;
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
    if Autoridade::de_requisicao(caller).and_then(Autoridade::sessao).is_none() {
        return Err(Forbidden.into());
    }
    let conf = Config::carregar(|nome| std::env::var(nome).ok()).context("inscrição Composio indisponível")?;
    let p = conf.admitir(hub, caller).map_err(|_| Forbidden)?;
    if metodo == "composioEnrollmentChallenge" {
        return Ok(serde_json::to_value(conf.envelope)?);
    }
    ensure!(metodo == "composioEnrollmentConfirm", "método de inscrição desconhecido");
    let nonce = b["nonce"].as_str().filter(|s| s.len() == 43).context("nonce inválido")?;
    ensure!(crypto::b64(&p.desafio.nonce) == nonce, "nonce divergente");
    let sig = b["deviceSignature"].as_str().filter(|s| s.len() == 86).context("prova inválida")?;
    let prova = p.confirmar_pareado(hub, caller, &crypto::unb64_n(sig)?).map_err(|_| Forbidden)?;
    Ok(json!({"hubSignature": crypto::b64(&prova)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuracao_fechada_sem_raizes_distintas_e_envelope_v2() {
        let admin = crypto::b64(ed25519_dalek::SigningKey::from_bytes(&[1; 32]).verifying_key().as_bytes());
        let worker = crypto::b64(ed25519_dalek::SigningKey::from_bytes(&[2; 32]).verifying_key().as_bytes());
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
