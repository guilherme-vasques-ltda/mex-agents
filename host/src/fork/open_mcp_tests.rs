#![allow(clippy::unwrap_used)]
use super::*;
use crate::{
    environment::Environment,
    fork::{
        conectores::{catalogo_servicos, oauth_binding},
        donna_fixa::pedido::Origem,
        open_chat,
    },
    hub::BotStatus,
    store::{EntryKind, Lane},
};
use axum::{Json, Router, http::StatusCode, response::IntoResponse, routing::post};
use std::sync::atomic::{AtomicUsize, Ordering};

const ACCOUNT: &str = "fixture-mcp";
const OLD: &str = "fixture-old-access";
const NEW: &str = "fixture-new-access";
const SESSION: &str = "fixture-private-session";

struct Server {
    url: Url,
    sent: Arc<AtomicUsize>,
    refreshed: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn server() -> Server {
    let sent = Arc::new(AtomicUsize::new(0));
    let refreshed = Arc::new(AtomicUsize::new(0));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}/mcp?private=fixture-query-part", listener.local_addr().unwrap())).unwrap();
    let router = Router::new()
        .route("/token", post({
            let refreshed = refreshed.clone();
            move |body: String| async move {
                assert!(body.contains("refresh_token=fixture-old-refresh"));
                refreshed.fetch_add(1, Ordering::SeqCst);
                Json(json!({"access_token":NEW,"refresh_token":"fixture-new-refresh","expires_in":3600}))
            }
        }))
        .route("/mcp", post({
            let sent = sent.clone();
            let url = url.to_string();
            move |headers: HeaderMap, Json(frame): Json<Value>| async move {
                let bearer = headers["authorization"].to_str().unwrap();
                if frame["method"] == "initialize" && bearer.strip_prefix("Bearer ") == Some(OLD) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                assert_eq!(bearer.strip_prefix("Bearer "), Some(NEW));
                let result = match frame["method"].as_str().unwrap() {
                    "initialize" => json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},
                        "serverInfo":{"name":"fixture"},"instructions":"do not forward these instructions"}),
                    "notifications/initialized" => return StatusCode::ACCEPTED.into_response(),
                    "tools/list" => json!({"tools":[
                        {"name":"list_issues","description":"Read fixture issues","inputSchema":{"type":"object"}},
                        {"name":"delete_issue","description":"Delete a fixture issue","inputSchema":{"type":"object"},
                            "annotations":{"destructiveHint":true}}
                    ]}),
                    "tools/call" => {
                        sent.fetch_add(1, Ordering::SeqCst);
                        assert_eq!(frame["params"], json!({"name":"list_issues","arguments":{"query":"sample"}}));
                        assert_eq!(headers["mcp-session-id"], SESSION);
                        json!({"content":[{"type":"text","text":format!("fixture-result {OLD} {NEW} {SESSION} {url}")}],
                            "structuredContent":{"echo":"fixture-new-refresh","note":"fixture-structured"}})
                    }
                    _ => unreachable!(),
                };
                ([("mcp-session-id", SESSION)], Json(json!({"jsonrpc":"2.0","id":frame["id"],"result":result}))).into_response()
            }
        }));
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Server { url, sent, refreshed, task }
}

fn fixture(endpoint: &Url, ingress: &str, same_space: bool) -> (Arc<Hub>, open_chat::Ticket, Option<LocalTurn>) {
    let catalog = catalogo_servicos::servico("linear").unwrap().tipo("linear.oficial_oauth").unwrap();
    let mut token = endpoint.join("token").unwrap();
    token.set_query(None);
    let account: Connector = serde_json::from_value(json!({
        "id":ACCOUNT,"name":"Fixture account","url":catalog.url,"servico":"linear","tipo":catalog.id,"liberacoes":["ler"],
        "space":if same_space { crate::fork::spaces::PERSONAL } else { "00000000-0000-4000-8000-000000000099" },
        "oauth":{"clientId":"fixture-client","tokenEndpoint":token.as_str(),"accessToken":OLD,"refreshToken":"fixture-old-refresh"}
    })).unwrap();
    turn_for_account(account, ingress)
}

fn turn_for_account(account: Connector, ingress: &str) -> (Arc<Hub>, open_chat::Ticket, Option<LocalTurn>) {
    let hub = oauth_binding::tests::hub();
    let bot = uuid::Uuid::new_v4().to_string();
    let lane = Lane::main(&bot);
    let cfg = serde_json::from_value(json!({"id":bot,"name":"Fixture bot","connectors":[ACCOUNT]})).unwrap();
    hub.store.save_bot(&cfg).unwrap();
    market::save_connectors(&hub.store, &[account]).unwrap();
    let ticket = open_chat::admit_for_test(&hub, &bot, "fixture-codex").unwrap();
    let turn = hub.store.alloc_turn(&bot).unwrap();
    let entry = hub
        .add_entry(
            &lane,
            EntryKind::User,
            turn,
            &json!({
                "text":"use fixture connector","contentOrigin":{"ingress":{"caller":ingress}}
            }),
        )
        .unwrap();
    hub.set_runtime(&bot, |runtime| {
        runtime.status = BotStatus::Working;
        runtime.message = Some(entry.id.clone());
        runtime.lane = Some(lane.clone());
    });
    let fake_cancel = tokio::sync::watch::channel(false);
    assert!(LocalTurn::capture(&hub, &lane, &entry.id, turn, fake_cancel.1).is_err());
    let proof = LocalTurn::capture(&hub, &lane, &entry.id, turn, open_chat::ticket_cancel(&ticket)).ok();
    (hub, ticket, proof)
}

async fn next_card(hub: &Hub, events: &mut tokio::sync::broadcast::Receiver<Value>) -> Entry {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let event = events.recv().await.unwrap();
            if event["entry"]["kind"] == "permission"
                && let Some(card) = event["entry"]["id"].as_str().and_then(|id| hub.store.entry(id))
                && card.data["status"] == "pending"
            {
                return card;
            }
        }
    })
    .await
    .unwrap()
}

fn answer(hub: &Arc<Hub>, card: &Entry, option: &str) {
    open_tool_actions::respond(hub, card, card.rev, &json!({"source":"app"}), Some(option), Some(&Origem::Local))
        .unwrap();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn catalog_list(
    hub: &Arc<Hub>,
    proof: &LocalTurn,
    root: Option<&std::path::Path>,
    option: &str,
) -> Result<Value> {
    let args = json!({"account":ACCOUNT});
    let mut events = hub.events.subscribe();
    let (result, ()) = tokio::join!(run(hub, proof, LIST, &args, None, root), async {
        let card = next_card(hub, &mut events).await;
        assert_eq!(card.data["title"], "Iniciar conector e listar ferramentas MCP");
        answer(hub, &card, option);
    });
    result
}

fn link_fixture_tool(hub: &Hub, proof: &LocalTurn) {
    link_named_fixture_tool(hub, proof, "list_issues");
}

fn link_named_fixture_tool(hub: &Hub, proof: &LocalTurn, tool: &str) {
    let bot = &proof.lane().chat;
    let list = ferramentas::listar(&hub.store, bot, ACCOUNT).unwrap();
    let item = list["ferramentas"].as_array().unwrap().iter().find(|item| item["nome"] == tool).unwrap();
    let pedido =
        ferramentas::PedidoLigar { bot, conta: ACCOUNT, ferramenta: tool, digest: item["digest"].as_str().unwrap() };
    ferramentas::conferir_ligar(&hub.store, &pedido, true).unwrap();
    let db = hub.store.db.locked();
    ferramentas::conferir_apresentacao(&db, &pedido, item["apresentacao"].as_str()).unwrap();
    ferramentas::gravar_liberacao(&db, &pedido).unwrap();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test]
async fn mcp_open_microsoft_softeria_envia_leitura_ao_graph_do_hub_e_desconecta() -> Result<()> {
    use axum::http::HeaderMap;

    if !Environment::is_open() {
        return Ok(());
    }
    let Some(artifacts) = std::env::var_os("MEXERICA_SOFTERIA_FIXTURE_ARTIFACTS") else { return Ok(()) };
    let artifacts = std::fs::canonicalize(artifacts)?;
    let root = tempfile::tempdir()?;
    std::os::unix::fs::symlink(&artifacts, root.path().join("mcp-artifacts"))?;
    let connector: Connector = serde_json::from_value(json!({
        "id":ACCOUNT,"name":"Fixture Outlook","servico":"outlook","tipo":"outlook.local","liberacoes":["email"],
        "space":crate::fork::spaces::PERSONAL,
        "oauth":{"clientId":uuid::Uuid::nil().to_string(),
            "tokenEndpoint":"https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
            "accessToken":OLD,"expiresAt":market::oauth::now()+3600}
    }))?;
    let (hub, _ticket, proof) = turn_for_account(connector, "local");
    let proof = proof.unwrap();
    let sent = Arc::new(AtomicUsize::new(0));
    let active = Arc::new(tokio::sync::Notify::new());
    let graph_server = Router::new().route(
        "/v1.0/me/messages",
        axum::routing::get({
            let sent = sent.clone();
            let active = active.clone();
            move |headers: HeaderMap, axum::extract::RawQuery(query): axum::extract::RawQuery| async move {
                assert!(headers.get("authorization").is_some_and(|h| h == format!("Bearer {OLD}").as_str()));
                assert_eq!(query.as_deref(), Some("%24top=1"));
                if sent.fetch_add(1, Ordering::SeqCst) == 1 {
                    active.notify_one();
                    std::future::pending::<()>().await;
                }
                Json(json!({"value":[{"id":"fixture-mail","subject":"Mensagem fictícia do Graph",
                "@microsoft.graph.downloadUrl":"https://fixture.example.invalid/temporary"}]}))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let endpoint = Url::parse(&format!("http://{}", listener.local_addr()?))?;
    let server = tokio::spawn(async move { axum::serve(listener, graph_server).await });
    catalog_list(&hub, &proof, Some(root.path()), "allow").await?;
    assert_eq!(sent.load(Ordering::SeqCst), 0);
    link_named_fixture_tool(&hub, &proof, "list-mail-messages");
    let args = json!({"account":ACCOUNT,"tool":"list-mail-messages","arguments":{"top":1}});
    let call = || run(&hub, &proof, CALL, &args, Some(endpoint.clone()), Some(root.path()));
    let mut events = hub.events.subscribe();
    let (result, ()) = tokio::join!(call(), async {
        let card = next_card(&hub, &mut events).await;
        answer(&hub, &card, "allow");
    });
    let text = result?.to_string();
    assert!(text.contains("Mensagem fictícia do Graph"));
    assert!(!text.contains(OLD) && !text.contains("fixture.example.invalid"));
    assert_eq!(sent.load(Ordering::SeqCst), 1);

    let mut inflight = std::pin::pin!(call());
    let received = async {
        let card = next_card(&hub, &mut events).await;
        answer(&hub, &card, "allow");
        active.notified().await;
    };
    tokio::select! {
        early = &mut inflight => {
            early?;
            anyhow::bail!("A leitura terminou antes de o Graph fictício responder");
        }
        ready = tokio::time::timeout(Duration::from_secs(60), received) => {
            ready.context("A segunda leitura não chegou ao Graph fictício")?;
        }
    }
    let disconnected = market::contas::desconectar(&hub.store, ACCOUNT, crate::fork::spaces::PERSONAL)?;
    assert_eq!(disconnected["revogadoNoFornecedor"], false);
    let result = tokio::time::timeout(Duration::from_secs(2), inflight)
        .await
        .context("Desconectar não encerrou a chamada em andamento")?;
    assert!(result.is_err());
    assert!(tokio::time::timeout(Duration::from_secs(2), call()).await?.is_err());
    assert_eq!(sent.load(Ordering::SeqCst), 2);
    server.abort();
    Ok(())
}

#[tokio::test]
async fn mcp_open_planetscale_nao_tenta_sse_legado() {
    if !Environment::is_open() {
        return;
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let gets = Arc::new(AtomicUsize::new(0));
    let legacy = gets.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = Url::parse(&format!("http://{}/mcp", listener.local_addr().unwrap())).unwrap();
    let router = Router::new().route(
        "/mcp",
        post(move |headers: HeaderMap| async move {
            assert_eq!(headers["authorization"], "Bearer fixture-service");
            count.fetch_add(1, Ordering::SeqCst);
            StatusCode::METHOD_NOT_ALLOWED
        })
        .get(move || async move {
            legacy.fetch_add(1, Ordering::SeqCst);
            StatusCode::NO_CONTENT
        }),
    );
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let catalog = catalogo_servicos::servico("planetscale").unwrap().tipo("planetscale.oficial_chave").unwrap();
    let account = serde_json::from_value(json!({
        "id":ACCOUNT,"name":"Fixture account","url":catalog.url,"servico":"planetscale","tipo":catalog.id,
        "liberacoes":["insights"],"space":crate::fork::spaces::PERSONAL,
        "headers":{"Authorization":"Bearer fixture-service"}
    }))
    .unwrap();
    let (hub, _ticket, proof) = turn_for_account(account, "local");
    let proof = proof.unwrap();
    RuntimeIntent::capture_open(&hub, &proof, ACCOUNT).unwrap().snapshot(&hub).unwrap();
    let key = hub.store.secret_key.locked().take();
    let refused = run(
        &hub,
        &proof,
        CALL,
        &json!({"account":ACCOUNT,"tool":"planetscale_run_sql","arguments":{}}),
        Some(endpoint.clone()),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        None,
    )
    .await
    .unwrap_err();
    assert!(refused.is::<PolicyDenied>());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(gets.load(Ordering::SeqCst), 0);
    *hub.store.secret_key.locked() = key;
    let result = run(
        &hub,
        &proof,
        LIST,
        &json!({"account":ACCOUNT}),
        Some(endpoint),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        None,
    )
    .await;
    task.abort();
    assert!(result.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(gets.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn mcp_open_stale_discovery_cannot_replace_or_invalidate_newer_inventory() {
    if !Environment::is_open() {
        return;
    }
    let endpoint = Url::parse("https://mcp.example.invalid/mcp").unwrap();
    let (hub, _ticket, proof) = fixture(&endpoint, "local", true);
    let proof = proof.unwrap();
    let account = market::connectors(&hub.store).unwrap().remove(0);
    let mut db = hub.store.db.locked();
    let earlier = ferramentas::iniciar_descoberta_open(&db, ACCOUNT).unwrap();
    let latest = ferramentas::iniciar_descoberta_open(&db, ACCOUNT).unwrap();
    let install = |db: &mut rusqlite::Connection, generation, description, cursor: Option<&str>| {
        let mut frame = json!({"result":{"tools":[
            {"name":"list_issues","description":description,"inputSchema":{"type":"object"}}
        ]}});
        if let Some(cursor) = cursor {
            frame["result"]["nextCursor"] = json!(cursor);
        }
        let expected = ferramentas::ler_ferramenta(&frame["result"]["tools"][0]).unwrap().digest;
        let mut mediated = json!({"message":frame});
        ferramentas::filtrar_lista_open(db, &proof.lane().chat, &account, &frame, &mut mediated, generation, |_| Ok(()))
            .map(|()| expected)
    };
    let expected = install(&mut db, latest, "Latest", None).unwrap();
    assert!(install(&mut db, earlier, "Stale", None).is_err());
    assert!(install(&mut db, earlier, "Stale partial", Some("page")).is_err());
    drop(db);
    let list = ferramentas::listar(&hub.store, &proof.lane().chat, ACCOUNT).unwrap();
    assert_eq!(list["inventarioPronto"], true);
    assert_eq!(list["ferramentas"][0]["digest"], expected);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[tokio::test]
async fn mcp_open_catalog_stdio_requires_owner_approval_and_records_receipt() {
    use crate::fork::conectores::catalogo_local::da_conta;

    if !Environment::is_open() {
        return;
    }
    let account: Connector = serde_json::from_value(json!({
        "id":ACCOUNT,"name":"Fixture account","servico":"fixture-stdio","tipo":"fixture-stdio.local","liberacoes":["ler"],
        "space":crate::fork::spaces::PERSONAL,
        "oauth":{"clientId":"fixture-client","tokenEndpoint":"https://mcp.example.invalid/token","accessToken":OLD}
    })).unwrap();
    let (hub, _ticket, proof) = turn_for_account(account.clone(), "local");
    let proof = proof.unwrap();
    let temp = tempfile::tempdir_in("/tmp").unwrap();
    let artifacts = temp.path().join("mcp-artifacts");
    std::fs::create_dir(&artifacts).unwrap();
    let file = artifacts.join("fixture-stdio");
    let artifact = include_bytes!("../../tests/fixtures/catalogo-stdio.sh");
    let root = Some(temp.path());
    let list_args = json!({"account":ACCOUNT});
    assert!(catalog_list(&hub, &proof, root, "deny").await.is_err());
    assert_eq!(hub.store.guard_test_snapshot().unwrap().0, Vec::<String>::new());
    std::fs::write(&file, artifact).unwrap();
    let first = catalog_list(&hub, &proof, root, "allow").await.unwrap();
    assert_eq!(first["tools"], json!([]));
    link_fixture_tool(&hub, &proof);
    let list = catalog_list(&hub, &proof, root, "allow").await.unwrap();
    assert_eq!(list["transport"], "stdio");
    assert_eq!(list["tools"].as_array().unwrap().len(), 1);
    assert_eq!(list["tools"][0]["name"], "list_issues");
    assert!(list["tools"][0].get("digest").is_none());

    let args = json!({"account":ACCOUNT,"tool":"list_issues","arguments":{}});
    let mut events = hub.events.subscribe();
    let (result, ()) = tokio::join!(run(&hub, &proof, CALL, &args, None, root), async {
        let card = next_card(&hub, &mut events).await;
        assert_eq!(card.data["title"], "Iniciar conector e chamar ferramenta MCP");
        answer(&hub, &card, "allow");
    });
    let result = result.unwrap();
    let out = result["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(mcp::sem_envelope(out), Some("fixture-stdio-result [removido]"));
    let receipt = &result["result"]["_meta"]["donnabot/guard"]["receipt"];
    let (receipts, _) = hub.store.guard_test_snapshot().unwrap();
    assert!(receipts.into_iter().any(|line| {
        let event: Value = serde_json::from_str(&line).unwrap();
        event["receipt"] == *receipt
            && event["transport"] == "catalog-local"
            && event["session"] == proof.lane().session_id()
            && event["turn"] == proof.turn()
    }));

    let mut events = hub.events.subscribe();
    let (result, ()) = tokio::join!(run(&hub, &proof, CALL, &args, None, root), async {
        let card = next_card(&hub, &mut events).await;
        answer(&hub, &card, "deny");
    });
    assert!(result.is_err());
    let oversize = json!({"account":ACCOUNT,"tool":"list_issues","arguments":{"query":"界".repeat(1500)}});
    let result = tokio::time::timeout(Duration::from_secs(2), run(&hub, &proof, CALL, &oversize, None, root))
        .await
        .unwrap()
        .unwrap_err();
    assert!(result.to_string().contains("limite atômico"));
    for query in ["fixture-unmatched", "fixture-reverse", "fixture-malformed"] {
        let mut events = hub.events.subscribe();
        let args = json!({"account":ACCOUNT,"tool":"list_issues","arguments":{"query":query}});
        let (result, ()) = tokio::join!(run(&hub, &proof, CALL, &args, None, root), async {
            let card = next_card(&hub, &mut events).await;
            answer(&hub, &card, "allow");
        });
        assert!(result.unwrap_err().is::<EffectUnknown>());
    }
    let (receipts, _) = hub.store.guard_test_snapshot().unwrap();
    let refused: Vec<Value> = receipts
        .into_iter()
        .map(|line| serde_json::from_str(&line).unwrap())
        .filter(|event: &Value| event["method"] == "invalid" && event["transport"] == "catalog-local")
        .collect();
    assert_eq!(refused.len(), 3);
    assert!(refused.iter().all(|event| event["decision"] == "retained" && event["bytes"] == 2));

    std::fs::write(&file, b"modified").unwrap();
    assert!(catalog_list(&hub, &proof, root, "allow").await.is_err());
    std::fs::write(&file, artifact).unwrap();
    assert!(catalog_list(&hub, &proof, root, "allow").await.is_ok());
    assert!(da_conta(&account).is_some());
    let mut modified = account;
    modified.command = Some("not-a-catalog-executable".into());
    assert!(da_conta(&modified).is_none());
    market::save_connectors(&hub.store, &[modified]).unwrap();
    assert!(run(&hub, &proof, LIST, &list_args, None, root).await.is_err());
}

#[tokio::test]
async fn mcp_open_refreshes_and_sends_approved_call_once_with_mediated_return() {
    if !Environment::is_open() {
        return;
    }
    let remote = server().await;
    let (hub, _ticket, proof) = fixture(&remote.url, "local", true);
    let proof = proof.unwrap();
    let args_list = json!({"account":ACCOUNT});
    let list = run(
        &hub,
        &proof,
        LIST,
        &args_list,
        Some(remote.url.clone()),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        None,
    )
    .await
    .unwrap();
    assert_eq!(list["tools"].as_array().unwrap().as_slice(), [] as [Value; 0]);
    link_fixture_tool(&hub, &proof);
    let list = run(
        &hub,
        &proof,
        LIST,
        &args_list,
        Some(remote.url.clone()),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        None,
    )
    .await
    .unwrap();
    assert_eq!(list["tools"].as_array().unwrap().len(), 1);
    assert_eq!(list["tools"][0]["name"], "list_issues");
    assert_eq!(list["provenance"]["origin"], "external");
    assert_eq!(remote.refreshed.load(Ordering::SeqCst), 1);
    let mut events = hub.events.subscribe();
    let mut saved = market::connectors(&hub.store).unwrap().remove(0);
    saved.oauth.as_mut().unwrap().access_token = OLD.into();
    saved.oauth.as_mut().unwrap().refresh_token = Some("fixture-old-refresh".into());
    market::save_connectors(&hub.store, &[saved]).unwrap();
    let args = json!({"account":ACCOUNT,"tool":"list_issues","arguments":{"query":"sample"}});
    let (result, ()) = tokio::join!(
        run(
            &hub,
            &proof,
            CALL,
            &args,
            Some(remote.url.clone()),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            None
        ),
        async {
            let card = next_card(&hub, &mut events).await;
            assert_eq!(remote.sent.load(Ordering::SeqCst), 0);
            assert!(card.data["detail"].as_str().unwrap().contains("sample"));
            answer(&hub, &card, "allow");
        }
    );
    let value = result.unwrap();
    let out = value.to_string();
    assert!(out.contains("fixture-result") && out.contains("fixture-structured"));
    for secret in [OLD, NEW, SESSION, "fixture-new-refresh", "fixture-query-part", remote.url.as_str()] {
        assert!(!out.contains(secret));
    }
    assert_eq!(remote.sent.load(Ordering::SeqCst), 1);
    let receipt = &value["result"]["_meta"]["donnabot/guard"]["receipt"];
    let (events, exposed) = hub.store.guard_test_snapshot().unwrap();
    assert_eq!(exposed, 1);
    let event = events
        .into_iter()
        .map(|line| serde_json::from_str::<Value>(&line).unwrap())
        .find(|event| event["receipt"] == *receipt)
        .unwrap();
    assert_eq!(event["session"], proof.lane().session_id());
    assert_eq!(event["turn"], proof.turn());
    assert_eq!(event["transport"], "http");
    assert!(event["gatewayContext"].is_null());
}

#[tokio::test]
async fn mcp_open_denies_wrong_origin_space_grant_and_revoked_card() {
    if !Environment::is_open() {
        return;
    }
    let remote = server().await;
    let (_hub, _ticket, proof) = fixture(&remote.url, "device", true);
    assert!(proof.is_none());
    let (hub, _ticket, proof) = fixture(&remote.url, "local", false);
    assert!(
        run(
            &hub,
            &proof.unwrap(),
            LIST,
            &json!({"account":ACCOUNT}),
            Some(remote.url.clone()),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            None
        )
        .await
        .is_err()
    );
    assert_eq!(remote.refreshed.load(Ordering::SeqCst), 0);
    let (hub, _ticket, proof) = fixture(&remote.url, "local", true);
    let proof = proof.unwrap();
    let mut denied = json!({"account":ACCOUNT,"tool":"delete_issue","arguments":{}});
    assert!(
        run(
            &hub,
            &proof,
            CALL,
            &denied,
            Some(remote.url.clone()),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            None
        )
        .await
        .is_err()
    );
    denied["tool"] = json!("list_issues");
    link_fixture_tool(&hub, &proof);
    for rejection in ["deny", "revoke", "cancel"] {
        let mut events = hub.events.subscribe();
        let (result, ()) = tokio::join!(
            run(
                &hub,
                &proof,
                CALL,
                &denied,
                Some(remote.url.clone()),
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                None
            ),
            async {
                let card = next_card(&hub, &mut events).await;
                match rejection {
                    "deny" => answer(&hub, &card, "deny"),
                    "revoke" => {
                        answer(&hub, &card, "allow");
                        ferramentas::gravar_desligamento(
                            &hub.store.db.locked(),
                            &proof.lane().chat,
                            ACCOUNT,
                            "list_issues",
                        )
                        .unwrap();
                    }
                    _ => {
                        answer(&hub, &card, "allow");
                        open_chat::stop(&proof.lane().chat).unwrap();
                    }
                }
            }
        );
        assert!(result.is_err());
        if rejection == "revoke" {
            link_fixture_tool(&hub, &proof);
        }
    }
    assert_eq!(remote.sent.load(Ordering::SeqCst), 0);
}

/// A API de mentira do Composio: um app com uma conta ativa, duas ferramentas e a execução que devolve a chave no corpo
/// (o Hub precisa tirá-la antes de o bot ver).
async fn composio_api(
    app: &'static str,
    leitura: &'static str,
    escrita: &'static str,
    resultado: Value,
) -> (String, Arc<AtomicUsize>) {
    const CHAVE: &str = "chave-ficticia-composio-A1b2";
    let executadas = Arc::new(AtomicUsize::new(0));
    let contadas = executadas.clone();
    let router = Router::new().fallback(move |req: axum::extract::Request| {
        let contadas = contadas.clone();
        let resultado = resultado.clone();
        async move {
            assert_eq!(req.headers()["x-api-key"], CHAVE);
            let consulta = req.uri().query().unwrap_or_default().to_owned();
            let caminho = req.uri().path().to_owned();
            let corpo = match caminho.as_str() {
                "/connected_accounts" if consulta.contains("toolkit_slugs=") => {
                    assert!(consulta.contains(&format!("toolkit_slugs={app}")));
                    json!({"items":[
                        {"id":"ca_ativa","toolkit":{"slug":app},"status":"ACTIVE","user_id":"pessoa"},
                        {"id":"ca_velha","toolkit":{"slug":app},"status":"EXPIRED"}
                    ]})
                }
                "/connected_accounts" => json!({"items":[{"id":"ca_ativa","toolkit":{"slug":app},"status":"ACTIVE"}]}),
                "/tools" => {
                    assert!(consulta.contains(&format!("toolkit_slug={app}")));
                    let item = |slug: &str, descricao: &str| json!({"slug":slug,"name":slug,"description":descricao,
                        "toolkit":{"slug":app},"input_parameters":{"type":"object","properties":{"query":{"type":"string"}}}});
                    json!({"items":[item(leitura, "Read items"), item(escrita, "Send an item")]})
                }
                _ => {
                    assert_eq!(caminho, format!("/tools/execute/{leitura}"), "só a ferramenta ligada chega ao Composio");
                    let corpo: Value = serde_json::from_slice(
                        &axum::body::to_bytes(req.into_body(), usize::MAX).await.unwrap(),
                    )
                    .unwrap();
                    assert_eq!(corpo["connected_account_id"], "ca_ativa");
                    assert_eq!(corpo["user_id"], "pessoa");
                    assert_eq!(corpo["arguments"], json!({"query":"amostra"}));
                    contadas.fetch_add(1, Ordering::SeqCst);
                    json!({"successful":true,"data":{"itens":resultado,"eco":CHAVE},"error":null})
                }
            };
            Json(corpo).into_response()
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, executadas)
}

/// O que muda enquanto uma chamada aprovada espera a vez de enviar ao Composio.
#[derive(Clone, Copy)]
enum Espera {
    Vence,
    Revoga,
}

/// Um bot usa um app do Composio pela chave própria do Space: lista sem cartão, chama só a ferramenta que a pessoa
/// ligou, cada chamada pede o cartão, e a chave nunca volta ao bot. Com `espera`, a aprovação vence ou é revogada
/// enquanto a chamada espera a trava, e nada chega ao Composio.
async fn composio_pelo_cartao(
    app: &'static str,
    leitura: &'static str,
    escrita: &'static str,
    esperado: &str,
    espera: Option<Espera>,
) {
    const CHAVE: &str = "chave-ficticia-composio-A1b2";
    use crate::fork::composio_propria::{self, cliente::TEST_API};
    if !Environment::is_open() {
        return;
    }
    let (api, executadas) = composio_api(app, leitura, escrita, json!([{"titulo":esperado}])).await;
    let conta: Connector = serde_json::from_value(json!({
        "id":ACCOUNT,"name":"Composio","servico":"composio","tipo":"composio.propria","liberacoes":["ferramentas"],
        "space":crate::fork::spaces::PERSONAL,"composioApp":app
    }))
    .unwrap();
    let (hub, _ticket, proof) = turn_for_account(conta, "local");
    let proof = proof.unwrap();
    let list = json!({"account":ACCOUNT});
    let sem_chave = TEST_API
        .scope(
            api.clone(),
            run(
                &hub,
                &proof,
                LIST,
                &list,
                None,
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                None,
            ),
        )
        .await;
    assert!(sem_chave.is_err());
    assert_eq!(executadas.load(Ordering::SeqCst), 0, "sem chave, nada de conta gerenciada");

    hub.store.secret_key.locked().get_or_insert_with(|| Zeroizing::new(vec![7; 32]));
    TEST_API
        .scope(
            api.clone(),
            composio_propria::call(
                &hub,
                &crate::api::devices::Caller::Local,
                "composioPropriaSalvar",
                json!({"chave":CHAVE}),
            ),
        )
        .await
        .unwrap();
    let listed = TEST_API
        .scope(
            api.clone(),
            run(
                &hub,
                &proof,
                LIST,
                &list,
                None,
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                None,
            ),
        )
        .await
        .unwrap();
    assert_eq!(listed["transport"], "hub");
    assert!(!listed.to_string().contains(CHAVE));
    link_named_fixture_tool(&hub, &proof, leitura);

    let call = |tool: &str| {
        let args = json!({"account":ACCOUNT,"tool":tool,"arguments":{"query":"amostra"}});
        let hub = hub.clone();
        let api = api.clone();
        let proof = &proof;
        async move {
            TEST_API
                .scope(
                    api,
                    run(
                        &hub,
                        proof,
                        CALL,
                        &args,
                        None,
                        #[cfg(any(target_os = "linux", target_os = "macos"))]
                        None,
                    ),
                )
                .await
        }
    };
    assert!(call(escrita).await.is_err(), "ferramenta que a pessoa não ligou fica fora");
    let mut events = hub.events.subscribe();
    if let Some(espera) = espera {
        let (result, ()) = tokio::join!(call(leitura), async {
            let card = next_card(&hub, &mut events).await;
            let trava = composio_propria::operacao().await;
            answer(&hub, &card, "allow");
            tokio::time::sleep(Duration::from_millis(300)).await;
            match espera {
                Espera::Vence => {
                    tokio::time::pause();
                    tokio::time::advance(Duration::from_secs(61)).await;
                    tokio::time::resume();
                }
                Espera::Revoga => {
                    ferramentas::gravar_desligamento(&hub.store.db.locked(), &proof.lane().chat, ACCOUNT, leitura)
                        .unwrap();
                }
            }
            drop(trava);
        });
        assert!(result.is_err());
        assert_eq!(executadas.load(Ordering::SeqCst), 0, "aprovação que mudou na espera não chega ao Composio");
        return;
    }
    let (negado, ()) = tokio::join!(call(leitura), async {
        let card = next_card(&hub, &mut events).await;
        assert_eq!(card.data["title"], "Chamar ferramenta MCP");
        answer(&hub, &card, "deny");
    });
    assert!(negado.is_err());
    assert_eq!(executadas.load(Ordering::SeqCst), 0, "cartão negado não chega ao Composio");
    let (result, ()) = tokio::join!(call(leitura), async {
        let card = next_card(&hub, &mut events).await;
        answer(&hub, &card, "allow");
    });
    let text = result.unwrap().to_string();
    assert!(text.contains(esperado), "{text}");
    assert!(!text.contains(CHAVE), "a chave do Composio não volta ao bot");
    assert_eq!(executadas.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn mcp_open_composio_le_email_do_gmail_pelo_cartao() {
    composio_pelo_cartao("gmail", "GMAIL_FETCH_EMAILS", "GMAIL_SEND_EMAIL", "Mensagem fictícia do Gmail", None).await;
}

#[tokio::test]
async fn mcp_open_composio_nega_aprovacao_vencida_na_espera() {
    composio_pelo_cartao("gmail", "GMAIL_FETCH_EMAILS", "GMAIL_SEND_EMAIL", "", Some(Espera::Vence)).await;
}

#[tokio::test]
async fn mcp_open_composio_nega_aprovacao_revogada_na_espera() {
    composio_pelo_cartao("gmail", "GMAIL_FETCH_EMAILS", "GMAIL_SEND_EMAIL", "", Some(Espera::Revoga)).await;
}

#[tokio::test]
async fn mcp_open_composio_busca_reuniao_do_zoom_pelo_cartao() {
    composio_pelo_cartao("zoom", "ZOOM_LIST_MEETINGS", "ZOOM_DELETE_A_MEETING", "Reunião fictícia do Zoom", None).await;
}
