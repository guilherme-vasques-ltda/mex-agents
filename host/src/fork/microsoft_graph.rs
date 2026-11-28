use crate::LockExt;
use anyhow::{Context, Result, ensure};
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use reqwest::{Client, Url};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    future::poll_fn,
    net::Ipv4Addr,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::watch};
use zeroize::Zeroizing;

const MAX_RESPONSE: usize = 512 * 1024;

type Stop = watch::Sender<bool>;

#[derive(Default)]
pub(crate) struct Sessions(Mutex<HashMap<String, Vec<Weak<Stop>>>>);

impl Sessions {
    pub(super) fn register(&self, id: &str, stop: &Arc<Stop>) {
        let mut entries = self.0.locked();
        entries.retain(|_, sessions| {
            sessions.retain(|session| session.strong_count() > 0);
            !sessions.is_empty()
        });
        entries.entry(id.into()).or_default().push(Arc::downgrade(stop));
    }

    pub(crate) fn revoke(&self, id: &str) {
        if let Some(sessions) = self.0.locked().remove(id) {
            for stop in sessions.into_iter().filter_map(|s| s.upgrade()) {
                stop.send_replace(true);
            }
        }
    }
}

type Authority = dyn Fn(&mut dyn FnMut(&str)) -> Result<()> + Send + Sync;

pub(super) struct Bridge {
    pub(super) url: String,
    pub(super) key: Zeroizing<String>,
    pub(super) stop: Arc<Stop>,
    pub(super) armed: Arc<AtomicBool>,
}

impl Bridge {
    pub(super) async fn start(
        call: Option<&Value>,
        work: bool,
        authority: impl Fn(&mut dyn FnMut(&str)) -> Result<()> + Send + Sync + 'static,
        #[cfg(test)] endpoint: Option<Url>,
    ) -> Result<Self> {
        let endpoint_base = Url::parse("https://graph.microsoft.com")?;
        #[cfg(test)]
        let endpoint_base = endpoint.unwrap_or(endpoint_base);
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(25))
            .build()?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let url = format!("http://{}", listener.local_addr()?);
        let key = Zeroizing::new(format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()));
        let expected_key = Sha256::digest(format!("Bearer {}", key.as_str())).into();
        let permit = call.map(|params| Permit::new(params, work)).transpose()?;
        let (stop, receiver) = watch::channel(false);
        let armed = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Gateway {
            client,
            endpoint: endpoint_base,
            permit,
            expected_key,
            armed: armed.clone(),
            used: AtomicBool::new(false),
            stop: receiver.clone(),
            authority: Box::new(authority),
        });
        tokio::spawn(async move {
            let _ = axum::serve(listener, Router::new().fallback(handle).with_state(state))
                .with_graceful_shutdown(cancelled(receiver))
                .await;
        });
        Ok(Self { url, key, stop: Arc::new(stop), armed })
    }

    pub(super) async fn stopped(&self) {
        cancelled(self.stop.subscribe()).await;
    }
}

async fn cancelled(mut stop: watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopped| *stopped).await;
}

struct Gateway {
    client: Client,
    endpoint: Url,
    permit: Option<Permit>,
    expected_key: [u8; 32],
    armed: Arc<AtomicBool>,
    used: AtomicBool,
    stop: watch::Receiver<bool>,
    authority: Box<Authority>,
}

async fn handle(State(state): State<Arc<Gateway>>, request: Request) -> Response {
    if request.method() != Method::GET || !state.chave_da_sessao(request.headers()) || *state.stop.borrow() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(permit) = &state.permit else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let Ok(target) = permit.target(&state.endpoint, request.uri()) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    tokio::select! {
        biased;
        () = cancelled(state.stop.clone()) => StatusCode::FORBIDDEN.into_response(),
        result = state.fetch(target, &permit.prefer) => match result {
            Ok(value) => Json(value).into_response(),
            Err(()) => StatusCode::BAD_GATEWAY.into_response(),
        }
    }
}

impl Gateway {
    fn chave_da_sessao(&self, headers: &HeaderMap) -> bool {
        let mut authorization = headers.get_all(header::AUTHORIZATION).iter();
        authorization.next().is_some_and(|key| Sha256::digest(key.as_bytes())[..] == self.expected_key)
            && authorization.next().is_none()
    }

    async fn fetch(&self, target: Url, prefer: &str) -> std::result::Result<Value, ()> {
        let eventual = target.query_pairs().any(|(key, _)| key == "$search" || key == "$count");
        let mut request =
            Some(self.client.get(target).header(header::ACCEPT, "application/json").header("Prefer", prefer));
        if eventual {
            request = request.map(|request| request.header("ConsistencyLevel", "eventual"));
        }
        let mut pending: Option<futures::future::BoxFuture<'_, std::result::Result<reqwest::Response, ()>>> = None;
        let mut response = poll_fn(|cx| {
            if let Some(future) = &mut pending {
                return future.as_mut().poll(cx);
            }
            let mut first = std::task::Poll::Ready(Err(()));
            if (self.authority)(&mut |secret| {
                if self.armed.load(Ordering::Acquire)
                    && !self.used.swap(true, Ordering::AcqRel)
                    && let Some(request) = request.take()
                {
                    let request = request.bearer_auth(secret);
                    let mut future = Box::pin(async move { request.send().await.map_err(|_| ()) });
                    first = future.as_mut().poll(cx);
                    pending = Some(future);
                }
            })
            .is_err()
            {
                return std::task::Poll::Ready(Err(()));
            }
            first
        })
        .await?;
        if !response.status().is_success()
            || response.content_length().is_some_and(|n| n > MAX_RESPONSE as u64)
            || !response.headers().get(header::CONTENT_TYPE).and_then(|s| s.to_str().ok()).is_some_and(|s| {
                s.split(';').next().is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
            })
        {
            return Err(());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
            if chunk.len() > MAX_RESPONSE - bytes.len() {
                return Err(());
            }
            bytes.extend_from_slice(&chunk);
        }
        let mut decoded: Value = serde_json::from_slice(&bytes).map_err(|_| ())?;
        let mut safe = false;
        (self.authority)(&mut |secret| {
            safe = !secret.is_empty()
                && !bytes.windows(secret.len()).any(|part| part == secret.as_bytes())
                && !decoded.to_string().contains(secret);
        })
        .map_err(|_| ())?;
        if !safe {
            return Err(());
        }
        strip_download_links(&mut decoded);
        Ok(decoded)
    }
}

fn strip_download_links(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|name, _| !name.eq_ignore_ascii_case("@microsoft.graph.downloadUrl"));
            for value in fields.values_mut() {
                strip_download_links(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_download_links),
        _ => {}
    }
}

struct Permit {
    path: Vec<String>,
    tool: String,
    args: Value,
    prefer: String,
}

impl Permit {
    fn new(params: &Value, work: bool) -> Result<Self> {
        let tool = params["name"].as_str().context("Ferramenta Microsoft inválida")?;
        let route = match tool {
            "get-calendar-event" => "me/events/:eventId",
            "get-drive-item" => "drives/:driveId/items/:driveItemId",
            "get-drive-root-item" => "drives/:driveId/root",
            "get-mail-message" => "me/messages/:messageId",
            "get-outlook-contact" => "me/contacts/:contactId",
            "get-todo-task" => "me/todo/lists/:todoTaskListId/tasks/:todoTaskId",
            "list-calendar-events" => "me/events",
            "list-calendars" => "me/calendars",
            "list-drives" => "me/drives",
            "list-folder-files" => "drives/:driveId/items/:driveItemId/children",
            "list-mail-folder-messages" => "me/mailFolders/:mailFolderId/messages",
            "list-mail-folders" => "me/mailFolders",
            "list-mail-messages" => "me/messages",
            "list-outlook-contacts" => "me/contacts",
            "list-todo-task-lists" => "me/todo/lists",
            "list-todo-tasks" => "me/todo/lists/:todoTaskListId/tasks",
            "get-chat-message" if work => "chats/:chatId/messages/:chatMessageId",
            "get-sharepoint-site" if work => "sites/:siteId",
            "list-chat-messages" if work => "chats/:chatId/messages",
            "list-chats" if work => "me/chats",
            "list-sharepoint-site-drives" if work => "sites/:siteId/drives",
            "list-sharepoint-site-list-items" if work => "sites/:siteId/lists/:listId/items",
            "list-sharepoint-site-lists" if work => "sites/:siteId/lists",
            "search-sharepoint-sites" if work => "sites",
            _ => anyhow::bail!("Rota Microsoft não autorizada"),
        };
        let args = &params["arguments"];
        let mut path = vec!["v1.0".into()];
        for segment in route.split('/') {
            let value = if let Some(name) = segment.strip_prefix(':') {
                let id = args[name].as_str().context("Identificador Microsoft obrigatório")?;
                ensure!(
                    !id.is_empty()
                        && id.len() <= 512
                        && !matches!(id, "." | "..")
                        && id.bytes().all(|b| b.is_ascii_alphanumeric()
                            || b"._-!=,@".contains(&b)
                            || (name == "chatId" && b == b':')),
                    "Identificador Microsoft inválido"
                );
                id
            } else {
                segment
            };
            path.push(value.into());
        }
        let mut prefer = "outlook.body-content-type=\"text\"".to_owned();
        if let Some(zone) = args["timezone"].as_str().filter(|zone| !zone.is_empty()) {
            ensure!(
                matches!(tool, "get-calendar-event" | "list-calendar-events")
                    && zone.len() <= 128
                    && zone.bytes().all(|b| b.is_ascii_alphanumeric() || b" _-/+.".contains(&b)),
                "Fuso Microsoft inválido"
            );
            write!(prefer, ", outlook.timezone=\"{zone}\"")?;
        }
        Ok(Self { path, tool: tool.into(), args: args.clone(), prefer })
    }

    fn target(&self, endpoint: &Url, uri: &axum::http::Uri) -> Result<Url> {
        ensure!(uri.scheme().is_none() && uri.authority().is_none(), "Alvo Graph inválido");
        let mut received = uri.path().strip_prefix('/').context("Rota Graph inválida")?.split('/');
        for part in &self.path {
            ensure!(received.next().and_then(decode).as_deref() == Some(part.as_str()), "Rota Graph não aprovada");
        }
        ensure!(received.next().is_none(), "Rota Graph não aprovada");

        let mut target = endpoint.clone();
        target.path_segments_mut().map_err(|()| anyhow::anyhow!("Base Graph inválida"))?.clear().extend(&self.path);
        let mut seen = HashSet::new();
        if let Some(query) = uri.query() {
            ensure!(query.len() <= 4096, "Consulta Graph inválida");
            for pair in query.split('&') {
                let (key, value) = pair.split_once('=').context("Parâmetro Graph inválido")?;
                let key = decode(key).context("Parâmetro Graph inválido")?;
                let value = decode(value).context("Valor Graph inválido")?;
                ensure!(seen.insert(key.clone()) && self.query(&key, &value), "Parâmetro Graph não aprovado");
                target.query_pairs_mut().append_pair(&key, &value);
            }
        }
        for key in [
            "$top",
            "$skip",
            "$skiptoken",
            "$search",
            "$filter",
            "$count",
            "$orderby",
            "$select",
            "$expand",
            "includeHiddenFolders",
            "includeHiddenMessages",
        ] {
            if self.approved(key).is_some_and(|s| !s.trim().is_empty()) {
                ensure!(
                    seen.contains(key)
                        || (key == "$skiptoken" && seen.contains("$skip"))
                        || (key == "$search" && self.tool == "search-sharepoint-sites" && seen.contains("search")),
                    "Consulta Graph diverge da chamada aprovada"
                );
            }
        }
        Ok(target)
    }

    fn approved(&self, key: &str) -> Option<String> {
        let value = self.args.get(key).or_else(|| self.args.get(key.trim_start_matches('$')))?;
        match value {
            Value::String(s) => Some(s.clone()),
            Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
            _ => None,
        }
    }

    fn query(&self, key: &str, value: &str) -> bool {
        if value.is_empty() || value.chars().any(char::is_control) {
            return false;
        }
        let approved = |name| self.approved(name);
        let cursor = || {
            let input = approved("$skiptoken")?;
            let trimmed = input.trim();
            if let Ok(link) = Url::parse(trimmed) {
                if link.scheme() != "https" || link.host_str() != Some("graph.microsoft.com") || link.query().is_none()
                {
                    return None;
                }
                let query = link.query()?;
                cursor_param(query, "$skiptoken")
                    .map(|value| ("$skiptoken", value))
                    .or_else(|| cursor_param(query, "$skip").map(|value| ("$skip", value)))
            } else {
                let token = cursor_param(trimmed, "$skiptoken").or_else(|| decode(trimmed))?;
                Some(("$skiptoken", token))
            }
        };
        match key {
            "$expand" => self.expand(value),
            "$search" if matches!(self.tool.as_str(), "list-mail-messages" | "list-mail-folder-messages") => {
                approved(key).is_some_and(|raw| {
                    raw.trim() == value
                        || value.strip_prefix('"').and_then(|s| s.strip_suffix('"')).is_some_and(|s| s == raw.trim())
                })
            }
            "search" if self.tool == "search-sharepoint-sites" => approved("$search")
                .is_some_and(|raw| raw.trim() == value || (value == "*" && raw.trim().trim_matches('"').trim() == "*")),
            "$skiptoken" => cursor().is_some_and(|(k, v)| k == key && v == value),
            "$skip" => approved(key).as_deref() == Some(value) || cursor().is_some_and(|(k, v)| k == key && v == value),
            "$top" | "$search" | "$filter" | "$count" | "$orderby" | "$select" => {
                approved(key).as_deref() == Some(value)
            }
            "includeHiddenFolders" if self.tool == "list-mail-folders" => approved(key).as_deref() == Some(value),
            "includeHiddenMessages" if self.tool == "list-mail-messages" => approved(key).as_deref() == Some(value),
            _ => false,
        }
    }

    fn expand(&self, value: &str) -> bool {
        let approved = self.approved("$expand").as_deref() == Some(value);
        match (self.tool.as_str(), value) {
            ("get-todo-task", "linkedResources") | ("list-sharepoint-site-list-items", "fields") => approved,
            ("list-sharepoint-site-list-items", value) if approved => value
                .strip_prefix("fields(")
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|s| s.strip_prefix("$select=").or_else(|| s.strip_prefix("select=")))
                .is_some_and(|columns| {
                    columns.split(',').all(|column| {
                        !column.is_empty() && column.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                }),
            ("get-calendar-event" | "list-calendar-events", "singleValueExtendedProperties") => {
                approved || self.args["expandExtendedProperties"] == true
            }
            (
                "get-mail-message" | "list-mail-messages" | "list-mail-folder-messages",
                "singleValueExtendedProperties",
            ) => approved,
            _ => false,
        }
    }
}

fn cursor_param(query: &str, name: &str) -> Option<String> {
    query
        .trim_start_matches('?')
        .split('&')
        .filter_map(|part| part.split_once('='))
        .find_map(|(key, value)| if decode(key)?.eq_ignore_ascii_case(name) { decode(value) } else { None })
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            decoded.push(u8::try_from((high << 4) | low).ok()?);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::get;
    use serde_json::json;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn microsoft_graph_tem_rota_para_toda_a_curadoria_das_duas_contas() -> Result<()> {
        use crate::fork::conectores::catalogo_servicos;

        let args = json!({
            "eventId":"fixture", "driveId":"fixture", "driveItemId":"fixture", "messageId":"fixture",
            "contactId":"fixture", "todoTaskListId":"fixture", "todoTaskId":"fixture", "mailFolderId":"fixture",
            "chatId":"fixture", "chatMessageId":"fixture", "siteId":"fixture", "listId":"fixture"
        });
        for (service, work, total) in [("outlook", false, 16), ("microsoft-365", true, 24)] {
            let card = catalogo_servicos::servico(service).context("Ficha Microsoft ausente")?;
            let kind = &card.tipos[0];
            let groups = kind.grupos.iter().map(|group| group.id.to_owned()).collect::<Vec<_>>();
            let tools = kind.ferramentas_curadas(&groups);
            assert_eq!(tools.len(), total);
            for tool in tools.keys() {
                Permit::new(&json!({"name":tool,"arguments":args}), work).with_context(|| tool.to_string())?;
            }
        }
        Ok(())
    }

    #[test]
    fn microsoft_graph_preserva_o_alvo_e_o_cursor_aprovados() -> Result<()> {
        let base = Url::parse("https://graph.microsoft.com")?;
        let params =
            json!({"name":"get-chat-message","arguments":{"chatId":"19:fixture@thread.v2","chatMessageId":"1"}});
        assert!(Permit::new(&params, false).is_err());
        let permit = Permit::new(&params, true)?;
        let path = "/v1.0/chats/19%3Afixture%40thread.v2/messages/1";
        assert_eq!(permit.target(&base, &path.parse()?)?.path(), "/v1.0/chats/19:fixture@thread.v2/messages/1");
        let params = json!({"name":"list-mail-messages","arguments":{"top":1,"skiptoken":
            "https://graph.microsoft.com/v1.0/me/messages?$skiptoken=fixture%2B%3D"}});
        let permit = Permit::new(&params, false)?;
        let uri = "/v1.0/me/messages?$top=1&$skiptoken=fixture%2B%3D".parse()?;
        assert_eq!(permit.target(&base, &uri)?.query(), Some("%24top=1&%24skiptoken=fixture%2B%3D"));
        for disallowed in [
            "/v1.0/me/messages?$top=1",
            "/v1.0/me/messages?$top=2&$skiptoken=fixture%2B%3D",
            "/v1.0/me/messages?$top=1&$skiptoken=fixture%2B%3D&$expand=attachments",
            "/v1.0/me/messages?$top=1&$skiptoken=another",
            "/v1.0/me/messages?$top=1&$skiptoken=fixture%2B%3D&$top=1",
            "/v1.0/me/messages?$top=1&$skiptoken=fixture%2B%3D&broken",
        ] {
            assert!(permit.target(&base, &disallowed.parse()?).is_err());
        }
        for cursor in [
            "$skiptoken=fixture%2B%3D",
            "?%24skiptoken=fixture%2B%3D",
            "fixture%2B%3D",
            "https://graph.microsoft.com/v1.0/me/messages?$skiptoken=fixture+=",
        ] {
            let permit = Permit::new(&json!({"name":"list-mail-messages","arguments":{"skiptoken":cursor}}), false)?;
            assert!(permit.target(&base, &"/v1.0/me/messages?$skiptoken=fixture%2B%3D".parse()?).is_ok());
        }
        Ok(())
    }

    #[test]
    fn microsoft_graph_limita_as_expansoes_de_leitura() -> Result<()> {
        let todo = Permit::new(
            &json!({"name":"get-todo-task","arguments":{
                "todoTaskListId":"fixture-list", "todoTaskId":"fixture-item","expand":"linkedResources"
            }}),
            false,
        )?;
        assert!(todo.query("$expand", "linkedResources"));
        assert!(!todo.query("$expand", "attachments"));
        for (expansion, accepted) in [
            ("fields", true),
            ("fields(select=Name,Color_1)", true),
            ("fields($select=Name,Color_1)", true),
            ("fields($select=Name;$expand=attachments)", false),
            ("fields(select=Name),attachments", false),
        ] {
            let list = Permit::new(
                &json!({"name":"list-sharepoint-site-list-items","arguments":{
                    "siteId":"fixture-site","listId":"fixture-list","expand":expansion
                }}),
                true,
            )?;
            assert_eq!(list.query("$expand", expansion), accepted);
        }
        Ok(())
    }

    #[tokio::test]
    async fn microsoft_graph_recusa_chamadas_nao_admitidas_e_nao_segue_redirect() -> Result<()> {
        let sent = Arc::new(AtomicUsize::new(0));
        let upstream = Router::new()
            .route(
                "/v1.0/drives/fixture/items/approved",
                get({
                    let sent = sent.clone();
                    move |headers: axum::http::HeaderMap| async move {
                        assert!(headers.get("authorization").is_some_and(|h| h == "Bearer fixture-upstream-only"));
                        assert!(!headers.contains_key("cookie") && !headers.contains_key("x-private"));
                        sent.fetch_add(1, Ordering::SeqCst);
                        (StatusCode::FOUND, [(header::LOCATION, "/must-not-be-called")])
                    }
                }),
            )
            .route(
                "/must-not-be-called",
                get({
                    let sent = sent.clone();
                    move || async move {
                        sent.fetch_add(1, Ordering::SeqCst);
                    }
                }),
            );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let endpoint = Url::parse(&format!("http://{}", listener.local_addr()?))?;
        let graph = tokio::spawn(async move { axum::serve(listener, upstream).await });
        let params = json!({"name":"get-drive-item","arguments":{"driveId":"fixture","driveItemId":"approved"}});
        let bridge = Bridge::start(
            Some(&params),
            false,
            |use_token| {
                use_token("fixture-upstream-only");
                Ok(())
            },
            Some(endpoint),
        )
        .await?;
        let client = Client::builder().no_proxy().build()?;
        let url = format!("{}/v1.0/drives/fixture/items/approved", bridge.url);
        let signed = || client.get(&url).bearer_auth(bridge.key.as_str());

        assert_eq!(signed().send().await?.status(), StatusCode::BAD_GATEWAY);
        bridge.armed.store(true, Ordering::Release);
        assert_eq!(client.get(&url).send().await?.status(), StatusCode::FORBIDDEN);
        assert_eq!(client.get(&url).bearer_auth("fixture-upstream-only").send().await?.status(), StatusCode::FORBIDDEN);
        assert_eq!(client.post(&url).bearer_auth(bridge.key.as_str()).send().await?.status(), StatusCode::FORBIDDEN);
        for path in ["items/other", "items/approved/children", "items/approved%2Fchildren", "items/approved?$top=1"] {
            let request =
                client.get(format!("{}/v1.0/drives/fixture/{path}", bridge.url)).bearer_auth(bridge.key.as_str());
            assert_eq!(request.send().await?.status(), StatusCode::FORBIDDEN);
        }
        assert_eq!(sent.load(Ordering::SeqCst), 0);
        assert_eq!(
            signed().header("cookie", "fixture-cookie").header("x-private", "fixture").send().await?.status(),
            StatusCode::BAD_GATEWAY
        );
        assert_eq!(signed().send().await?.status(), StatusCode::BAD_GATEWAY);
        assert_eq!(sent.load(Ordering::SeqCst), 1);
        let sessions = Sessions::default();
        sessions.register("fixture", &bridge.stop);
        sessions.revoke("fixture");
        assert!(!signed().send().await.is_ok_and(|r| r.status().is_success()));
        assert_eq!(sent.load(Ordering::SeqCst), 1);
        graph.abort();
        Ok(())
    }
}
