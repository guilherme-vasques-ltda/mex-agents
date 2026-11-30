//! Caixa Gmail real pelo conector curado, sempre mediada pelo Hub.
//!
//! O token da conta só existe dentro da sessão MCP do Hub (Session), com o destino fixo da ficha
//! (HTTPS, sem seguir redirecionamento). Cada operação confere o vínculo da caixa, a permissão do
//! participante e a ferramenta descoberta antes do envio e de novo antes de projetar a resposta. Só
//! saem campos projetados: nada de HTML, link ativo, ID do provedor ou page token.
use super::{
    link::{self, Link},
    model::{MailError, Participant, Permission},
    store,
};
use crate::{
    LockExt,
    api::devices::{Caller, Forbidden},
    fork::{
        conectores::{mcp_version, oauth_refresh, oauth_runtime::RuntimeIntent},
        spaces::PERSONAL,
        web_local::SessaoStreamGuard,
    },
    guard_hub::mcp::http::{Mediation, PolicyDenied, Session, Target},
    hub::Hub,
    market::{self, Connector},
    store::{BotConfig, now_ms},
};
use anyhow::{Result, anyhow, ensure};
use reqwest::{Url, header::HeaderMap};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

tokio::task_local! {
    /// Sessão Web que pediu a leitura; só o roteador HTTP a define.
    static SESSAO: Arc<SessaoStreamGuard>;
}

/// Roda a leitura presa à sessão Web que a pediu: a sessão é reconferida antes de cada envio ao
/// provedor e de novo antes da entrega, então logout ou expiração no meio da leitura não entregam nada.
pub(crate) async fn na_sessao(guard: SessaoStreamGuard, leitura: impl Future<Output = Result<Value>>) -> Result<Value> {
    let guard = Arc::new(guard);
    let out = SESSAO.scope(Arc::clone(&guard), leitura).await?;
    ensure!(guard.esta_ativa(), Forbidden);
    Ok(out)
}

/// O que autorizou a leitura no início: as concessões exatas e a sessão Web, quando houver. Toda
/// conferência posterior exige essas mesmas, não apenas alguma válida agora.
struct Autoridade {
    grants: Vec<String>,
    permissions: &'static [Permission],
    sessao: Option<Arc<SessaoStreamGuard>>,
}

impl Autoridade {
    fn conferir(
        &self,
        db: &rusqlite::Connection,
        link: &Link,
        who: &Participant,
    ) -> std::result::Result<(), ReadError> {
        if self.sessao.as_ref().is_some_and(|s| !s.esta_ativa()) {
            return Err(ReadError::AccessDenied);
        }
        store::require_grants(db, &link.mailbox, who, self.permissions, &self.grants)
            .map_err(|_| ReadError::AccessDenied)?;
        if !link::current(db, link).map_err(storage)? {
            return Err(ReadError::ReconnectRequired);
        }
        Ok(())
    }
}

pub(crate) const METHODS: &[&str] = &[
    "donnaMailManagerAccounts",
    "donnaMailManagerInbox",
    "donnaMailManagerLink",
    "donnaMailManagerUnlink",
    "donnaMailManagerThreads",
    "donnaMailManagerThread",
];

const READONLY: &str = "https://www.googleapis.com/auth/gmail.readonly";
/// Destinos fixos por jeito de conectar da ficha do Gmail. Nada vem de usuário, conteúdo ou ferramenta.
const ENDPOINTS: &[(&str, &str)] = &[
    ("gmail.oficial_app_self", "https://gmailmcp.googleapis.com/mcp/v1self"),
    ("gmail.oficial_app", "https://gmailmcp.googleapis.com/mcp/v1"),
];
const QUERY_MAX: usize = 200;
const PAGE_SIZE: usize = 20;
const BODY_MAX: usize = 32 * 1024;
const SNIPPET_MAX: usize = 300;
const MESSAGES_MAX: usize = 50;

/// Erros de leitura, cada um com um código fixo para o app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadError {
    /// Sem Ver nesta caixa, plugin desligado ou pedido fora do app local.
    AccessDenied,
    /// A caixa não tem conta vinculada.
    NotConnected,
    /// A conta mudou, saiu, perdeu o login ou não provou o escopo: precisa entrar e vincular de novo.
    ReconnectRequired,
    /// Falha temporária do serviço ou do transporte; nada foi alterado.
    Unavailable,
    /// Cursor vencido, de outra busca, de outro participante ou de um vínculo antigo.
    CursorInvalid,
    InvalidRequest,
}

impl ReadError {
    fn code(self) -> &'static str {
        match self {
            Self::AccessDenied => "access_denied",
            Self::NotConnected => "not_connected",
            Self::ReconnectRequired => "reconnect_required",
            Self::Unavailable => "unavailable",
            Self::CursorInvalid => "cursor_invalid",
            Self::InvalidRequest => "invalid_request",
        }
    }

    fn into_error(self) -> anyhow::Error {
        anyhow!("{}: leitura do Mail Manager indisponível.", self.code())
    }
}

fn storage(_: MailError) -> ReadError {
    ReadError::Unavailable
}

/// Endereço fixo do jeito de conectar da conta, só se a URL salva for exatamente ele.
fn endpoint(saved: &Connector) -> Option<&'static str> {
    let tipo = saved.tipo.as_deref()?;
    let (_, url) = ENDPOINTS.iter().find(|(id, _)| *id == tipo)?;
    (saved.url.as_deref() == Some(*url)).then_some(*url)
}

/// Conta Gmail curada, do Pessoal, com login ativo e escopo gmail.readonly declarado pelo próprio
/// Google no login. Com link, também a mesma instância e a mesma geração do login vinculado.
pub(crate) fn conferir_conta(saved: &Connector, link: Option<&Link>) -> std::result::Result<(), ReadError> {
    let binding = saved.oauth_binding.as_ref().ok_or(ReadError::ReconnectRequired)?;
    let scopes = binding.login_scopes().ok_or(ReadError::ReconnectRequired)?;
    let ok = saved.servico.as_deref() == Some("gmail")
        && endpoint(saved).is_some()
        && market::contas::tipo_da_conta(saved).ok().flatten().is_some()
        && saved.space == PERSONAL
        && saved.liberacoes == ["ler"]
        && saved.command.is_none()
        && saved.configured()
        && !saved.missing_catalog_header()
        && saved.oauth.as_ref().is_some_and(market::oauth::OAuth::signed_in)
        && !binding.scopes_retained()
        && scopes == [READONLY]
        && link.is_none_or(|l| {
            l.connector == saved.id && l.instance == binding.instance() && l.binding_generation == binding.generation()
        });
    if ok { Ok(()) } else { Err(ReadError::ReconnectRequired) }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LinkRequest {
    mailbox_id: String,
    connector_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MailboxRequest {
    mailbox_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThreadsRequest {
    mailbox_id: String,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThreadRequest {
    mailbox_id: String,
    thread: String,
}

pub(crate) async fn call(hub: &Arc<Hub>, caller: &Caller, method: &str, mut body: Value) -> Result<Value> {
    if !matches!(caller, Caller::Local) {
        return Err(Forbidden.into());
    }
    let Some(fields) = body.as_object_mut() else { return Err(ReadError::InvalidRequest.into_error()) };
    match fields.remove("spaceId") {
        None | Some(Value::Null) => {}
        Some(Value::String(space)) if space == PERSONAL => {}
        Some(_) => return Err(ReadError::AccessDenied.into_error()),
    }
    let result = match method {
        "donnaMailManagerAccounts" => match serde_json::from_value::<Empty>(body) {
            Ok(_) => accounts(hub),
            Err(_) => Err(ReadError::InvalidRequest),
        },
        "donnaMailManagerInbox" => match serde_json::from_value::<Empty>(body) {
            Ok(_) => inbox(hub, &Participant::Owner),
            Err(_) => Err(ReadError::InvalidRequest),
        },
        "donnaMailManagerLink" => match serde_json::from_value::<LinkRequest>(body) {
            Ok(req) => link_account(hub, &req),
            Err(_) => Err(ReadError::InvalidRequest),
        },
        "donnaMailManagerUnlink" => match serde_json::from_value::<MailboxRequest>(body) {
            Ok(req) => link::remove(&hub.store.db.locked(), &req.mailbox_id).map(|()| json!({})).map_err(storage),
            Err(_) => Err(ReadError::InvalidRequest),
        },
        "donnaMailManagerThreads" => match serde_json::from_value::<ThreadsRequest>(body) {
            Ok(req) => threads(hub, &Participant::Owner, req).await,
            Err(_) => Err(ReadError::InvalidRequest),
        },
        "donnaMailManagerThread" => match serde_json::from_value::<ThreadRequest>(body) {
            Ok(req) => thread(hub, &Participant::Owner, req).await,
            Err(_) => Err(ReadError::InvalidRequest),
        },
        _ => Err(ReadError::InvalidRequest),
    };
    result.map_err(ReadError::into_error)
}

/// Contas Gmail que podem ser vinculadas (curadas, só leitura, escopo provado, fora de bots) e o
/// vínculo atual de cada caixa. Só nome e ID local da conta: nada do provedor.
fn accounts(hub: &Hub) -> std::result::Result<Value, ReadError> {
    let all = market::connectors(&hub.store).map_err(|_| ReadError::Unavailable)?;
    let db = hub.store.db.locked();
    if !store::enabled(&db).map_err(storage)? {
        return Err(ReadError::AccessDenied);
    }
    let in_bots = bot_connectors(&db)?;
    let accounts: Vec<Value> = all
        .iter()
        .filter(|c| conferir_conta(c, None).is_ok() && !in_bots.contains(&c.id))
        .map(|c| json!({"connectorId":c.id,"name":c.name}))
        .collect();
    let mut links = Vec::new();
    for mailbox in store::mailboxes(&db).map_err(storage)? {
        if let Some(l) = link::of_mailbox(&db, &mailbox.id).map_err(storage)? {
            let ok = all.iter().any(|c| c.id == l.connector && conferir_conta(c, Some(&l)).is_ok());
            links.push(json!({"mailboxId":mailbox.id,"connectorId":l.connector,"ok":ok}));
        }
    }
    Ok(json!({"accounts":accounts,"links":links}))
}

/// Caixas que o participante pode ler agora, no formato do app.
fn inbox(hub: &Hub, who: &Participant) -> std::result::Result<Value, ReadError> {
    let all = market::connectors(&hub.store).map_err(|_| ReadError::Unavailable)?;
    let db = hub.store.db.locked();
    if !store::enabled(&db).map_err(storage)? {
        return Ok(json!({"state":"not_connected"}));
    }
    let (mut ready, mut stale) = (Vec::new(), false);
    for mailbox in store::mailboxes(&db).map_err(storage)? {
        match store::require(&db, &mailbox.id, who, &[Permission::View]) {
            Ok(()) => {}
            Err(MailError::Denied) => continue,
            Err(_) => return Err(ReadError::Unavailable),
        }
        let Some(l) = link::of_mailbox(&db, &mailbox.id).map_err(storage)? else { continue };
        if all.iter().any(|c| c.id == l.connector && conferir_conta(c, Some(&l)).is_ok()) {
            ready.push(json!({"mailboxId":mailbox.id,"label":mailbox.label}));
        } else {
            stale = true;
        }
    }
    Ok(match (ready.is_empty(), stale) {
        (false, _) => json!({"state":"ready","mailboxes":ready}),
        (true, true) => json!({"state":"reconnect_required"}),
        (true, false) => json!({"state":"not_connected"}),
    })
}

fn bot_connectors(db: &rusqlite::Connection) -> std::result::Result<Vec<String>, ReadError> {
    let mut bots = db.prepare("SELECT config FROM bots WHERE deleted=0").map_err(|_| ReadError::Unavailable)?;
    let configs: Vec<String> =
        bots.query_map([], |r| r.get(0)).and_then(Iterator::collect).map_err(|_| ReadError::Unavailable)?;
    let mut out = Vec::new();
    for raw in configs {
        let config = serde_json::from_str::<BotConfig>(&raw).map_err(|_| ReadError::Unavailable)?;
        out.extend(config.connectors);
    }
    Ok(out)
}

/// Vincula a conta à caixa. A conta não pode estar ligada a nenhum bot: a partir daqui ela fica sob
/// custódia exclusiva do Mail Manager.
fn link_account(hub: &Hub, req: &LinkRequest) -> std::result::Result<Value, ReadError> {
    let accounts = market::connectors(&hub.store).map_err(|_| ReadError::Unavailable)?;
    let saved = accounts.iter().find(|c| c.id == req.connector_id).ok_or(ReadError::InvalidRequest)?;
    conferir_conta(saved, None).map_err(|_| ReadError::InvalidRequest)?;
    let binding = saved.oauth_binding.as_ref().ok_or(ReadError::InvalidRequest)?;
    let db = hub.store.db.locked();
    let tx = db.unchecked_transaction().map_err(|_| ReadError::Unavailable)?;
    let mailbox_ok = store::enabled(&tx).map_err(storage)?
        && store::mailboxes(&tx).map_err(storage)?.iter().any(|m| m.id == req.mailbox_id);
    if !mailbox_ok {
        return Err(ReadError::AccessDenied);
    }
    if bot_connectors(&tx)?.contains(&saved.id) {
        return Err(ReadError::InvalidRequest);
    }
    if link::in_custody(&tx, &saved.id).map_err(storage)?
        && link::of_mailbox(&tx, &req.mailbox_id).map_err(storage)?.is_none_or(|l| l.connector != saved.id)
    {
        return Err(ReadError::InvalidRequest);
    }
    link::save(&tx, &req.mailbox_id, &saved.id, binding.instance(), binding.generation()).map_err(storage)?;
    tx.commit().map_err(|_| ReadError::Unavailable)?;
    Ok(json!({}))
}

/// Vínculo da caixa e a conta atual dele, com a permissão do participante conferida.
fn prepare(
    hub: &Hub,
    mailbox: &str,
    who: &Participant,
    permissions: &'static [Permission],
) -> std::result::Result<(Link, Connector, Autoridade), ReadError> {
    let sessao = SESSAO.try_with(Arc::clone).ok();
    if sessao.as_ref().is_some_and(|s| !s.esta_ativa()) {
        return Err(ReadError::AccessDenied);
    }
    let (link, grants) = {
        let db = hub.store.db.locked();
        let grants = store::active_grants(&db, mailbox, who, permissions).map_err(|_| ReadError::AccessDenied)?;
        (link::of_mailbox(&db, mailbox).map_err(storage)?.ok_or(ReadError::NotConnected)?, grants)
    };
    let accounts = market::connectors(&hub.store).map_err(|_| ReadError::Unavailable)?;
    let saved = accounts.into_iter().find(|c| c.id == link.connector).ok_or(ReadError::ReconnectRequired)?;
    conferir_conta(&saved, Some(&link))?;
    Ok((link, saved, Autoridade { grants, permissions, sessao }))
}

/// Termo de busca saneado: uma linha, sem controle nem bidi, até 200 caracteres.
fn query(raw: Option<&str>) -> std::result::Result<String, ReadError> {
    let raw = raw.unwrap_or_default().trim();
    if raw.chars().count() > QUERY_MAX || raw.chars().any(|c| c.is_control() || bidi(c)) {
        return Err(ReadError::InvalidRequest);
    }
    Ok(if raw.is_empty() { "in:inbox".to_owned() } else { format!("in:inbox {raw}") })
}

async fn threads(hub: &Arc<Hub>, who: &Participant, req: ThreadsRequest) -> std::result::Result<Value, ReadError> {
    let query = query(req.query.as_deref())?;
    let (link, saved, autoridade) = prepare(hub, &req.mailbox_id, who, &[Permission::View])?;
    let page_token = match req.cursor.as_deref() {
        None => None,
        Some(handle) => Some(
            link::cursor(&hub.store.db.locked(), handle, who, &link.generation, &query, now_ms())
                .map_err(storage)?
                .ok_or(ReadError::CursorInvalid)?,
        ),
    };
    let first_page = page_token.is_none();
    let mut arguments = json!({"query":query,"pageSize":PAGE_SIZE,"includeTrash":false,"view":"THREAD_VIEW_MINIMAL"});
    if let Some(token) = page_token {
        arguments["pageToken"] = json!(token);
    }
    let result =
        Box::pin(run(hub, &link, saved, who, &autoridade, "search_threads", arguments, endpoint_override())).await?;
    let db = hub.store.db.locked();
    autoridade.conferir(&db, &link, who)?;
    let mut items = Vec::new();
    for thread in array_or_absent(&result["threads"])?.iter().take(PAGE_SIZE) {
        let id = thread["id"].as_str().filter(|id| !id.is_empty()).ok_or(ReadError::Unavailable)?;
        let messages = array_or_absent(&thread["messages"])?;
        let count = thread["messageCount"].as_u64();
        let unread = if messages.iter().any(|m| labels(m).any(|l| l == "UNREAD")) {
            json!(true)
        } else if count.is_some_and(|n| n <= messages.len() as u64) {
            json!(false)
        } else {
            Value::Null
        };
        let latest = messages.last().unwrap_or(&Value::Null);
        let subject = messages.iter().find_map(|m| m["subject"].as_str().filter(|s| !s.trim().is_empty()));
        let (from_display, from_domain) = sender(latest);
        items.push(json!({
            "threadId": link::mint_thread(&db, &link.generation, id).map_err(storage)?,
            "subject": text_or_null(subject.unwrap_or_default()),
            "lastMessageAt": date(latest),
            "fromDisplay": from_display,
            "fromDomain": from_domain,
            "snippet": clean(latest["snippet"].as_str().unwrap_or_default(), SNIPPET_MAX).0,
            "unread": unread,
            "messageCount": count.unwrap_or(messages.len() as u64),
        }));
    }
    let cursor = match result["nextPageToken"].as_str().filter(|t| !t.is_empty()) {
        Some(token) => Some(link::save_cursor(&db, who, &link.generation, &query, token, now_ms()).map_err(storage)?),
        None => None,
    };
    let empty = first_page && items.is_empty() && cursor.is_none();
    Ok(json!({"threads":items,"nextCursor":cursor,"empty":empty}))
}

async fn thread(hub: &Arc<Hub>, who: &Participant, req: ThreadRequest) -> std::result::Result<Value, ReadError> {
    let (link, saved, autoridade) = prepare(hub, &req.mailbox_id, who, &[Permission::View])?;
    let id = link::resolve_thread(&hub.store.db.locked(), &link.generation, &req.thread)
        .map_err(storage)?
        .ok_or(ReadError::InvalidRequest)?;
    let arguments = json!({"threadId":id,"messageFormat":"PLAIN_TEXT"});
    let result =
        Box::pin(run(hub, &link, saved, who, &autoridade, "get_thread", arguments, endpoint_override())).await?;
    if result["id"].as_str() != Some(id.as_str()) {
        return Err(ReadError::Unavailable);
    }
    autoridade.conferir(&hub.store.db.locked(), &link, who)?;
    let all = array_or_absent(&result["messages"])?;
    let subject = all.iter().find_map(|m| m["subject"].as_str().filter(|s| !s.trim().is_empty()));
    let messages: Vec<Value> = all
        .iter()
        .skip(all.len().saturating_sub(MESSAGES_MAX))
        .enumerate()
        .map(|(i, m)| {
            let (body, truncated) = clean(m["plaintextBody"].as_str().unwrap_or_default(), BODY_MAX);
            let attachments: Vec<Value> = m["attachments"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| {
                    json!({
                        "name": clean(a["filename"].as_str().unwrap_or_default(), 255).0,
                        "mimeType": clean(a["mimeType"].as_str().unwrap_or_default(), 127).0,
                    })
                })
                .collect();
            let (from_display, from_domain) = sender(m);
            json!({
                "messageId": format!("m{i}"),
                "fromDisplay": from_display,
                "fromDomain": from_domain,
                "sentAt": date(m),
                "bodyText": body,
                "truncated": truncated,
                "attachments": attachments,
            })
        })
        .collect();
    Ok(json!({
        "threadId": req.thread,
        "subject": text_or_null(subject.unwrap_or_default()),
        "messages": messages,
        "truncated": all.len() > MESSAGES_MAX,
    }))
}

/// Lista do provedor: ausente vale vazia; presente com outro tipo é resposta inesperada.
fn array_or_absent(value: &Value) -> std::result::Result<&[Value], ReadError> {
    match value {
        Value::Null => Ok(&[]),
        Value::Array(items) => Ok(items),
        _ => Err(ReadError::Unavailable),
    }
}

fn labels(message: &Value) -> impl Iterator<Item = &str> {
    message["labelIds"].as_array().into_iter().flatten().filter_map(Value::as_str)
}

fn text_or_null(raw: &str) -> Value {
    let text = clean(raw, SNIPPET_MAX).0;
    if text.trim().is_empty() { Value::Null } else { json!(text) }
}

/// Data no formato RFC 3339 que a ferramenta promete; qualquer outra coisa vira null.
fn date(message: &Value) -> Value {
    let raw = message["date"].as_str().unwrap_or_default();
    let ok = raw.len() <= 40
        && chrono::DateTime::parse_from_rfc3339(raw).is_ok()
        && raw.chars().all(|c| c.is_ascii_graphic());
    if ok { json!(raw) } else { Value::Null }
}

/// Remetente como nome de exibição e domínio, sem o endereço completo.
fn sender(message: &Value) -> (Value, Value) {
    let address = message["sender"].as_str().unwrap_or_default();
    let domain = address
        .rsplit_once('@')
        .map(|(_, d)| d.trim_end_matches('>').to_ascii_lowercase())
        .filter(|d| {
            !d.is_empty() && d.len() <= 253 && d.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        })
        .unwrap_or_default();
    let name = message["addressDisplayNames"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|n| n["emailAddress"].as_str() == Some(address))
        .and_then(|n| n["displayName"].as_str())
        .unwrap_or_default();
    let name = clean(name, 120).0;
    let opt = |s: String| if s.is_empty() { Value::Null } else { json!(s) };
    (opt(name), opt(domain))
}

fn bidi(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Texto puro: sem caractere de controle (exceto quebra de linha e tabulação) nem bidi, cortado em
/// max bytes numa fronteira de caractere. Diz se cortou.
fn clean(raw: &str, max: usize) -> (String, bool) {
    let mut out = String::new();
    for c in raw.chars().filter(|&c| !bidi(c) && (!c.is_control() || c == '\n' || c == '\t')) {
        if out.len() + c.len_utf8() > max {
            return (out, true);
        }
        out.push(c);
    }
    (out, false)
}

#[cfg(not(test))]
fn endpoint_override() -> Option<Url> {
    None
}

#[cfg(test)]
fn endpoint_override() -> Option<Url> {
    tests::ENDPOINT.with(|e| e.borrow().clone())
}

fn rpc(id: i64, method: &str, params: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

/// Propriedades que cada ferramenta precisa declarar, com o tipo JSON esperado. Divergência é recusa.
fn pinned(tool: &str) -> &'static [(&'static str, &'static str)] {
    match tool {
        "search_threads" => &[
            ("query", "string"),
            ("pageSize", "integer"),
            ("pageToken", "string"),
            ("includeTrash", "boolean"),
            ("view", "string"),
        ],
        "get_thread" => &[("threadId", "string"), ("messageFormat", "string")],
        _ => &[],
    }
}

/// Valor fixo que o Hub sempre manda em cada ferramenta; um `enum` publicado precisa aceitá-lo.
fn fixed(tool: &str) -> &'static [(&'static str, &'static str)] {
    match tool {
        "search_threads" => &[("view", "THREAD_VIEW_MINIMAL")],
        "get_thread" => &[("messageFormat", "PLAIN_TEXT")],
        _ => &[],
    }
}

fn schema_ok(listed: &Value, tool: &str) -> bool {
    let pins = pinned(tool);
    let always_sent = |name: &str| pins.iter().any(|(pin, _)| *pin == name) && name != "pageToken";
    !pins.is_empty()
        && listed["result"]["tools"].as_array().is_some_and(|tools| {
            let mut found = tools.iter().filter(|t| t["name"] == tool);
            let (Some(t), None) = (found.next(), found.next()) else { return false };
            let props = &t["inputSchema"]["properties"];
            let required = &t["inputSchema"]["required"];
            t["inputSchema"]["type"] == "object"
                && pins.iter().all(|(name, kind)| {
                    let declared = &props[*name]["type"];
                    declared == kind || (*kind == "integer" && declared == "number")
                })
                && (required.is_null()
                    || required
                        .as_array()
                        .is_some_and(|names| names.iter().all(|n| n.as_str().is_some_and(always_sent))))
                && fixed(tool).iter().all(|(name, value)| {
                    let allowed = &props[*name]["enum"];
                    allowed.is_null() || allowed.as_array().is_some_and(|v| v.iter().any(|x| x == value))
                })
        })
}

/// Uma chamada de ferramenta pela sessão do Hub: initialize, tools/list (com o pin), tools/call.
/// Devolve o conteúdo estruturado; toda falha de transporte é Unavailable.
#[allow(clippy::too_many_arguments)]
async fn run(
    hub: &Hub,
    link: &Link,
    saved: Connector,
    who: &Participant,
    autoridade: &Autoridade,
    tool: &'static str,
    arguments: Value,
    test_endpoint: Option<Url>,
) -> std::result::Result<Value, ReadError> {
    let intent = RuntimeIntent::capture_mail(hub, link.clone()).map_err(|_| ReadError::ReconnectRequired)?;
    let saved = intent.current(hub, &saved).map_err(|_| ReadError::ReconnectRequired)?;
    let endpoint = endpoint(&saved).ok_or(ReadError::ReconnectRequired)?;
    let call = json!({"name":tool,"arguments":arguments});
    let mediation = MailMediation {
        hub,
        intent,
        saved,
        endpoint,
        link: link.clone(),
        who: who.clone(),
        autoridade,
        call: call.clone(),
        listed: false,
        target: None,
        test_endpoint,
    };
    let mut session = Session::new(mediation).map_err(|_| ReadError::Unavailable)?;
    let init = json!({"protocolVersion":mcp_version::PREFERIDA.as_str(),"capabilities":{},
        "clientInfo":{"name":"mexerica-hub","version":"1"}});
    let initialized =
        session.exchange(rpc(1, "initialize", &init)).await.ok().flatten().ok_or(ReadError::Unavailable)?;
    if initialized["result"]["capabilities"].get("tools").is_none() {
        return Err(ReadError::Unavailable);
    }
    session
        .exchange(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}))
        .await
        .map_err(|_| ReadError::Unavailable)?;
    let listed =
        session.exchange(rpc(2, "tools/list", &json!({}))).await.ok().flatten().ok_or(ReadError::Unavailable)?;
    if !schema_ok(&listed, tool) {
        return Err(ReadError::Unavailable);
    }
    session.mediation_mut().listed = true;
    let reply = session.exchange(rpc(3, "tools/call", &call)).await.ok().flatten().ok_or(ReadError::Unavailable)?;
    let result = &reply["result"];
    if result.is_null() || result["isError"] == true {
        return Err(ReadError::Unavailable);
    }
    if result["structuredContent"].is_object() {
        return Ok(result["structuredContent"].clone());
    }
    result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["type"] == "text")
        .and_then(|c| c["text"].as_str())
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .filter(Value::is_object)
        .ok_or(ReadError::Unavailable)
}

const SESSION_STEPS: &[&str] = &["initialize", "notifications/initialized", "tools/list", "tools/call"];

struct MailMediation<'a> {
    hub: &'a Hub,
    intent: RuntimeIntent,
    saved: Connector,
    endpoint: &'static str,
    link: Link,
    who: Participant,
    autoridade: &'a Autoridade,
    /// Única chamada de ferramenta que esta sessão pode enviar.
    call: Value,
    /// O pin do tools/list já passou.
    listed: bool,
    target: Option<oauth_refresh::Target>,
    test_endpoint: Option<Url>,
}

impl MailMediation<'_> {
    /// Vínculo, conta e permissão continuam valendo agora.
    fn check(&self, frame: Option<&Value>, step: &str) -> Result<()> {
        ensure!(SESSION_STEPS.contains(&step), PolicyDenied);
        if step == "tools/call" {
            ensure!(self.listed && frame.is_none_or(|f| f["params"] == self.call), PolicyDenied);
        }
        let db = self.hub.store.db.locked();
        self.intent.validate_db(&db)?;
        self.autoridade.conferir(&db, &self.link, &self.who).map_err(|_| PolicyDenied)?;
        Ok(())
    }
}

impl Mediation for MailMediation<'_> {
    async fn target(&mut self, method: &str, stale: bool) -> Result<Target> {
        self.check(None, method)?;
        let current = self.intent.current(self.hub, &self.saved)?;
        ensure!(endpoint(&current) == Some(self.endpoint), PolicyDenied);
        let target = market::oauth::target(self.hub, &current, &self.intent, stale).await?;
        let payload = target.payload();
        ensure!(payload["url"].as_str() == Some(self.endpoint), PolicyDenied);
        let url = Url::parse(self.endpoint)?;
        ensure!(url.scheme() == "https", PolicyDenied);
        let url = if cfg!(test) { self.test_endpoint.clone().unwrap_or(url) } else { url };
        let mut headers = HeaderMap::new();
        for (name, value) in payload["headers"].as_object().ok_or(PolicyDenied)? {
            let value = value.as_str().ok_or(PolicyDenied)?;
            headers.insert(reqwest::header::HeaderName::from_bytes(name.as_bytes())?, value.parse()?);
        }
        target.validate_delivery()?;
        self.target = Some(target);
        Ok(Target { url, headers, streamable_only: true })
    }

    #[allow(clippy::unused_async_trait_impl)]
    async fn admit(&mut self, frame: &Value, method: &str) -> Result<()> {
        self.check(Some(frame), method)
    }

    fn before_send(&mut self, frame: &Value, method: &str) -> Result<()> {
        self.check(Some(frame), method)?;
        self.target.as_ref().ok_or(PolicyDenied)?.validate_delivery()
    }

    #[allow(clippy::unused_async_trait_impl)]
    async fn observe(&mut self, frame: Value, step: &str) -> Result<Option<Value>> {
        if !SESSION_STEPS.contains(&step) {
            return Ok(None);
        }
        self.check(None, step)?;
        Ok(Some(frame))
    }
}

#[cfg(test)]
#[path = "gmail_tests.rs"]
mod tests;
