//! O Berga cria rotina pelo chat: em cada motor, a conversa fixa recebe o servidor `routines` do Hub e o
//! `save_routine` grava a rotina ativa (D544). Nas conversas adicionais o servidor ainda não é anunciado.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
use common::host::Host;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PEDIDO: &str = "Todo dia às 9h me lembre de beber água. CREATE_ROUTINE_OVER_MCP";
const PESSOAL: &str = "00000000-0000-4000-8000-000000000001";

async fn berga_no_motor(host: &Host, engine: &str) -> String {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/instructions_agent.py");
    let command = format!("{} {engine}", common::python_agent(&script));
    let id = host.call("teamSettings", json!({})).await["primaryBotId"].as_str().unwrap().to_owned();
    host.call("updateBot", json!({"id":id,"backend":engine,"command":command,"connectors":[],"notify":false})).await;
    id
}

async fn registros(host: &Host, quantos: usize) -> Vec<Value> {
    let path = host.home.join("routine-over-mcp.jsonl");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let lidos: Vec<Value> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        if lidos.len() >= quantos {
            return lidos;
        }
        assert!(Instant::now() < deadline, "o motor não registrou a tentativa {quantos}: {lidos:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn confere_motor(host: &Host, berga: &str, engine: &str) {
    let nova = &host.requests(berga, "session/new")[0]["params"];
    match engine {
        "claude" => assert!(nova["_meta"]["claudeCode"]["options"].is_object(), "{nova}"),
        "grok" => assert_eq!(nova["_meta"]["agentProfile"]["name"], "grok-build", "{nova}"),
        _ => assert!(host.requests(berga, "initialize")[0]["codexConfig"]["developer_instructions"].is_string()),
    }
}

#[tokio::test]
async fn berga_cria_rotina_pelo_chat_em_cada_motor() {
    for engine in ["codex", "claude", "grok"] {
        let host = Host::start().await;
        let berga = berga_no_motor(&host, engine).await;
        host.reply(&berga, PEDIDO).await;
        confere_motor(&host, &berga, engine);

        let principal = registros(&host, 1).await.remove(0);
        let ferramentas: Vec<&str> = principal["tools"]
            .as_array()
            .unwrap_or_else(|| panic!("{engine}: sem servidor routines na conversa fixa: {principal}"))
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for nome in ["save_routine", "list_routines", "set_routine_enabled", "delete_routine", "run_routine"] {
            assert!(ferramentas.contains(&nome), "{engine}: {nome} ausente: {ferramentas:?}");
        }
        let salvo = &principal["saved"]["result"];
        assert_ne!(salvo["isError"], true, "{engine}: save_routine recusado: {principal}");
        let rotina: Value = serde_json::from_str(salvo["content"][0]["text"].as_str().unwrap()).unwrap();
        let id = rotina["routine"]["id"].as_str().unwrap();
        assert_eq!(rotina["routine"]["enabled"], true, "{engine}: criada pelo bot nasce ativa: {rotina}");
        let lista = host.call("routines", json!({"botId":berga})).await;
        let gravada = lista["routines"].as_array().unwrap().iter().find(|r| r["id"] == id).expect("rotina no Hub");
        assert_eq!(gravada["name"], "Água às 9h");
        assert_eq!(gravada["enabled"], true);

        let conversa = host
            .call("donnaConversationCreate", json!({"spaceId":PESSOAL,"botId":berga,"title":"Outra conversa"}))
            .await["conversation"]
            .clone();
        host.call(
            "donnaConversationSend",
            json!({"spaceId":PESSOAL,"conversationId":conversa["id"],"expectedRevision":conversa["revision"],
                "text":PEDIDO,"clientNonce":uuid::Uuid::new_v4().to_string()}),
        )
        .await;
        let adicional = registros(&host, 2).await.remove(1);
        assert!(adicional["servers"].as_array().unwrap().iter().all(|s| s != "routines"), "{engine}: {adicional}");
        assert!(adicional.get("tools").is_none(), "{engine}: {adicional}");
    }
}
