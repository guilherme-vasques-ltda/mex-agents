use super::*;
use crate::store::{EntryKind, Lane};
use serde_json::json;

fn hub_de_teste() -> (Arc<Hub>, std::path::PathBuf) {
    let dados = std::env::temp_dir().join(format!("open-contexto-{}", uuid::Uuid::new_v4()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(&dados).unwrap();
    }
    #[cfg(not(unix))]
    std::fs::create_dir(&dados).unwrap();
    let store = Store::open(&dados.join("hub.db")).unwrap();
    let cfg: BotConfig =
        serde_json::from_value(json!({"id": "bot-a", "name": "b", "backend": "claude", "cwd": "/tmp"})).unwrap();
    store.save_bot(&cfg).unwrap();
    let identidade = crate::remote::identity::Identity::load_or_create(&dados).unwrap();
    (Hub::new(store, "fixture".into(), identidade, "fixture".into(), 0), dados)
}

fn chat(hub: &Hub, account: &str) -> Chat {
    let row = hub.store.bot("bot-a").unwrap().unwrap();
    let lane = Lane::main("bot-a");
    let thread = open_chat::saved_thread(hub, &lane, account, "bot-a").unwrap();
    Chat {
        cfg: row.config,
        id: "bot-a".into(),
        space: String::new(),
        account: account.into(),
        bot: "bot-a".into(),
        thread,
    }
}

fn entries(hub: &Hub, session: Option<&str>) {
    let lane = Lane { chat: "bot-a".into(), session: session.map(str::to_owned) };
    hub.add_entry(&lane, EntryKind::User, 1, &json!({"text": "oi"})).unwrap();
}

fn count(hub: &Hub, session: Option<&str>) -> i64 {
    hub.store
        .db
        .locked()
        .query_row("SELECT COUNT(*) FROM entries WHERE bot_id = 'bot-a' AND session IS ?1", [session], |r| r.get(0))
        .unwrap()
}

fn kv(hub: &Hub, key: &str) -> Option<String> {
    hub.store.kv_read(key).unwrap()
}

fn clear_as(hub: &Arc<Hub>, account: &str, summary: bool) -> Result<Value> {
    let chat = chat(hub, account);
    let cutoff = hub
        .store
        .db
        .locked()
        .query_row("SELECT COALESCE(MAX(seq), 0) FROM entries WHERE bot_id = 'bot-a' AND session IS NULL", [], |r| {
            r.get(0)
        })
        .unwrap();
    let targets = open_chat::saved_threads(hub, &Lane::main("bot-a"), account, "bot-a").unwrap();
    let authority = Autoridade::capturar(hub, &Caller::Local).unwrap();
    apply_clear(
        hub,
        &authority,
        &chat,
        cutoff,
        (&targets, vinculo(hub, &targets), (summary && !targets.is_empty()).then_some("resumo")),
    )
}

fn vinculo(hub: &Hub, targets: &[(String, String)]) -> Option<Value> {
    let (key, _) = targets.iter().find(|(key, _)| key.ends_with(".hub-v4"))?;
    serde_json::from_str::<Value>(&kv(hub, key)?).ok().map(|session| session["binding"].clone())
}

fn resumo_de(hub: &Hub, account: &str) -> Option<Resumo> {
    serde_json::from_str(&kv(hub, &summary_key("bot-a", account))?).ok()
}

#[test]
fn clear_so_apaga_a_aba_e_a_conta_atuais() {
    let (hub, dir) = hub_de_teste();
    let main_a = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    let aba_a =
        open_chat::member_thread_key(&Lane { chat: "bot-a".into(), session: Some("aba2".into()) }, "conta-a", "bot-a");
    let aba_b =
        open_chat::member_thread_key(&Lane { chat: "bot-a".into(), session: Some("aba2".into()) }, "conta-b", "bot-a");
    for (key, thread) in [(&main_a, "t-a"), (&aba_a, "t-a2"), (&aba_b, "t-b2")] {
        hub.store.kv_set(key, thread).unwrap();
    }
    hub.store.kv_set(&summary_key("bot-a", "conta-b"), "resumo da conta b").unwrap();
    entries(&hub, None);
    entries(&hub, Some("aba2"));
    let outra_aba = count(&hub, Some("aba2"));
    assert!(outra_aba >= 1);

    let out = clear_as(&hub, "conta-a", true).unwrap();
    assert_eq!(out["cleared"], true);
    assert_eq!(count(&hub, None), 0, "a aba principal foi limpa");
    assert_eq!(count(&hub, Some("aba2")), outra_aba, "a outra aba fica");
    assert_eq!(kv(&hub, &main_a), None);
    assert_eq!(kv(&hub, &aba_a).as_deref(), Some("t-a2"), "outra aba da mesma conta fica");
    assert_eq!(kv(&hub, &aba_b).as_deref(), Some("t-b2"), "outra conta fica");
    assert_eq!(kv(&hub, &summary_key("bot-a", "conta-b")).as_deref(), Some("resumo da conta b"));
    assert_eq!(resumo_de(&hub, "conta-a").unwrap().text, "resumo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_quando_outra_conta_tem_a_aba_principal() {
    let (hub, dir) = hub_de_teste();
    let main_a = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    let main_b = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-b", "bot-a");
    hub.store.kv_set(&main_a, "t-a").unwrap();
    hub.store.kv_set(&main_b, "t-b").unwrap();
    entries(&hub, None);

    let error = clear_as(&hub, "conta-a", true).unwrap_err().to_string();
    assert_eq!(error, "clear_other_account");
    assert_eq!(count(&hub, None), 1, "nada foi apagado");
    assert_eq!(kv(&hub, &main_a).as_deref(), Some("t-a"));
    assert_eq!(kv(&hub, &main_b).as_deref(), Some("t-b"));
    assert_eq!(kv(&hub, &summary_key("bot-a", "conta-a")), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_se_a_thread_mudou_no_meio() {
    let (hub, dir) = hub_de_teste();
    let main_a = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    hub.store.kv_set(&main_a, "t-a").unwrap();
    entries(&hub, None);
    let chat = chat(&hub, "conta-a");
    let targets = open_chat::saved_threads(&hub, &Lane::main("bot-a"), "conta-a", "bot-a").unwrap();
    hub.store.kv_set(&main_a, "t-nova").unwrap();
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    let error = apply_clear(&hub, &authority, &chat, 1, (&targets, None, Some("resumo"))).unwrap_err().to_string();
    assert_eq!(error, "clear_thread_changed");
    assert_eq!(count(&hub, None), 1);
    assert_eq!(kv(&hub, &main_a).as_deref(), Some("t-nova"));
    assert_eq!(kv(&hub, &summary_key("bot-a", "conta-a")), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_sem_thread_e_com_historico_nao_apaga() {
    let (hub, dir) = hub_de_teste();
    entries(&hub, None);
    let error = clear_as(&hub, "conta-a", false).unwrap_err().to_string();
    assert_eq!(error, "clear_no_thread");
    assert_eq!(count(&hub, None), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_le_a_thread_das_ferramentas_do_hub_e_apaga_a_chave() {
    let (hub, dir) = hub_de_teste();
    let main_a = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    let ferramentas = format!("{main_a}.hub-v4");
    hub.store
        .kv_set(&ferramentas, r#"{"thread":"t-hub","fingerprint":"f","binding":{"person":"p","cutoff":0}}"#)
        .unwrap();
    entries(&hub, None);

    clear_as(&hub, "conta-a", true).unwrap();
    assert_eq!(count(&hub, None), 0);
    assert_eq!(kv(&hub, &ferramentas), None);
    let vinculo = json!({"person": "p", "cutoff": 0});
    assert_eq!(resumo_de(&hub, "conta-a").unwrap().binding, Some(vinculo.clone()));
    assert!(starting_point(&hub, "bot-a", "conta-a", Some(&vinculo)).is_some(), "mesmo vínculo recebe o resumo");
    assert!(starting_point(&hub, "bot-a", "conta-a", Some(&json!({"person": "q", "cutoff": 0}))).is_none());
    assert!(starting_point(&hub, "bot-a", "conta-a", Some(&json!({"person": "p", "cutoff": 3}))).is_none());
    assert!(starting_point(&hub, "bot-a", "conta-a", None).is_none(), "sem vínculo provado o resumo não vai");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_apaga_todas_as_chaves_resumidas_e_recusa_chave_nova() {
    let (hub, dir) = hub_de_teste();
    let base = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    hub.store.kv_set(&format!("{base}.hub-v2"), "t-v2").unwrap();
    hub.store.kv_set(&base, "t-base").unwrap();
    entries(&hub, None);
    let chat = chat(&hub, "conta-a");
    let targets = open_chat::saved_threads(&hub, &Lane::main("bot-a"), "conta-a", "bot-a").unwrap();
    assert_eq!(targets.len(), 2, "as duas threads entram no resumo");

    hub.store
        .kv_set(&format!("{base}.hub-v4"), r#"{"thread":"t-v4","fingerprint":"f","binding":{"person":"p","cutoff":0}}"#)
        .unwrap();
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    let error = apply_clear(&hub, &authority, &chat, 1, (&targets, None, Some("resumo"))).unwrap_err().to_string();
    assert_eq!(error, "clear_thread_changed", "thread que apareceu depois do resumo não é apagada");
    assert_eq!(count(&hub, None), 1);
    assert_eq!(kv(&hub, &base).as_deref(), Some("t-base"));

    hub.store.db.locked().execute("DELETE FROM kv WHERE k = ?1", [format!("{base}.hub-v4")]).unwrap();
    clear_as(&hub, "conta-a", true).unwrap();
    assert_eq!(kv(&hub, &format!("{base}.hub-v2")), None);
    assert_eq!(kv(&hub, &base), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_se_o_vinculo_da_thread_das_ferramentas_mudou() {
    let (hub, dir) = hub_de_teste();
    let base = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    let ferramentas = format!("{base}.hub-v4");
    hub.store
        .kv_set(&ferramentas, r#"{"thread":"t-hub","fingerprint":"f","binding":{"person":"p","cutoff":0}}"#)
        .unwrap();
    entries(&hub, None);
    let chat = chat(&hub, "conta-a");
    let targets = open_chat::saved_threads(&hub, &Lane::main("bot-a"), "conta-a", "bot-a").unwrap();
    let lido = vinculo(&hub, &targets);
    hub.store
        .kv_set(&ferramentas, r#"{"thread":"t-hub","fingerprint":"f","binding":{"person":"q","cutoff":0}}"#)
        .unwrap();
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    let error = apply_clear(&hub, &authority, &chat, 1, (&targets, lido, Some("resumo"))).unwrap_err().to_string();
    assert_eq!(error, "clear_thread_changed");
    assert_eq!(count(&hub, None), 1);
    assert!(kv(&hub, &ferramentas).is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_confere_o_bot_dono_e_nao_o_id_da_conversa() {
    let (hub, dir) = hub_de_teste();
    let mut chat = chat(&hub, "conta-a");
    chat.id = "conversa-x".into();
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    assert!(apply_clear(&hub, &authority, &chat, 0, (&[], None, None)).is_ok());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn resumo_grande_demais_e_recusado_sem_truncar() {
    assert_eq!(
        parse_summary(&format!("RESUMO:\n{}", "a".repeat(MAX_SUMMARY + 1))).unwrap_err().to_string(),
        "clear_summary_too_long"
    );
    assert_eq!(parse_summary("RESUMO:\nok\n").unwrap(), "ok");
    assert!(parse_summary("sem formato").is_err());
}
