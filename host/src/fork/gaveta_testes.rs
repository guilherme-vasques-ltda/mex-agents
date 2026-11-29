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

fn aba(bot: &str, sessao: Option<&str>) -> Lane {
    Lane { chat: bot.into(), session: sessao.map(str::to_owned) }
}

fn gaveta(hub: &crate::hub::Hub, bot: &str) -> Vec<(Option<String>, String)> {
    let row = hub.store.bot(bot).unwrap().unwrap();
    hub.bot_json(&row)["recentReplies"]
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
    registrar(&hub, bot, &aba(bot, None), Desfecho::Done);
    registrar(&hub, bot, &aba(bot, Some("s1")), Desfecho::Failed);
    registrar(&hub, bot, &aba(bot, Some("s2")), Desfecho::Stopped);
    assert_eq!(
        gaveta(&hub, bot),
        vec![(Some("s2".into()), "stopped".into()), (Some("s1".into()), "failed".into()), (None, "done".into()),],
        "mais nova primeiro"
    );
    registrar(&hub, bot, &aba(bot, None), Desfecho::Failed);
    assert_eq!(gaveta(&hub, bot)[0], (None, "failed".into()), "uma por conversa e aba: a nova substitui a antiga");
    assert_eq!(gaveta(&hub, bot).len(), 3);
    for n in 0..6 {
        registrar(&hub, bot, &aba(bot, Some(&format!("extra{n}"))), Desfecho::Done);
    }
    assert_eq!(gaveta(&hub, bot).len(), 5, "guarda só as últimas");
    assert_eq!(gaveta(&hub, bot)[0].0.as_deref(), Some("extra5"));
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
