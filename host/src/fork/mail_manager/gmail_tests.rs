#![allow(clippy::unwrap_used)]
//! Leitura do Gmail contra um MCP falso: só as ferramentas de leitura chegam ao servidor, nada marca
//! como lido, o token não sai e cada recusa tem o seu código.
use super::{super::model::Participant, super::store, READONLY, call};
use crate::{
    LockExt,
    api::devices::Caller,
    fork::{conectores::oauth_binding, spaces::PERSONAL},
    hub::Hub,
    market::{self, Connector},
};
use axum::{Json, Router, http::HeaderMap, routing::post};
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
};

thread_local! {
    pub(super) static ENDPOINT: RefCell<Option<Url>> = const { RefCell::new(None) };
}

const ACCOUNT: &str = "gmail-fixture";
const ACCESS: &str = "fixture-gmail-access";
const PAGE: &str = "fixture-provider-page-token";
const THREAD: &str = "fixture-provider-thread-id";

struct Server {
    calls: Arc<Mutex<Vec<Value>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        ENDPOINT.with(|e| *e.borrow_mut() = None);
    }
}

fn tools_list(search_schema: &Value) -> Value {
    json!({"tools":[
        {"name":"search_threads","inputSchema":search_schema},
        {"name":"get_thread","inputSchema":{"type":"object","properties":{
            "threadId":{"type":"string"},"messageFormat":{"type":"string"}}}},
        {"name":"modify_thread","inputSchema":{"type":"object","properties":{"threadId":{"type":"string"}}}},
        {"name":"send_message","inputSchema":{"type":"object","properties":{"to":{"type":"array"}}}}
    ]})
}

fn search_schema() -> Value {
    json!({"type":"object","properties":{"query":{"type":"string"},"pageSize":{"type":"integer"},
        "pageToken":{"type":"string"},"includeTrash":{"type":"boolean"},"view":{"type":"string"}}})
}

async fn server(search: Value) -> Server {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/mcp", listener.local_addr().unwrap())).unwrap();
    let router = Router::new().route(
        "/mcp",
        post({
            let calls = calls.clone();
            move |headers: HeaderMap, Json(frame): Json<Value>| {
                let calls = calls.clone();
                let search = search.clone();
                async move {
                    assert_eq!(headers["authorization"].to_str().unwrap(), format!("Bearer {ACCESS}"));
                    let result = match frame["method"].as_str().unwrap() {
                        "initialize" => json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},
                            "serverInfo":{"name":"fixture"}}),
                        "notifications/initialized" => {
                            return axum::response::IntoResponse::into_response(axum::http::StatusCode::ACCEPTED);
                        }
                        "tools/list" => tools_list(&search),
                        "tools/call" => {
                            calls.lock().unwrap().push(frame["params"].clone());
                            match frame["params"]["name"].as_str().unwrap() {
                                "search_threads" => json!({"structuredContent":{
                                    "threads":[{"id":THREAD,"messageCount":2,"messages":[
                                        {"subject":"Olá\u{202E}fdp.exe","snippet":"primeira","labelIds":["INBOX"]},
                                        {"subject":"","snippet":"<b>oi</b>\u{0007}","sender":"ana@exemplo.example.invalid",
                                         "date":"2026-11-29T10:00:00Z","labelIds":["INBOX","UNREAD"],
                                         "addressDisplayNames":[{"emailAddress":"ana@exemplo.example.invalid","displayName":"Ana"}]}
                                    ]}],
                                    "nextPageToken":PAGE}}),
                                "get_thread" => json!({"content":[{"type":"text","text":json!({"id":THREAD,"messages":[
                                    {"subject":"Olá","sender":"ana@exemplo.example.invalid","date":"ontem",
                                     "plaintextBody":"corpo em texto","attachments":[{"filename":"nota.pdf","mimeType":"application/pdf","attachmentId":"x"}]}
                                ]}).to_string()}]}),
                                other => panic!("ferramenta inesperada: {other}"),
                            }
                        }
                        other => panic!("método inesperado: {other}"),
                    };
                    axum::response::IntoResponse::into_response(Json(json!({"jsonrpc":"2.0","id":frame["id"],"result":result})))
                }
            }
        }),
    );
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    ENDPOINT.with(|e| *e.borrow_mut() = Some(url));
    Server { calls, task }
}

fn account(scope_response: &Value) -> Connector {
    let mut account: Connector = serde_json::from_value(json!({
        "id":ACCOUNT,"name":"Gmail","url":"https://gmailmcp.googleapis.com/mcp/v1self","servico":"gmail",
        "tipo":"gmail.oficial_app_self","liberacoes":["ler"],"space":PERSONAL,
        "oauth":{"clientId":"fixture-client","clientSecret":"fixture-secret","tokenEndpoint":"https://oauth2.example.invalid/token",
            "accessToken":ACCESS,"refreshToken":"fixture-refresh"}
    }))
    .unwrap();
    let mut binding = oauth_binding::Binding::new();
    binding.grant(
        "https://gmailmcp.googleapis.com/mcp/v1self",
        "https://accounts.google.com",
        "http://127.0.0.1/callback",
        &[READONLY.to_owned()],
    );
    binding.validate_login_scopes(scope_response).unwrap();
    account.oauth_binding = Some(binding);
    account
}

fn hub_with(account: Connector) -> (Arc<Hub>, String) {
    let hub = oauth_binding::tests::hub();
    market::save_connectors(&hub.store, &[account]).unwrap();
    let mailbox = {
        let db = hub.store.db.locked();
        store::set_enabled(&db, true).unwrap();
        store::connect_mailbox(&db, "Caixa", &["dono@example.invalid"]).unwrap()
    };
    (hub, mailbox)
}

fn fixture() -> (Arc<Hub>, String) {
    hub_with(account(&json!({"scope":READONLY})))
}

fn grant_view(hub: &Hub, mailbox: &str) {
    store::set_grant(&hub.store.db.locked(), mailbox, &Participant::Owner, super::Permission::View, true).unwrap();
}

async fn rpc(hub: &Arc<Hub>, method: &str, body: Value) -> Result<Value, String> {
    call(hub, &Caller::Local, method, body).await.map_err(|e| e.to_string())
}

async fn link(hub: &Arc<Hub>, mailbox: &str) -> Result<Value, String> {
    rpc(hub, "donnaMailManagerLink", json!({"mailboxId":mailbox,"connectorId":ACCOUNT})).await
}

fn code(error: &str) -> &str {
    error.split(':').next().unwrap()
}

#[tokio::test]
async fn le_lista_e_fio_sem_marcar_como_lida_nem_vazar_token() {
    let server = server(search_schema()).await;
    let (hub, mailbox) = fixture();
    grant_view(&hub, &mailbox);
    link(&hub, &mailbox).await.unwrap();

    let list = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox,"query":"from:ana"})).await.unwrap();
    let item = &list["threads"][0];
    assert_eq!(item["subject"], "Oláfdp.exe");
    assert_eq!(item["fromDisplay"], "Ana");
    assert_eq!(item["fromDomain"], "exemplo.example.invalid");
    assert_eq!(item["snippet"], "<b>oi</b>");
    assert_eq!(item["unread"], true);
    assert_eq!(item["lastMessageAt"], "2026-11-29T10:00:00Z");
    assert_eq!(list["empty"], false);
    let text = list.to_string();
    for secret in [ACCESS, PAGE, THREAD, "ana@"] {
        assert!(!text.contains(secret), "{secret} saiu do Hub");
    }

    let handle = item["threadId"].as_str().unwrap();
    let thread = rpc(&hub, "donnaMailManagerThread", json!({"mailboxId":mailbox,"thread":handle})).await.unwrap();
    let message = &thread["messages"][0];
    assert_eq!(thread["subject"], "Olá");
    assert_eq!(message["bodyText"], "corpo em texto");
    assert_eq!(message["sentAt"], Value::Null);
    assert_eq!(message["fromDomain"], "exemplo.example.invalid");
    assert_eq!(message["attachments"], json!([{"name":"nota.pdf","mimeType":"application/pdf"}]));
    assert!(!thread.to_string().contains(ACCESS));

    let calls = server.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0],
        json!({"name":"search_threads","arguments":{
        "query":"in:inbox from:ana","pageSize":20,"includeTrash":false,"view":"THREAD_VIEW_MINIMAL"}})
    );
    assert_eq!(calls[1], json!({"name":"get_thread","arguments":{"threadId":THREAD,"messageFormat":"PLAIN_TEXT"}}));
}

#[tokio::test]
async fn sem_ver_nada_e_lido_e_nada_chega_ao_servidor() {
    let server = server(search_schema()).await;
    let (hub, mailbox) = fixture();
    link(&hub, &mailbox).await.unwrap();
    let error = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox})).await.unwrap_err();
    assert_eq!(code(&error), "access_denied");
    grant_view(&hub, &mailbox);
    store::set_grant(&hub.store.db.locked(), &mailbox, &Participant::Owner, super::Permission::View, false).unwrap();
    let error = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox})).await.unwrap_err();
    assert_eq!(code(&error), "access_denied");
    assert!(server.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn caixa_sem_conta_e_cursor_alheio_tem_codigos_distintos() {
    let server = server(search_schema()).await;
    let (hub, mailbox) = fixture();
    grant_view(&hub, &mailbox);
    let error = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox})).await.unwrap_err();
    assert_eq!(code(&error), "not_connected");
    link(&hub, &mailbox).await.unwrap();
    let list = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox,"query":"a"})).await.unwrap();
    let cursor = list["nextCursor"].as_str().unwrap();
    let error = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox,"query":"b","cursor":cursor}))
        .await
        .unwrap_err();
    assert_eq!(code(&error), "cursor_invalid");
    let error =
        rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox,"query":"a\u{202E}"})).await.unwrap_err();
    assert_eq!(code(&error), "invalid_request");
    let next =
        rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox,"query":"a","cursor":cursor})).await.unwrap();
    assert!(next["threads"].is_array());
    assert_eq!(server.calls.lock().unwrap()[1]["arguments"]["pageToken"], PAGE);
}

#[tokio::test]
async fn inbox_e_contas_mostram_so_o_que_o_dono_pode_ler() {
    let _server = server(search_schema()).await;
    let (hub, mailbox) = fixture();
    assert_eq!(rpc(&hub, "donnaMailManagerInbox", json!({})).await.unwrap(), json!({"state":"not_connected"}));
    let accounts = rpc(&hub, "donnaMailManagerAccounts", json!({})).await.unwrap();
    assert_eq!(accounts, json!({"accounts":[{"connectorId":ACCOUNT,"name":"Gmail"}],"links":[]}));
    link(&hub, &mailbox).await.unwrap();
    assert_eq!(rpc(&hub, "donnaMailManagerInbox", json!({})).await.unwrap(), json!({"state":"not_connected"}));
    let grant = json!({"mailboxId":mailbox,"participantKind":"owner","participantId":"owner","permission":"view","allowed":true});
    call(&hub, &Caller::Local, "donnaMailManagerGrant", grant.clone()).await.unwrap_err();
    super::super::api::call(&hub, &Caller::Local, "donnaMailManagerGrant", grant).unwrap();
    let inbox = rpc(&hub, "donnaMailManagerInbox", json!({})).await.unwrap();
    assert_eq!(inbox, json!({"state":"ready","mailboxes":[{"mailboxId":mailbox,"label":"Caixa"}]}));
    let accounts = rpc(&hub, "donnaMailManagerAccounts", json!({})).await.unwrap();
    assert_eq!(accounts["links"], json!([{"mailboxId":mailbox,"connectorId":ACCOUNT,"ok":true}]));
    let send = json!({"mailboxId":mailbox,"participantKind":"owner","participantId":"owner","permission":"send","allowed":true});
    assert!(super::super::api::call(&hub, &Caller::Local, "donnaMailManagerGrant", send).is_err());
    let other =
        json!({"mailboxId":mailbox,"participantKind":"owner","participantId":"x","permission":"view","allowed":true});
    assert!(super::super::api::call(&hub, &Caller::Local, "donnaMailManagerGrant", other).is_err());
}

#[tokio::test]
async fn conta_ligada_a_bot_nao_entra_na_custodia() {
    let _server = server(search_schema()).await;
    let (hub, mailbox) = fixture();
    let cfg = serde_json::from_value(json!({"id":"bot-fixture","name":"Bot","connectors":[ACCOUNT]})).unwrap();
    hub.store.save_bot(&cfg).unwrap();
    assert_eq!(code(&link(&hub, &mailbox).await.unwrap_err()), "invalid_request");
}

#[tokio::test]
async fn escopo_nao_declarado_pelo_google_nao_vincula() {
    let _server = server(search_schema()).await;
    let (hub, mailbox) = hub_with(account(&json!({})));
    assert_eq!(code(&link(&hub, &mailbox).await.unwrap_err()), "invalid_request");
}

#[tokio::test]
async fn ferramenta_com_schema_diferente_nao_e_chamada() {
    let server = server(json!({"type":"object","properties":{"query":{"type":"string"}}})).await;
    let (hub, mailbox) = fixture();
    grant_view(&hub, &mailbox);
    link(&hub, &mailbox).await.unwrap();
    let error = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox})).await.unwrap_err();
    assert_eq!(code(&error), "unavailable");
    assert!(server.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn desvincular_corta_a_leitura() {
    let server = server(search_schema()).await;
    let (hub, mailbox) = fixture();
    grant_view(&hub, &mailbox);
    link(&hub, &mailbox).await.unwrap();
    rpc(&hub, "donnaMailManagerUnlink", json!({"mailboxId":mailbox})).await.unwrap();
    let error = rpc(&hub, "donnaMailManagerThreads", json!({"mailboxId":mailbox})).await.unwrap_err();
    assert_eq!(code(&error), "not_connected");
    assert!(server.calls.lock().unwrap().is_empty());
}
