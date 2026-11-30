//! Gaveta de respostas: o desfecho das últimas respostas de cada bot, por conversa e aba, para o app não deduzir
//! pela troca de status.
use crate::LockExt;
use crate::api::devices::Caller;
use crate::environment::Environment;
use crate::hub::Hub;
use crate::store::Lane;
use anyhow::{Result, anyhow, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Quantas respostas terminadas o app recebe, contadas depois do filtro de audiência.
pub(crate) const GUARDADAS: usize = 5;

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

/// Grava o desfecho no runtime do bot, um por conversa e aba; quem chama emite o bot depois.
/// Aba fechada ou excluída não ganha desfecho, nem de um turno que terminou depois do fechamento.
pub(crate) fn registrar(hub: &Hub, bot: &str, lane: &Lane, outcome: Desfecho) {
    if let Some(sessao) = &lane.session
        && crate::fork::sessoes::store::get(&hub.store.db.locked(), sessao)
            .ok()
            .flatten()
            .is_none_or(|s| s.closed_at.is_some())
    {
        return;
    }
    hub.set_runtime(bot, |rt| {
        rt.respostas.retain(|r| r.chat != lane.chat || r.session != lane.session);
        rt.respostas.insert(
            0,
            Resposta { chat: lane.chat.clone(), session: lane.session.clone(), outcome, at: crate::store::now_ms() },
        );
    });
}

/// A aba saiu: o desfecho dela sai junto. Quem chama emite o bot depois.
pub(crate) fn esquecer(hub: &Hub, bot: &str, lane: &Lane) {
    hub.set_runtime(bot, |rt| rt.respostas.retain(|r| r.chat != lane.chat || r.session != lane.session));
}

/// Na Open, as abas extras são só deste computador: quem chega de fora vê, no estado do bot, só a conversa principal.
pub(crate) fn abas_visiveis(caller: &Caller) -> bool {
    matches!(caller, Caller::Local) || !Environment::is_open()
}

/// Último passo de todo estado de bot dentro de `v` antes de sair: sem `abas`, tira o desfecho e a resposta em curso
/// das abas extras; depois corta a gaveta em [`GUARDADAS`], contadas só entre as que quem pede pode ver.
pub(crate) fn projetar(v: &mut Value, abas: bool) {
    match v {
        Value::Object(o) => {
            if let Some(Value::Array(respostas)) = o.get_mut("recentReplies") {
                if !abas {
                    respostas.retain(|r| r["session"].is_null());
                }
                respostas.truncate(GUARDADAS);
            }
            if !abas && o.get("workingSession").is_some_and(|s| !s.is_null()) {
                let perguntas = o.get("pendingQuestions").and_then(Value::as_array).is_some_and(|q| !q.is_empty());
                o.insert("status".into(), json!(if perguntas { "needsInput" } else { "idle" }));
                o.insert("activity".into(), json!(""));
                for campo in ["activityCode", "startedAt", "resumeAt", "workingChat", "workingSession"] {
                    o.insert(campo.into(), Value::Null);
                }
                o.insert("startingEntries".into(), json!([]));
            }
            o.values_mut().for_each(|v| projetar(v, abas));
        }
        Value::Array(a) => a.iter_mut().for_each(|v| projetar(v, abas)),
        _ => {}
    }
}

/// Verdadeiro quando os dois estados de bot só diferem nas abas extras.
pub(crate) fn so_abas(antes: &Value, depois: &Value) -> bool {
    let (mut antes, mut depois) = (antes.clone(), depois.clone());
    projetar(&mut antes, false);
    projetar(&mut depois, false);
    antes == depois
}

/// Sem abas, um estado de bot igual ao último que saiu (tirada a revisão) só contaria que uma aba extra mudou.
pub(crate) fn repetido(vistos: &mut HashMap<String, Value>, event: &Value) -> bool {
    let Some(id) = event["bot"]["id"].as_str().filter(|_| event["type"] == "bot") else { return false };
    let mut bot = event["bot"].clone();
    if let Some(o) = bot.as_object_mut() {
        o.remove("rev");
    }
    vistos.insert(id.to_owned(), bot.clone()).is_some_and(|antes| antes == bot)
}

/// A conversa e a aba pedidas no `stop`; sem `chatId` é a parada antiga do bot inteiro. Tipo errado, ou aba sem
/// conversa, é recusado em vez de virar uma parada mais ampla.
pub(crate) fn seletor(pedido: &Value) -> Result<Option<Lane>> {
    let texto = |v: &Value| match v {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(anyhow!("invalid_reply_selector")),
    };
    let (chat, session) = (texto(&pedido["chatId"])?, texto(&pedido["sessionId"])?);
    let Some(chat) = chat else {
        ensure!(session.is_none(), "invalid_reply_selector");
        return Ok(None);
    };
    Ok(Some(Lane { chat, session }))
}

/// O alvo do x precisa ser uma conversa aberta deste bot e, numa aba extra, uma aba aberta da conversa principal dele.
/// Recusa qualquer outro seletor. Vale antes do pedido e de novo no ator, no ponto da parada.
pub(crate) fn conferir(hub: &Hub, space: &str, bot: &str, lane: &Lane) -> Result<()> {
    let conversa = hub.store.space_conversation(space, &lane.chat).map_err(|_| anyhow!("invalid_reply_selector"))?;
    ensure!(conversa.bot_id == bot && !conversa.closed, "invalid_reply_selector");
    if let Some(sessao) = &lane.session {
        let aba = crate::fork::sessoes::store::get(&hub.store.db.locked(), sessao)?;
        ensure!(
            lane.chat == bot && aba.is_some_and(|s| s.chat_id == bot && !s.principal && s.closed_at.is_none()),
            "invalid_reply_selector"
        );
    }
    Ok(())
}

/// O que o app via quando o x foi apertado: o `startedAt` do turno na tela (`None` sem turno) e o instante em
/// que o pedido chegou ao Hub. Um turno com outro início, ou uma mensagem criada depois, não é o que foi parado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Visto {
    pub(crate) turno: Turno,
    pub(crate) ate: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turno {
    /// Cliente antigo, sem `startedAt`: para o que estiver rodando na aba.
    SemConferir,
    /// O `startedAt` que o app mostrava.
    Viu(Option<i64>),
}

/// O `startedAt` opcional do `stop`: ausente é cliente antigo, sem conferência do turno; tipo errado é recusado.
pub(crate) fn visto(pedido: &Value) -> Result<Visto> {
    let turno = match pedido.get("startedAt") {
        None => Turno::SemConferir,
        Some(Value::Null) => Turno::Viu(None),
        Some(v) => Turno::Viu(Some(v.as_i64().ok_or_else(|| anyhow!("invalid_reply_selector"))?)),
    };
    Ok(Visto { turno, ate: crate::store::now_ms() })
}

/// O x da gaveta numa resposta em curso: para só a desta conversa e aba. Num canal, que não tem abas, para a sala.
pub(crate) async fn parar(
    hub: &Arc<Hub>,
    caller: &Caller,
    space: &str,
    bot: &str,
    lane: &Lane,
    visto: Visto,
) -> Result<()> {
    let row = hub.store.bot(bot)?.filter(|r| !r.deleted).ok_or_else(|| anyhow!("unknown bot"))?;
    if row.config.is_group() {
        ensure!(lane.chat == bot && lane.session.is_none(), "invalid_reply_selector");
        conferir(hub, space, bot, lane)?;
        if !Environment::is_open() {
            return crate::fork::grupo_entrega::stop(hub, bot);
        }
        for membro in &row.config.members {
            crate::fork::open_chat::stop_lane(membro, lane)?;
        }
        return Ok(());
    }
    ensure!(lane.session.is_none() || abas_visiveis(caller), "session_local_only");
    conferir(hub, space, bot, lane)?;
    if Environment::is_open() {
        return crate::fork::open_chat::stop_lane(bot, lane);
    }
    let (reply, result) = tokio::sync::oneshot::channel();
    hub.send_cmd(bot, crate::agent::bot::Cmd::StopReply { space: space.to_owned(), lane: lane.clone(), visto, reply })?;
    tokio::time::timeout(Duration::from_secs(10), result)
        .await
        .map_err(|_| anyhow!("context_control_pending"))???;
    Ok(())
}

#[cfg(test)]
#[path = "gaveta_testes.rs"]
mod testes;
