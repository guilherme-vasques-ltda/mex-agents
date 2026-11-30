//! D545: transporte, ator, transação e replay, só com fixtures em memória.
use super::*;
use crate::fork::sessoes::excluir::{self, Request};
use crate::fork::spaces::PERSONAL;

fn request(hub: &Hub, id: &str) -> Request {
    Request {
        hub_id: hub.host_id.clone(),
        space_id: PERSONAL.into(),
        bot_id: "b".into(),
        session_id: id.into(),
        expected_revision: revision(hub, id),
    }
}
fn body(r: &Request) -> Value {
    json!({"hubId":r.hub_id,"spaceId":r.space_id,"botId":r.bot_id,"sessionId":r.session_id,"expectedRevision":r.expected_revision})
}
async fn rpc(actor: &mut Actor, caller: &crate::api::devices::Caller, r: &Request) -> Result<Value> {
    let hub = actor.hub.clone();
    let mut commands = hub.test_bot_commands("b");
    let (done, _rx) = mpsc::unbounded_channel();
    let b = body(r);
    let request = crate::api::dispatch(&hub, caller, "sessionDelete", b);
    tokio::pin!(request);
    tokio::time::timeout(Duration::from_secs(2), async {
        tokio::select! {
            result = &mut request => result,
            command = commands.recv() => {
                actor.on_cmd(command.unwrap(), &done).await;
                request.await
            }
        }
    })
    .await
    .expect("o dispatcher e o ator devem responder sem espera")
}

#[tokio::test]
async fn excluir_extra_apaga_mensagens_atomicamente_preserva_memoria_rotinas_e_repete() {
    let (hub, dir) = fixture();
    let (id, sister) = (extra(&hub), extra(&hub));
    let own =
        hub.store.insert_entry(&lane(&id), EntryKind::User, 1, &json!({"text":"Apagar","status":"sent"})).unwrap();
    let trace = hub
        .store
        .insert_entry(&lane(&id), EntryKind::Tool, 1, &json!({"title":"Leitura","status":"completed"}))
        .unwrap();
    let other = hub
        .store
        .insert_entry(&lane(&sister), EntryKind::User, 2, &json!({"text":"Preservar","status":"sent"}))
        .unwrap();
    let main = hub
        .store
        .insert_entry(&Lane::main("b"), EntryKind::User, 3, &json!({"text":"Principal","status":"sent"}))
        .unwrap();
    let memory = hub
        .store
        .memory_write(|c, now, rev| {
            codync_mem::store::add(
                c,
                codync_mem::store::Writer::User,
                codync_mem::store::New { bot: Some("b"), text: "Memória preservada", room: None, evidence: &[] },
                now,
                rev,
            )
        })
        .unwrap();
    hub.routines.restore(&hub.store).unwrap();
    hub.routines
        .save(&hub, "b", &json!({"name":"Outra rotina","instruction":"Preservar","triggers":[{"type":"webhook"}]}))
        .unwrap();
    let routines = hub.store.kv_get("routines.v1");
    let memory_rev = hub.store.memory_rev();
    hub.store
        .kv_set(
            "turn.waiting.b",
            &json!({"phase":"finished","input":{"visibleSession":id,"text":"Apagar checkpoint"}}).to_string(),
        )
        .unwrap();
    let r = request(&hub, &id);
    let mut actor = actor_of(&hub);
    actor.lane = Lane::main("b");
    actor.turn = Some(42);
    let result = rpc(&mut actor, &crate::api::devices::Caller::Local, &r).await.unwrap();
    assert_eq!(result["sessionId"], id);
    assert_eq!(actor.turn, Some(42), "o turno de outra sessão continua");
    assert!(sessions::get(&hub.store.db.locked(), &id).unwrap().is_none());
    assert!(hub.store.entry(&own.id).is_none() && hub.store.entry(&trace.id).is_none());
    assert!(hub.store.entry(&other.id).is_some() && hub.store.entry(&main.id).is_some());
    assert_eq!(hub.store.memory_rev(), memory_rev);
    assert!(hub.store.kv_get("turn.waiting.b").is_none());
    let text = hub.store.memory_read(|c| codync_mem::store::get(c, memory.id)).unwrap().unwrap().text;
    assert_eq!(text, "Memória preservada");
    assert_eq!(hub.store.kv_get("routines.v1"), routines);
    assert_eq!(rpc(&mut actor, &crate::api::devices::Caller::Local, &r).await.unwrap(), result);
    let (d, _) = device(&hub);
    let (_, caller) = crate::fork::autoridade::autenticar(&hub, &d.key).unwrap();
    assert_eq!(rpc(&mut actor, &caller, &r).await.unwrap(), result);
    // Um produtor atrasado não pode recriar mensagens da sessão apagada.
    assert!(hub.store.insert_entry(&lane(&id), EntryKind::User, 4, &json!({"text":"atrasada"})).is_err());
    // Mesmo um cliente cujo cursor já passou da exclusão precisa limpar cache antigo.
    let db = hub.store.db.locked();
    let replay = excluir::catch_up(&db, PERSONAL, i64::MAX).unwrap();
    assert_eq!(replay, vec![result.clone()]);
    assert_eq!(excluir::catch_up(&db, "outro-space", 0).unwrap(), Vec::<Value>::new());
    drop(db);
    assert!(crate::fork::spaces::filter_event(&hub, "outro-space", result).is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_recusa_space_bot_id_principal_revisao_e_nao_altera_dados() {
    let (hub, dir) = fixture();
    let id = extra(&hub);
    let r = request(&hub, &id);
    let original =
        hub.store.insert_entry(&lane(&id), EntryKind::User, 1, &json!({"text":"Preservar","status":"sent"})).unwrap();
    let mut actor = actor_of(&hub);
    let mut cases = Vec::new();
    let mut bad = r.clone();
    bad.space_id = "outro-space".into();
    cases.push(bad);
    let mut bad = r.clone();
    bad.bot_id = "c".into();
    cases.push(bad);
    let mut bad = r.clone();
    bad.session_id = "id-trocado".into();
    cases.push(bad);
    let mut bad = r.clone();
    bad.session_id = "b".into();
    cases.push(bad);
    let mut bad = r.clone();
    bad.expected_revision += 1;
    cases.push(bad);
    let mut bad = r.clone();
    bad.hub_id = "outro-hub".into();
    cases.push(bad);
    for bad in cases {
        assert!(actor.session_delete(&bad, &Autoridade::local()).is_err());
        assert!(sessions::get(&hub.store.db.locked(), &id).unwrap().is_some());
        assert!(hub.store.entry(&original.id).is_some());
    }
    let mut other_actor = new_actor(hub.clone(), hub.store.bot("c").unwrap().unwrap().config);
    let mut cross_bot = r.clone();
    cross_bot.bot_id = "c".into();
    assert!(other_actor.session_delete(&cross_bot, &Autoridade::local()).is_err());
    let spaces = hub.store.spaces().unwrap();
    let created = crate::api::dispatch(
        &hub,
        &crate::api::devices::Caller::Local,
        "donnaSpaceCreate",
        json!({"hubId":hub.host_id,"expectedRevision":spaces.revision,"name":"Outro Space",
        "tile":{"color":"oceano","style":"filled","symbol":{"kind":"icon","value":"code"}}}),
    )
    .await
    .unwrap();
    let mut cross_space = body(&r);
    cross_space["spaceId"] = created["spaces"].as_array().unwrap().last().unwrap()["id"].clone();
    let denied = tokio::time::timeout(
        Duration::from_secs(1),
        crate::api::dispatch(&hub, &crate::api::devices::Caller::Local, "sessionDelete", cross_space),
    )
    .await
    .unwrap();
    assert!(denied.is_err(), "Space real diferente deve recusar no dispatcher");
    assert!(hub.store.entry(&original.id).is_some());
    // Não confundir outro bot/Space com repetição válida depois da exclusão.
    actor.session_delete(&r, &Autoridade::local()).unwrap();
    let mut bad = r.clone();
    bad.bot_id = "c".into();
    assert!(actor.session_delete(&bad, &Autoridade::local()).is_err());
    let mut bad = r.clone();
    bad.space_id = "outro-space".into();
    assert!(actor.session_delete(&bad, &Autoridade::local()).is_err());
    let mut bad = r.clone();
    bad.expected_revision += 1;
    assert!(actor.session_delete(&bad, &Autoridade::local()).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_recusa_execucao_fila_e_checkpoint_sem_parar_ou_apagar() {
    let (hub, dir) = fixture();
    let id = extra(&hub);
    let r = request(&hub, &id);
    let mut actor = actor_of(&hub);
    actor.lane = lane(&id);
    actor.turn = Some(1);
    let error = rpc(&mut actor, &crate::api::devices::Caller::Local, &r).await.unwrap_err();
    assert!(format!("{error:#}").contains("session_busy"));
    assert_eq!(actor.turn, Some(1));
    actor.turn = None;
    let queued_id = queued(&mut actor, &lane(&id), "Pendente");
    assert!(actor.session_delete(&r, &Autoridade::local()).is_err());
    assert!(hub.store.entry(&queued_id).is_some());
    // A fila restaurável também precisa impedir a exclusão (o durável confere).
    actor.queue.clear();
    assert!(actor.session_delete(&r, &Autoridade::local()).is_err());
    hub.store
        .db
        .locked()
        .execute("UPDATE entries SET data=json_set(data,'$.status','sent') WHERE id=?1", [&queued_id])
        .unwrap();
    hub.store.kv_set("turn.waiting.b", &json!({"phase":"waiting","input":{"visibleSession":id}}).to_string()).unwrap();
    assert!(actor.session_delete(&r, &Autoridade::local()).is_err());
    assert!(sessions::get(&hub.store.db.locked(), &id).unwrap().is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_reconfere_autoridade_original_e_nao_executa_pedido_expirado() {
    let (hub, dir) = fixture();
    let id = extra(&hub);
    let r = request(&hub, &id);
    let mut actor = actor_of(&hub);
    let (d, authority) = device(&hub);
    revoke(&hub, &d);
    assert!(actor.session_delete(&r, &authority).is_err());
    let (_, authority) = device(&hub);
    // Revogação no gancho imediatamente antes da Tx da escrita.
    let h = hub.clone();
    let d2 = d.clone();
    *hub.store.before_owner_write.locked() = Some(Box::new(move || {
        revoke(&h, &d2);
    }));
    assert!(actor.session_delete(&r, &authority).is_err());
    let (reply, answer) = tokio::sync::oneshot::channel();
    drop(answer);
    let (done, _rx) = mpsc::unbounded_channel();
    actor
        .on_cmd(Cmd::SessionDelete { request: Box::new(r), autoridade: Box::new(Autoridade::local()), reply }, &done)
        .await;
    assert!(sessions::get(&hub.store.db.locked(), &id).unwrap().is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_rollback_inclui_catalogo_mensagens_e_tombstone() {
    let (hub, dir) = fixture();
    let id = extra(&hub);
    let r = request(&hub, &id);
    let own =
        hub.store.insert_entry(&lane(&id), EntryKind::User, 1, &json!({"text":"Preservar","status":"sent"})).unwrap();
    hub.store.db.locked().execute_batch("CREATE TEMP TRIGGER reject_session_delete BEFORE DELETE ON donna_bot_sessions BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    let mut actor = actor_of(&hub);
    assert!(actor.session_delete(&r, &Autoridade::local()).is_err());
    assert!(hub.store.entry(&own.id).is_some());
    assert!(sessions::get(&hub.store.db.locked(), &id).unwrap().is_some());
    assert_eq!(excluir::catch_up(&hub.store.db.locked(), PERSONAL, 0).unwrap(), Vec::<Value>::new());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_recusa_bot_e_aparelho_sem_autoridade_no_dispatch() {
    let (hub, dir) = fixture();
    let id = extra(&hub);
    let r = request(&hub, &id);
    let binding = bindings::issue(&hub.store, "b", "b", "b", Some("acp-ponte")).unwrap();
    bindings::activate(&hub.store, &binding, "acp-ponte").unwrap();
    let mut servers = vec![json!({"env":[],"args":["mcp","remote","--context","original"]})];
    crate::fork::ponte_credencial::provisionar(&hub, "b", None, &binding, &mut servers).unwrap();
    let token = zeroize::Zeroizing::new(servers[0]["env"][0]["value"].as_str().unwrap().to_owned());
    let bot = hub.pontes.autenticar(&hub, &token).unwrap();
    assert!(crate::api::dispatch(&hub, &bot, "sessionDelete", body(&r)).await.is_err());
    assert!(
        crate::api::dispatch(
            &hub,
            &crate::api::devices::Caller::Device {
                key: "sem-origem".into(),
                scopes: vec![Scope::Control],
                autoridade: None
            },
            "sessionDelete",
            body(&r)
        )
        .await
        .is_err()
    );
    assert!(sessions::get(&hub.store.db.locked(), &id).unwrap().is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_preserva_checkpoint_finalizado_da_irma() {
    let (hub, dir) = fixture();
    let id = extra(&hub);
    let sister = extra(&hub);
    let checkpoint = json!({"phase":"finished","input":{"visibleSession":sister,"text":"Preservar irmã"}}).to_string();
    hub.store.kv_set("turn.waiting.b", &checkpoint).unwrap();
    let mut actor = actor_of(&hub);
    actor.session_delete(&request(&hub, &id), &Autoridade::local()).unwrap();
    assert_eq!(hub.store.kv_get("turn.waiting.b"), Some(checkpoint));
    assert!(sessions::get(&hub.store.db.locked(), &sister).unwrap().is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn excluir_extra_apaga_o_pdf_liberado_que_so_ela_cita() {
    let (hub, _dir) = fixture();
    let (id, sister) = (extra(&hub), extra(&hub));
    let root = crate::chat::uploads::root(&hub.store.bot("b").unwrap().unwrap().config);
    let only = crate::chat::fork_attachments::test_upload(&root, true);
    let shared = crate::chat::fork_attachments::test_upload(&root, true);
    let locked = crate::chat::fork_attachments::test_upload(&root, false);
    let plain = uuid::Uuid::new_v4().to_string();
    let _cleanup = Remove(vec![root.join(&shared), root.join(&plain)]);
    std::fs::create_dir_all(root.join(&plain)).unwrap();
    std::fs::write(root.join(&plain).join("nota.txt"), b"ficticio").unwrap();
    let cite = |ids: &[&String]| json!({"text":"anexo","status":"sent","attachments":ids.iter().map(|id| json!({"id":id,"name":"extrato.pdf"})).collect::<Vec<_>>()});
    hub.store.insert_entry(&lane(&id), EntryKind::User, 1, &cite(&[&only, &shared, &locked, &plain])).unwrap();
    hub.store.insert_entry(&lane(&sister), EntryKind::User, 2, &cite(&[&shared])).unwrap();
    let r = request(&hub, &id);
    let mut actor = actor_of(&hub);
    rpc(&mut actor, &crate::api::devices::Caller::Local, &r).await.unwrap();
    assert!(!root.join(&only).exists(), "o texto liberado que só a extra citava sai");
    assert!(root.join(&shared).exists(), "anexo ainda citado em outra aba fica");
    assert!(!root.join(&locked).exists(), "o PDF ainda trancado sai e não pode mais ser lido depois");
    assert!(root.join(&plain).exists(), "anexo sem senha fica como estava");
    let path = root.join(&locked).join("extrato.pdf");
    let late = crate::chat::fork_attachments::save_unlocked(&hub, "b", &path, b"{}", None);
    assert!(late.is_err(), "um desbloqueio atrasado não recria a prévia");
    assert!(!root.join(&locked).exists());
}

struct Remove(Vec<std::path::PathBuf>);

impl Drop for Remove {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Bot próprio do teste: a pasta de uploads não é dividida com outros testes do processo.
fn own_bot(hub: &Hub) -> (String, std::path::PathBuf, Remove) {
    let id = uuid::Uuid::new_v4().to_string();
    let cfg: BotConfig =
        serde_json::from_value(json!({"id": id, "name": "anexos", "backend": "claude", "cwd": "/tmp"})).unwrap();
    hub.store.save_bot(&cfg).unwrap();
    let root = crate::chat::uploads::root(&cfg);
    (id, root.clone(), Remove(vec![root]))
}

fn age(root: &std::path::Path, upload: &str, by: Duration) {
    let sidecar = root.join(upload).join(".mexerica-prepared.json");
    let file = std::fs::File::options().write(true).open(sidecar).unwrap();
    file.set_modified(std::time::SystemTime::now() - by).unwrap();
}

#[tokio::test]
async fn previa_liberada_de_envio_abortado_expira() {
    let (hub, _dir) = fixture();
    let (_, root, _cleanup) = own_bot(&hub);
    let abandoned = crate::chat::fork_attachments::test_upload(&root, true);
    let sent = crate::chat::fork_attachments::test_upload(&root, true);
    let locked = crate::chat::fork_attachments::test_upload(&root, false);
    let data = json!({"text":"anexo","status":"sent","attachments":[{"id":sent,"name":"extrato.pdf"}]});
    hub.store.insert_entry(&lane(&extra(&hub)), EntryKind::User, 1, &data).unwrap();
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(root.join(&abandoned).exists(), "prévia recente pode ser de um envio em curso");
    for upload in [&abandoned, &sent, &locked] {
        age(&root, upload, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    }
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&abandoned).exists(), "prévia sem mensagem depois do prazo sai");
    assert!(root.join(&sent).exists(), "prévia citada por uma mensagem fica");
    assert!(root.join(&locked).exists(), "PDF ainda trancado não tem texto em claro e fica");
}

#[tokio::test]
async fn varredura_apaga_a_previa_vencida_sem_novo_upload() {
    let (hub, _dir) = fixture();
    let (_, root, _cleanup) = own_bot(&hub);
    let (gone, _, gone_cleanup) = own_bot(&hub);
    let old = crate::chat::fork_attachments::test_upload(&root, true);
    let fresh = crate::chat::fork_attachments::test_upload(&root, true);
    let sent = crate::chat::fork_attachments::test_upload(&root, true);
    for upload in [&old, &sent] {
        age(&root, upload, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    }
    let data = json!({"text":"anexo","status":"sent","attachments":[{"id":sent,"name":"extrato.pdf"}]});
    hub.store.insert_entry(&lane(&extra(&hub)), EntryKind::User, 1, &data).unwrap();
    let leftover = crate::chat::fork_attachments::test_upload(&gone_cleanup.0[0], true);
    age(&gone_cleanup.0[0], &leftover, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    hub.store.db.locked().execute("UPDATE bots SET deleted = 1 WHERE id = ?1", [&gone]).unwrap();
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&old).exists(), "prévia vencida sai sem esperar outro upload");
    assert!(root.join(&fresh).exists(), "prévia dentro do prazo fica");
    assert!(root.join(&sent).exists(), "prévia citada por uma mensagem fica");
    assert!(!gone_cleanup.0[0].join(&leftover).exists(), "texto lido que sobrou na pasta de um bot excluído sai");
}

#[tokio::test]
async fn varredura_espera_o_envio_que_ja_conferiu_o_anexo() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let upload = crate::chat::fork_attachments::test_upload(&root, true);
    age(&root, &upload, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    let sweeper = Arc::new(std::sync::Mutex::new(None));
    let (other, slot) = (hub.clone(), sweeper.clone());
    let reached = crate::fork::sessoes::call_tests::interleave(&hub.store, "send_attachments", move || {
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        let store = other.clone();
        let handle = std::thread::spawn(move || {
            crate::chat::fork_attachments::sweep(&store.store);
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!done.load(std::sync::atomic::Ordering::SeqCst), "a varredura espera o envio gravar a mensagem");
        *slot.lock().unwrap() = Some(handle);
    });
    let nonce = uuid::Uuid::new_v4().to_string();
    let body = json!({"botId": bot, "text": "anexo", "clientNonce": nonce, "attachments": [upload]});
    let _ = crate::api::dispatch(&hub, &crate::api::devices::Caller::Local, "send", body).await;
    assert!(reached.load(std::sync::atomic::Ordering::SeqCst));
    sweeper.lock().unwrap().take().unwrap().join().unwrap();
    assert!(hub.store.find_by_nonce(&bot, &nonce).is_some(), "a mensagem foi gravada");
    assert!(root.join(&upload).exists(), "o anexo citado pela mensagem fica depois da varredura");
}

#[tokio::test]
async fn referencia_em_maiusculas_protege_o_anexo_e_o_envio_grava_minusculas() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let old = crate::chat::fork_attachments::test_upload(&root, true);
    let data = json!({"text":"anexo","status":"sent","attachments":[{"id":old.to_uppercase(),"name":"extrato.pdf"}]});
    hub.store.insert_entry(&lane(&extra(&hub)), EntryKind::User, 1, &data).unwrap();
    age(&root, &old, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(root.join(&old).exists(), "referência antiga em maiúsculas ainda cita o anexo");
    let fresh = crate::chat::fork_attachments::test_upload(&root, true);
    let nonce = uuid::Uuid::new_v4().to_string();
    let body = json!({"botId": bot, "text": "anexo", "clientNonce": nonce, "attachments": [fresh.to_uppercase()]});
    let _ = crate::api::dispatch(&hub, &crate::api::devices::Caller::Local, "send", body).await;
    let entry = hub.store.find_by_nonce(&bot, &nonce).expect("a mensagem foi gravada");
    assert_eq!(entry.data["attachments"][0]["id"], json!(fresh), "o envio grava o id em minúsculas");
    age(&root, &fresh, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(root.join(&fresh).exists());
}

#[tokio::test]
async fn previa_da_raiz_antiga_sai_na_varredura_e_desbloqueio_atrasado_e_recusado() {
    let (hub, _dir) = fixture();
    let id = uuid::Uuid::new_v4().to_string();
    let workspace = crate::agent::workspace::path(&id);
    let mut cfg: BotConfig = serde_json::from_value(
        json!({"id": id, "name": "anexos", "backend": "claude", "cwd": workspace.to_string_lossy()}),
    )
    .unwrap();
    hub.store.save_bot(&cfg).unwrap();
    let old_root = crate::chat::uploads::root(&cfg);
    let unlocked = crate::chat::fork_attachments::test_upload(&old_root, false);
    let late = crate::chat::fork_attachments::test_upload(&old_root, false);
    let path = |upload: &String| old_root.join(upload).join("extrato.pdf");
    let preview = serde_json::to_vec(
        &json!({"source":"extrato.pdf","unlocked":true,"preview":{"readAs":"pdf","code":"lido","text":"ficticio"}}),
    )
    .unwrap();
    crate::chat::fork_attachments::save_unlocked(&hub, &id, &path(&unlocked), &preview, None).unwrap();
    cfg.cwd = "/tmp".into();
    hub.store.save_bot(&cfg).unwrap();
    let new_root = crate::chat::uploads::root(&cfg);
    let _cleanup = Remove(vec![workspace, new_root.clone()]);
    assert_ne!(old_root, new_root);
    assert!(
        crate::chat::fork_attachments::save_unlocked(&hub, &id, &path(&late), &preview, None).is_err(),
        "um desbloqueio que termina depois da troca não grava na raiz antiga"
    );
    assert!(crate::chat::fork_attachments::needs_password(&path(&late)));
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(old_root.join(&unlocked).exists(), "dentro do prazo fica");
    age(&old_root, &unlocked, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!old_root.join(&unlocked).exists(), "texto lido da raiz antiga sai na varredura");
}

#[tokio::test]
async fn envio_com_previa_ja_varrida_e_recusado() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let upload = crate::chat::fork_attachments::test_upload(&root, true);
    age(&root, &upload, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&upload).exists());
    let nonce = uuid::Uuid::new_v4().to_string();
    let body = json!({"botId": bot, "text": "anexo", "clientNonce": nonce, "attachments": [upload]});
    assert!(crate::api::dispatch(&hub, &crate::api::devices::Caller::Local, "send", body).await.is_err());
    assert!(hub.store.find_by_nonce(&bot, &nonce).is_none(), "nada é enviado sem o texto lido");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn excluir_extra_nao_segura_emit_lock_enquanto_espera_a_barreira() {
    let (hub, _dir) = fixture();
    let id = extra(&hub);
    let root = crate::chat::uploads::root(&hub.store.bot("b").unwrap().unwrap().config);
    let only = crate::chat::fork_attachments::test_upload(&root, true);
    let data = json!({"text":"anexo","status":"sent","attachments":[{"id":only,"name":"extrato.pdf"}]});
    hub.store.insert_entry(&lane(&id), EntryKind::User, 1, &data).unwrap();
    let (held, wait) = std::sync::mpsc::channel();
    let other = hub.clone();
    let holder = std::thread::spawn(move || {
        let _boundary = other.store.memory_boundary.locked();
        held.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let _emit = other.emit_lock.locked();
    });
    wait.recv().unwrap();
    let r = request(&hub, &id);
    let mut actor = actor_of(&hub);
    let done = tokio::time::timeout(Duration::from_secs(10), rpc(&mut actor, &crate::api::devices::Caller::Local, &r));
    done.await.expect("a exclusão não trava contra quem segura a barreira e pede o emit_lock").unwrap();
    holder.join().unwrap();
    assert!(!root.join(&only).exists());
}

fn locked_upload(root: &std::path::Path) -> (String, std::path::PathBuf) {
    let upload = crate::chat::fork_attachments::test_upload(root, false);
    let path = root.join(&upload).join("extrato.pdf");
    (upload, path)
}

fn preview() -> Vec<u8> {
    serde_json::to_vec(
        &json!({"source":"extrato.pdf","unlocked":true,"preview":{"readAs":"pdf","code":"lido","text":"ficticio"}}),
    )
    .unwrap()
}

fn recorded(hub: &Hub, root: &std::path::Path, upload: &str) -> Option<String> {
    hub.store.kv_get(&format!("fork.attachments.unlocked.{}", root.join(upload).display()))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desbloqueio_com_autoridade_nao_trava_e_registra_no_inventario() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let (upload, path) = locked_upload(&root);
    let (done, wait) = std::sync::mpsc::channel();
    let (other, at) = (hub.clone(), path.clone());
    std::thread::spawn(move || {
        let saved =
            crate::chat::fork_attachments::save_unlocked(&other, &bot, &at, &preview(), Some(&Autoridade::local()));
        done.send(saved.map_err(|error| error.to_string())).unwrap();
    });
    let saved = wait.recv_timeout(Duration::from_secs(20)).expect("o desbloqueio com autoridade não trava");
    saved.unwrap();
    assert!(!crate::chat::fork_attachments::needs_password(&path), "o texto lido foi gravado");
    assert_eq!(recorded(&hub, &root, &upload).as_deref(), root.to_str());
    age(&root, &upload, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&upload).exists());
    assert_eq!(recorded(&hub, &root, &upload), None, "a pasta apagada sai do inventário");
}

#[tokio::test]
async fn falha_ao_gravar_o_inventario_faz_o_desbloqueio_falhar() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let (upload, path) = locked_upload(&root);
    hub.store
        .db
        .locked()
        .execute_batch(
            "CREATE TRIGGER sem_inventario BEFORE INSERT ON kv WHEN NEW.k LIKE 'fork.attachments.unlocked.%'
             BEGIN SELECT RAISE(ABORT, 'inventário indisponível'); END;",
        )
        .unwrap();
    assert!(crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), None).is_err());
    assert!(
        crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), Some(&Autoridade::local()))
            .is_err()
    );
    assert!(crate::chat::fork_attachments::needs_password(&path), "sem inventário, o texto lido não vai ao disco");
    assert_eq!(recorded(&hub, &root, &upload), None);
}

#[tokio::test]
async fn falha_de_leitura_nao_tira_a_pasta_do_inventario() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let aged = crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60);
    let (first, path) = locked_upload(&root);
    crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), None).unwrap();
    age(&root, &first, aged);
    hub.store.db.locked().execute_batch("ALTER TABLE kv RENAME TO kv_fora").unwrap();
    crate::chat::fork_attachments::sweep(&hub.store);
    hub.store.db.locked().execute_batch("ALTER TABLE kv_fora RENAME TO kv").unwrap();
    assert!(recorded(&hub, &root, &first).is_some(), "inventário ilegível não perde o registro");
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&first).exists());
    assert_eq!(recorded(&hub, &root, &first), None, "a passada seguinte confirma que a pasta saiu");
    let (upload, path) = locked_upload(&root);
    crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), None).unwrap();
    age(&root, &upload, aged);
    let sidecar = root.join(&upload).join(".mexerica-prepared.json");
    let saved = std::fs::read(&sidecar).unwrap();
    std::fs::remove_file(&sidecar).unwrap();
    std::fs::create_dir(&sidecar).unwrap();
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(root.join(&upload).exists());
    assert!(recorded(&hub, &root, &upload).is_some(), "prévia ilegível não tira a pasta do inventário");
    std::fs::remove_dir(&sidecar).unwrap();
    std::fs::write(&sidecar, saved).unwrap();
    age(&root, &upload, aged);
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&upload).exists());
    assert_eq!(recorded(&hub, &root, &upload), None);
}

#[tokio::test]
async fn mesmo_id_em_duas_raizes_fica_com_duas_entradas_e_colisao_e_recusada() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let (other_bot, other_root, _other_cleanup) = own_bot(&hub);
    let (upload, path) = locked_upload(&root);
    std::fs::create_dir_all(other_root.join(&upload)).unwrap();
    for name in ["extrato.pdf", ".mexerica-prepared.json"] {
        std::fs::copy(root.join(&upload).join(name), other_root.join(&upload).join(name)).unwrap();
    }
    let other_path = other_root.join(&upload).join("extrato.pdf");
    crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), None).unwrap();
    crate::chat::fork_attachments::save_unlocked(&hub, &other_bot, &other_path, &preview(), None).unwrap();
    assert_eq!(recorded(&hub, &root, &upload).as_deref(), root.to_str());
    assert_eq!(
        recorded(&hub, &other_root, &upload).as_deref(),
        other_root.to_str(),
        "o mesmo id não apaga o outro registro"
    );
    let aged = crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60);
    age(&root, &upload, aged);
    age(&other_root, &upload, aged);
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&upload).exists(), "as duas prévias saem na varredura");
    assert!(!other_root.join(&upload).exists(), "as duas prévias saem na varredura");
    assert_eq!(recorded(&hub, &root, &upload), None);
    assert_eq!(recorded(&hub, &other_root, &upload), None);
    let (taken, path) = locked_upload(&root);
    let key = format!("fork.attachments.unlocked.{}", root.join(&taken).display());
    hub.store.kv_set(&key, "/outra/raiz").unwrap();
    assert!(crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), None).is_err());
    assert!(crate::chat::fork_attachments::needs_password(&path), "colisão recusada não grava o texto lido");
    assert_eq!(hub.store.kv_get(&key).as_deref(), Some("/outra/raiz"), "o registro existente não é sobrescrito");
}

#[tokio::test]
async fn pasta_de_uploads_inacessivel_mantem_o_registro() {
    let (hub, _dir) = fixture();
    let (bot, root, _cleanup) = own_bot(&hub);
    let (upload, path) = locked_upload(&root);
    crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &preview(), None).unwrap();
    age(&root, &upload, crate::chat::fork_attachments::UNSENT_TTL + Duration::from_secs(60));
    let away = root.with_extension("fora");
    let _away = Remove(vec![away.clone()]);
    std::fs::rename(&root, &away).unwrap();
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(recorded(&hub, &root, &upload).is_some(), "pasta sumida não tira o registro");
    std::fs::rename(&away, &root).unwrap();
    crate::chat::fork_attachments::sweep(&hub.store);
    assert!(!root.join(&upload).exists(), "quando a pasta volta, a prévia vencida sai");
    assert_eq!(recorded(&hub, &root, &upload), None);
}
