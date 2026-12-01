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
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

const TTL: i64 = 30_000;

mod vinculo_space;
pub(crate) use vinculo_space::{apagar_do_space, migrate};

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pedido {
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
    epoch: u64,
    pedido: Pedido,
    config: Config,
    desafio: Desafio,
    iniciado: Instant,
    emitido: i64,
}

pub(crate) struct VinculoPendente {
    canal: Pendente,
    pedido_id: String,
    vence: i64,
}

#[derive(Clone, Copy)]
enum ProvaEsperada<'a> {
    Canal,
    Space(&'a str),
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
    fn conferir(&self, config: &Config, desafio: &Desafio, agora: i64, esperada: ProvaEsperada) -> Result<()> {
        let c = &config.contexto;
        let r = &config.registro;
        let (tipo, nonce, limite, space_ok) = match esperada {
            ProvaEsperada::Canal => ("channel", desafio.challenge.as_str(), desafio.deadline, self.space_id.is_empty()),
            ProvaEsperada::Space(id) => (
                "space",
                id,
                r.vence,
                self.space_id
                    .strip_prefix("sp_")
                    .and_then(|id| crypto::unb64_n::<16>(id).ok().map(|bytes| crypto::b64(&bytes) == id))
                    .unwrap_or(false),
            ),
        };
        ensure!(
            self.kind == tipo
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
                && space_ok
                && self.challenge == nonce
                && self.credential_digest.is_empty()
                && (1..=agora).contains(&self.issued_at)
                && (agora + 1..=limite.min(r.vence)).contains(&self.expires_at)
                && self.expires_at - self.issued_at <= TTL,
            "atestado de execução divergente"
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

fn conferir_local<T>(
    hub: &Hub,
    autoridade: &Autoridade,
    epoch: u64,
    pedido: &Pedido,
    config: &Config,
    conferir: impl FnOnce(&Connection) -> Result<T>,
) -> Result<T> {
    let r = &config.registro;
    autoridade.with_db_owner(hub, None, |tx, dono| {
        let dono = dono.context("canal sem titular")?;
        ensure!(
            matches!(vinculo::ler_on(tx), vinculo::Estado::Vinculado(v)
                if matches!(&v.tipo, vinculo::Tipo::Pessoal { dono: esperado } if esperado == dono))
                && workspace::epoch_on(tx)? == epoch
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
        conferir(tx)
    })
}

impl Pendente {
    pub(crate) fn iniciar(
        hub: &Hub,
        caller: &Caller,
        epoch: u64,
        prazo_canal: i64,
        corpo: Value,
    ) -> Result<(Self, Value)> {
        let config = Config::carregar(|nome| std::env::var(nome).ok()).context("execução não configurada")?;
        Self::iniciar_com(hub, caller, epoch, prazo_canal, corpo, config, |chave| chave_local(hub, chave))
    }

    fn iniciar_com(
        hub: &Hub,
        caller: &Caller,
        epoch: u64,
        prazo_canal: i64,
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
        conferir_local(hub, autoridade, epoch, &pedido, &config, |_| Ok(()))?;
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
            deadline: (emitido + TTL).min(config.registro.vence).min(prazo_canal),
        };
        ensure!(desafio.deadline > emitido, "registro expirado");
        let resposta = serde_json::to_value(&desafio)?;
        Ok((Self { autoridade: autoridade.clone(), epoch, pedido, config, desafio, iniciado, emitido }, resposta))
    }

    fn agora(&self) -> Result<i64> {
        let decorrido = i64::try_from(self.iniciado.elapsed().as_millis())?;
        let agora = now_ms().max(self.emitido.saturating_add(decorrido));
        ensure!(agora < self.desafio.deadline, "canal expirado");
        Ok(agora)
    }

    fn conferir_canal(&self, prova: &Atestado) -> Result<()> {
        prova.conferir(&self.config, &self.desafio, self.agora()?, ProvaEsperada::Canal)
    }

    pub(crate) fn autorizar(self, hub: &Hub, corpo: Value) -> Result<(VinculoPendente, Value)> {
        self.autorizar_com(hub, corpo, |chave| chave_local(hub, chave))
    }

    fn autorizar_com(
        self,
        hub: &Hub,
        corpo: Value,
        chave: impl FnOnce(&[u8; 32]) -> Result<ed25519_dalek::SigningKey>,
    ) -> Result<(VinculoPendente, Value)> {
        let prova: Autorizacao = serde_json::from_value(corpo)?;
        let pedido_id = crypto::b64(&crypto::random::<32>());
        let vence = self.desafio.deadline.min(prova.attestation.expires_at);
        let resposta = self.pedido_vinculo(hub, &prova.attestation, &pedido_id, vence, chave)?;
        Ok((VinculoPendente { canal: self, pedido_id, vence }, resposta))
    }

    fn pedido_vinculo(
        &self,
        hub: &Hub,
        prova: &Atestado,
        pedido_id: &str,
        vence: i64,
        chave: impl FnOnce(&[u8; 32]) -> Result<ed25519_dalek::SigningKey>,
    ) -> Result<Value> {
        conferir_local(hub, &self.autoridade, self.epoch, &self.pedido, &self.config, |_| {
            self.conferir_canal(prova)?;
            let chave = chave(&crypto::unb64_n(&self.desafio.hub_key)?)?;
            let emitido = self.agora()?;
            ensure!(emitido < vence, "atestado expirado");
            vinculo_space::pedido(&self.config, &self.desafio, &chave, pedido_id, emitido, vence)
        })
    }
}

impl VinculoPendente {
    pub(crate) fn confirmar(self, hub: &Hub, corpo: Value) -> Result<()> {
        let prova: Autorizacao = serde_json::from_value(corpo)?;
        let p = self.canal;
        conferir_local(hub, &p.autoridade, p.epoch, &p.pedido, &p.config, |tx| {
            let prova = prova.attestation;
            let agora = p.agora()?;
            ensure!(agora < self.vence, "pedido de vínculo expirado");
            prova.conferir(&p.config, &p.desafio, agora, ProvaEsperada::Space(&self.pedido_id))?;
            vinculo_space::gravar(tx, &p.pedido, &prova)
        })
    }
}
