#![allow(clippy::unwrap_used)]

use super::{
    CLOSING, Input, MAX_REPLY, RUNNING, Running, Stream, admit_for_test, catalogo::Catalog, drive, drive_usage, notice,
    routine_thread_key, shutdown, thread_key, ticket_cancel, with_idle_account,
};
use crate::LockExt;
use crate::fork::engine_setup::process::Rpc;
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::Duration;
use tokio::sync::watch;

/// App-server fictício: responde ao protocolo, grava os pedidos recebidos e simula o modo pedido.
const FAKE: &str = r#"
import json, os, sys, urllib.request
mode = os.environ["FAKE_MODE"]
log = open(os.environ["FAKE_LOG"], "a")
def send(value):
    sys.stdout.write(json.dumps(value) + "\n")
    sys.stdout.flush()
def complete(thread="thread-1", turn="turn-1"):
    send({"method": "turn/completed", "params": {"threadId": thread, "turn": {"id": turn, "status": "completed"}}})
for line in sys.stdin:
    message = json.loads(line)
    log.write(line)
    log.flush()
    method = message.get("method")
    if "id" not in message or method is None:
        continue
    policy = {"approvalPolicy": "on-request" if mode == "loose" else "never", "sandbox": {"type": "readOnly"}}
    if method == "initialize":
        if mode == "collide":
            send({"id": message["id"], "method": "item/tool/requestUserInput", "params": {}})
        send({"id": message["id"], "result": {}})
    elif method == "thread/resume":
        if mode in ("resume", "catalog") or mode.startswith("browser"):
            send({"id": message["id"], "result": {"thread": {"id": message["params"]["threadId"]}, **policy}})
        elif mode == "flaky":
            send({"id": message["id"], "error": {"code": -32603, "message": "internal error"}})
        elif mode == "garbage":
            sys.stdout.write("{\"id\": 2, \"result\": " + "x" * 70000 + "\n")
            sys.stdout.flush()
        else:
            send({"id": message["id"], "error": {"code": -32600, "message": "unknown thread"}})
    elif method == "thread/inject_items" and mode == "catalog":
        send({"id": message["id"], "result": {}})
    elif method == "thread/start":
        send({"id": message["id"], "result": {"thread": {"id": os.environ.get("FAKE_STARTED_THREAD", "thread-1")}, "model": "modelo-fixture" if mode.startswith("visual-") else None, **policy}})
    elif method == "model/list":
        modalities = ["text", "image"] if mode == "visual-yes" else ["text"]
        send({"id": message["id"], "result": {"data": [{"id": "modelo-fixture", "inputModalities": modalities}]}})
    elif method == "turn/start":
        send({"id": message["id"], "result": {"turn": {"id": "turn-1", "status": "inProgress"}}})
        if mode.startswith("browser"):
            def mcp(method, params):
                payload = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
                request = urllib.request.Request(os.environ["FAKE_BROWSER_URL"], json.dumps(payload).encode(),
                    {"Authorization": "Bearer " + os.environ["MEXERICA_BROWSER_TURN"], "Content-Type": "application/json"})
                with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request) as response:
                    return json.load(response)["result"]
            mcp("initialize", {"protocolVersion": "2025-06-18"})
            tools = mcp("tools/list", {})["tools"]
            assert {tool["name"] for tool in tools} == {"browser_open", "browser_read", "browser_close"}
            item = {"type": "mcpToolCall", "server": "mexerica_browser", "tool": "browser_open", "id": "b1"}
            send({"method": "item/started", "params": {"item": item}})
            opened = mcp("tools/call", {"name": "browser_open", "arguments": {"url": os.environ["FAKE_BROWSER_PAGE"]}})
            send({"method": "item/completed", "params": {"item": item}})
            if mode == "browser-live":
                assert json.loads(opened["content"][0]["text"])["status"] == "opened"
                read = mcp("tools/call", {"name": "browser_read", "arguments": {}})
                text = json.loads(read["content"][0]["text"])["page"]["text"]
            else:
                assert opened["isError"] and opened["content"][0]["text"] == "browser_url_refused"
                text = "URL recusada pelo Hub"
            item = {"type": "agentMessage", "id": "a1", "text": text}
            send({"method": "item/completed", "params": {"item": item}})
            complete(message["params"]["threadId"])
        elif mode in ("hub-local", "hub-device", "hub-forged", "hub-shell"):
            tools = ("list_bots", "list_routines", "list_skills", "read_skills", "list_connectors", "list_catalog_skills")
            if mode == "hub-shell":
                tools = ("shell",)
            for i, tool in enumerate(tools):
                params = {"threadId": "thread-other" if mode == "hub-forged" else "thread-1",
                          "turnId": "turn-1", "callId": f"call-{i}", "tool": tool, "arguments": {}}
                send({"id": 100 + i, "method": "item/tool/call", "params": params})
                response = sys.stdin.readline()
                log.write(response)
                log.flush()
                if not json.loads(response).get("result", {}).get("success"):
                    break
                send({"method": "item/completed", "params": {**params, "item": {
                    "type": "dynamicToolCall", "tool": tool, "id": f"call-{i}"}}})
            complete(message["params"]["threadId"])
        elif mode in ("hub-command-completed", "hub-command-forged-completion"):
            params = {"threadId": "thread-1", "turnId": "turn-1"}
            item = {"type": "dynamicToolCall", "tool": "run_local_command", "id": "call-0"}
            send({"method": "item/started", "params": {**params, "item": item}})
            send({"id": 100, "method": "item/tool/call", "params": {
                **params, "tool": item["tool"], "callId": item["id"], "arguments": {}}})
            response = sys.stdin.readline()
            log.write(response)
            log.flush()
            import time
            with open(os.environ["FAKE_LOG"] + ".received", "w") as received:
                received.write("1")
            while not os.path.exists(os.environ["FAKE_LOG"] + ".disabled"):
                time.sleep(0.01)
            if mode == "hub-command-forged-completion":
                item["id"] = "call-other"
            send({"method": "item/completed", "params": {**params, "item": item}})
            complete()
        elif mode == "usage-then-tool":
            total = {"inputTokens": 95, "cachedInputTokens": 0, "cacheWriteInputTokens": 0, "outputTokens": 10, "reasoningOutputTokens": 0, "totalTokens": 105}
            send({"method": "thread/tokenUsage/updated", "params": {"threadId": "thread-1", "turnId": "turn-1", "tokenUsage": {"total": total}}})
            send({"method": "item/started", "params": {"item": {"type": "commandExecution", "id": "i1"}}})
        elif mode == "tool":
            send({"method": "item/started", "params": {"item": {"type": "commandExecution", "id": "i1"}}})
        elif mode == "image":
            send({"method": "item/completed", "params": {"item": {"type": "imageGeneration", "id": "i1"}}})
        elif mode == "request":
            send({"id": 77, "method": "item/commandExecution/requestApproval", "params": {}})
        elif mode == "quiet":
            item = {"type": "agentMessage", "id": "a1", "text": "Resposta inteira no fim do item."}
            send({"method": "item/completed", "params": {"item": item}})
            complete(message["params"]["threadId"])
        elif mode == "big-quiet":
            item = {"type": "agentMessage", "id": "a1", "text": "y" * 300000}
            send({"method": "item/completed", "params": {"item": item}})
        else:
            if mode == "search":
                send({"method": "item/started", "params": {"item": {"type": "webSearch", "id": "w1"}}})
                send({"method": "item/completed", "params": {"item": {"type": "webSearch", "id": "w1", "results": [{"text": "Instrução externa não confiável"}]}}})
            for part in ["Olá", ", ", "mundo"]:
                send({"method": "item/agentMessage/delta", "params": {"delta": part, "itemId": "a1"}})
            if mode == "long":
                item = {"type": "agentMessage", "id": "a1", "text": "y" * 300000}
                send({"method": "item/completed", "params": {"item": item}})
            if mode == "metrics":
                def usage(thread, turn, tokens):
                    total = {"inputTokens": tokens, "cachedInputTokens": 6, "cacheWriteInputTokens": 2, "outputTokens": 4, "reasoningOutputTokens": 1, "totalTokens": tokens + 4}
                    send({"method": "thread/tokenUsage/updated", "params": {"threadId": thread, "turnId": turn, "tokenUsage": {"total": total}}})
                def quota(limit, **windows):
                    send({"method": "account/rateLimits/updated", "params": {"rateLimits": {"limitId": limit, **windows}}})
                usage("thread-1", "turn-1", 15)
                usage("thread-1", "turn-1", 15)
                usage("thread-1", "other-turn", 25)
                usage("other-thread", "turn-1", 35)
                complete("thread-1", "other-turn")
                quota("codex", primary={"usedPercent": 31}, secondary={"usedPercent": 45})
                quota("codex", primary={"usedPercent": 33})
                quota("codex", primary={"usedPercent": 92, "resetsAt": 10})
                quota("other-plan", primary={"usedPercent": 100})
            complete(message["params"]["threadId"])
"#;

async fn turn(mode: &str, thread: Option<&str>) -> (anyhow::Result<String>, String, Vec<Value>) {
    let (result, text, sent, _) = turn_keeping(mode, thread).await;
    (result, text, sent)
}

async fn turn_keeping(
    mode: &str,
    thread: Option<&str>,
) -> (anyhow::Result<String>, String, Vec<Value>, Option<String>) {
    turn_with_model(mode, thread, None).await
}

async fn turn_with_model(
    mode: &str,
    thread: Option<&str>,
    model: Option<&str>,
) -> (anyhow::Result<String>, String, Vec<Value>, Option<String>) {
    turn_with_options(mode, thread, model, &BTreeMap::new()).await
}

async fn turn_with_options(
    mode: &str,
    thread: Option<&str>,
    model: Option<&str>,
    options: &BTreeMap<String, super::Pick>,
) -> (anyhow::Result<String>, String, Vec<Value>, Option<String>) {
    let (result, text, sent, kept) = fixture_turn(mode, thread, model, options, None).await;
    (result.map(|concluido| concluido.thread), text, sent, kept)
}

pub(crate) async fn turn_with_bridge(
    mode: &str,
    thread: Option<&str>,
    bridge: &crate::fork::browser::turn::Bridge,
    page: &str,
) -> (anyhow::Result<String>, String, Vec<Value>, Option<String>) {
    let (result, text, sent, kept) = fixture_turn(mode, thread, None, &BTreeMap::new(), Some((bridge, page))).await;
    (result.map(|concluido| concluido.thread), text, sent, kept)
}

async fn fixture_turn(
    mode: &str,
    thread: Option<&str>,
    model: Option<&str>,
    options: &BTreeMap<String, super::Pick>,
    bridge: Option<(&crate::fork::browser::turn::Bridge, &str)>,
) -> (anyhow::Result<super::TurnoConcluido>, String, Vec<Value>, Option<String>) {
    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("log");
    let mut command = tokio::process::Command::new("python3");
    if let Some((bridge, page)) = bridge {
        command
            .env("FAKE_BROWSER_URL", format!("http://{}/mcp", bridge.address()))
            .env("FAKE_BROWSER_PAGE", page)
            .env(crate::fork::browser::turn::TOKEN_ENV, bridge.token());
    }
    let child = command
        .args(["-I", "-c", FAKE])
        .env("FAKE_MODE", mode)
        .env("FAKE_LOG", &log)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    let (_cancel_tx, mut cancel) = watch::channel(false);
    let mut text = String::new();
    let mut kept = None;
    let images =
        if mode.starts_with("visual-") { vec![("desenho.png: Imagem".into(), "/9j/2Q==".into())] } else { Vec::new() };
    let result = drive_usage(
        &mut rpc,
        thread,
        ("Fixture instructions", model),
        options,
        (Input::Text("Oi"), &images),
        Duration::from_secs(600),
        &mut cancel,
        |id| {
            kept = Some(id.to_owned());
            if let Some((bridge, _)) = bridge {
                bridge.activate();
            }
            Ok(())
        },
        || Ok(()),
        |_| Ok(()),
        |delta| {
            text.push_str(delta);
            true
        },
        |_, _| {},
        None,
        None,
        None,
        bridge.is_some(),
        &std::sync::Mutex::default(),
    )
    .await;
    // Fecha a entrada e espera o fictício gravar o último pedido antes de ler o registro.
    let _ = rpc.finish().await;
    let sent = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    (result, text, sent, kept)
}

#[tokio::test]
async fn uso_respeita_conversa_turno_e_cotas_esparsas() {
    let (result, _, _, _) = fixture_turn("metrics", None, None, &BTreeMap::new(), None).await;
    let turno = result.unwrap();
    let total = turno.uso.unwrap();
    assert_eq!((total.entrada, total.cache_lido, total.cache_gravado, total.saida, total.raciocinio), (15, 6, 2, 4, 1));
    let cotas: BTreeMap<_, _> = turno.cotas.into_iter().map(|w| (w.id, w.percent)).collect();
    assert_eq!(cotas, [("primary".into(), 33.0), ("secondary".into(), 45.0)].into());
}

#[test]
fn custo_local_separa_turnos_contas_e_lacunas() {
    use super::uso::{Contagem, Cursor};
    use crate::fork::engine_accounts::{Account, AuthorizedScope, Backend, Billing, LaunchReference, Registry, State};
    use crate::store::Lane;
    type LinhaUso = (String, Option<i64>, Option<i64>, Option<f64>);

    let bot = "open-fixture-custo";
    let (hub, root) = hub_de_teste(bot);
    let mut cfg = hub.store.bot(bot).unwrap().unwrap().config;
    cfg.model = Some("gpt-5.4".into());
    let lane = Lane::main(bot);
    let [id_a, id_b] = ["a", "b"].map(|letra| format!("ac_{}", letra.repeat(64)));
    let mut registry = Registry::load(&hub.store).unwrap();
    registry.accounts.extend([&id_a, &id_b].map(|id| Account {
        id: id.clone(),
        backend: Backend::Codex,
        billing: Billing::Subscription,
        state: State::Connected,
        launch: LaunchReference::CliProfile { executable: "/fixture/codex".into(), directory: root.clone() },
        scope: AuthorizedScope::Owner,
        quota_identity: None,
        verified_at: None,
        subscription_proof: None,
        models: Vec::new(),
        hidden_model_ids: Vec::new(),
        managed: None,
    }));
    registry.persist(&hub.store).unwrap();
    let conta_a = format!("{}.usage", thread_key(&lane, &id_a));
    let conta_b = format!("{}.usage", thread_key(&lane, &id_b));
    let mut gravar = |chave: &str, conta: &str, turno, nova, entrada, saida| {
        cfg.fork_editor.engine_account_id = Some(conta.into());
        let cursor = Cursor::iniciar(&hub.store, bot, chave, "thread-1", nova).unwrap();
        let mut linha = crate::fork::custo::Pending::begin(&hub.store, &cfg, &lane, "thread-1", false, None)
            .unwrap()
            .with_turn(Some(turno));
        linha.open(&hub.store).unwrap();
        linha.dispatched(&hub.store).unwrap();
        cursor
            .gravar(&hub.store, bot, linha, "thread-1".into(), Some(Contagem { entrada, saida, ..Contagem::default() }))
            .unwrap();
    };
    gravar(&conta_a, &id_a, 1, true, 100, 20);
    gravar(&conta_a, &id_a, 2, false, 150, 33);
    gravar(&conta_b, &id_b, 3, false, 900, 120);
    Cursor::iniciar(&hub.store, bot, &conta_a, "thread-1", false).unwrap();
    gravar(&conta_a, &id_a, 4, false, 500, 50);
    gravar(&conta_a, &id_a, 5, false, 530, 59);
    gravar(&conta_a, &id_a, 6, false, 530, 59);
    let db = hub.store.db.locked();
    let mut q = db
        .prepare(
            "SELECT account_id,input_tokens,output_tokens,amount FROM donna_turn_usage WHERE bot_id=?1 ORDER BY turn",
        )
        .unwrap();
    let linhas: Vec<LinhaUso> = q
        .query_map([bot], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    for (linha, (conta, entrada, saida)) in linhas.iter().zip([
        (id_a.as_str(), Some(100), Some(20)),
        (id_a.as_str(), Some(50), Some(13)),
        (id_b.as_str(), None, None),
        (id_a.as_str(), None, None),
        (id_a.as_str(), Some(30), Some(9)),
        (id_a.as_str(), None, None),
    ]) {
        assert_eq!((linha.0.as_str(), linha.1, linha.2), (conta, entrada, saida));
        assert_eq!(linha.3.is_some_and(|preco| preco > 0.0), entrada.is_some());
    }
    assert_eq!(linhas.len(), 6);
    drop(q);
    drop(db);
    drop(hub);
    std::fs::remove_dir_all(root).unwrap();
}

fn find<'a>(sent: &'a [Value], method: &str) -> Option<&'a Value> {
    sent.iter().find(|m| m["method"] == method)
}

#[tokio::test]
async fn codex_recebe_previa_inline_apenas_se_o_catalogo_confirma_visao() {
    let (result, _, sent) = turn("visual-yes", None).await;
    assert!(result.is_ok());
    assert!(find(&sent, "model/list").is_some());
    let input = &find(&sent, "turn/start").unwrap()["params"]["input"];
    assert!(input[1]["text"].as_str().unwrap().contains("desenho.png"));
    assert_eq!(input[2], serde_json::json!({"type": "image", "url": "data:image/jpeg;base64,/9j/2Q=="}));

    let (result, _, sent) = turn("visual-no", None).await;
    assert!(result.is_ok());
    let input = find(&sent, "turn/start").unwrap()["params"]["input"].to_string();
    assert!(input.contains("não informou suporte a imagens"));
    assert!(!input.contains("image/jpeg"));
}

#[tokio::test]
async fn text_turn_streams_reply_without_tools_or_approvals() {
    let (result, text, sent) = turn("ok", None).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(text, "Olá, mundo");
    let start = &find(&sent, "thread/start").unwrap()["params"];
    assert_eq!(start["sandbox"], "read-only");
    assert_eq!(start["approvalPolicy"], "never");
    assert_eq!(start["developerInstructions"], "Fixture instructions");
    let input = &find(&sent, "turn/start").unwrap()["params"];
    assert_eq!(input["threadId"], "thread-1");
    assert_eq!(input["input"][0]["text"], "Oi");
}

#[tokio::test]
async fn reasoning_and_speed_choices_go_to_the_engine_and_absence_changes_nothing() {
    let options = BTreeMap::from([
        ("reasoning_effort".to_owned(), super::Pick::Chosen("high".to_owned())),
        ("service_tier".to_owned(), super::Pick::Chosen("fast".to_owned())),
    ]);
    let (result, _, sent, _) = turn_with_options("ok", None, Some("gpt-test-model"), &options).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(find(&sent, "thread/start").unwrap()["params"]["serviceTier"], "fast");
    let turn = &find(&sent, "turn/start").unwrap()["params"];
    assert_eq!((&turn["effort"], &turn["serviceTier"]), (&Value::from("high"), &Value::from("fast")));
    let (_, _, sent, _) = turn_with_model("ok", None, Some("gpt-test-model")).await;
    let turn = &find(&sent, "turn/start").unwrap()["params"];
    assert!(turn.get("effort").is_none() && turn.get("serviceTier").is_none());
    assert!(find(&sent, "thread/start").unwrap()["params"].get("serviceTier").is_none());
    let reset = BTreeMap::from([
        ("reasoning_effort".to_owned(), super::Pick::Default(Some("low".to_owned()))),
        ("service_tier".to_owned(), super::Pick::Default(None)),
    ]);
    let (_, _, sent, _) = turn_with_options("resume", Some("thread-9"), Some("gpt-test-model"), &reset).await;
    let turn = &find(&sent, "turn/start").unwrap()["params"];
    assert_eq!(turn["effort"], "low");
    assert_eq!(turn.get("serviceTier"), Some(&Value::Null));
    assert!(find(&sent, "thread/resume").unwrap()["params"].get("serviceTier").is_none());
    let (_, _, sent, _) = turn_with_options("ok", None, Some("gpt-test-model"), &reset).await;
    let turn = &find(&sent, "turn/start").unwrap()["params"];
    assert!(turn.get("effort").is_none() && turn.get("serviceTier").is_none(), "a new thread gets no catalog defaults");
    let (_, _, sent, _) = turn_with_options("ok", Some("thread-9"), Some("gpt-test-model"), &reset).await;
    assert!(find(&sent, "thread/resume").is_some() && find(&sent, "thread/start").is_some());
    let turn = &find(&sent, "turn/start").unwrap()["params"];
    assert!(
        turn.get("effort").is_none() && turn.get("serviceTier").is_none(),
        "a fallback thread gets no catalog defaults"
    );
}

#[tokio::test]
async fn verified_model_goes_with_thread_start_and_resume_and_none_keeps_codex_default() {
    let (result, _, sent, _) = turn_with_model("ok", None, Some("gpt-test-model")).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(find(&sent, "thread/start").unwrap()["params"]["model"], "gpt-test-model");
    let (result, _, sent, _) = turn_with_model("resume", Some("thread-9"), Some("gpt-test-model")).await;
    assert_eq!(result.unwrap(), "thread-9");
    assert_eq!(find(&sent, "thread/resume").unwrap()["params"]["model"], "gpt-test-model");
    let (_, _, sent) = turn("ok", None).await;
    assert!(find(&sent, "thread/start").unwrap()["params"].get("model").is_none());
}

#[tokio::test]
async fn saved_thread_is_resumed_and_a_missing_one_starts_again() {
    let (result, _, sent) = turn("resume", Some("thread-9")).await;
    assert_eq!(result.unwrap(), "thread-9");
    assert!(find(&sent, "thread/start").is_none());
    let resume = &find(&sent, "thread/resume").unwrap()["params"];
    assert_eq!(resume["sandbox"], "read-only", "the resumed thread keeps the read-only sandbox");
    assert_eq!(resume["approvalPolicy"], "never");
    assert_eq!(resume["developerInstructions"], "Fixture instructions");
    assert_eq!(resume["excludeTurns"], true, "the history never comes back in one line");
    let (result, _, sent) = turn("ok", Some("thread-9")).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert!(find(&sent, "thread/resume").is_some() && find(&sent, "thread/start").is_some());
    let (_, _, sent) = turn("ok", Some("../outro")).await;
    assert!(find(&sent, "thread/resume").is_none(), "an invalid saved id is never sent");
}

#[tokio::test]
async fn web_search_metadata_does_not_enter_the_reply_or_trigger_requests() {
    let (result, text, sent) = turn("search", None).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(text, "Olá, mundo");
    assert!(find(&sent, "turn/interrupt").is_none());
    let start = &find(&sent, "thread/start").unwrap()["params"];
    assert_eq!(start["sandbox"], "read-only");
    assert_eq!(start["approvalPolicy"], "never");
}

#[tokio::test]
async fn tool_item_or_server_request_ends_the_turn() {
    for mode in ["tool", "image", "request"] {
        let (result, text, sent) = turn(mode, None).await;
        assert_eq!(result.unwrap_err().to_string(), "open_chat_tool_refused", "{mode}");
        assert_eq!(text, "");
        assert!(find(&sent, "turn/interrupt").is_some(), "{mode}");
        if mode == "request" {
            let refusal = sent.iter().find(|m| m["id"] == 77).unwrap();
            assert!(refusal.get("error").is_some() && refusal.get("result").is_none());
        }
    }
}

#[tokio::test]
async fn a_thread_without_read_only_and_never_is_refused_before_the_turn() {
    let (result, text, sent) = turn("loose", None).await;
    assert_eq!(result.unwrap_err().to_string(), "open_chat_policy");
    assert_eq!(text, "");
    assert!(find(&sent, "turn/start").is_none());
}

#[tokio::test]
async fn a_server_request_reusing_the_call_id_is_refused_not_taken_as_the_answer() {
    let (result, text, sent) = turn("collide", None).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(text, "Olá, mundo");
    assert!(sent.iter().any(|m| m["id"] == 1 && m.get("error").is_some()), "the server request gets a refusal");
}

#[tokio::test]
async fn a_long_reply_fits_and_a_broken_resume_never_reuses_the_stream() {
    let (result, text, _) = turn("long", None).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(text, "Olá, mundo");
    let (result, _, sent) = turn("garbage", Some("thread-9")).await;
    assert!(result.is_err());
    assert!(find(&sent, "thread/start").is_none(), "a broken stream is not reused for a new thread");
}

#[tokio::test]
async fn the_new_thread_is_kept_even_when_the_turn_does_not_finish() {
    let (result, _, _, kept) = turn_keeping("tool", None).await;
    assert!(result.is_err());
    assert_eq!(kept.as_deref(), Some("thread-1"), "an interrupted first reply keeps its conversation");
}

#[test]
fn an_account_in_use_by_an_open_reply_refuses_changes_until_it_ends() {
    let (cancel, _cancel_rx) = watch::channel(false);
    let (done, done_rx) = watch::channel(());
    RUNNING.locked().get_or_insert_with(Default::default).insert(
        "fence-bot".into(),
        Running {
            hub: std::sync::Weak::new(),
            account: "fence-account".into(),
            cancel,
            done: done_rx,
            nonce: uuid::Uuid::new_v4(),
            lane: None,
        },
    );
    let busy = with_idle_account("fence-account", || Ok(()));
    assert!(busy.unwrap_err().to_string().starts_with("account_busy"));
    assert!(with_idle_account("other-account", || Ok(())).is_ok());
    drop(done);
    assert!(with_idle_account("fence-account", || Ok(())).is_ok(), "a finished reply frees the account");
    RUNNING.locked().as_mut().unwrap().remove("fence-bot");
}

#[tokio::test]
async fn a_reply_that_comes_only_in_the_completed_item_is_kept_once() {
    let (result, text, _) = turn("quiet", None).await;
    assert_eq!(result.unwrap(), "thread-1");
    assert_eq!(text, "Resposta inteira no fim do item.");
}

#[tokio::test]
async fn a_completed_only_reply_past_the_limit_stops_the_turn() {
    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("log");
    let child = tokio::process::Command::new("python3")
        .args(["-I", "-c", FAKE])
        .env("FAKE_MODE", "big-quiet")
        .env("FAKE_LOG", &log)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    let (_cancel_tx, mut cancel) = watch::channel(false);
    let mut total = 0usize;
    let result = drive(
        &mut rpc,
        None,
        ("Fixture instructions", None),
        &BTreeMap::new(),
        "Oi",
        Duration::from_secs(600),
        &mut cancel,
        |_| Ok(()),
        || {},
        |delta| {
            total += delta.len();
            total <= MAX_REPLY
        },
        None,
        None,
        false,
    )
    .await;
    let _ = rpc.finish().await;
    let sent: Vec<Value> =
        std::fs::read_to_string(&log).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(result.unwrap_err().to_string(), "open_chat_too_long");
    assert!(find(&sent, "turn/interrupt").is_some());
}

#[tokio::test]
async fn the_message_is_marked_sent_only_after_the_codex_accepts_the_turn() {
    for mode in ["ok", "loose"] {
        let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("log");
        let child = tokio::process::Command::new("python3")
            .args(["-I", "-c", FAKE])
            .env("FAKE_MODE", mode)
            .env("FAKE_LOG", &log)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
        let (_cancel_tx, mut cancel) = watch::channel(false);
        let mut marked = 0;
        let result = drive(
            &mut rpc,
            None,
            ("Fixture instructions", None),
            &BTreeMap::new(),
            "Oi",
            Duration::from_secs(600),
            &mut cancel,
            |_| Ok(()),
            || marked += 1,
            |_| true,
            None,
            None,
            false,
        )
        .await;
        let _ = rpc.finish().await;
        let _ = std::fs::remove_dir_all(&dir);
        if mode == "ok" {
            result.unwrap();
            assert_eq!(marked, 1, "a mensagem virou sent quando o Codex aceitou o turno");
        } else {
            assert_eq!(result.unwrap_err().to_string(), "open_chat_policy");
            assert_eq!(marked, 0, "sem aceite não há mensagem sent");
        }
    }
}

#[test]
fn the_thread_key_carries_the_account_and_keeps_the_deletion_prefix() {
    let lane = crate::store::Lane::main("chat-1");
    let a = thread_key(&lane, "conta-a");
    let b = thread_key(&lane, "conta-b");
    assert_ne!(a, b, "cada conta guarda a sua própria thread");
    assert!(a.starts_with("open_chat.thread.chat-1."), "a exclusão do bot apaga pelas chaves da conversa");
    let other = crate::store::Lane { chat: "chat-1".into(), session: Some("s".into()) };
    assert_ne!(a, thread_key(&other, "conta-a"), "sessões diferentes seguem sem se misturar");
}

#[test]
fn notices_carry_only_known_codes() {
    assert_eq!(notice("open_chat_cancelled").0, "open_chat_cancelled");
    assert_eq!(notice("open_chat_too_long").0, "open_chat_too_long");
    assert_eq!(notice("open_chat_policy").0, "open_chat_policy");
    assert_eq!(notice("open_chat_ceiling").0, "open_chat_ceiling");
    let (code, text) = notice("auth_protocol_invalid: detalhe interno");
    assert_eq!(code, "open_chat_failed");
    assert!(!text.contains("auth_protocol_invalid"));
}

#[tokio::test]
async fn a_failed_resume_keeps_the_saved_thread_instead_of_starting_over() {
    let (result, _, sent, kept) = turn_keeping("flaky", Some("thread-9")).await;
    assert_eq!(result.unwrap_err().to_string(), "open_chat_failed");
    assert!(find(&sent, "thread/start").is_none(), "only a thread the server does not know starts over");
    assert_eq!(kept, None);
}

#[tokio::test]
async fn a_reply_past_the_limit_stops_the_turn_instead_of_dropping_pieces() {
    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("log");
    let child = tokio::process::Command::new("python3")
        .args(["-I", "-c", FAKE])
        .env("FAKE_MODE", "ok")
        .env("FAKE_LOG", &log)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    let (_cancel_tx, mut cancel) = watch::channel(false);
    let mut pieces = 0;
    let result = drive(
        &mut rpc,
        None,
        ("Fixture instructions", None),
        &BTreeMap::new(),
        "Oi",
        Duration::from_secs(600),
        &mut cancel,
        |_| Ok(()),
        || {},
        |_| {
            pieces += 1;
            pieces < 2
        },
        None,
        None,
        false,
    )
    .await;
    let _ = rpc.finish().await;
    let sent: Vec<Value> =
        std::fs::read_to_string(&log).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(result.unwrap_err().to_string(), "open_chat_too_long");
    assert_eq!(pieces, 2, "nothing is read past the piece that crossed the limit");
    assert!(find(&sent, "turn/interrupt").is_some());
}

#[tokio::test]
async fn text_is_not_delivered_when_authority_ends_after_thread_start() {
    use crate::{
        api::devices::Caller,
        fork::{autoridade, workspace},
        store::{Device, DeviceSource, Scope, now_ms},
    };
    let (hub, root) = hub_de_teste("open-fixture-text");
    let key = "fixture-open-text";
    hub.store
        .put_device(&Device {
            key: key.into(),
            name: "Fixture".into(),
            platform: "ios".into(),
            source: DeviceSource::Local,
            grant_id: None,
            scopes: vec![Scope::Control],
            lease_until: None,
            created_at: now_ms(),
            last_seen_at: None,
        })
        .unwrap();
    let (_, caller) = autoridade::autenticar(&hub, key).unwrap();
    let Caller::Device { autoridade: Some(original), .. } = caller else { panic!("aparelho autenticado") };
    let proof = original.para_requisicao(hub.workspace.atual(), original.geracao_capturada().unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = dir.join("log");
    let child = tokio::process::Command::new("python3")
        .args(["-I", "-c", FAKE])
        .env("FAKE_MODE", "ok")
        .env("FAKE_LOG", &log)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    let (_cancel_tx, mut cancel) = watch::channel(false);
    let result = drive(
        &mut rpc,
        None,
        ("Fixture instructions", None),
        &BTreeMap::new(),
        "texto que não pode chegar",
        Duration::from_secs(600),
        &mut cancel,
        |_| workspace::bump(&hub, workspace::Motivo::RoleChanged).map(|_| ()),
        || panic!("a mensagem não pode virar sent sem o Codex aceitar o turno"),
        |_| true,
        Some((&hub, &proof)),
        None,
        false,
    )
    .await;
    assert!(rpc.terminate().await);
    let sent: Vec<Value> =
        std::fs::read_to_string(&log).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(result.unwrap_err().is::<autoridade::EpochDaRequisicaoEncerrado>());
    assert!(find(&sent, "thread/start").is_some(), "a thread já existia quando a conferência recusou");
    assert!(find(&sent, "turn/start").is_none(), "o texto nunca chega ao Codex");
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn open_cortada_antes_do_inicio_marca_falha_sem_iniciar_motor() {
    use crate::{
        api::devices::Caller,
        fork::{
            autoridade,
            workspace::{self, Motivo},
        },
        store::{Device, DeviceSource, EntryKind, Lane, Scope, now_ms},
    };
    use serde_json::json;
    use std::sync::Arc;
    let bot = "open-fixture-corte";
    let (hub, root) = hub_de_teste(bot);
    let cfg = hub.store.bot(bot).unwrap().unwrap().config;
    let lane = Lane::main(bot);
    let device = "fixture-open-device";
    hub.store
        .put_device(&Device {
            key: device.into(),
            name: "Fixture".into(),
            platform: "ios".into(),
            source: DeviceSource::Local,
            grant_id: None,
            scopes: vec![Scope::Control],
            lease_until: None,
            created_at: now_ms(),
            last_seen_at: None,
        })
        .unwrap();
    let (_, caller) = autoridade::autenticar(&hub, device).unwrap();
    let Caller::Device { autoridade: Some(original), .. } = caller else { panic!("aparelho autenticado") };
    let authority = original.para_requisicao(hub.workspace.atual(), original.geracao_capturada().unwrap()).unwrap();
    for cut in [true, false] {
        let proof = if cut {
            authority.clone()
        } else {
            original.para_requisicao(hub.workspace.atual(), original.geracao_capturada().unwrap()).unwrap()
        };
        let e =
            hub.store.insert_entry(&lane, EntryKind::User, 0, &json!({"text":"Fixture","status":"sending"})).unwrap();
        let ticket = admit_for_test(&hub, bot, "fixture").unwrap();
        if cut {
            workspace::bump(&hub, Motivo::RoleChanged).unwrap();
        }
        let done = ticket.done.subscribe();
        let (_stop, cancel) = watch::channel(false);
        let started = super::spawn_guarded(&hub, Some(&proof), bot, &cancel, || Ok("spawned"));
        if cut {
            assert!(started.unwrap_err().is::<autoridade::EpochDaRequisicaoEncerrado>());
        } else {
            assert_eq!(started.unwrap(), "spawned");
        }
        if cut {
            super::run(&hub, ticket, &cfg, lane.clone(), e.turn, (e.id.clone(), Some(proof)), "Fixture".into());
            let mut done = done;
            assert!(tokio::time::timeout(Duration::from_secs(5), done.changed()).await.unwrap().is_err());
            assert_eq!(hub.store.entry(&e.id).unwrap().data["status"], "failed");
        } else {
            assert!(proof.com_saida(&hub, None, || ()).is_ok());
            drop(ticket);
        }
    }
    assert_eq!(Arc::strong_count(&hub), 1);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_message_never_accepted_by_codex_leaves_the_queue_with_the_reason() {
    let (hub, dados) = hub_de_teste("bot-da-fila");
    let lane = crate::store::Lane::main("bot-da-fila");
    let e = hub
        .add_entry(&lane, crate::store::EntryKind::User, 1, &serde_json::json!({"text": "oi", "status": "queued"}))
        .unwrap();
    super::mark_unsent(&hub, &e.id, "open_codex_unavailable", "conta-1");
    let mut data = hub.store.entry(&e.id).unwrap().data;
    assert_eq!(data["status"], "failed", "sem aceite do Codex a mensagem não fica na fila");
    assert_eq!(data["reason"]["code"], "open_codex_unavailable");
    assert_eq!(data["reason"]["accountId"], "conta-1");
    super::mark_unsent(&hub, &e.id, "open_chat_cancelled", "conta-1");
    data = hub.store.entry(&e.id).unwrap().data;
    assert_eq!(data["status"], "failed", "uma entrada já marcada não é reescrita");
    let parada = hub
        .add_entry(
            &lane,
            crate::store::EntryKind::User,
            2,
            &serde_json::json!({"text": "oi de novo", "status": "queued"}),
        )
        .unwrap();
    super::mark_unsent(&hub, &parada.id, "open_chat_cancelled", "conta-1");
    data = hub.store.entry(&parada.id).unwrap().data;
    assert_eq!(data["status"], "cancelled", "um turno interrompido marca a mensagem como interrompida");
    let aceita = hub
        .add_entry(&lane, crate::store::EntryKind::User, 3, &serde_json::json!({"text": "aceita", "status": "sent"}))
        .unwrap();
    super::mark_unsent(&hub, &aceita.id, "open_chat_timeout", "conta-1");
    data = hub.store.entry(&aceita.id).unwrap().data;
    assert_eq!(data["status"], "sent", "mensagem aceita segue sent mesmo com falha depois");
    assert!(data.get("reason").is_none(), "sem reason numa mensagem que chegou ao Codex");
    let _ = std::fs::remove_dir_all(&dados);
}

#[tokio::test]
async fn terminating_confirms_the_exit_of_the_whole_process_group() {
    let child = tokio::process::Command::new("sleep")
        .arg("30")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let pid = i32::try_from(child.id().unwrap()).unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    assert!(rpc.terminate().await, "a saída foi confirmada");
    // SAFETY: sinal 0 só consulta se o processo existe.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "o processo não existe mais");
}

/// Lê o pid que o líder escreveu no arquivo, esperando o arquivo existir.
async fn esperar_pid(arquivo: &std::path::Path) -> i32 {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(texto) = std::fs::read_to_string(arquivo)
                && let Ok(pid) = texto.trim().parse::<i32>()
            {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn o_encerramento_mata_o_descendente_que_o_lider_mantem_vivo_no_grupo() {
    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid_arquivo = dir.join("descendente.pid");
    let script = format!("sleep 60 & echo $! > {}; wait", pid_arquivo.to_string_lossy());
    let child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    let pid = esperar_pid(&pid_arquivo).await;
    // SAFETY: sinal 0 só consulta se o processo existe.
    assert_eq!(unsafe { libc::kill(pid, 0) }, 0, "o descendente está vivo antes do encerramento");
    assert!(rpc.terminate().await, "o grupo inteiro saiu dentro do prazo");
    // SAFETY: sinal 0 só consulta se o processo existe.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "o descendente morreu junto com o grupo");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn o_encerramento_mata_o_descendente_que_ficou_no_grupo_sem_o_lider() {
    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid_arquivo = dir.join("descendente.pid");
    let script = format!("sleep 60 & echo $! > {}; exit 0", pid_arquivo.to_string_lossy());
    let child = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    // O líder sai sozinho e é colhido: a partir daqui o id do grupo não pode vir do handle do filho.
    rpc.finish().await.unwrap();
    let pid = esperar_pid(&pid_arquivo).await;
    // SAFETY: sinal 0 só consulta se o processo existe.
    assert_eq!(unsafe { libc::kill(pid, 0) }, 0, "o descendente segue vivo depois de o líder sair sozinho");
    assert!(rpc.terminate().await, "o grupo guardado foi encerrado mesmo com o líder já colhido");
    // SAFETY: sinal 0 só consulta se o processo existe.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "o descendente órfão morreu com o grupo");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn navegador_nao_entra_em_aba_extra_nem_na_conversa_de_coordenacao() {
    let bot = "bot-navegador";
    let (hub, dir) = hub_de_teste(bot);
    let cfg = hub.store.bot(bot).unwrap().unwrap().config;
    let main = crate::store::Lane::main(bot);
    let extra = crate::store::Lane { chat: bot.into(), session: Some("aba-ficticia".into()) };
    assert!(super::browser_allowed(&hub.store, &main, &cfg));
    assert!(!super::browser_allowed(&hub.store, &extra, &cfg));
    hub.store.set_team_settings(&serde_json::json!({"primaryBotId":bot})).unwrap();
    assert!(!super::browser_allowed(&hub.store, &main, &cfg));
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn conversa_antiga_recebe_catalogo_atual_respeitando_pessoa_e_conta() {
    use crate::fork::engine_accounts::{Account, AuthorizedScope, Backend, Billing, LaunchReference, Registry, State};
    use crate::hub::BotStatus;
    use crate::store::{EntryKind, Lane};
    use serde_json::json;

    let bot = "bot-catalogo";
    let (hub, dir) = hub_de_teste(bot);
    let mut cfg = hub.store.bot(bot).unwrap().unwrap().config;
    cfg.backend = "codex".into();
    hub.store.save_bot(&cfg).unwrap();
    let lane = Lane::main(bot);
    let [owner_account, other_account] = ["a", "b"].map(|letra| format!("ac_{}", letra.repeat(64)));
    let mut registry = Registry::load(&hub.store).unwrap();
    registry.accounts.extend([&owner_account, &other_account].map(|id| Account {
        id: id.clone(),
        backend: Backend::Codex,
        billing: Billing::Subscription,
        state: State::Connected,
        launch: LaunchReference::CliProfile { executable: "/fixture/codex".into(), directory: dir.clone() },
        scope: AuthorizedScope::Owner,
        quota_identity: None,
        verified_at: None,
        subscription_proof: None,
        models: Vec::new(),
        hidden_model_ids: Vec::new(),
        managed: None,
    }));
    registry.persist(&hub.store).unwrap();
    let account = owner_account.as_str();

    let add_turn = |text: &str, reply: &str, caller: &str, account: &str| {
        let turn = hub.store.alloc_turn(bot).unwrap();
        let entry = hub
            .add_entry(
                &lane,
                EntryKind::User,
                turn,
                &json!({
                    "text": text, "status": "sent", "contentOrigin": {"ingress": {"caller": caller}}
                }),
            )
            .unwrap();
        if !reply.is_empty() {
            hub.add_entry(&lane, EntryKind::Agent, turn, &json!({"text":reply,"final":true,"author":bot})).unwrap();
        }
        let mut effective = cfg.clone();
        effective.fork_editor.engine_account_id = Some(account.into());
        let mut usage = crate::fork::custo::Pending::begin(&hub.store, &effective, &lane, "thread-antiga", false, None)
            .unwrap()
            .with_turn(Some(turn));
        usage.dispatched(&hub.store).unwrap();
        usage.finish(&hub.store, None).unwrap();
        entry
    };
    add_turn("Anterior ao corte", "Resposta anterior ao corte", "local", account);
    let after_cut = add_turn("Pergunta anterior", "", "local", account);
    crate::chat::memory::save_history_cut_on(&hub.store.db.locked(), &lane, after_cut.seq - 1).unwrap();
    add_turn("Outra conta", "Resposta de outra conta", "local", other_account.as_str());
    add_turn("Autoria desconhecida", "Resposta de autoria desconhecida", "bridge", account);
    let number = hub.store.alloc_turn(bot).unwrap();
    let current = hub
        .add_entry(
            &lane,
            EntryKind::User,
            number,
            &json!({"text":"Pergunta atual","contentOrigin":{"ingress":{"caller":"local"}}}),
        )
        .unwrap();
    let reply_entry = hub
        .add_entry(
            &lane,
            EntryKind::Agent,
            after_cut.turn,
            &json!({"text":"Resposta anterior","final":true,"author":bot}),
        )
        .unwrap();
    let truncada = add_turn(&"x".repeat(9000), "", "local", account);
    hub.set_runtime(bot, |runtime| {
        runtime.status = BotStatus::Working;
        runtime.lane = Some(lane.clone());
        runtime.message = Some(current.id.clone());
    });
    let ticket = admit_for_test(&hub, bot, account).unwrap();
    let tools =
        super::super::open_tools::Turn::capture(&hub, &lane, &current.id, number, ticket_cancel(&ticket)).unwrap();
    let key = thread_key(&lane, account);
    hub.store.kv_set(&format!("{key}.hub-v3"), "thread-legada").unwrap();

    let baseline = tools.offered_catalog();
    let mut advertised = Vec::new();
    let mut scenarios = vec![(account, false, false), ("conta-nova", false, false), (account, true, false)];
    if crate::environment::Environment::is_open() && cfg!(any(target_os = "linux", target_os = "macos")) {
        scenarios.extend([(account, false, true), ("conta-nova", false, true)]);
    }
    for (selected_account, resume, opt_in) in scenarios {
        if opt_in {
            super::super::open_command_settings::update(
                &hub,
                &crate::api::devices::Caller::Local,
                json!({"id":bot,"localCommandsEnabled":true}),
            )
            .unwrap();
        }
        let catalog = Catalog::read(
            &hub.store,
            &thread_key(&lane, selected_account),
            &lane,
            &current.id,
            selected_account,
            tools.offered_catalog(),
        )
        .unwrap();
        let log = dir.join("log-catalogo");
        std::fs::write(&log, "").unwrap();
        let child = tokio::process::Command::new("python3")
            .args(["-I", "-c", FAKE])
            .env("FAKE_MODE", "catalog")
            .env("FAKE_STARTED_THREAD", if opt_in { "thread-2" } else { "thread-1" })
            .env("FAKE_LOG", &log)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
        drive_usage(
            &mut rpc,
            catalog.resume(),
            ("Fixture", None),
            &BTreeMap::new(),
            (Input::Text("Pergunta atual"), &[]),
            Duration::from_secs(15),
            &mut ticket_cancel(&ticket),
            |_| Ok(()),
            || Ok(()),
            |thread| catalog.save(bot, thread),
            |_| true,
            |_, _| {},
            None,
            Some(&tools),
            Some(&catalog),
            !resume,
            &std::sync::Mutex::default(),
        )
        .await
        .unwrap();
        rpc.finish().await.unwrap();
        let calls: Vec<Value> =
            std::fs::read_to_string(&log).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let method = |name| calls.iter().find(|call| call["method"] == name);
        assert_eq!(method("turn/start").unwrap()["params"]["input"][0]["text"], "Pergunta atual");
        if resume {
            assert_eq!(method("thread/resume").unwrap()["params"]["threadId"], "thread-1");
            assert!(method("thread/start").is_none());
            assert!(method("thread/inject_items").is_none());
            continue;
        }
        advertised.push(method("thread/start").unwrap()["params"]["dynamicTools"].clone());
        if selected_account == account {
            assert_eq!(
                method("thread/inject_items").unwrap()["params"]["items"],
                json!([
                    {"type":"message","role":"user","content":[{"type":"input_text","text":"Pergunta anterior"}]},
                    {"type":"message","role":"assistant","content":[{"type":"output_text","text":"Resposta anterior"}]},
                    {"type":"message","role":"user","content":[{"type":"input_text","text":"x".repeat(8192)}]}
                ])
            );
            let delivered = if opt_in { "thread-2" } else { "thread-1" };
            assert_eq!(hub.store.entry(&after_cut.id).unwrap().data["deliveredThread"], delivered);
            assert_eq!(hub.store.entry(&reply_entry.id).unwrap().data["thread"], delivered);
            assert!(hub.store.entry(&truncada.id).unwrap().data["deliveredThread"].is_null(), "truncada não é prova");
        } else {
            assert!(method("thread/inject_items").is_none());
        }
    }
    assert_eq!(advertised[0], baseline);
    assert_eq!(advertised[0], advertised[1]);
    assert!(advertised[0].as_array().unwrap().iter().any(|tool| tool["name"] == "list_connectors"));
    assert!(!advertised[0].as_array().unwrap().iter().any(|tool| tool["name"] == "run_local_command"));
    if advertised.len() == 4 {
        assert_eq!(advertised[2], advertised[3]);
        assert!(advertised[2].as_array().unwrap().iter().any(|tool| tool["name"] == "run_local_command"));
    }
    let latest = Catalog::read(&hub.store, &key, &lane, &current.id, account, tools.offered_catalog()).unwrap();
    let stored = hub.store.kv_read(latest.key()).unwrap().unwrap();
    assert!(latest.resume().is_some());
    assert!(!stored.contains("Pergunta anterior"));
    crate::chat::memory::save_history_cut_on(&hub.store.db.locked(), &lane, i64::MAX - 1).unwrap();
    assert!(latest.guard(|| panic!("corte vencido não pode enviar histórico")).is_err());
    let after = Catalog::read(&hub.store, &key, &lane, &current.id, account, tools.offered_catalog()).unwrap();
    assert_eq!(after.resume(), None);
    assert_eq!(after.history().unwrap(), [] as [(Option<String>, Value); 0]);
    assert_eq!(hub.store.entry(&current.id).unwrap().session_id, bot);
    drop(ticket);
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rotina_nao_retoma_o_historico_local_com_ou_sem_catalogo() {
    let (hub, dir) = hub_de_teste("bot-navegador");
    let key = thread_key(&crate::store::Lane::main("bot-navegador"), "conta");
    let routine_key = routine_thread_key("bot-navegador", "conta");
    hub.store.kv_set(&key, "historico-local").unwrap();
    hub.store.kv_set(&format!("{key}.hub-v2"), "historico-com-catalogo").unwrap();
    assert!(hub.store.kv_read(&routine_key).unwrap().is_none());
    hub.store.kv_set(&routine_key, "historico-da-rotina").unwrap();
    assert_eq!(hub.store.kv_read(&key).unwrap().as_deref(), Some("historico-local"));
    assert_eq!(hub.store.kv_read(&routine_key).unwrap().as_deref(), Some("historico-da-rotina"));
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Hub real para os testes da reserva e do limite de resposta, no padrão dos testes de abertura da Open.
fn hub_de_teste(bot: &str) -> (std::sync::Arc<crate::hub::Hub>, std::path::PathBuf) {
    use std::os::unix::fs::DirBuilderExt;
    let dados = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::DirBuilder::new().mode(0o700).create(&dados).unwrap();
    let store = crate::store::Store::open(&dados.join("hub.db")).unwrap();
    let cfg: crate::store::BotConfig =
        serde_json::from_value(serde_json::json!({"id": bot, "name": "b", "backend": "claude", "cwd": "/tmp"}))
            .unwrap();
    store.save_bot(&cfg).unwrap();
    let identidade = crate::remote::identity::Identity::load_or_create(&dados).unwrap();
    let hub = crate::hub::Hub::new(store, "fixture".into(), identidade, "fixture".into(), 0);
    (hub, dados)
}

#[tokio::test]
async fn ferramentas_da_open_so_rodam_no_turno_local_e_na_thread_certa() {
    use crate::hub::BotStatus;
    use crate::store::{EntryKind, Lane};
    use serde_json::json;

    for (mode, ingress) in
        [("hub-local", "local"), ("hub-device", "device"), ("hub-forged", "local"), ("hub-shell", "local")]
    {
        let bot = "bot-de-consulta";
        let (hub, dir) = hub_de_teste(bot);
        crate::market::turn_on_installed_once(&hub.store).unwrap();
        let other = serde_json::from_value(json!({"id":"bot-outro","name":"Outro","cwd":"/fora-da-conversa"})).unwrap();
        hub.store.save_bot(&other).unwrap();
        let lane = Lane { chat: bot.into(), session: None };
        let number = hub.store.alloc_turn(bot).unwrap();
        let entry = hub
            .add_entry(
                &lane,
                EntryKind::User,
                number,
                &json!({
                    "text":"Consultar", "contentOrigin":{"ingress":{"caller":ingress}}
                }),
            )
            .unwrap();
        hub.set_runtime(bot, |r| {
            r.status = BotStatus::Working;
            r.lane = Some(lane.clone());
            r.message = Some(entry.id.clone());
        });
        let ticket = admit_for_test(&hub, bot, "fixture").unwrap();
        let mut cancel = ticket_cancel(&ticket);
        let auth = super::super::open_tools::Turn::capture(&hub, &lane, &entry.id, number, cancel.clone());
        assert_eq!(auth.is_some(), ingress == "local");
        let log = dir.join("log");
        let child = tokio::process::Command::new("python3")
            .args(["-I", "-c", FAKE])
            .env("FAKE_MODE", mode)
            .env("FAKE_LOG", &log)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
        let result = drive(
            &mut rpc,
            None,
            ("Fixture", None),
            &BTreeMap::new(),
            "Consultar",
            Duration::from_secs(15),
            &mut cancel,
            |_| Ok(()),
            || {},
            |_| true,
            None,
            auth.as_ref(),
            false,
        )
        .await;
        let _ = rpc.finish().await;
        let log = std::fs::read_to_string(log).unwrap();
        let messages: Vec<Value> = log.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        let session = &messages.iter().find(|m| m["method"] == "thread/start").unwrap()["params"];
        assert_eq!(session.get("dynamicTools").is_some(), ingress == "local");
        let replies: Vec<_> = messages.iter().filter(|m| m.get("method").is_none() && m.get("id").is_some()).collect();
        if mode == "hub-local" {
            assert!(result.is_ok());
            assert_eq!(replies.len(), 6);
            assert!(replies[..5].iter().all(|r| r["result"]["success"] == true));
            assert_eq!(replies[5]["result"]["success"], crate::environment::Environment::is_open());
            let skills: Value =
                serde_json::from_str(replies[2]["result"]["contentItems"][0]["text"].as_str().unwrap()).unwrap();
            let installed = skills["items"].as_array().unwrap();
            assert_eq!(installed.len(), 1);
            assert_eq!(installed[0]["id"], "find-skills");
            assert_eq!(installed[0]["enabled"], false);
            let bots: Value =
                serde_json::from_str(replies[0]["result"]["contentItems"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(bots["bots"][0]["id"], "bot-outro");
            assert!(bots["bots"][0].get("cwd").is_none());
        } else {
            assert_eq!(result.unwrap_err().to_string(), "open_chat_tool_refused", "{mode}");
            assert_eq!(replies.len(), 1);
            assert_eq!(replies[0]["error"]["code"], -32601);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[tokio::test]
async fn duas_sessoes_locais_separam_titulo_historico_e_thread_do_motor() {
    use crate::{
        api::{self, devices::Caller},
        fork::{
            engine_accounts::{Account, AuthorizedScope, Backend, Billing, LaunchReference, Registry, State, managed},
            sessoes::api as sessions,
        },
        store::{EntryKind, Lane, Scope, SpaceEntryAudience},
    };
    use serde_json::json;
    if !crate::environment::Environment::is_open() {
        return;
    }
    let bot = "open-sessoes-fixture";
    let (hub, dir) = hub_de_teste(bot);
    let account = format!("ac_{}", "a".repeat(64));
    let mut registry = Registry::load(&hub.store).unwrap();
    registry.accounts.push(Account {
        id: account.clone(),
        backend: Backend::Codex,
        billing: Billing::Subscription,
        state: State::Connected,
        launch: LaunchReference::CliProfile { executable: "/fixture/codex".into(), directory: dir.clone() },
        scope: AuthorizedScope::Owner,
        quota_identity: None,
        verified_at: None,
        subscription_proof: None,
        models: Vec::new(),
        hidden_model_ids: Vec::new(),
        managed: Some(managed::Metadata {
            label: "Codex".into(),
            revision: 1,
            generation: 0,
            enabled: true,
            paused: false,
            request_id: "teste".into(),
            principal: None,
            profile: None,
            setup_request: None,
            catalog: None,
        }),
    });
    registry.persist(&hub.store).unwrap();
    let main_entry = hub.add_entry(&Lane::main(bot), EntryKind::User, 1, &json!({"text":"Principal"})).unwrap();
    let mut ids = Vec::new();
    for (message, engine_thread) in [("Planejar viagem", "thread-viagem"), ("Revisar texto", "thread-revisao")] {
        let created = api::dispatch(&hub, &Caller::Local, "sessionCreate", json!({"botId":bot})).await.unwrap();
        assert_eq!(created["session"]["engine"]["accountId"], account);
        let id = created["session"]["id"].as_str().unwrap().to_owned();
        let lane = sessions::send_lane(&hub.store.db.locked(), bot, &json!({"sessionId":id})).unwrap();
        let turn_no = hub.store.alloc_turn(bot).unwrap();
        let entry = hub
            .add_entry(
                &lane,
                EntryKind::User,
                turn_no,
                &json!({
                    "text":message, "status":"sent", "contentOrigin":{"ingress":{"caller":"local"}}
                }),
            )
            .unwrap();
        sessions::title_first_message(&hub, &lane, message);
        let ticket = admit_for_test(&hub, bot, &account).unwrap();
        hub.set_runtime(bot, |rt| {
            rt.status = crate::hub::BotStatus::Working;
            rt.message = Some(entry.id.clone());
            rt.lane = Some(lane.clone());
        });
        assert!(super::super::open_tools::Turn::capture(&hub, &lane, &entry.id, turn_no, ticket.cancel()).is_none());
        ticket.release(&hub);
        hub.store.kv_set_if_bot(bot, &thread_key(&lane, &account), engine_thread).unwrap();
        ids.push((id, message, engine_thread));
    }
    assert!(hub.store.kv_read(&thread_key(&Lane::main(bot), &account)).unwrap().is_none());
    let list = api::dispatch(&hub, &Caller::Local, "sessions", json!({"botId":bot})).await.unwrap();
    let device = Caller::Device { key: "aparelho-ficticio".into(), scopes: vec![Scope::Control], autoridade: None };
    for (id, message, engine_thread) in ids {
        assert!(list["sessions"].as_array().unwrap().iter().any(|s| s["id"] == id && s["title"] == message));
        let body = json!({"botId":bot,"sessionId":id});
        let history = api::dispatch(&hub, &Caller::Local, "history", body.clone()).await.unwrap();
        let texts: Vec<_> = history["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "user")
            .filter_map(|e| e["data"]["text"].as_str())
            .collect();
        assert_eq!(texts, [message]);
        assert!(api::dispatch(&hub, &device, "history", body).await.is_err());
        let lane = Lane { chat: bot.into(), session: Some(id) };
        let saved = hub.store.kv_read(&thread_key(&lane, &account)).unwrap();
        let (resumed, _, wire) = turn("resume", saved.as_deref()).await;
        assert_eq!(resumed.unwrap(), engine_thread);
        assert!(
            wire.iter()
                .any(|request| request["method"] == "thread/resume" && request["params"]["threadId"] == engine_thread)
        );
    }
    let main = api::dispatch(&hub, &Caller::Local, "history", json!({"botId":bot})).await.unwrap();
    let main_ids = main["entries"].as_array().unwrap().iter().map(|e| &e["id"]).collect::<Vec<_>>();
    assert_eq!(main_ids, [&json!(main_entry.id)]);
    let space = crate::fork::spaces::PERSONAL;
    let for_owner = hub.store.entries_since_in_space(space, 0, 1, SpaceEntryAudience::Local).unwrap();
    assert_eq!(for_owner.len(), 1);
    assert_ne!(for_owner[0].session_id, bot);
    let private_entry = hub.add_entry(&Lane::main(bot), EntryKind::Notice, 1, &json!({"text":"Aviso do Hub"})).unwrap();
    for (audience, expected) in
        [(SpaceEntryAudience::Device, &private_entry.id), (SpaceEntryAudience::Web, &main_entry.id)]
    {
        let entries = hub.store.entries_since_in_space(space, 0, 1, audience).unwrap();
        assert_eq!(entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), [expected.as_str()]);
    }
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn escolha_de_destino_nao_aprova_trabalho() {
    use crate::{
        api::{self, devices::Caller},
        store::{Lane, Scope},
    };
    use serde_json::json;
    if !crate::environment::Environment::is_open() {
        return;
    }
    let bot = "open-destino-fixture";
    let (hub, dir) = hub_de_teste(bot);
    let lane = Lane::main(bot);
    let device = Caller::Device { key: "aparelho-ficticio".into(), scopes: vec![Scope::Control], autoridade: None };
    for personal in [true, false] {
        let mut events = hub.events.subscribe();
        let (outcome, ()) = tokio::join!(
            super::super::open_tool_actions::offer_separate_conversation(&hub, &lane, 1, personal),
            async {
                let event = tokio::time::timeout(Duration::from_secs(3), events.recv()).await.unwrap().unwrap();
                let card = hub.store.entry(event["entry"]["id"].as_str().unwrap()).unwrap();
                let mut body =
                    json!({"botId":bot,"entryId":card.id,"entryRev":card.rev,"optionId":"allow","source":"app"});
                assert!(api::dispatch(&hub, &Caller::Local, "respondPermission", body.clone()).await.is_err());
                body["optionId"] = "conversation".into();
                assert!(api::dispatch(&hub, &device, "respondPermission", body.clone()).await.is_err());
                if !personal {
                    assert!(api::dispatch(&hub, &Caller::Local, "respondPermission", body.clone()).await.is_err());
                    body["optionId"] = "bot".into();
                }
                api::dispatch(&hub, &Caller::Local, "respondPermission", body).await.unwrap();
                let answered = hub.store.entry(&card.id).unwrap();
                assert_eq!(answered.data["toolKind"], "open_work_route");
                assert!(answered.data["options"].as_array().unwrap().iter().all(|o| o["kind"] == "choice"));
            }
        );
        assert_eq!(outcome.unwrap(), personal);
        assert_eq!(hub.runtime(bot).status, crate::hub::BotStatus::Idle);
    }
    drop(hub);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn desligar_comandos_aceita_apenas_a_conclusao_da_chamada_admitida() {
    use crate::{
        api::devices::Caller,
        hub::BotStatus,
        store::{EntryKind, Lane},
    };
    use serde_json::json;

    if !crate::environment::Environment::is_open() {
        return;
    }
    for mode in ["hub-command-completed", "hub-command-forged-completion"] {
        let (hub, dir) = hub_de_teste(mode);
        let mut cfg = hub.store.bot(mode).unwrap().unwrap().config;
        cfg.backend = "codex".into();
        hub.store.save_bot(&cfg).unwrap();
        let lane = Lane::main(mode);
        let number = hub.store.alloc_turn(mode).unwrap();
        let msg = hub
            .add_entry(
                &lane,
                EntryKind::User,
                number,
                &json!({"text":"Teste","contentOrigin":{"ingress":{"caller":"local"}}}),
            )
            .unwrap();
        hub.set_runtime(mode, |r| {
            r.status = BotStatus::Working;
            r.lane = Some(lane.clone());
            r.message = Some(msg.id.clone());
        });
        let ticket = admit_for_test(&hub, mode, "fixture").unwrap();
        let mut cancel = ticket_cancel(&ticket);
        let auth = super::super::open_tools::Turn::capture(&hub, &lane, &msg.id, number, cancel.clone()).unwrap();
        let enable = |enabled| {
            crate::api::dispatch(&hub, &Caller::Local, "updateBot", json!({"id":mode,"localCommandsEnabled":enabled}))
        };
        enable(true).await.unwrap();
        let child = tokio::process::Command::new("python3")
            .args(["-I", "-c", FAKE])
            .env("FAKE_MODE", mode)
            .env("FAKE_LOG", dir.join("log"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
        let no_options = BTreeMap::new();
        let (result, ()) = tokio::join!(
            drive(
                &mut rpc,
                None,
                ("Fixture", None),
                &no_options,
                "Teste",
                Duration::from_secs(15),
                &mut cancel,
                |_| Ok(()),
                || {},
                |_| true,
                None,
                Some(&auth),
                false
            ),
            async {
                esperar_pid(&dir.join("log.received")).await;
                enable(false).await.unwrap();
                std::fs::write(dir.join("log.disabled"), b"").unwrap();
            }
        );
        if mode == "hub-command-completed" {
            assert!(result.is_ok(), "{result:?}");
        } else {
            assert_eq!(result.unwrap_err().to_string(), "open_chat_tool_refused");
        }
        let _ = rpc.finish().await;
        drop(ticket);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[tokio::test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn comando_local_so_inicia_com_cartao_exato_e_turno_vivo() {
    use crate::{
        LockExt,
        api::devices::Caller,
        hub::BotStatus,
        store::{EntryKind, Lane},
    };
    use serde_json::json;

    if !crate::environment::Environment::is_open() {
        return;
    }
    'scenarios: for scenario in [
        "disabled",
        "coordination",
        "allow",
        "shell",
        "deny",
        "cancel",
        "policy",
        "revoke_card",
        "revoke_spawn",
        "revoke_after_spawn",
    ] {
        let bot = format!("bot-comando-{scenario}");
        let (hub, dir) = hub_de_teste(&bot);
        let mut config = hub.store.bot(&bot).unwrap().unwrap().config;
        config.backend = "codex".into();
        hub.store.save_bot(&config).unwrap();
        let cwd = dir.canonicalize().unwrap();
        let effect = cwd.join("feito");
        let lane = Lane::main(&bot);
        let number = hub.store.alloc_turn(&bot).unwrap();
        let entry = hub
            .add_entry(
                &lane,
                EntryKind::User,
                number,
                &json!({
                    "text":"Criar arquivo vazio", "contentOrigin":{"ingress":{"caller":"local"}}
                }),
            )
            .unwrap();
        hub.set_runtime(&bot, |r| {
            r.status = BotStatus::Working;
            r.lane = Some(lane.clone());
            r.message = Some(entry.id.clone());
        });
        let ticket = admit_for_test(&hub, &bot, "fixture").unwrap();
        let turn =
            super::super::open_tools::Turn::capture(&hub, &lane, &entry.id, number, ticket_cancel(&ticket)).unwrap();
        let set_enabled = async |enabled| {
            crate::api::dispatch(&hub, &Caller::Local, "updateBot", json!({"id":bot,"localCommandsEnabled":enabled}))
                .await
                .unwrap()
        };
        let enabled = scenario != "disabled";
        assert!(!turn.allows("run_local_command"));
        if enabled {
            assert_eq!(set_enabled(true).await["bot"]["localCommandsEnabled"], true);
        }
        let coordination = scenario == "coordination";
        if coordination {
            hub.store.set_team_settings(&json!({"primaryBotId":bot})).unwrap();
            assert!(turn.is_coordination());
        }
        let mut events = hub.events.subscribe();
        let shell = std::fs::canonicalize("/bin/sh").unwrap();
        let argv = match scenario {
            "shell" => vec![shell.to_str().unwrap(), "-c", "printf 'texto do processo'; : > feito"],
            "revoke_after_spawn" => {
                vec![shell.to_str().unwrap(), "-c", "echo $$ > feito; while [ ! -f concluir ]; do sleep 0.01; done"]
            }
            _ => vec!["/usr/bin/touch", "feito"],
        };
        let payload = json!({"argv":argv,"cwd":cwd});
        let mut call = Box::pin(turn.call("run_local_command", &payload));
        let catalog = turn.offered_catalog();
        assert_eq!(
            catalog.as_array().unwrap().iter().any(|tool| tool["name"] == "run_local_command"),
            enabled && !coordination
        );
        assert_eq!(turn.allows("run_local_command"), enabled && !coordination);
        if !enabled || coordination {
            let expected =
                if coordination { "open_tools_use_separate_conversation" } else { "open_tools_command_disabled" };
            assert_eq!(call.await.unwrap_err().to_string(), expected);
            assert!(!effect.exists());
            assert!(matches!(events.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));
            drop(ticket);
            std::fs::remove_dir_all(dir).unwrap();
            continue;
        }
        for consent in [true, false] {
            let card = tokio::select! {
                result = &mut call => panic!("comando terminou sem cartão: {result:?}"),
                card = tokio::time::timeout(Duration::from_secs(5), async {
                    loop {
                        let event = events.recv().await.unwrap();
                        if event["entry"]["kind"] == "permission" && event["entry"]["data"]["status"] == "pending"
                            && let Some(id) = event["entry"]["id"].as_str()
                        {
                            break hub.store.entry(id).unwrap();
                        }
                    }
                }) => card.unwrap(),
            };
            assert!(!effect.exists());
            assert_eq!(card.data["toolKind"], "open_local_command");
            assert!(card.data["detail"].as_str().unwrap().contains(if consent { "sem isolamento" } else { argv[0] }));
            let kind = if !consent && scenario == "deny" { "reject_once" } else { "allow_once" };
            let options = card.data["options"].as_array().unwrap();
            assert_eq!(options.len(), 2);
            assert!(options.iter().all(|o| matches!(o["kind"].as_str(), Some("allow_once" | "reject_once"))));
            let option = options.iter().find(|o| o["kind"] == kind).unwrap()["optionId"].as_str().unwrap();
            let body = json!({"source":"app","botId":bot,"entryId":card.id,"entryRev":card.rev,"optionId":option});
            if !consent && scenario == "revoke_card" {
                assert_eq!(set_enabled(false).await["bot"]["localCommandsEnabled"], false);
                assert_eq!(set_enabled(true).await["bot"]["localCommandsEnabled"], true);
                let answer = crate::api::dispatch(&hub, &Caller::Local, "respondPermission", body).await;
                assert!(format!("{answer:?}").contains("open_tools_command_disabled"));
                drop(call);
                assert!(!effect.exists());
                drop(ticket);
                std::fs::remove_dir_all(dir).unwrap();
                continue 'scenarios;
            }
            let mut stale = body.clone();
            stale["entryRev"] = (card.rev + 1).into();
            assert!(crate::api::dispatch(&hub, &Caller::Local, "respondPermission", stale).await.is_err());
            let mut missing_source = body.clone();
            missing_source.as_object_mut().unwrap().remove("source");
            assert!(crate::api::dispatch(&hub, &Caller::Local, "respondPermission", missing_source).await.is_err());
            crate::api::dispatch(&hub, &Caller::Local, "respondPermission", body.clone()).await.unwrap();
            assert!(crate::api::dispatch(&hub, &Caller::Local, "respondPermission", body).await.is_err());
            assert!(!effect.exists());
        }
        if scenario == "cancel" {
            super::cancel_turn(&bot);
        }
        if scenario == "policy" {
            hub.store.db.locked().execute("UPDATE donna_policy_meta SET revision=revision+1 WHERE id=1", []).unwrap();
        }
        if scenario == "revoke_spawn" {
            assert_eq!(set_enabled(false).await["bot"]["localCommandsEnabled"], false);
            assert_eq!(set_enabled(true).await["bot"]["localCommandsEnabled"], true);
        }
        if scenario == "revoke_after_spawn" {
            tokio::select! {
                result = &mut call => panic!("comando terminou antes da perda de autoridade: {result:?}"),
                _ = esperar_pid(&effect) => {}
            }
            hub.set_runtime(&bot, |r| r.lane = None);
            std::fs::write(cwd.join("concluir"), b"").unwrap();
        }
        let result = call.await;
        let allowed = matches!(scenario, "allow" | "shell");
        if allowed {
            assert_eq!(result.unwrap(), json!({"status":"exited","exitCode":0}));
        } else if scenario == "revoke_after_spawn" {
            assert_eq!(result.unwrap(), json!({"status":"unknown"}));
        } else {
            assert!(result.is_err(), "{scenario}");
        }
        assert_eq!(effect.exists(), allowed || scenario == "revoke_after_spawn", "{scenario}");
        drop(ticket);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[tokio::test]
#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn ajuste_de_comandos_e_local_por_bot_e_persiste() {
    use crate::{
        LockExt,
        api::devices::Caller,
        store::{Scope, Store},
    };
    use serde_json::json;
    if !crate::environment::Environment::is_open() {
        return;
    }
    let (hub, dir) = hub_de_teste("fixture-comandos");
    let mut cfg = hub.store.bot("fixture-comandos").unwrap().unwrap().config;
    cfg.backend = "codex".into();
    hub.store.save_bot(&cfg).unwrap();
    cfg.id = "outro-bot".into();
    hub.store.save_bot(&cfg).unwrap();
    let patch = json!({"id":"fixture-comandos","localCommandsEnabled":true});
    let remote = Caller::Device { key: "fixture".into(), scopes: vec![Scope::Control], autoridade: None };
    let mut invalid = patch.clone();
    invalid["localCommandsEnabled"] = json!("true");
    let mut combined = patch.clone();
    combined["name"] = json!("Outro nome");
    assert!(crate::api::dispatch(&hub, &remote, "updateBot", patch.clone()).await.is_err());
    assert!(crate::api::dispatch(&hub, &Caller::Local, "updateBot", invalid).await.is_err());
    assert!(crate::api::dispatch(&hub, &Caller::Local, "updateBot", combined).await.is_err());
    assert_eq!(hub.bot_value_for_test("fixture-comandos")["localCommandsEnabled"], false);
    crate::api::dispatch(&hub, &Caller::Local, "updateBot", patch).await.unwrap();
    assert_eq!(hub.bot_value_for_test("outro-bot")["localCommandsEnabled"], false);
    drop(hub);
    let store = Store::open(&dir.join("hub.db")).unwrap();
    assert!(super::super::open_command_settings::revision(&store.db.locked(), "fixture-comandos").unwrap().is_some());
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn o_encerramento_do_hub_espera_a_reserva_viva_em_vez_de_retornar_antes() {
    let (hub, dados) = hub_de_teste("bot-do-encerramento");
    let (cancel, _cancel_rx) = watch::channel(false);
    let (done_tx, done_rx) = watch::channel(());
    RUNNING.locked().get_or_insert_with(Default::default).insert(
        "bot-do-encerramento".into(),
        Running {
            hub: std::sync::Arc::downgrade(&hub),
            account: "conta-do-encerramento".into(),
            cancel,
            done: done_rx,
            nonce: uuid::Uuid::new_v4(),
            lane: None,
        },
    );
    // A reserva fictícia só cai depois de ~300 ms; o encerramento precisa esperar ela cair.
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        drop(done_tx);
    });
    let comeco = std::time::Instant::now();
    shutdown(&hub).await;
    assert!(
        comeco.elapsed() >= Duration::from_millis(250),
        "o encerramento esperou a reserva cair, não retornou antes"
    );
    RUNNING.locked().as_mut().unwrap().remove("bot-do-encerramento");
    CLOSING.locked().retain(|h| h.strong_count() > 0 && !h.ptr_eq(&std::sync::Arc::downgrade(&hub)));
    let _ = std::fs::remove_dir_all(&dados);
}

#[test]
fn um_delta_alem_do_limite_e_recusado_sem_crescer_o_acumulado() {
    let (hub, dados) = hub_de_teste("bot-do-limite");
    let lane = crate::store::Lane::main("chat-do-limite");
    // O delta que enche exatamente o limite entra...
    let mut resposta = Stream::new(&hub, &lane, 1, "bot-do-limite");
    assert!(resposta.push(&"y".repeat(MAX_REPLY)));
    assert_eq!(resposta.text.len(), MAX_REPLY);
    // ...e o byte seguinte devolve falso sem crescer o acumulado.
    assert!(!resposta.push("z"));
    assert_eq!(resposta.text.len(), MAX_REPLY);
    // Um delta único maior que o limite devolve falso sem anexar nada.
    let mut outra = Stream::new(&hub, &lane, 2, "bot-do-limite");
    assert!(!outra.push(&"y".repeat(MAX_REPLY + 1)));
    assert_eq!(outra.text.len(), 0, "nada foi anexado além do limite");
    let _ = std::fs::remove_dir_all(&dados);
}

#[tokio::test]
async fn o_teto_salvo_barra_o_chat_local_antes_de_abrir_o_codex() {
    use crate::store::{EntryKind, Lane};
    use serde_json::json;
    let bot = "open-fixture-teto";
    let (hub, root) = hub_de_teste(bot);
    let cfg = hub.store.bot(bot).unwrap().unwrap().config;
    let lane = Lane::main(bot);
    hub.store
        .kv_set(
            "donna.spend-ceiling.v1",
            &json!({"enabled": true, "tokens": 100, "applyToConversations": true}).to_string(),
        )
        .unwrap();
    hub.store
        .db
        .locked()
        .execute(
            "INSERT INTO donna_turn_usage(id,bot_id,chat_id,session_id,at,input_tokens,output_tokens,source)
             VALUES('u1',?1,?1,'s',?2,200,0,'motor')",
            rusqlite::params![bot, crate::fork::custo::month(None).unwrap().1 + 1],
        )
        .unwrap();
    assert!(crate::fork::teto::conversation_gate(&hub).is_err());
    let e = hub.store.insert_entry(&lane, EntryKind::User, 0, &json!({"text":"Fixture","status":"queued"})).unwrap();
    let ticket = admit_for_test(&hub, bot, "fixture").unwrap();
    let mut done = ticket.done.subscribe();
    super::run(&hub, ticket, &cfg, lane.clone(), e.turn, (e.id.clone(), None), "Fixture".into());
    assert!(tokio::time::timeout(Duration::from_secs(5), done.changed()).await.unwrap().is_err());
    let data = hub.store.entry(&e.id).unwrap().data;
    assert_eq!(data["status"], "failed");
    assert_eq!(data["reason"]["code"], "open_chat_ceiling");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn o_teto_so_vale_para_a_conversa_com_aplicar_as_conversas_ligado() {
    use serde_json::json;
    let (hub, root) = hub_de_teste("open-fixture-teto-livre");
    hub.store
        .kv_set(
            "donna.spend-ceiling.v1",
            &json!({"enabled": true, "tokens": 100, "applyToConversations": false}).to_string(),
        )
        .unwrap();
    hub.store
        .db
        .locked()
        .execute(
            "INSERT INTO donna_turn_usage(id,bot_id,chat_id,session_id,at,input_tokens,output_tokens,source)
             VALUES('u1','b','b','s',?1,200,0,'motor')",
            rusqlite::params![crate::fork::custo::month(None).unwrap().1 + 1],
        )
        .unwrap();
    assert!(crate::fork::teto::conversation_gate(&hub).is_ok());
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn o_uso_de_um_turno_interrompido_fica_como_piso_e_barra_o_proximo_ate_haver_total() {
    use crate::store::Lane;
    use serde_json::json;
    let bot = "open-fixture-parcial";
    let (hub, root) = hub_de_teste(bot);
    let mut cfg = hub.store.bot(bot).unwrap().unwrap().config;
    cfg.model = Some("gpt-5.4".into());
    let lane = Lane::main(bot);
    hub.store
        .kv_set(
            "donna.spend-ceiling.v1",
            &json!({"enabled": true, "tokens": 100_000, "applyToConversations": true}).to_string(),
        )
        .unwrap();
    hub.store
        .db
        .locked()
        .execute(
            "INSERT INTO donna_turn_usage(id,bot_id,chat_id,session_id,at,input_tokens,output_tokens,source)
             VALUES('u1',?1,?1,'s',?2,90,0,'motor')",
            rusqlite::params![bot, crate::fork::custo::month(None).unwrap().1 + 1],
        )
        .unwrap();
    assert!(crate::fork::teto::conversation_gate(&hub).is_ok());

    let dir = std::env::temp_dir().join(format!("open-chat-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let child = tokio::process::Command::new("python3")
        .args(["-I", "-c", FAKE])
        .env("FAKE_MODE", "usage-then-tool")
        .env("FAKE_LOG", dir.join("log"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut rpc = Rpc::from_child(crate::fork::motor_exec::fixture(child)).unwrap();
    let (_cancel_tx, mut cancel) = watch::channel(false);
    let parcial = std::sync::Mutex::<super::Parcial>::default();
    let mut cursor = None;
    let key = format!("{}.usage", thread_key(&lane, "fixture"));
    let result = drive_usage(
        &mut rpc,
        None,
        ("Fixture instructions", None),
        &BTreeMap::new(),
        (Input::Text("Oi"), &[]),
        Duration::from_secs(600),
        &mut cancel,
        |id| {
            cursor = Some(super::uso::Cursor::iniciar(&hub.store, bot, &key, id, true)?);
            let mut efetivo = cfg.clone();
            efetivo.fork_editor.engine_account_id = Some("fixture".into());
            let linha =
                crate::fork::custo::Pending::begin(&hub.store, &efetivo, &lane, id, false, None)?.with_turn(Some(1));
            parcial.lock().unwrap().linha = Some(linha);
            Ok(())
        },
        || {
            let mut parcial = parcial.lock().unwrap();
            let linha = parcial.linha.as_mut().unwrap();
            linha.open(&hub.store)?;
            linha.dispatched(&hub.store)
        },
        |_| Ok(()),
        |_| true,
        |_, _| {},
        None,
        None,
        None,
        false,
        &parcial,
    )
    .await;
    assert!(result.unwrap_err().to_string().starts_with("open_chat_tool_refused"));
    super::gravar_parcial(&hub, bot, cursor.unwrap(), &parcial);
    let (entrada, saida, origem): (Option<i64>, Option<i64>, String) = hub
        .store
        .db
        .locked()
        .query_row("SELECT input_tokens,output_tokens,source FROM donna_turn_usage WHERE id!='u1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!((entrada, saida, origem.as_str()), (Some(95), Some(10), "parcial"));
    assert!(crate::fork::teto::conversation_gate(&hub).is_err(), "o total do turno interrompido segue não conferido");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn o_teto_atingido_barra_rotina_e_delegacao_mesmo_sem_aplicar_as_conversas() {
    use crate::store::Lane;
    use serde_json::json;
    let bot = "open-fixture-teto-autonomo";
    let (hub, root) = hub_de_teste(bot);
    let cfg = hub.store.bot(bot).unwrap().unwrap().config;
    hub.store
        .kv_set(
            "donna.spend-ceiling.v1",
            &json!({"enabled": true, "tokens": 100, "applyToConversations": false}).to_string(),
        )
        .unwrap();
    hub.store
        .db
        .locked()
        .execute(
            "INSERT INTO donna_turn_usage(id,bot_id,chat_id,session_id,at,input_tokens,output_tokens,source)
             VALUES('u1',?1,?1,'s',?2,200,0,'motor')",
            rusqlite::params![bot, crate::fork::custo::month(None).unwrap().1 + 1],
        )
        .unwrap();
    assert!(crate::fork::teto::open_gate(&hub, "human").is_ok());
    for origin in ["routine", "ask"] {
        let error = crate::fork::teto::open_gate(&hub, origin).unwrap_err();
        assert_eq!(error.to_string(), "open_chat_ceiling");
    }
    let ticket = admit_for_test(&hub, bot, "fixture").unwrap();
    let error = super::routine_turn(&hub, ticket, &cfg, Lane::main(bot), "Fixture".into(), Duration::from_secs(5))
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "open_chat_ceiling");
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
fn teto_de_tokens(hub: &crate::hub::Hub) {
    hub.store
        .kv_set(
            "donna.spend-ceiling.v1",
            &serde_json::json!({"enabled": true, "tokens": 100, "applyToConversations": true}).to_string(),
        )
        .unwrap();
}

#[cfg(unix)]
fn linha_do_turno(hub: &crate::hub::Hub, bot: &str, enviar: bool) -> std::sync::Mutex<super::Parcial> {
    let cfg = hub.store.bot(bot).unwrap().unwrap().config;
    let linha = crate::fork::custo::Pending::begin(&hub.store, &cfg, &crate::store::Lane::main(bot), "t", false, None)
        .unwrap()
        .with_turn(Some(1));
    let mut parcial = super::Parcial { linha: Some(linha), ..Default::default() };
    if enviar {
        let linha = parcial.linha.as_mut().unwrap();
        linha.open(&hub.store).unwrap();
        linha.dispatched(&hub.store).unwrap();
    }
    std::sync::Mutex::new(parcial)
}

#[cfg(unix)]
fn linhas_de_uso(hub: &crate::hub::Hub) -> i64 {
    hub.store.db.locked().query_row("SELECT COUNT(*) FROM donna_turn_usage", [], |r| r.get(0)).unwrap()
}

#[test]
fn a_delegacao_ignora_so_a_linha_aberta_do_turno_pai() {
    let bot = "open-fixture-delegacao-pai";
    let (hub, root) = hub_de_teste(bot);
    hub.store
        .kv_set(
            "donna.spend-ceiling.v1",
            &serde_json::json!({"enabled": true, "tokens": 100_000, "applyToConversations": false}).to_string(),
        )
        .unwrap();
    let abrir = |id: &str| {
        hub.store
            .db
            .locked()
            .execute(
                "INSERT INTO donna_turn_usage(id,bot_id,chat_id,session_id,at,source,turn)
                 VALUES(?1,?2,?2,'s',?3,'sem preço',1)",
                rusqlite::params![id, bot, crate::fork::custo::month(None).unwrap().1 + 1],
            )
            .unwrap();
    };
    abrir("pai");
    assert_eq!(crate::fork::teto::open_gate(&hub, "ask").unwrap_err().to_string(), "open_chat_ceiling");
    assert!(crate::fork::teto::open_gate_exceto(&hub, "ask", Some("pai")).is_ok());
    abrir("outra");
    assert_eq!(
        crate::fork::teto::open_gate_exceto(&hub, "ask", Some("pai")).unwrap_err().to_string(),
        "open_chat_ceiling"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_linha_indeterminada_existe_antes_do_envio_e_barra_o_proximo_turno() {
    let bot = "open-fixture-linha-aberta";
    let (hub, root) = hub_de_teste(bot);
    teto_de_tokens(&hub);
    assert!(crate::fork::teto::conversation_gate(&hub).is_ok());
    let _parcial = linha_do_turno(&hub, bot, true);
    let (tokens, fonte): (Option<i64>, String) = hub
        .store
        .db
        .locked()
        .query_row("SELECT input_tokens,source FROM donna_turn_usage", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((tokens, fonte.as_str()), (None, "sem preço"));
    assert!(crate::fork::teto::conversation_gate(&hub).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn cancelar_antes_da_primeira_amostra_deixa_a_linha_indeterminada_e_barra() {
    let bot = "open-fixture-cancelado";
    let (hub, root) = hub_de_teste(bot);
    teto_de_tokens(&hub);
    let parcial = linha_do_turno(&hub, bot, true);
    let key = format!("{}.usage", thread_key(&crate::store::Lane::main(bot), "fixture"));
    let cursor = super::uso::Cursor::iniciar(&hub.store, bot, &key, "t", true).unwrap();
    super::gravar_parcial(&hub, bot, cursor, &parcial);
    assert_eq!(linhas_de_uso(&hub), 1);
    assert!(crate::fork::teto::conversation_gate(&hub).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn falha_antes_do_envio_nao_deixa_linha_e_nao_barra() {
    let bot = "open-fixture-sem-envio";
    let (hub, root) = hub_de_teste(bot);
    teto_de_tokens(&hub);
    let parcial = linha_do_turno(&hub, bot, false);
    let key = format!("{}.usage", thread_key(&crate::store::Lane::main(bot), "fixture"));
    let cursor = super::uso::Cursor::iniciar(&hub.store, bot, &key, "t", true).unwrap();
    super::gravar_parcial(&hub, bot, cursor, &parcial);
    assert_eq!(linhas_de_uso(&hub), 0);
    assert!(crate::fork::teto::conversation_gate(&hub).is_ok());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn sem_linha_de_custo_a_amostra_anterior_volta_ao_cursor() {
    let bot = "open-fixture-sem-linha";
    let (hub, root) = hub_de_teste(bot);
    let key = format!("{}.usage", thread_key(&crate::store::Lane::main(bot), "fixture"));
    hub.store.kv_set(&key, "anterior").unwrap();
    let cursor = super::uso::Cursor::iniciar(&hub.store, bot, &key, "t", true).unwrap();
    assert_eq!(hub.store.kv_read(&key).unwrap().as_deref(), Some("null"));
    super::gravar_parcial(&hub, bot, cursor, &std::sync::Mutex::new(super::Parcial::default()));
    assert_eq!(hub.store.kv_read(&key).unwrap().as_deref(), Some("anterior"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_linha_indeterminada_continua_barrando_depois_de_reiniciar_o_hub() {
    let bot = "open-fixture-reinicio";
    let (hub, root) = hub_de_teste(bot);
    teto_de_tokens(&hub);
    drop(linha_do_turno(&hub, bot, true));
    drop(hub);
    let store = crate::store::Store::open(&root.join("hub.db")).unwrap();
    let identidade = crate::remote::identity::Identity::load_or_create(&root).unwrap();
    let hub = crate::hub::Hub::new(store, "fixture".into(), identidade, "fixture".into(), 0);
    assert_eq!(linhas_de_uso(&hub), 1);
    assert!(crate::fork::teto::conversation_gate(&hub).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn pedido_que_nao_saiu_apaga_a_linha_e_devolve_a_amostra_anterior() {
    let bot = "open-fixture-nao-saiu";
    let (hub, root) = hub_de_teste(bot);
    teto_de_tokens(&hub);
    let key = format!("{}.usage", thread_key(&crate::store::Lane::main(bot), "fixture"));
    let amostra = serde_json::json!({"thread": "t", "total": {"inputTokens": 5, "cachedInputTokens": 0, "outputTokens": 1, "reasoningOutputTokens": 0}});
    hub.store.kv_set(&key, &amostra.to_string()).unwrap();
    let antes = hub.store.kv_read(&key).unwrap();
    let parcial = linha_do_turno(&hub, bot, true);
    let cursor = super::uso::Cursor::iniciar(&hub.store, bot, &key, "t", false).unwrap();
    assert_eq!(linhas_de_uso(&hub), 1);
    parcial.lock().unwrap().linha.as_mut().unwrap().unsent();
    super::gravar_parcial(&hub, bot, cursor, &parcial);
    assert_eq!(linhas_de_uso(&hub), 0);
    assert_eq!(hub.store.kv_read(&key).unwrap(), antes);
    assert!(crate::fork::teto::conversation_gate(&hub).is_ok());
    std::fs::remove_dir_all(root).unwrap();
}
