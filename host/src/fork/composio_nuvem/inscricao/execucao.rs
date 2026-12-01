use super::{
    MAX_INTEIRO, RegistroAparelho,
    canal::{ContextoWire, raiz},
    chave_local,
};
use crate::api::devices::Caller;
use crate::fork::{autoridade::Autoridade, sessao_clerk::vinculo, spaces, workspace};
use crate::hub::Hub;
use crate::remote::crypto;
use crate::store::now_ms;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

pub(crate) const DESAFIAR: &str = "composioExecutionChallenge";
pub(crate) const AUTORIZAR: &str = "composioExecutionAuthorize";
const TTL: i64 = 30_000;

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pedido {
    workspace_epoch: u64,
    local_space_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Desafio {
    challenge: String,
    local_space_key: String,
    hub_key: String,
    hub_generation: i64,
    deadline: i64,
}

struct Config {
    contexto: ContextoWire,
    registro: RegistroAparelho,
    admin: [u8; 32],
    worker: [u8; 32],
    ambiente: String,
    geracao: i64,
}

impl Config {
    fn carregar(env: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let admin = raiz(&env("MEXERICA_COMPOSIO_ADMIN_ROOT_KEY")?)?;
        let worker = raiz(&env("MEXERICA_COMPOSIO_WORKER_ROOT_KEY")?)?;
        let ambiente = env("MEXERICA_COMPOSIO_ENVIRONMENT")?;
        let geracao = match env("MEXERICA_COMPOSIO_ENROLLMENT_MODE")?.as_str() {
            "create" => 1,
            s => {
                let anterior = s.strip_prefix("replace:")?.parse::<i64>().ok()?;
                if anterior <= 0 {
                    return None;
                }
                anterior.checked_add(1)?
            }
        };
        let raw = env("MEXERICA_COMPOSIO_ENROLLMENT_CONTEXT")?;
        if raw.len() > 4096 || !(1..=MAX_INTEIRO).contains(&geracao) || admin == worker {
            return None;
        }
        let contexto: ContextoWire = serde_json::from_str(&raw).ok()?;
        let registro = contexto.pairing_record.registro().ok()?;
        Some(Self { contexto, registro, admin, worker, ambiente, geracao })
    }
}

pub(crate) struct Pendente {
    autoridade: Arc<Autoridade>,
    pedido: Pedido,
    config: Config,
    desafio: Desafio,
    iniciado: Instant,
    emitido: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Autorizacao {
    attestation: Atestado,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Atestado {
    kind: String,
    environment: String,
    owner_ref: String,
    deployment_id: String,
    manifest_hash: String,
    computer_id: String,
    grant_id: String,
    host_transport_key: String,
    hub_key: String,
    hub_generation: i64,
    paired_device_key: String,
    anchor_generation: i64,
    pairing_generation: i64,
    local_space_key: String,
    space_id: String,
    challenge: String,
    credential_digest: String,
    issued_at: i64,
    expires_at: i64,
    signature: String,
}

impl Atestado {
    fn conferir(&self, config: &Config, desafio: &Desafio, agora: i64) -> Result<()> {
        let c = &config.contexto;
        let r = &config.registro;
        ensure!(
            self.kind == "channel"
                && self.environment == config.ambiente
                && self.owner_ref == r.vinculo.titular
                && self.deployment_id == c.deployment_id
                && self.manifest_hash == c.manifest_hash
                && self.computer_id == c.computer_id
                && self.grant_id == c.grant_id
                && self.host_transport_key == c.host_transport_key
                && self.hub_key == desafio.hub_key
                && self.hub_generation == desafio.hub_generation
                && self.paired_device_key == crypto::b64(&r.chave_pareada)
                && self.anchor_generation == r.vinculo.geracao_ancora
                && self.pairing_generation == r.vinculo.epoca_pareamento
                && self.local_space_key == desafio.local_space_key
                && self.space_id.is_empty()
                && self.challenge == desafio.challenge
                && self.credential_digest.is_empty()
                && (1..=agora).contains(&self.issued_at)
                && (agora + 1..=desafio.deadline.min(r.vence)).contains(&self.expires_at)
                && self.expires_at - self.issued_at <= TTL,
            "atestado de canal divergente"
        );
        let campos = [
            "mexerica-composio-execution-attestation-v1",
            &self.kind,
            &self.environment,
            &self.owner_ref,
            &self.deployment_id,
            &self.manifest_hash,
            &self.computer_id,
            &self.grant_id,
            &self.host_transport_key,
            &self.hub_key,
            &self.hub_generation.to_string(),
            &self.paired_device_key,
            &self.anchor_generation.to_string(),
            &self.pairing_generation.to_string(),
            &self.local_space_key,
            &self.space_id,
            &self.challenge,
            &self.credential_digest,
            &self.issued_at.to_string(),
            &self.expires_at.to_string(),
        ];
        ensure!(campos.iter().all(|c| !c.contains('\0')), "transcrito inválido");
        let assinatura = crypto::unb64_n(&self.signature)?;
        ensure!(crypto::b64(&assinatura) == self.signature, "assinatura não canônica");
        crypto::verify(&config.worker, campos.join("\0").as_bytes(), &assinatura)
    }
}

fn conferir_local(
    hub: &Hub,
    autoridade: &Autoridade,
    pedido: &Pedido,
    config: &Config,
    conferir: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let r = &config.registro;
    autoridade.with_db_owner(hub, None, |tx, dono| {
        let dono = dono.context("canal sem titular")?;
        ensure!(
            matches!(vinculo::ler_on(tx), vinculo::Estado::Vinculado(v)
                if matches!(&v.tipo, vinculo::Tipo::Pessoal { dono: esperado } if esperado == dono))
                && workspace::epoch_on(tx)? == pedido.workspace_epoch
                && r.vinculo.ambiente == config.ambiente
                && (1..=MAX_INTEIRO).contains(&r.vinculo.geracao_ancora)
                && (1..=MAX_INTEIRO).contains(&r.vinculo.epoca_pareamento)
                && autoridade.geracao_capturada() == Some(r.vinculo.epoca_pareamento)
                && r.dono == crypto::sha256(&[b"mexerica-composio-owner-v2\0", dono.as_bytes()])
                && (now_ms() + 1..=MAX_INTEIRO).contains(&r.vence),
            "vínculo de execução divergente"
        );
        spaces::require_space(tx, &pedido.local_space_id)?;
        crypto::verify(&config.admin, &r.bytes(), &r.assinatura)?;
        config.contexto.conferir_instalacao(tx, hub, &config.ambiente, (&config.admin, &config.worker), r)?;
        conferir()
    })
}

impl Pendente {
    pub(crate) fn iniciar(hub: &Hub, caller: &Caller, epoch: u64, corpo: Value) -> Result<(Self, Value)> {
        let config = Config::carregar(|nome| std::env::var(nome).ok()).context("execução não configurada")?;
        Self::iniciar_com(hub, caller, epoch, corpo, config, |chave| chave_local(hub, chave))
    }

    fn iniciar_com(
        hub: &Hub,
        caller: &Caller,
        epoch: u64,
        corpo: Value,
        config: Config,
        chave_local: impl FnOnce(&[u8; 32]) -> Result<ed25519_dalek::SigningKey>,
    ) -> Result<(Self, Value)> {
        let Caller::Device { key, autoridade: Some(autoridade), .. } = caller else {
            anyhow::bail!("canal sem aparelho pareado");
        };
        ensure!(
            autoridade.inscricao_a2()
                && !autoridade.tem_admissao_de_requisicao()
                && key == &crypto::b64(&config.registro.chave_pareada),
            "aparelho de execução divergente"
        );
        let pedido: Pedido = serde_json::from_value(corpo)?;
        ensure!(pedido.workspace_epoch == epoch, "época do canal divergente");
        conferir_local(hub, autoridade, &pedido, &config, || Ok(()))?;
        let chave = chave_local(&crypto::unb64_n(&config.contexto.hub_key)?)?;
        let opaca = crypto::sign(
            &chave,
            &[b"mexerica-composio-execution-local-space-v1\0", pedido.local_space_id.as_bytes()].concat(),
        );
        let iniciado = Instant::now();
        let emitido = now_ms();
        let desafio = Desafio {
            challenge: crypto::b64(&crypto::random::<32>()),
            local_space_key: crypto::b64(&crypto::sha256(&[&opaca])),
            hub_key: config.contexto.hub_key.clone(),
            hub_generation: config.geracao,
            deadline: (emitido + TTL).min(config.registro.vence),
        };
        ensure!(desafio.deadline > emitido, "registro expirado");
        let resposta = serde_json::to_value(&desafio)?;
        Ok((Self { autoridade: autoridade.clone(), pedido, config, desafio, iniciado, emitido }, resposta))
    }

    pub(crate) fn autorizar(self, hub: &Hub, corpo: Value) -> Result<()> {
        let prova: Autorizacao = serde_json::from_value(corpo)?;
        conferir_local(hub, &self.autoridade, &self.pedido, &self.config, || {
            let decorrido = i64::try_from(self.iniciado.elapsed().as_millis())?;
            let agora = now_ms().max(self.emitido.saturating_add(decorrido));
            prova.attestation.conferir(&self.config, &self.desafio, agora)
        })
    }
}
