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
    hub.add_entry(&lane, EntryKind::User, 1, &json!({"text": "oi", "status": "sent", "deliveredThread": "t-a"}))
        .unwrap();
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

fn v4(hub: &Hub, account: &str, thread: &str, person: &str) -> String {
    let key = format!("{}.hub-v4", open_chat::member_thread_key(&Lane::main("bot-a"), account, "bot-a"));
    let raw = json!({"thread": thread, "fingerprint": "f", "binding": {"person": person, "cutoff": 0}});
    hub.store.kv_set(&key, &raw.to_string()).unwrap();
    key
}

fn clear_as(hub: &Arc<Hub>, account: &str) -> Result<Value> {
    let chat = chat(hub, account);
    let (cutoff, source) = read_source(hub, &chat)?;
    let authority = Autoridade::capturar(hub, &Caller::Local).unwrap();
    apply_clear(hub, &authority, &chat, cutoff, (source.as_ref(), source.as_ref().map(|_| "resumo")))
}

fn resumo_de(hub: &Hub, account: &str) -> Option<Resumo> {
    serde_json::from_str(&kv(hub, &summary_key("bot-a", account))?).ok()
}

#[test]
fn clear_so_apaga_a_aba_e_a_conta_atuais() {
    let (hub, dir) = hub_de_teste();
    let main_a = v4(&hub, "conta-a", "t-a", "p");
    let aba_a =
        open_chat::member_thread_key(&Lane { chat: "bot-a".into(), session: Some("aba2".into()) }, "conta-a", "bot-a");
    let aba_b =
        open_chat::member_thread_key(&Lane { chat: "bot-a".into(), session: Some("aba2".into()) }, "conta-b", "bot-a");
    for (key, thread) in [(&aba_a, "t-a2"), (&aba_b, "t-b2")] {
        hub.store.kv_set(key, thread).unwrap();
    }
    hub.store.kv_set(&summary_key("bot-a", "conta-b"), "resumo da conta b").unwrap();
    entries(&hub, None);
    entries(&hub, Some("aba2"));
    let outra_aba = count(&hub, Some("aba2"));
    assert!(outra_aba >= 1);

    let out = clear_as(&hub, "conta-a").unwrap();
    assert_eq!(out["cleared"], true);
    assert_eq!(count(&hub, None), 0, "a aba principal foi limpa");
    assert_eq!(count(&hub, Some("aba2")), outra_aba, "a outra aba fica");
    assert_eq!(kv(&hub, &main_a), None);
    assert_eq!(kv(&hub, &aba_a).as_deref(), Some("t-a2"), "outra aba da mesma conta fica");
    assert_eq!(kv(&hub, &aba_b).as_deref(), Some("t-b2"), "outra conta fica");
    assert_eq!(kv(&hub, &summary_key("bot-a", "conta-b")).as_deref(), Some("resumo da conta b"));
    let vinculo = json!({"person": "p", "cutoff": 0});
    assert_eq!(resumo_de(&hub, "conta-a").unwrap().binding, vinculo);
    assert!(starting_point(&hub, "bot-a", "conta-a", Some(&vinculo)).is_some(), "mesmo vínculo recebe o resumo");
    assert!(starting_point(&hub, "bot-a", "conta-a", Some(&json!({"person": "q", "cutoff": 0}))).is_none());
    assert!(starting_point(&hub, "bot-a", "conta-a", Some(&json!({"person": "p", "cutoff": 3}))).is_none());
    assert!(starting_point(&hub, "bot-a", "conta-a", None).is_none(), "sem vínculo provado o resumo não vai");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_quando_outra_conta_tem_a_aba_principal() {
    let (hub, dir) = hub_de_teste();
    let main_a = v4(&hub, "conta-a", "t-a", "p");
    let main_b = v4(&hub, "conta-b", "t-b", "p");
    entries(&hub, None);

    let error = clear_as(&hub, "conta-a").unwrap_err().to_string();
    assert_eq!(error, "clear_other_account");
    assert_eq!(count(&hub, None), 1, "nada foi apagado");
    assert!(kv(&hub, &main_a).is_some() && kv(&hub, &main_b).is_some());
    assert_eq!(kv(&hub, &summary_key("bot-a", "conta-a")), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_thread_antiga_sem_vinculo() {
    for (sufixo, coexiste) in [("", false), (".hub-v2", false), (".hub-v2", true)] {
        let (hub, dir) = hub_de_teste();
        let base = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
        let antiga = format!("{base}{sufixo}");
        hub.store.kv_set(&antiga, "t-antiga").unwrap();
        if coexiste {
            v4(&hub, "conta-a", "t-v4", "p");
        }
        entries(&hub, None);
        let error = clear_as(&hub, "conta-a").unwrap_err().to_string();
        assert_eq!(error, "clear_legacy_thread", "{sufixo} {coexiste}");
        assert_eq!(count(&hub, None), 1);
        assert_eq!(kv(&hub, &antiga).as_deref(), Some("t-antiga"));
        assert_eq!(kv(&hub, &summary_key("bot-a", "conta-a")), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn clear_recusa_se_a_thread_ou_o_vinculo_mudou_no_meio() {
    for (thread, pessoa) in [("t-nova", "p"), ("t-a", "q")] {
        let (hub, dir) = hub_de_teste();
        let main_a = v4(&hub, "conta-a", "t-a", "p");
        entries(&hub, None);
        let chat = chat(&hub, "conta-a");
        let (cutoff, source) = read_source(&hub, &chat).unwrap();
        v4(&hub, "conta-a", thread, pessoa);
        let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
        let error =
            apply_clear(&hub, &authority, &chat, cutoff, (source.as_ref(), Some("resumo"))).unwrap_err().to_string();
        assert_eq!(error, "clear_thread_changed");
        assert_eq!(count(&hub, None), 1);
        assert!(kv(&hub, &main_a).is_some());
        assert_eq!(kv(&hub, &summary_key("bot-a", "conta-a")), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn clear_recusa_thread_que_apareceu_depois_da_leitura() {
    let (hub, dir) = hub_de_teste();
    let base = open_chat::member_thread_key(&Lane::main("bot-a"), "conta-a", "bot-a");
    v4(&hub, "conta-a", "t-a", "p");
    entries(&hub, None);
    let chat = chat(&hub, "conta-a");
    let (cutoff, source) = read_source(&hub, &chat).unwrap();
    hub.store.kv_set(&format!("{base}.hub-v2"), "t-antiga").unwrap();
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    let error =
        apply_clear(&hub, &authority, &chat, cutoff, (source.as_ref(), Some("resumo"))).unwrap_err().to_string();
    assert_eq!(error, "clear_thread_changed");
    assert_eq!(count(&hub, None), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_mensagem_depois_do_corte() {
    let (hub, dir) = hub_de_teste();
    v4(&hub, "conta-a", "t-a", "p");
    entries(&hub, None);
    let chat = chat(&hub, "conta-a");
    let (cutoff, source) = read_source(&hub, &chat).unwrap();
    entries(&hub, None);
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    let error =
        apply_clear(&hub, &authority, &chat, cutoff, (source.as_ref(), Some("resumo"))).unwrap_err().to_string();
    assert_eq!(error, "clear_messages_changed");
    assert_eq!(count(&hub, None), 2, "nada foi apagado");
    assert_eq!(kv(&hub, &summary_key("bot-a", "conta-a")), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_recusa_mensagem_sem_prova_de_entrega_a_thread_resumida() {
    let casos = [
        json!({"text": "x", "status": "queued"}),
        json!({"text": "x", "status": "sending"}),
        json!({"text": "x", "status": "failed"}),
        json!({"text": "x", "status": "cancelled"}),
        json!({"text": "x", "status": "novo"}),
        json!({"text": "x"}),
        json!({"text": "x", "status": "sent"}),
        json!({"text": "x", "status": "sent", "deliveredThread": "t-outra"}),
    ];
    for data in casos {
        let (hub, dir) = hub_de_teste();
        v4(&hub, "conta-a", "t-a", "p");
        entries(&hub, None);
        hub.add_entry(&Lane::main("bot-a"), EntryKind::User, 2, &data).unwrap();
        let error = clear_as(&hub, "conta-a").unwrap_err().to_string();
        assert_eq!(error, "clear_unproven_messages", "{data}");
        assert_eq!(count(&hub, None), 2, "nada foi apagado");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn clear_recusa_se_a_thread_trocou_depois_da_entrega() {
    let (hub, dir) = hub_de_teste();
    v4(&hub, "conta-a", "t-nova", "p");
    entries(&hub, None);
    let error = clear_as(&hub, "conta-a").unwrap_err().to_string();
    assert_eq!(error, "clear_unproven_messages");
    assert_eq!(count(&hub, None), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_so_apaga_resposta_gravada_com_a_thread_resumida() {
    let casos = [
        (json!({"text": "r", "final": true, "author": "bot-a", "thread": "t-a"}), true),
        (json!({"text": "r", "final": true, "author": "bot-a"}), false),
        (json!({"text": "Retorno dos pedidos", "final": true, "author": "bot-a", "thread": "t-outra"}), false),
    ];
    for (data, apaga) in casos {
        let (hub, dir) = hub_de_teste();
        v4(&hub, "conta-a", "t-a", "p");
        entries(&hub, None);
        hub.add_entry(&Lane::main("bot-a"), EntryKind::Agent, 1, &data).unwrap();
        let resultado = clear_as(&hub, "conta-a");
        if apaga {
            resultado.unwrap();
            assert_eq!(count(&hub, None), 0);
        } else {
            assert_eq!(resultado.unwrap_err().to_string(), "clear_unproven_messages", "{data}");
            assert_eq!(count(&hub, None), 2, "nada foi apagado");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn clear_recusa_tipo_sem_regra_de_prova_e_ignora_thought_e_tool() {
    for (kind, apaga) in [
        (EntryKind::Thought, true),
        (EntryKind::Tool, true),
        (EntryKind::Plan, false),
        (EntryKind::Permission, false),
        (EntryKind::Notice, false),
    ] {
        let (hub, dir) = hub_de_teste();
        v4(&hub, "conta-a", "t-a", "p");
        entries(&hub, None);
        hub.add_entry(&Lane::main("bot-a"), kind, 1, &json!({"text": "x"})).unwrap();
        let resultado = clear_as(&hub, "conta-a");
        if apaga {
            resultado.unwrap();
            assert_eq!(count(&hub, None), 0);
        } else {
            assert_eq!(resultado.unwrap_err().to_string(), "clear_unproven_messages");
            assert_eq!(count(&hub, None), 2, "nada foi apagado");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn clear_recusa_mensagem_com_anexo() {
    let (hub, dir) = hub_de_teste();
    v4(&hub, "conta-a", "t-a", "p");
    let data = json!({"text": "x", "status": "sent", "deliveredThread": "t-a", "attachments": [{"name": "a.txt"}]});
    hub.add_entry(&Lane::main("bot-a"), EntryKind::User, 1, &data).unwrap();
    assert_eq!(clear_as(&hub, "conta-a").unwrap_err().to_string(), "clear_unproven_messages");
    assert_eq!(count(&hub, None), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_sem_thread_e_com_historico_nao_apaga() {
    let (hub, dir) = hub_de_teste();
    entries(&hub, None);
    let error = clear_as(&hub, "conta-a").unwrap_err().to_string();
    assert_eq!(error, "clear_no_thread");
    assert_eq!(count(&hub, None), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clear_confere_o_bot_dono_e_nao_o_id_da_conversa() {
    let (hub, dir) = hub_de_teste();
    let mut chat = chat(&hub, "conta-a");
    chat.id = "conversa-x".into();
    let authority = Autoridade::capturar(&hub, &Caller::Local).unwrap();
    assert!(apply_clear(&hub, &authority, &chat, 0, (None, None)).is_ok());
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

#[test]
fn clear_recusa_a_aba_com_pdf_liberado_e_a_previa_fica_com_a_mensagem() {
    let (hub, dir) = hub_de_teste();
    v4(&hub, "conta-a", "t-a", "p");
    let root = crate::chat::uploads::root(&hub.store.bot("bot-a").unwrap().unwrap().config);
    let id = crate::chat::fork_attachments::test_upload(&root, true);
    let data = json!({"text": "anexo", "status": "sent", "deliveredThread": "t-a",
        "attachments": [{"id": id, "name": "extrato.pdf"}]});
    hub.add_entry(&Lane::main("bot-a"), EntryKind::User, 1, &data).unwrap();
    let error = clear_as(&hub, "conta-a").unwrap_err();
    assert_eq!(error.to_string(), "clear_unproven_messages");
    assert_eq!(count(&hub, None), 1, "a mensagem com o anexo fica");
    assert!(root.join(&id).exists(), "a prévia segue com a mensagem que a cita");
    let _ = std::fs::remove_dir_all(root.join(&id));
    let _ = std::fs::remove_dir_all(dir);
}
