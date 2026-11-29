use super::*;
use rusqlite::Connection;
use serde_json::json;

const REQ_A: &str = "00000000-0000-4000-8000-00000000000a";
const REQ_B: &str = "00000000-0000-4000-8000-00000000000b";

fn banco() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    migrate(&c).unwrap();
    c
}

fn pedido(argumentos: &Value) -> Pedido<'_> {
    Pedido {
        bot: "bot",
        lane: "chat",
        run: None,
        execucao: "execucao",
        conta: "conta",
        geracao: "g1",
        ferramenta: "criar",
        argumentos,
    }
}

fn estado(c: &Connection) -> String {
    c.query_row("SELECT estado FROM mexerica_concessoes_escrita", [], |r| r.get(0)).unwrap()
}

#[test]
fn escrita_sem_concessao_e_recusada() {
    let c = banco();
    let args = json!({"titulo": "a"});
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Conferir, 0).unwrap());
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 0).unwrap());
}

#[test]
fn concessao_vale_so_para_os_argumentos_exatos() {
    let c = banco();
    let args = json!({"titulo": "a", "pasta": {"x": 1, "y": 2}});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    let outro = json!({"titulo": "b", "pasta": {"x": 1, "y": 2}});
    assert!(!admitir(&c, &pedido(&outro), REQ_A, Fase::Consumir, 1).unwrap());
    let reordenado = json!({"pasta": {"y": 2, "x": 1}, "titulo": "a"});
    assert!(admitir(&c, &pedido(&reordenado), REQ_A, Fase::Conferir, 1).unwrap());
    let mut outra_conversa = pedido(&args);
    outra_conversa.lane = "outra";
    assert!(!admitir(&c, &outra_conversa, REQ_A, Fase::Consumir, 1).unwrap());
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
}

#[test]
fn concessao_e_de_uso_unico() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Conferir, 2).unwrap());
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 2).unwrap());
    assert!(!admitir(&c, &pedido(&args), REQ_B, Fase::Consumir, 2).unwrap());
    assert!(!admitir(&c, &pedido(&args), REQ_B, Fase::Conferir, 2).unwrap());
    assert!(admitir(&c, &pedido(&args), "nao-uuid", Fase::Conferir, 2).is_err());
}

#[test]
fn desfecho_e_gravado_uma_vez() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(!assentar(&c, REQ_A, Desfecho::Concluida, 1).unwrap());
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    assert!(assentar(&c, REQ_A, Desfecho::Falha, 2).unwrap());
    assert!(!assentar(&c, REQ_A, Desfecho::Concluida, 3).unwrap());
    assert_eq!(estado(&c), "falha");
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Conferir, 3).unwrap());
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 3).unwrap());
}

#[test]
fn concessao_vence_no_prazo() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, PRAZO_APROVACAO_MS).unwrap());
    assert_eq!(varrer(&c, PRAZO_APROVACAO_MS, false).unwrap().len(), 0);
    assert_eq!(estado(&c), "vencida");
}

#[test]
fn envio_sem_resposta_fica_incerto_e_nao_volta() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", Some("sessao"), &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    assert_eq!(varrer(&c, 2, false).unwrap().len(), 0);
    let incertas = varrer(&c, 1 + PRAZO_ENVIO_MS, false).unwrap();
    assert_eq!(incertas.len(), 1);
    assert_eq!(incertas[0].sessao.as_deref(), Some("sessao"));
    assert!(!assentar(&c, REQ_A, Desfecho::Concluida, 2 + PRAZO_ENVIO_MS).unwrap());
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 2 + PRAZO_ENVIO_MS).unwrap());
    marcar_avisada(&c, &incertas[0].id).unwrap();
    assert_eq!(varrer(&c, 3 + PRAZO_ENVIO_MS, false).unwrap().len(), 0);
}

#[test]
fn reinicio_fecha_tudo_que_estava_aberto() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    assert_eq!(varrer(&c, 2, true).unwrap().len(), 1);
    assert_eq!(estado(&c), "incerta");
}

#[test]
fn trocar_o_vinculo_revoga_o_que_nao_foi_usado() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    revogar_conta(&c, "conta").unwrap();
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    assert_eq!(estado(&c), "revogada");
}

#[test]
fn concessao_presa_a_execucao_e_a_geracao_da_conta() {
    let c = banco();
    let args = json!({"titulo": "a"});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    let mut outra_execucao = pedido(&args);
    outra_execucao.execucao = "outra";
    assert!(!admitir(&c, &outra_execucao, REQ_A, Fase::Consumir, 1).unwrap());
    let mut reconectada = pedido(&args);
    reconectada.geracao = "g2";
    assert!(!admitir(&c, &reconectada, REQ_A, Fase::Consumir, 1).unwrap());
    let mut sem_execucao = pedido(&args);
    sem_execucao.execucao = "";
    assert!(admitir(&c, &sem_execucao, REQ_A, Fase::Consumir, 1).is_err());
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
}

#[test]
fn desligar_a_ferramenta_ou_perder_o_cartao_revoga() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    revogar_ferramenta(&c, "bot", "conta", "outra").unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Conferir, 1).unwrap());
    revogar_ferramenta(&c, "bot", "conta", "criar").unwrap();
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    conceder(&c, "cartao-2", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    revogar_cartao(&c, "cartao-2").unwrap();
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    conceder(&c, "cartao-3", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    revogar_cartao(&c, "cartao-3").unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Conferir, 2).unwrap());
}

#[test]
fn cartao_concede_uma_vez() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).is_err());
    assert!(conceder(&c, "outro", None, &pedido(&json!([1])), Aprovador::Dono, 0).is_err());
}

#[test]
fn desfecho_do_frame() {
    assert_eq!(Desfecho::do_frame(&json!({"result": {"content": []}})), Some(Desfecho::Concluida));
    assert_eq!(Desfecho::do_frame(&json!({"result": {"isError": true}})), Some(Desfecho::Falha));
    assert_eq!(Desfecho::do_frame(&json!({"error": {"code": 1}})), Some(Desfecho::Falha));
    assert_eq!(Desfecho::do_frame(&json!({"method": "x"})), None);
}

#[test]
fn projecao_mostra_tudo_ou_nao_deixa_aprovar() {
    let p = projecao("conta", "criar", &json!({"b": {"y": 1, "x": 2}, "a": "texto"}));
    assert_eq!(p["completo"], true);
    assert_eq!(p["campos"], json!([{"rotulo": "a", "valor": "texto"}, {"rotulo": "b", "valor": "{\"x\":2,\"y\":1}"}]));
    let grande = "x".repeat(LIMITE_CAMPO + 1);
    assert_eq!(projecao("conta", "criar", &json!({"a": grande}))["completo"], false);
    assert_eq!(projecao("conta", "criar", &json!([1]))["completo"], false);
    assert_eq!(projecao("conta", "criar", &Value::Null)["completo"], true);
    let grande = projecao("conta", "criar", &json!({"a": "x".repeat(LIMITE_CAMPO + 1)}));
    assert_eq!(grande["campos"], json!([{"rotulo": "a", "valor": null}]));
    let segredo = projecao("conta", "criar", &json!({"api_key": "fake-value", "Access-Token": "fake", "nome": "n"}));
    assert_eq!(segredo["completo"], false);
    assert!(!segredo.to_string().contains("fake"));
    assert_eq!(segredo["campos"][2], json!({"rotulo": "nome", "valor": "n"}));
    let aninhado = projecao(
        "conta",
        "criar",
        &json!({"corpo": {"headers": [{"Authorization": "fake-aninhado"}]}, "lista": [{"senha": "fake-lista"}]}),
    );
    assert_eq!(aninhado["completo"], false);
    assert!(!aninhado.to_string().contains("fake"));
}

#[test]
fn fim_do_turno_fecha_o_que_nao_foi_usado() {
    let c = banco();
    let args = json!({});
    conceder(&c, "cartao", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    revogar_turno(&c, "bot", "outro-chat").unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_A, Fase::Conferir, 1).unwrap());
    revogar_turno(&c, "bot", "chat").unwrap();
    assert!(!admitir(&c, &pedido(&args), REQ_A, Fase::Consumir, 1).unwrap());
    conceder(&c, "cartao-2", None, &pedido(&args), Aprovador::Dono, 0).unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_B, Fase::Consumir, 1).unwrap());
    revogar_turno(&c, "bot", "chat").unwrap();
    assert!(admitir(&c, &pedido(&args), REQ_B, Fase::Conferir, 2).unwrap(), "o envio já em curso não é desfeito");
}
