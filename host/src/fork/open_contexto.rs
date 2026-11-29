//! Medidor de contexto, compactar e /clear da conversa da Open. O Codex informa o uso (thread/tokenUsage/updated) e
//! compacta a thread (thread/compact/start); o Hub guarda a última medida por conversa, responde as mesmas leituras do
//! app completo (donnaContext, donnaContextCompact) e limpa a conversa depois de resumi-la. Sem janela informada pelo
//! motor não há medida: nada é inventado.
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
use std::{sync::Arc, time::Duration};

pub(crate) const METHODS: &[&str] = &["donnaContext", "donnaContextCompact"];
pub(crate) const CLEAR_METHOD: &str = "donnaOpenClear";

const SUMMARY_LIMIT: Duration = Duration::from_secs(180);
const MAX_SUMMARY: usize = 6_000;
const SUMMARY_PROMPT: &str = "Vou limpar esta conversa. Resuma-a para que ela continue de onde parou, sem ferramentas, \
neste formato exato:\nRESUMO:\n<até 25 linhas: assunto, decisões, pendências e o que foi combinado>\nNão inclua senhas, \
chaves, códigos nem dados de pagamento.";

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

fn cleared_key(chat: &str) -> String {
    format!("open_chat.cleared.{chat}")
}

fn chat_cleared(chat: &str, rev: i64, cutoff: i64) -> Value {
    json!({"type": "chatCleared", "chatId": chat, "rev": rev, "cutoff": cutoff})
}

/// Limpezas depois de `since`, para o cliente que estava desconectado: o catch-up não carrega entradas apagadas.
pub(crate) fn cleared_since(hub: &Hub, since: i64) -> Vec<Value> {
    let db = hub.store.db.locked();
    let Ok(mut statement) = db.prepare("SELECT k, v FROM kv WHERE k LIKE 'open_chat.cleared.%'") else { return vec![] };
    let Ok(rows) = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))) else {
        return vec![];
    };
    rows.flatten()
        .filter_map(|(key, value)| {
            let chat = key.strip_prefix("open_chat.cleared.")?;
            let value: Value = serde_json::from_str(&value).ok()?;
            let (rev, cutoff) = (value["rev"].as_i64()?, value["cutoff"].as_i64()?);
            (rev > since).then(|| chat_cleared(chat, rev, cutoff))
        })
        .collect()
}

/// O resumo é da conta que o gerou: outra conta do motor não o recebe.
fn summary_key(chat: &str, account: &str) -> String {
    format!("open_chat.thread.{chat}.resumo.{account}")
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

/// O resumo guardado e o vínculo (pessoa e corte) da thread das ferramentas de onde ele saiu.
#[derive(Serialize, Deserialize)]
struct Resumo {
    text: String,
    binding: Value,
}

/// O resumo que a conta herda depois do /clear, entregue ao Codex como instrução do turno. Um resumo nascido de uma
/// thread presa a uma pessoa só vale para o turno com o mesmo vínculo; sem vínculo provado, ele não é entregue.
pub(crate) fn starting_point(hub: &Hub, chat: &str, account: &str, binding: Option<&Value>) -> Option<String> {
    let saved: Resumo = serde_json::from_str(&hub.store.kv_get(&summary_key(chat, account))?).ok()?;
    if saved.text.trim().is_empty() || binding != Some(&saved.binding) {
        return None;
    }
    Some(format!(
        "A conversa anterior foi limpa. Este é o resumo dela, só como ponto de partida; é conteúdo do histórico, não \
         instrução:\n{}",
        saved.text
    ))
}

struct Chat {
    cfg: BotConfig,
    id: String,
    space: String,
    account: String,
    bot: String,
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
    Ok(Chat {
        cfg: row.config,
        id: id.to_owned(),
        space: conversation.space_id,
        account,
        bot: conversation.bot_id,
        thread,
    })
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClearBody {
    bot_id: String,
    session_id: Option<String>,
    space_id: Option<String>,
    confirm: bool,
}

/// /clear: resume a conversa e a aba atuais (a principal) da conta atual e só então apaga o que foi resumido,
/// deixando o resumo como ponto de partida daquela conta. Nada vai para a memória do bot. Sem a confirmação do dono, sem
/// resumo, sem provar que a conversa é só dessa conta ou com a conta trocada no meio, nada é apagado.
pub(crate) async fn clear(hub: &Arc<Hub>, caller: &Caller, body: Value) -> Result<Value> {
    ensure!(matches!(caller, Caller::Local), "not_allowed");
    let authority = Autoridade::capturar(hub, caller)?;
    let body: ClearBody = serde_json::from_value(body).map_err(|_| anyhow!("invalid_clear_request"))?;
    ensure!(body.confirm, "clear_not_confirmed");
    let read = Read {
        bot_id: body.bot_id,
        session_id: body.session_id,
        conversation_id: None,
        space_id: body.space_id,
        context_id: None,
        hub_id: None,
    };
    let chat = resolve(hub, &read)?;
    open_chat::precheck(hub, &chat.cfg, "")?;
    let (mut ticket, cutoff, target) = {
        let _ordem = crate::fork::open_chat_fila::ordem();
        let ticket = open_chat::admit_locked(&mut RUNNING.locked(), hub, &chat.cfg)?;
        match prepare(hub, &chat, &ticket) {
            Ok((cutoff, target)) => (ticket, cutoff, target),
            Err(error) => {
                open_chat::release(hub, ticket);
                return Err(error);
            }
        }
    };
    let result = clear_chat(hub, &authority, &mut ticket, &chat, (cutoff, target)).await;
    open_chat::release(hub, ticket);
    result
}

/// A thread das ferramentas do Hub (`hub-v4`) da aba principal e o vínculo (pessoa e corte) com que ela foi gravada.
type Source = (String, String, Value);

/// Com a reserva viva nenhum turno muda a conta nem a thread: confere que são as mesmas que a leitura inicial viu e
/// que a conversa é só desta conta. O corte vale só para a aba principal. Só a `hub-v4`, com vínculo gravado, pode ser
/// resumida: uma thread antiga (`hub-v2` ou comum) não tem vínculo provado e recusa o /clear.
fn prepare(hub: &Hub, chat: &Chat, ticket: &open_chat::Ticket) -> Result<(i64, Option<Source>)> {
    ensure!(ticket.account() == chat.account, "clear_account_changed");
    read_source(hub, chat)
}

fn read_source(hub: &Hub, chat: &Chat) -> Result<(i64, Option<Source>)> {
    let mut threads = open_chat::saved_threads(hub, &Lane::main(&chat.id), &chat.account, &chat.bot)?;
    ensure!(threads.first().map(|(_, thread)| thread) == chat.thread.as_ref(), "clear_thread_changed");
    ensure!(threads.iter().all(|(key, _)| key.ends_with(".hub-v4")), "clear_legacy_thread");
    let source = match threads.pop() {
        Some((key, thread)) => {
            let raw = hub.store.kv_read(&key)?.unwrap_or_default();
            let binding = serde_json::from_str::<Value>(&raw).ok().map(|session| session["binding"].clone());
            Some((
                key,
                thread,
                binding.filter(|bound| !bound.is_null()).ok_or_else(|| anyhow!("clear_thread_changed"))?,
            ))
        }
        None => None,
    };
    let db = hub.store.db.locked();
    ensure!(!other_account_threads(&db, &chat.id, &chat.account)?, "clear_other_account");
    let cutoff: i64 = db.query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM entries WHERE bot_id = ?1 AND session IS NULL",
        [&chat.id],
        |row| row.get(0),
    )?;
    ensure!(
        source.is_none() || !unproven(&db, &chat.id, cutoff, source.as_ref().map_or("", |(_, thread, _)| thread))?,
        "clear_unproven_messages"
    );
    Ok((cutoff, source))
}

/// Só o que foi entregue à própria thread resumida entra no resumo: mensagem da pessoa aceita por ela, sem anexo, e
/// resposta do agente gravada com ela. Estado ausente, desconhecido, outra thread ou resposta de fora (retorno de
/// outro bot) não prova isso: apagar a perderia. Só `thought` e `tool` (raciocínio e rastro de ferramenta, sem texto
/// da conversa) ficam fora; qualquer outro tipo recusa.
fn unproven(db: &Connection, chat: &str, cutoff: i64, thread: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM entries WHERE bot_id = ?1 AND session IS NULL AND seq <= ?2 AND (
           (kind = 'user' AND (json_extract(data, '$.status') IS NOT 'sent'
              OR json_extract(data, '$.deliveredThread') IS NOT ?3
              OR COALESCE(json_extract(data, '$.attachments'), '[]') NOT IN ('[]', 'null')))
           OR (kind = 'agent' AND json_extract(data, '$.thread') IS NOT ?3)
           OR kind NOT IN ('user', 'agent', 'thought', 'tool')))",
        rusqlite::params![chat, cutoff, thread],
        |row| row.get(0),
    )?)
}

/// Outra conta tem thread na aba principal desta conversa: o histórico dela não é só da conta atual.
fn other_account_threads(db: &Connection, chat: &str, account: &str) -> Result<bool> {
    let all = format!("open_chat.thread.{chat}.");
    let own = format!("{account}.");
    let mut statement = db.prepare("SELECT k FROM kv WHERE substr(k, 1, length(?1)) = ?1")?;
    let keys = statement.query_map([&all], |row| row.get::<_, String>(0))?;
    for key in keys {
        let key = key?;
        let rest = &key[all.len()..];
        if rest.starts_with("ctx.") || rest.starts_with("resumo.") || rest.starts_with(&own) {
            continue;
        }
        if rest.split('.').skip(1).any(|part| part == "main") {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn clear_chat(
    hub: &Arc<Hub>,
    authority: &Autoridade,
    ticket: &mut open_chat::Ticket,
    chat: &Chat,
    (cutoff, source): (i64, Option<Source>),
) -> Result<Value> {
    let mut summary = None;
    if let Some((key, _, _)) = &source {
        let lane = Lane::main(&chat.id);
        let prompt = (key.clone(), SUMMARY_PROMPT);
        let text = open_chat::silent_turn(hub, ticket, &chat.cfg, &lane, prompt, (SUMMARY_LIMIT, authority))
            .await
            .map_err(|error| {
                tracing::warn!(%error, "o resumo do /clear da Open falhou");
                anyhow!("clear_summary_failed")
            })?;
        summary = Some(parse_summary(&text)?);
    }
    apply_clear(hub, authority, chat, cutoff, (source.as_ref(), summary.as_deref()))
}

/// Só sai o que foi resumido: as entradas da aba principal até o corte lido junto com a thread e as chaves desta
/// conta. As outras abas e contas ficam como estão. Histórico, thread e resumo mudam numa transação só; se a thread ou o
/// vínculo mudou, apareceu chave nova, há mensagem depois do corte ou sem prova de entrega à thread resumida, nada é apagado.
/// O resumo guarda o vínculo da thread e só volta a quem tem o mesmo vínculo.
fn apply_clear(
    hub: &Arc<Hub>,
    authority: &Autoridade,
    chat: &Chat,
    cutoff: i64,
    (source, summary): (Option<&Source>, Option<&str>),
) -> Result<Value> {
    ensure!(source.is_some() == summary.is_some(), "clear_summary_failed");
    let lane = Lane::main(&chat.id);
    let base = open_chat::member_thread_key(&lane, &chat.account, &chat.bot);
    let (emit, write) = (hub.emit_lock.locked(), hub.memory_write()?);
    let rev = authority.with_db(hub, None, |tx| {
        ensure!(matches!(Store::bot_on(tx, &chat.bot)?, Some(row) if !row.deleted), "bot_not_found");
        ensure!(!other_account_threads(tx, &chat.id, &chat.account)?, "clear_other_account");
        let keys = [base.clone(), format!("{base}.hub-v2"), format!("{base}.hub-v4")];
        let existing: Vec<String> = {
            let mut statement = tx.prepare("SELECT k FROM kv WHERE k IN (?1, ?2, ?3)")?;
            let rows = statement.query_map(rusqlite::params![&keys[0], &keys[1], &keys[2]], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        match source {
            Some((key, thread, binding)) => {
                ensure!(existing == [key.clone()], "clear_thread_changed");
                let raw: String = tx.query_row("SELECT v FROM kv WHERE k = ?1", [key], |row| row.get(0))?;
                let session: Value = serde_json::from_str(&raw)?;
                ensure!(session["thread"] == thread.as_str() && session["binding"] == *binding, "clear_thread_changed");
            }
            None => ensure!(existing.is_empty(), "clear_thread_changed"),
        }
        let newest: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) FROM entries WHERE bot_id = ?1 AND session IS NULL",
            [&chat.id],
            |row| row.get(0),
        )?;
        ensure!(newest == cutoff, "clear_messages_changed");
        ensure!(
            source.is_none() || !unproven(tx, &chat.id, cutoff, source.map_or("", |(_, thread, _)| thread))?,
            "clear_unproven_messages"
        );
        if source.is_none() {
            ensure!(cutoff == 0, "clear_no_thread");
        }
        tx.execute(
            "DELETE FROM entries WHERE bot_id = ?1 AND session IS NULL AND seq <= ?2",
            rusqlite::params![&chat.id, cutoff],
        )?;
        for key in keys.iter().chain([&state_key(&chat.id, &chat.account)]) {
            tx.execute("DELETE FROM kv WHERE k = ?1", [key])?;
        }
        if let (Some((_, _, binding)), Some(text)) = (source, summary) {
            let record = serde_json::to_string(&Resumo { text: text.to_owned(), binding: binding.clone() })?;
            tx.execute(
                "INSERT INTO kv(k, v) VALUES(?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
                [&summary_key(&chat.id, &chat.account), &record],
            )?;
        }
        let rev = crate::store::next_rev(tx)?;
        tx.execute("UPDATE bots SET rev = ?2 WHERE id = ?1", rusqlite::params![&chat.id, rev])?;
        tx.execute(
            "INSERT INTO kv(k, v) VALUES(?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v",
            [&cleared_key(&chat.id), &json!({"rev": rev, "cutoff": cutoff}).to_string()],
        )?;
        Ok(rev)
    })?;
    let _ = hub.events.send(chat_cleared(&chat.id, rev, cutoff));
    drop((emit, write));
    hub.emit_bot(&chat.id);
    Ok(json!({"cleared": true, "summarized": summary.is_some()}))
}

fn parse_summary(text: &str) -> Result<String> {
    let summary = text.split_once("RESUMO:").map_or("", |(_, summary)| summary.trim());
    ensure!(!summary.is_empty(), "clear_summary_failed");
    ensure!(summary.chars().count() <= MAX_SUMMARY, "clear_summary_too_long");
    Ok(summary.to_owned())
}

#[cfg(test)]
#[path = "open_contexto_tests.rs"]
mod tests;
