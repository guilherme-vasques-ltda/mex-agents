//! Gaveta de respostas: o desfecho das últimas respostas de cada bot, por conversa e aba, para o app não deduzir
//! pela troca de status.
use crate::environment::Environment;
use crate::hub::Hub;
use crate::store::Lane;
use anyhow::{Result, anyhow};
use serde::Serialize;
use std::sync::Arc;

/// Quantas respostas terminadas cada bot guarda; só a mais recente de cada conversa e aba.
const GUARDADAS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Desfecho {
    Done,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Resposta {
    pub(crate) chat: String,
    pub(crate) session: Option<String>,
    pub(crate) outcome: Desfecho,
    pub(crate) at: i64,
}

/// Grava o desfecho no runtime do bot; quem chama emite o bot depois.
pub(crate) fn registrar(hub: &Hub, bot: &str, lane: &Lane, outcome: Desfecho) {
    hub.set_runtime(bot, |rt| {
        rt.respostas.retain(|r| r.chat != lane.chat || r.session != lane.session);
        rt.respostas.insert(
            0,
            Resposta { chat: lane.chat.clone(), session: lane.session.clone(), outcome, at: crate::store::now_ms() },
        );
        rt.respostas.truncate(GUARDADAS);
    });
}

/// O x da gaveta numa resposta em curso: para só a desta conversa e aba (num canal, a dos membros nela). Fora da Open,
/// a fila é do bot inteiro: o turno só para quando é desta conversa e aba.
pub(crate) async fn parar(hub: &Arc<Hub>, space: &str, bot: &str, lane: &Lane) -> Result<()> {
    let row = hub.store.bot(bot)?.filter(|r| !r.deleted).ok_or_else(|| anyhow!("unknown bot"))?;
    let grupo = row.config.is_group();
    let alvos = if grupo { row.config.members } else { vec![bot.to_owned()] };
    let nesta = |alvo: &str| hub.observed_runtime(alvo).and_then(|rt| rt.lane).as_ref() == Some(lane);
    let mut parar_fora_da_open = false;
    for alvo in &alvos {
        if Environment::is_open() {
            crate::fork::open_chat::stop_lane(alvo, lane);
        } else {
            parar_fora_da_open |= nesta(alvo);
        }
    }
    if parar_fora_da_open {
        if grupo {
            crate::fork::grupo_entrega::stop(hub, bot)?;
        } else {
            crate::fork::spaces::legacy_control(hub, space, bot, false).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "gaveta_testes.rs"]
mod testes;
