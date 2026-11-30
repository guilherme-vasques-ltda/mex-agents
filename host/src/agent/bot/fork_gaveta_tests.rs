#![allow(clippy::unwrap_used)]
use super::super::*;
use crate::LockExt;
use crate::fork::autoridade::Autoridade;
use crate::fork::gaveta::{Desfecho, Turno, Visto, registrar};
use crate::fork::sessoes::{origin::SessionOrigin, store as sessions};
use crate::fork::spaces::PERSONAL;

const SEM_CONFERIR: Visto = Visto { turno: Turno::SemConferir, ate: i64::MAX };

fn fixture() -> Arc<Hub> {
    let dir = std::env::temp_dir().join(format!("gaveta-ator-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = crate::store::Store::open(std::path::Path::new(":memory:")).unwrap();
    for id in ["b", "c"] {
        let cfg: BotConfig =
            serde_json::from_value(json!({"id": id, "name": id, "backend": "claude", "cwd": "/tmp"})).unwrap();
        store.save_bot(&cfg).unwrap();
    }
    let identity = crate::remote::identity::Identity::load_or_create(&dir).unwrap();
    Hub::new(store, "fixture".into(), identity, "fixture".into(), 0)
}

fn extra(hub: &Hub, chat: &str) -> String {
    let new = sessions::NewSession {
        chat: chat.into(),
        origin: SessionOrigin::Owner,
        source_session: None,
        parent_session: None,
        title: String::new(),
        runs_on: None,
    };
    sessions::create(&hub.store.db.locked(), &new).unwrap().id
}

fn aba(session: &str) -> Lane {
    Lane { chat: "b".into(), session: Some(session.into()) }
}

fn queued(actor: &mut Actor, lane: &Lane) -> String {
    let entry =
        actor.hub.store.insert_entry(lane, EntryKind::User, 1, &json!({"text": "x", "status": "queued"})).unwrap();
    actor.queue.push_back(Queued::User { lane: lane.clone(), entry_id: entry.id.clone(), text: "x".into() });
    entry.id
}

fn revisao(hub: &Hub, id: &str) -> i64 {
    sessions::get(&hub.store.db.locked(), id).unwrap().unwrap().revision
}

fn status(hub: &Hub, id: &str) -> Value {
    hub.store.entry(id).unwrap().data["status"].clone()
}

#[tokio::test]
async fn o_x_no_ator_para_so_a_fila_e_o_turno_da_aba_escolhida() {
    let hub = fixture();
    let (a, b) = (extra(&hub, "b"), extra(&hub, "b"));
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let da_a = queued(&mut actor, &aba(&a));
    let da_principal = queued(&mut actor, &Lane::main("b"));
    actor.lane = aba(&a);
    actor.turn = Some(1);
    let outra = actor.stop_reply(PERSONAL, &aba(&b), SEM_CONFERIR).await.unwrap();
    assert_eq!(outra["stopRequested"], false, "a resposta em curso é de outra aba da mesma conversa");
    assert!(!actor.stop_requested);
    assert_eq!(status(&hub, &da_a), "queued");
    let parada = actor.stop_reply(PERSONAL, &aba(&a), SEM_CONFERIR).await.unwrap();
    assert_eq!(parada["stopRequested"], true);
    assert!(actor.stop_requested);
    assert_eq!(status(&hub, &da_a), "cancelled");
    assert_eq!(status(&hub, &da_principal), "queued", "a principal da mesma conversa segue");
    assert_eq!(actor.queue.len(), 1);
}

#[tokio::test]
async fn o_x_cancela_a_mensagem_duravel_da_aba_que_ainda_nao_voltou_a_fila() {
    let hub = fixture();
    let a = extra(&hub, "b");
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let queued = json!({"text": "x", "status": "queued"});
    let da_a = hub.store.insert_entry(&aba(&a), EntryKind::User, 1, &queued).unwrap().id;
    let da_principal = hub.store.insert_entry(&Lane::main("b"), EntryKind::User, 1, &queued).unwrap().id;
    let parada = actor.stop_reply(PERSONAL, &aba(&a), SEM_CONFERIR).await.unwrap();
    assert_eq!(parada["entryIds"], json!([da_a]));
    assert_eq!(status(&hub, &da_a), "cancelled", "não volta à fila depois da parada confirmada");
    assert_eq!(status(&hub, &da_principal), "queued");
}

#[tokio::test]
async fn o_ator_recusa_seletor_que_nao_e_dele() {
    let hub = fixture();
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let da_principal = queued(&mut actor, &Lane::main("b"));
    let do_outro = extra(&hub, "c");
    let fechada = extra(&hub, "b");
    actor.session_close(&fechada, revisao(&hub, &fechada), &Autoridade::local()).await.unwrap();
    for lane in [
        Lane::main("c"),
        aba("inexistente"),
        aba(&do_outro),
        aba(&fechada),
        Lane { chat: "c".into(), session: Some(do_outro.clone()) },
    ] {
        let erro = actor.stop_reply(PERSONAL, &lane, SEM_CONFERIR).await.unwrap_err();
        assert!(erro.to_string().contains("invalid_reply_selector"), "{lane:?}: {erro}");
    }
    assert!(actor.stop_reply("outro-espaco", &Lane::main("b"), SEM_CONFERIR).await.is_err());
    assert_eq!(status(&hub, &da_principal), "queued", "seletor recusado não para nada");
}

#[tokio::test]
async fn fechar_a_aba_tira_o_desfecho_dela_da_gaveta() {
    let hub = fixture();
    let a = extra(&hub, "b");
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    registrar(&hub, "b", &aba(&a), Desfecho::Done);
    registrar(&hub, "b", &Lane::main("b"), Desfecho::Failed);
    actor.session_close(&a, revisao(&hub, &a), &Autoridade::local()).await.unwrap();
    let row = hub.store.bot("b").unwrap().unwrap();
    let gaveta = hub.bot_json(&row)["recentReplies"].clone();
    assert_eq!(gaveta.as_array().unwrap().len(), 1, "{gaveta}");
    assert_eq!(gaveta[0]["session"], Value::Null);
}

#[tokio::test]
async fn arquivar_a_aba_parada_tira_o_desfecho_dela_da_gaveta() {
    let hub = fixture();
    let a = extra(&hub, "b");
    let antigo = crate::store::now_ms() - 4 * 24 * 60 * 60 * 1000;
    let sql = "UPDATE donna_bot_sessions SET created_at=?2,last_used_at=?2 WHERE id=?1";
    hub.store.db.locked().execute(sql, rusqlite::params![a, antigo]).unwrap();
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    registrar(&hub, "b", &aba(&a), Desfecho::Done);
    actor.session_idle_close(&a);
    assert_eq!(sessions::get(&hub.store.db.locked(), &a).unwrap().unwrap().state.as_str(), "closed");
    let gaveta = hub.bot_json(&hub.store.bot("b").unwrap().unwrap())["recentReplies"].clone();
    assert_eq!(gaveta, json!([]), "a aba arquivada sozinha não deixa desfecho para trás");
}

const SEM_GRAVAR: &str = "CREATE TRIGGER sem_gravar BEFORE UPDATE ON entries BEGIN SELECT RAISE(ABORT, 'falha'); END";

#[tokio::test]
async fn parada_sem_gravar_tira_a_mensagem_da_fila_e_para_o_turno_da_aba() {
    let hub = fixture();
    let a = extra(&hub, "b");
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let da_a = queued(&mut actor, &aba(&a));
    let da_principal = queued(&mut actor, &Lane::main("b"));
    actor.lane = aba(&a);
    actor.turn = Some(1);
    hub.store.db.locked().execute(SEM_GRAVAR, []).unwrap();
    let erro = actor.stop_reply(PERSONAL, &aba(&a), SEM_CONFERIR).await.unwrap_err();
    assert!(erro.to_string().contains("stop_not_persisted"), "{erro}");
    assert!(actor.stop_requested, "o turno da aba para mesmo sem gravar o cancelamento");
    assert_eq!(actor.queue.len(), 1, "a mensagem da aba não roda depois; a da principal segue");
    assert!(matches!(&actor.queue[0], Queued::User { entry_id, .. } if *entry_id == da_principal));
    actor.requeue_unreserved_humans(std::slice::from_ref(&da_a));
    actor.queue.push_back(Queued::RestoreUser { entry_id: da_a.clone(), retry_at: None });
    actor.retry_queue_restore();
    assert_eq!(actor.queue.len(), 1, "reler a fila do banco não traz de volta a mensagem retida");
    let erro = actor.stop_reply(PERSONAL, &aba(&a), SEM_CONFERIR).await.unwrap_err();
    assert!(erro.to_string().contains("stop_not_persisted"), "a segunda tentativa ainda acha a mensagem: {erro}");
    hub.store.db.locked().execute("DROP TRIGGER sem_gravar", []).unwrap();
    let parada = actor.stop_reply(PERSONAL, &aba(&a), SEM_CONFERIR).await.unwrap();
    assert_eq!(parada["entryIds"], json!([da_a]));
    assert!(actor.retidas.is_empty(), "gravada a parada, nada fica retido");
    assert_eq!(status(&hub, &da_a), "cancelled");
    assert_eq!(status(&hub, &da_principal), "queued");
}

#[tokio::test]
async fn recomeco_com_parada_que_falha_ainda_faz_a_limpeza() {
    let hub = fixture();
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let main = Lane::main("b");
    actor.lane = main.clone();
    actor.pending_admission =
        Some(fork_admission::Pending::Recovery { lane: main.clone(), legacy: Some("admissionVersion".into()) });
    actor.handoff = Some("antiga".into());
    actor.handoff_chat = Some(main.clone());
    let revision = hub.store.space_conversation(PERSONAL, "b").unwrap().revision;
    let erro = actor.primary_restart("b", revision, &Autoridade::local()).await.unwrap_err();
    assert!(erro.to_string().contains("stop_not_persisted"), "{erro}");
    assert_eq!(actor.handoff, None, "a passagem antiga sai mesmo com a parada sem gravar");
    assert_eq!(actor.handoff_chat, None);
}

#[tokio::test]
async fn o_x_de_um_turno_que_ja_acabou_nao_para_o_turno_novo_da_aba() {
    let hub = fixture();
    let a = extra(&hub, "b");
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let antiga = queued(&mut actor, &aba(&a));
    let do_turno =
        hub.store.insert_entry(&aba(&a), EntryKind::User, 2, &json!({"text": "x", "status": "queued"})).unwrap().id;
    actor.lane = aba(&a);
    actor.turn = Some(2);
    let starting = vec![do_turno.clone()];
    hub.set_runtime("b", |r| {
        r.started_at = Some(200);
        r.starting = starting;
        r.message = Some(do_turno.clone());
    });
    let visto = Visto { turno: Turno::Viu(Some(100)), ate: crate::store::now_ms() };
    let parada = actor.stop_reply(PERSONAL, &aba(&a), visto).await.unwrap();
    assert_eq!(parada["stopRequested"], false, "o turno na tela já acabou; o que roda agora é outro");
    assert!(!actor.stop_requested);
    assert_eq!(status(&hub, &do_turno), "queued", "a mensagem do turno novo não vira cancelada");
    assert_eq!(status(&hub, &antiga), "cancelled", "a fila que o app via sai");
    let visto = Visto { turno: Turno::Viu(Some(200)), ate: crate::store::now_ms() };
    let parada = actor.stop_reply(PERSONAL, &aba(&a), visto).await.unwrap();
    assert_eq!(parada["stopRequested"], true, "o mesmo turno da tela para");
    assert!(actor.stop_requested);
}

#[tokio::test]
async fn o_x_nao_cancela_mensagem_que_chegou_depois_do_pedido() {
    let hub = fixture();
    let a = extra(&hub, "b");
    let mut actor = new_actor(hub.clone(), hub.store.bot("b").unwrap().unwrap().config);
    let nova = queued(&mut actor, &aba(&a));
    let criada = hub.store.entry(&nova).unwrap().created_at;
    let duravel =
        hub.store.insert_entry(&aba(&a), EntryKind::User, 1, &json!({"text": "x", "status": "queued"})).unwrap().id;
    let visto = Visto { turno: Turno::Viu(None), ate: criada - 1 };
    let parada = actor.stop_reply(PERSONAL, &aba(&a), visto).await.unwrap();
    assert_eq!(parada["entryIds"], json!([]));
    assert_eq!(status(&hub, &nova), "queued");
    assert_eq!(status(&hub, &duravel), "queued");
    assert_eq!(actor.queue.len(), 1, "a mensagem nova segue na fila");
    assert!(actor.retidas.is_empty());
}
