//! Medidor de contexto e compactar da conversa da Open. O Codex informa o uso (thread/tokenUsage/updated) e
//! compacta a thread (thread/compact/start); o Hub guarda a última medida por conversa, responde as mesmas leituras do
//! app completo (donnaContext, donnaContextCompact). Sem janela informada pelo motor não há medida: nada é inventado.
use crate::{
    LockExt,
    api::devices::{self, Caller},
    fork::{
        autoridade::Autoridade,
        contexto::{Compaction, Read, Usage},
        open_chat::{self, RUNNING},
    },
    hub::Hub,
    store::{BotConfig, Lane, Store, now_ms},
};
use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

pub(crate) const METHODS: &[&str] = &["donnaContext", "donnaContextCompact"];

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    epoch: u32,
    usage: Option<Usage>,
    last_compaction: Option<Compaction>,
    /// O Codex recusou thread/compact/start como método desconhecido: o app deixa de oferecer Comprimir até o prazo
    /// vencer, quando o motor pode ter sido atualizado e a compactação é tentada de novo.
    unsupported: bool,
    #[serde(default)]
    unsupported_at: i64,
}

const UNSUPPORTED_TTL_MS: i64 = 6 * 60 * 60 * 1000;

impl State {
    fn cannot_compact(&self) -> bool {
        self.unsupported && now_ms() - self.unsupported_at < UNSUPPORTED_TTL_MS
    }
}

fn state_key(chat: &str, account: &str) -> String {
    format!("open_chat.thread.{chat}.ctx.{account}")
}

fn load(hub: &Hub, chat: &str, account: &str) -> State {
    hub.store.kv_get(&state_key(chat, account)).and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default()
}

/// Grava a medida sob a autoridade que a pediu, na mesma transação que a confere; sem autoridade (rotinas), direto.
fn update(
    hub: &Hub,
    (bot, chat): (&str, &str),
    account: &str,
    authority: Option<&Autoridade>,
    change: impl FnOnce(&mut State),
) {
    let write = |db: &Connection| -> Result<()> {
        if !matches!(Store::bot_on(db, bot)?, Some(row) if !row.deleted) {
            return Ok(());
        }
        let key = state_key(chat, account);
        let raw: Option<String> = db.query_row("SELECT v FROM kv WHERE k = ?1", [&key], |row| row.get(0)).optional()?;
        let mut state: State = raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
        change(&mut state);
        db.execute(
            "INSERT INTO kv(k, v) VALUES(?1, ?2) ON CONFLICT(k) DO UPDATE SET v = ?2",
            rusqlite::params![key, serde_json::to_string(&state)?],
        )?;
        Ok(())
    };
    let result = match authority {
        Some(authority) => authority.with_db(hub, None, write),
        None => write(&hub.store.db.locked()),
    };
    if let Err(error) = result {
        tracing::warn!(%error, "a medida de contexto da Open não foi guardada");
    }
}

/// Guarda a medida do último turno: used é o tamanho do contexto na última chamada ao modelo.
pub(crate) fn record(
    hub: &Hub,
    target: (&str, &Lane),
    account: &str,
    (used, size): (u64, u64),
    authority: Option<&Autoridade>,
) {
    update(hub, (target.0, &target.1.chat), account, authority, |state| {
        state.usage = Some(Usage { epoch: state.epoch, used, size, updated_at: now_ms() });
    });
}

/// A compactação terminou: época nova (o app fecha o pedido por ela) e, se o motor já mediu o contexto novo, a medida.
pub(crate) fn compacted(
    hub: &Hub,
    target: (&str, &Lane),
    account: &str,
    measured: Option<(u64, u64)>,
    authority: Option<&Autoridade>,
) {
    update(hub, (target.0, &target.1.chat), account, authority, |state| {
        state.epoch += 1;
        state.unsupported = false;
        state.last_compaction = Some(Compaction { at: now_ms(), by_host: true });
        state.usage = measured.map(|(used, size)| Usage { epoch: state.epoch, used, size, updated_at: now_ms() });
    });
}

pub(crate) fn unsupported(hub: &Hub, target: (&str, &Lane), account: &str, authority: Option<&Autoridade>) {
    update(hub, (target.0, &target.1.chat), account, authority, |state| {
        state.unsupported = true;
        state.unsupported_at = now_ms();
    });
}

struct Chat {
    cfg: BotConfig,
    id: String,
    space: String,
    account: String,
    thread: Option<String>,
}

fn resolve(hub: &Hub, read: &Read) -> Result<Chat> {
    ensure!(crate::environment::Environment::is_open(), "context_engine_unavailable");
    ensure!(read.hub_id.as_deref().is_none_or(|id| id == hub.host_id), "context_engine_changed");
    let id = read.conversation_id.as_deref().unwrap_or(&read.bot_id);
    let space = read.space_id.as_deref().unwrap_or(crate::fork::spaces::PERSONAL);
    let conversation = hub.store.space_conversation(space, id)?;
    ensure!(read.bot_id == id || read.bot_id == conversation.bot_id, "cross_conversation_reference");
    ensure!(read.session_id.as_deref().is_none_or(|session| session == id), "unknown_session");
    let row = hub.store.bot(&conversation.bot_id)?.filter(|r| !r.deleted).ok_or_else(|| anyhow!("bot_not_found"))?;
    ensure!(!row.config.is_group(), "context_group_unsupported");
    let (account, _, _) = open_chat::account_profile(hub, &row.config)?;
    let thread = open_chat::saved_thread(hub, &Lane::main(id), &account, &conversation.bot_id)?;
    Ok(Chat { cfg: row.config, id: id.to_owned(), space: conversation.space_id, account, thread })
}

fn scope_id(hub: &Hub, chat: &Chat) -> Result<String> {
    let scope = (&chat.id, &hub.host_id, &chat.space, &chat.account, &chat.thread);
    Ok(crate::agent::registry::sha256_hex(&serde_json::to_vec(&scope)?))
}

fn context_id(hub: &Hub, chat: &Chat, epoch: u32) -> Result<String> {
    Ok(crate::agent::registry::sha256_hex(&serde_json::to_vec(&(scope_id(hub, chat)?, epoch))?))
}

pub(crate) fn call(hub: &Arc<Hub>, caller: &Caller, method: &str, body: Value) -> Result<Value> {
    devices::permit(caller, "send")?;
    let authority = Autoridade::capturar(hub, caller)?;
    let read: Read = serde_json::from_value(body).map_err(|_| anyhow!("invalid_context_request"))?;
    let chat = resolve(hub, &read)?;
    let state = load(hub, &chat.id, &chat.account);
    if method == "donnaContextCompact" {
        return compact(hub, &chat, &state, read.context_id.as_deref(), authority);
    }
    let mut answer = json!({"hubId": hub.host_id, "botId": chat.id, "sessionId": chat.id, "spaceId": chat.space,
        "epoch": state.epoch, "scopeId": scope_id(hub, &chat)?});
    Autoridade::no_efeito(hub, Some(&authority), || Ok(()))?;
    let Some(usage) = state.usage.as_ref().filter(|u| u.size > 0 && u.epoch == state.epoch) else { return Ok(answer) };
    let mut context = json!({"used": usage.used, "size": usage.size, "updatedAt": usage.updated_at,
        "trigger": 0, "canCompact": chat.thread.is_some() && !state.cannot_compact(),
        "busy": !open_chat::open_busy(&[chat.cfg.id.as_str()]).is_empty(),
        "contextId": context_id(hub, &chat, state.epoch)?, "automaticPaused": false, "automaticFailures": 0});
    if let Some(last) = state.last_compaction {
        context["lastCompaction"] = serde_json::to_value(last)?;
    }
    answer["context"] = context;
    Ok(answer)
}

fn can_compact(hub: &Hub, chat: &Chat, state: &State, context: Option<&str>) -> Result<()> {
    ensure!(!state.cannot_compact(), "context_cannot_compact");
    ensure!(chat.thread.is_some(), "context_unavailable");
    ensure!(state.usage.as_ref().is_some_and(|u| u.size > 0 && u.epoch == state.epoch), "context_unavailable");
    ensure!(context == Some(context_id(hub, chat, state.epoch)?.as_str()), "context_engine_changed");
    Ok(())
}

fn compact(hub: &Arc<Hub>, chat: &Chat, state: &State, context: Option<&str>, authority: Autoridade) -> Result<Value> {
    can_compact(hub, chat, state, context)?;
    open_chat::precheck(hub, &chat.cfg, "")?;
    Autoridade::no_efeito(hub, Some(&authority), || Ok(()))?;
    let mut running = RUNNING.locked();
    let ticket = open_chat::admit_locked(&mut running, hub, &chat.cfg).map_err(|error| {
        if error.to_string().starts_with("open_chat_busy") { anyhow!("context_busy") } else { error }
    })?;
    let current = load(hub, &chat.id, &chat.account);
    drop(running);
    can_compact(hub, chat, &current, context)?;
    open_chat::compact(hub, ticket, &chat.cfg, Lane::main(&chat.id), authority);
    Ok(json!({"accepted": true}))
}
