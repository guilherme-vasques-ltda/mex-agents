use super::*;
use crate::analytics::capture;
use crate::store::Store;
use serde::Deserialize as _;
use serde_json::json;
use std::sync::Arc;

const TODOS: [Event; 52] = [
    Event::AppOpened,
    Event::WindowOpened,
    Event::HostStarted,
    Event::OnboardingCompleted,
    Event::ComputerAccessFinished,
    Event::SignInStarted,
    Event::SignInFailed,
    Event::SignedIn,
    Event::SignedOut,
    Event::PairingCodeCreated,
    Event::DevicePaired,
    Event::AccessRequestDenied,
    Event::DeviceRevoked,
    Event::PhoneConnected,
    Event::LinkOpened,
    Event::ScreenViewed,
    Event::BotCreated,
    Event::BotUpdated,
    Event::BotsReordered,
    Event::BotDeleted,
    Event::MessageSent,
    Event::TurnStopped,
    Event::TurnFinished,
    Event::SessionReset,
    Event::PermissionAnswered,
    Event::ReactionAdded,
    Event::HandoffAnswered,
    Event::MemoryEdited,
    Event::RoutineSaved,
    Event::RoutineToggled,
    Event::RoutineDeleted,
    Event::RoutineRun,
    Event::VoiceCallStarted,
    Event::VoiceCallFinished,
    Event::RemoteScreenOpened,
    Event::ScreenTakenOver,
    Event::ConnectorInstalled,
    Event::ConnectorsImported,
    Event::ConnectorRemoved,
    Event::ConnectorSigninStarted,
    Event::SkillInstalled,
    Event::SkillRemoved,
    Event::CredentialSaved,
    Event::AgentSetupStarted,
    Event::AgentSignedIn,
    Event::SettingChanged,
    Event::HostUpdateInstalled,
    Event::Exception,
    Event::CallFailed,
    Event::VoiceCallFailed,
    Event::UserActive,
    Event::TokensProcessed,
];

const ENVELOPE: [&str; 7] = ["$lib", "app_version", "env", "$os", "arch", "$geoip_disable", "$ip"];

fn hub(modo: Modo) -> Arc<Hub> {
    let hub = hub_sem_conta(modo);
    crate::remote::cloud::update_status(&hub, |s| {
        s.owner = Some(crate::remote::cloud::Owner { user_id: "conta-teste".into(), email: None });
    });
    hub
}

fn hub_sem_conta(modo: Modo) -> Arc<Hub> {
    let store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let identity = crate::remote::identity::Identity {
        sign: ed25519_dalek::SigningKey::from_bytes(&[3; 32]),
        box_secret: x25519_dalek::StaticSecret::from([4; 32]),
    };
    let hub = Hub::new(store, "instalacao-teste".into(), identity, "t".into(), 0);
    hub.analytics.set_destino(Some(Destino::de_teste()));
    hub.analytics.set_enabled(&hub.store, modo == Modo::Completa).unwrap();
    hub
}

/// Tudo o que o app ou o Hub poderia tentar mandar junto, conteúdo acima de tudo.
fn sujo() -> Map<String, Value> {
    let mut p = json!({
        "text": "meu plano secreto", "prompt": "resuma isto", "response": "resposta", "content": "conteúdo",
        "audio": "AAAA", "transcript": "fala", "file": "pasta-teste/relatorio.pdf", "path": "pasta-teste/ana",
        "url": "https://example.invalid/x", "email": "ana@example.invalid", "name": "Ana", "$ip": "203.0.113.9",
        "key": "sk-teste", "token": "phc_teste", "api_key": "x", "args": {"cmd": "ls"}, "output": "saída",
        "nested": {"email": "ana@example.invalid", "lista": [{"text": "meu plano secreto"}]},
        "agent": "claude", "model": "anthropic/claude-x", "error": "timeout", "area": "model",
        "engine": "openai", "active": true, "process": "desktop-renderer", "$exception_level": "error",
        "$exception_list": [{"type": "TypeError", "value": "", "message": "meu plano secreto"}],
    });
    p.as_object_mut().unwrap().clone()
}

fn fila(hub: &Hub) -> Vec<Value> {
    let mut rx = hub.analytics.rx.locked();
    let rx = rx.as_mut().unwrap();
    let mut saiu = Vec::new();
    while let Ok(super::super::Msg::Event(e)) = rx.try_recv() {
        saiu.push(e);
    }
    saiu
}

fn chaves(v: &Value, achadas: &mut Vec<String>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, v)| {
            achadas.push(k.clone());
            chaves(v, achadas);
        }),
        Value::Array(a) => a.iter().for_each(|v| chaves(v, achadas)),
        _ => {}
    }
}

fn sem_nada_proibido(evento: &Value) {
    let texto = evento.to_string();
    for proibido in [
        "meu plano secreto",
        "resuma isto",
        "ana@example.invalid",
        "Ana",
        "203.0.113.9",
        "sk-teste",
        "phc_teste",
        "pasta-teste",
        "relatorio.pdf",
        "instalacao-teste",
        "conta-teste",
    ] {
        assert!(!texto.contains(proibido), "{proibido} saiu em {texto}");
    }
    let mut achadas = Vec::new();
    chaves(&evento["properties"], &mut achadas);
    for k in achadas {
        assert!(!NUNCA.contains(&k.as_str()) || (k == "$ip" && evento["properties"]["$ip"] == "0.0.0.0"), "{k} saiu");
    }
}

#[test]
fn desligada_so_saem_o_hash_ativo_e_os_erros() {
    let hub = hub(Modo::Minima);
    for event in TODOS {
        capture(&hub, event, sujo());
    }
    let saiu = fila(&hub);
    let nomes: Vec<&str> = saiu.iter().map(|e| e["event"].as_str().unwrap()).collect();
    assert_eq!(nomes, ["$exception", "call_failed", "voice_call_failed", "user_active"]);
    let esperado =
        [vec!["$exception_list", "$exception_level", "process"], vec!["area", "error"], vec!["engine"], vec!["active"]];
    for (evento, proprias) in saiu.iter().zip(esperado) {
        sem_nada_proibido(evento);
        let p = evento["properties"].as_object().unwrap();
        for k in p.keys() {
            assert!(
                proprias.contains(&k.as_str()) || ENVELOPE.contains(&k.as_str()) || k == "$process_person_profile",
                "{k} saiu no modo mínimo em {}",
                evento["event"]
            );
        }
        assert_eq!(p["$process_person_profile"], false);
        assert_eq!(evento["distinct_id"], id_com_hash("conta-teste"));
    }
}

#[test]
fn completa_nunca_leva_conteudo_nem_id_cru() {
    let hub = hub(Modo::Completa);
    for event in TODOS {
        capture(&hub, event, sujo());
    }
    let saiu = fila(&hub);
    assert!(saiu.len() > 4, "a completa mede uso");
    for evento in &saiu {
        sem_nada_proibido(evento);
        assert_eq!(evento["distinct_id"], id_com_hash("conta-teste"));
        assert_eq!(evento["properties"]["$ip"], "0.0.0.0");
        assert_eq!(evento["properties"]["$geoip_disable"], true);
        assert!(permitido(Event::deserialize(&evento["event"]).unwrap_or(Event::Exception), Modo::Completa));
    }
    let nomes: Vec<&str> = saiu.iter().map(|e| e["event"].as_str().unwrap()).collect();
    for fora in ["message_sent", "bot_created", "memory_edited", "screen_viewed", "connector_installed"] {
        assert!(!nomes.contains(&fora), "{fora} não é dado básico");
    }
    assert!(nomes.contains(&"tokens_processed") && nomes.contains(&"turn_finished"));
}

#[test]
fn sem_conta_nada_sai_nem_erro_nem_ativo() {
    for modo in [Modo::Completa, Modo::Minima] {
        let hub = hub_sem_conta(modo);
        for event in TODOS {
            capture(&hub, event, sujo());
        }
        usuario_ativo(&hub);
        chamada_falhou(&hub, "model", "timeout", Map::new());
        assert!(fila(&hub).is_empty(), "sem conta saiu algo no modo {modo:?}");
    }
}

#[test]
fn trocar_para_minima_descarta_o_que_so_a_completa_permite() {
    assert!(nome_minimo("$exception") && nome_minimo("user_active") && nome_minimo("call_failed"));
    assert!(!nome_minimo("tokens_processed") && !nome_minimo("$identify") && !nome_minimo("turn_finished"));
    let hub = hub(Modo::Completa);
    capture(&hub, Event::TokensProcessed, Map::new());
    chamada_falhou(&hub, "model", "timeout", Map::new());
    let mut pendentes = fila(&hub);
    assert!(pendentes.iter().all(|e| e["properties"]["$process_person_profile"] == true));
    preparar_fila(&mut pendentes, Some(&id_com_hash("conta-teste")), Modo::Minima);
    assert_eq!(pendentes.len(), 1);
    let p = &pendentes[0]["properties"];
    assert_eq!(pendentes[0]["event"], "call_failed");
    assert_eq!(p["$process_person_profile"], false);
    assert!(p.get("computer").is_none() && p.get("$session_id").is_none());
}

#[test]
fn eventos_de_outra_conta_ou_sem_conta_nao_saem() {
    let hub = hub(Modo::Completa);
    chamada_falhou(&hub, "model", "timeout", Map::new());
    let pendentes = fila(&hub);
    let mut outra = pendentes.clone();
    preparar_fila(&mut outra, Some(&id_com_hash("outra-conta")), Modo::Completa);
    assert!(outra.is_empty(), "evento de outra conta saiu: {outra:?}");
    let mut sem = pendentes.clone();
    preparar_fila(&mut sem, None, Modo::Minima);
    assert!(sem.is_empty(), "sem conta saiu: {sem:?}");
    let mut mesma = pendentes;
    preparar_fila(&mut mesma, Some(&id_com_hash("conta-teste")), Modo::Completa);
    assert_eq!(mesma.len(), 1);
}

#[test]
fn do_app_so_sai_motivo_do_electron() {
    let hub = hub(Modo::Minima);
    for (valor, sai) in [("oom", "oom"), ("crashed", "crashed"), ("segredo", ""), ("meu-plano", "")] {
        let corpo = json!({"process": "desktop-renderer", "type": "RendererGone", "mechanism": "render-process-gone", "value": valor});
        crate::analytics::errors::report(&hub, &corpo).unwrap();
        let eventos = fila(&hub);
        assert_eq!(eventos[0]["properties"]["$exception_list"][0]["value"], sai, "{valor}");
    }
}

#[test]
fn uso_recente_conta_mesmo_sem_gravar_de_novo() {
    let hub = hub(Modo::Completa);
    notar_uso(&hub, Event::MessageSent);
    *hub.analytics.ultimo_uso.locked() -= 10;
    let antes = *hub.analytics.ultimo_uso.locked();
    notar_uso(&hub, Event::MessageSent);
    assert!(*hub.analytics.ultimo_uso.locked() > antes);
}

#[test]
fn sem_https_nao_ha_destino() {
    assert!(Destino::novo("phc_x".into(), "http://posthog.example.invalid").is_none());
    assert!(Destino::novo("phc x".into(), "https://posthog.example.invalid").is_none());
    let d = Destino::novo("phc_x".into(), "https://posthog.example.invalid/").unwrap();
    assert_eq!(d.url, "https://posthog.example.invalid/batch/");
}

#[test]
fn tokens_levam_provider_modelo_e_contagens() {
    let hub = hub(Modo::Completa);
    let uso = crate::fork::custo::Tokens::from_answer(
        &json!({"usage": {"inputTokens": 120, "outputTokens": 30, "cachedReadTokens": 5}}),
    );
    tokens_processados(&hub, "mexerica", Some("anthropic/claude-x <script>"), &uso);
    let saiu = fila(&hub);
    let p = &saiu[0]["properties"];
    assert_eq!(saiu[0]["event"], "tokens_processed");
    assert_eq!(
        (p["agent"].as_str(), p["provider"].as_str(), p["model"].as_str()),
        (Some("mexerica"), Some("anthropic"), Some("anthropic/claude-xscript"))
    );
    assert_eq!(
        (p["input_tokens"].as_i64(), p["output_tokens"].as_i64(), p["cached_read_tokens"].as_i64()),
        (Some(120), Some(30), Some(5))
    );
    assert_eq!(provider("codex", Some("gpt-5")), "codex");
    assert_eq!(provider("claude", None), "claude");
}

#[test]
fn o_id_que_sai_e_um_hash() {
    let h = id_com_hash("user_2abc");
    assert_eq!(h.len(), 32);
    assert!(!h.contains("user_2abc"));
    assert_eq!(h, id_com_hash("user_2abc"));
    assert_ne!(h, id_com_hash("user_2abd"));
}
