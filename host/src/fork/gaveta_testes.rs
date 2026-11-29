use super::{Desfecho, registrar};
use crate::store::Lane;
use serde_json::json;

fn hub_de_teste(bot: &str) -> std::sync::Arc<crate::hub::Hub> {
    let dados = std::env::temp_dir().join(format!("gaveta-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dados).unwrap();
    let store = crate::store::Store::open(std::path::Path::new(":memory:")).unwrap();
    let cfg: crate::store::BotConfig =
        serde_json::from_value(json!({"id": bot, "name": "b", "backend": "claude", "cwd": "/tmp"})).unwrap();
    store.save_bot(&cfg).unwrap();
    let identidade = crate::remote::identity::Identity::load_or_create(&dados).unwrap();
    crate::hub::Hub::new(store, "fixture".into(), identidade, "fixture".into(), 0)
}

fn sessao(hub: &crate::hub::Hub, bot: &str) -> String {
    use crate::LockExt;
    let nova = crate::fork::sessoes::store::NewSession {
        chat: bot.into(),
        origin: crate::fork::sessoes::origin::SessionOrigin::Owner,
        source_session: None,
        parent_session: None,
        title: String::new(),
        runs_on: None,
    };
    crate::fork::sessoes::store::create(&hub.store.db.locked(), &nova).unwrap().id
}

fn aba(bot: &str, sessao: Option<&str>) -> Lane {
    Lane { chat: bot.into(), session: sessao.map(str::to_owned) }
}

fn gaveta(hub: &crate::hub::Hub, bot: &str) -> Vec<(Option<String>, String)> {
    let row = hub.store.bot(bot).unwrap().unwrap();
    let mut estado = hub.bot_json(&row);
    super::projetar(&mut estado, true);
    estado["recentReplies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            assert_eq!(r["chat"], bot);
            assert!(r["at"].as_i64().is_some());
            (r["session"].as_str().map(str::to_owned), r["outcome"].as_str().unwrap().to_owned())
        })
        .collect()
}

#[test]
fn desfecho_de_cada_resposta_vai_ao_app_com_conversa_e_aba() {
    let bot = "gaveta-desfecho";
    let hub = hub_de_teste(bot);
    let (s1, s2) = (sessao(&hub, bot), sessao(&hub, bot));
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    registrar(&hub, bot, &aba(bot, Some(&s1)), Desfecho::Failed);
    registrar(&hub, bot, &aba(bot, Some(&s2)), Desfecho::Stopped);
    assert_eq!(
        gaveta(&hub, bot),
        vec![(Some(s2), "stopped".into()), (Some(s1), "failed".into()), (None, "done".into()),],
        "mais nova primeiro"
    );
    registrar(&hub, bot, &aba(bot, None), Desfecho::Failed);
    assert_eq!(gaveta(&hub, bot)[0], (None, "failed".into()), "uma por conversa e aba: a nova substitui a antiga");
    assert_eq!(gaveta(&hub, bot).len(), 3);
    let extras: Vec<String> = (0..6).map(|_| sessao(&hub, bot)).collect();
    for extra in &extras {
        registrar(&hub, bot, &aba(bot, Some(extra)), Desfecho::Done);
    }
    assert_eq!(gaveta(&hub, bot).len(), 5, "guarda só as últimas");
    assert_eq!(gaveta(&hub, bot)[0].0.as_ref(), extras.last());
}

#[test]
fn bot_sem_audiencia_nao_mostra_a_gaveta() {
    let bot = "gaveta-redigida";
    let hub = hub_de_teste(bot);
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    let mut fora = json!({});
    crate::fork::runtime_audiencia::project_in_space(
        &hub,
        &hub.store.bot(bot).unwrap().unwrap().config,
        "outro-espaco-inexistente",
        hub.observed_runtime(bot).as_ref(),
        &mut fora,
    );
    assert_eq!(fora["recentReplies"], json!([]));
    assert_eq!(fora["workingSession"], serde_json::Value::Null);
}

#[test]
fn o_limite_vale_depois_do_filtro_de_audiencia() {
    let bot = "gaveta-limite";
    let hub = hub_de_teste(bot);
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    for n in 0..8 {
        registrar(&hub, bot, &Lane { chat: format!("conversa-de-fora-{n}"), session: None }, Desfecho::Done);
    }
    assert_eq!(gaveta(&hub, bot), vec![(None, "done".into())], "o que fica fora da audiência não empurra a visível");
}

#[test]
fn fora_deste_computador_o_estado_do_bot_so_leva_a_principal() {
    let bot = "gaveta-principal";
    let hub = hub_de_teste(bot);
    let s1 = sessao(&hub, bot);
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    registrar(&hub, bot, &aba(bot, Some(&s1)), Desfecho::Failed);
    let mut resposta = json!({"bots": [hub.bot_json(&hub.store.bot(bot).unwrap().unwrap())], "bot": {"workingSession": s1, "workingChat": bot}});
    assert_eq!(resposta["bots"][0]["recentReplies"].as_array().unwrap().len(), 2);
    super::projetar(&mut resposta, false);
    let respostas = resposta["bots"][0]["recentReplies"].as_array().unwrap();
    assert_eq!(respostas.len(), 1);
    assert_eq!(respostas[0]["session"], serde_json::Value::Null);
    assert_eq!(resposta["bot"]["workingSession"], serde_json::Value::Null);
    assert_eq!(
        resposta["bot"]["workingChat"],
        serde_json::Value::Null,
        "trabalho de aba não vira trabalho da principal"
    );
    assert!(super::abas_visiveis(&crate::api::devices::Caller::Local));
}

#[test]
fn excluir_a_aba_esquece_o_desfecho_dela() {
    let bot = "gaveta-esquecer";
    let hub = hub_de_teste(bot);
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    let s1 = sessao(&hub, bot);
    registrar(&hub, bot, &aba(bot, Some(&s1)), Desfecho::Done);
    super::esquecer(&hub, bot, &aba(bot, Some(&s1)));
    assert_eq!(gaveta(&hub, bot), vec![(None, "done".into())]);
}

#[test]
fn aba_fechada_ou_apagada_nao_ganha_desfecho() {
    use crate::LockExt;
    let bot = "gaveta-fechada";
    let hub = hub_de_teste(bot);
    let fechada = sessao(&hub, bot);
    crate::fork::sessoes::store::mark_closed_on(&hub.store.db.locked(), &fechada, "teste").unwrap();
    registrar(&hub, bot, &aba(bot, Some(&fechada)), Desfecho::Stopped);
    registrar(&hub, bot, &aba(bot, Some("apagada")), Desfecho::Done);
    assert_eq!(gaveta(&hub, bot), vec![], "turno que termina depois do fechamento não traz a aba de volta");
}

#[test]
fn fora_deste_computador_o_limite_conta_so_a_principal() {
    let bot = "gaveta-limite-principal";
    let hub = hub_de_teste(bot);
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    for _ in 0..5 {
        let extra = sessao(&hub, bot);
        registrar(&hub, bot, &aba(bot, Some(&extra)), Desfecho::Done);
    }
    let estado = hub.bot_json(&hub.store.bot(bot).unwrap().unwrap());
    let (mut local, mut fora) = (estado.clone(), estado);
    super::projetar(&mut local, true);
    super::projetar(&mut fora, false);
    assert_eq!(local["recentReplies"].as_array().unwrap().len(), 5);
    assert!(local["recentReplies"][0]["session"].is_string());
    assert_eq!(fora["recentReplies"].as_array().unwrap().len(), 1, "cinco abas novas não empurram a principal");
    assert_eq!(fora["recentReplies"][0]["session"], serde_json::Value::Null);
}

#[test]
fn seletor_de_outro_bot_ou_aba_inexistente_e_recusado() {
    let bot = "gaveta-seletor";
    let hub = hub_de_teste(bot);
    let space = crate::fork::spaces::PERSONAL;
    super::conferir(&hub, space, bot, &aba(bot, None)).unwrap();
    for lane in [aba("outro-bot", None), aba(bot, Some("inexistente")), aba(bot, Some(bot))] {
        let erro = super::conferir(&hub, space, bot, &lane).unwrap_err();
        assert!(erro.to_string().contains("invalid_reply_selector"), "{lane:?}: {erro}");
    }
}

#[test]
fn seletor_de_tipo_errado_ou_aba_sem_conversa_e_recusado() {
    for pedido in [json!({"chatId": 5}), json!({"sessionId": "s"}), json!({"chatId": "b", "sessionId": 7})] {
        let erro = super::seletor(&pedido).unwrap_err();
        assert!(erro.to_string().contains("invalid_reply_selector"), "{pedido}: {erro}");
    }
    assert_eq!(super::seletor(&json!({})).unwrap(), None, "sem conversa é a parada antiga do bot");
    assert_eq!(
        super::seletor(&json!({"chatId": "b", "sessionId": "b"})).unwrap(),
        Some(aba("b", Some("b"))),
        "a aba pedida chega inteira à conferência, que a recusa; nunca vira a principal"
    );
}

#[test]
fn fora_deste_computador_o_turno_de_uma_aba_nao_aparece() {
    let mut estado = json!({"bot": {
        "status": "working", "activity": "lendo", "activityCode": "x", "startedAt": 10, "resumeAt": 20,
        "workingChat": "b", "workingSession": "s1", "startingEntries": ["e1"], "pendingQuestions": [],
    }});
    super::projetar(&mut estado, false);
    assert_eq!(
        estado["bot"],
        json!({
            "status": "idle", "activity": "", "activityCode": null, "startedAt": null, "resumeAt": null,
            "workingChat": null, "workingSession": null, "startingEntries": [], "pendingQuestions": [],
        })
    );
    let mut principal = json!({"status": "working", "startedAt": 10, "workingChat": "b", "workingSession": null});
    super::projetar(&mut principal, false);
    assert_eq!(principal["status"], "working", "o turno da principal continua visível");
    assert_eq!(principal["startedAt"], 10);
}

#[test]
fn evento_igual_depois_da_audiencia_nao_sai_de_novo() {
    let mut vistos = std::collections::HashMap::new();
    let evento =
        |rev: i64, status: &str| json!({"type": "bot", "rev": rev, "bot": {"id": "b", "rev": rev, "status": status}});
    assert!(!super::repetido(&mut vistos, &evento(1, "idle")));
    assert!(super::repetido(&mut vistos, &evento(2, "idle")), "só a revisão mudou: a aba privada não vaza pelo evento");
    assert!(!super::repetido(&mut vistos, &evento(3, "working")));
    assert!(!super::repetido(&mut vistos, &json!({"type": "entry", "rev": 4})));
}
