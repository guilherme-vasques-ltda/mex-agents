//! Provas da conta própria do Composio contra uma API de mentira: nenhuma rede, nenhuma chave real.
use super::*;
use crate::{api::devices::Caller, remote::identity::Identity};
use axum::response::IntoResponse;
use std::sync::atomic::{AtomicUsize, Ordering};

const VALIDA: &str = "chave-ficticia-valida-A1b2";
const OUTRA: &str = "chave-ficticia-outra-Z9y8";
const REVOGADA: &str = "chave-ficticia-revogada-0000";
const SEM_FIM: &str = "chave-ficticia-sem-fim-0000";
const PESSOAL: &str = crate::fork::spaces::PERSONAL;

fn slot(prefixo: &str, space: &str) -> String {
    format!("{prefixo}/{space}")
}

/// A API de mentira: responde por chave e conta os pedidos de cada uma.
async fn api() -> (String, Arc<AtomicUsize>) {
    let pedidos = Arc::new(AtomicUsize::new(0));
    let contados = pedidos.clone();
    let app = axum::Router::new().fallback(move |req: axum::extract::Request| {
        let contados = contados.clone();
        async move {
            contados.fetch_add(1, Ordering::SeqCst);
            assert_eq!(req.uri().path(), "/connected_accounts");
            let chave = req.headers().get("x-api-key").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
            let consulta = req.uri().query().unwrap_or_default().to_owned();
            assert!(consulta.contains("account_type=ALL"), "sem account_type a API v3.1 devolve só as conexões privadas");
            let corpo = match chave.as_str() {
                VALIDA if consulta.contains("cursor=p2") => json!({"items": [
                    {"id": "ca_4", "toolkit": {"slug": "google_calendar"}, "status": "ACTIVE"}
                ], "next_cursor": null}),
                VALIDA => json!({"items": [
                    {"id": "ca_1", "toolkit": {"slug": "gmail"}, "status": "ACTIVE"},
                    {"id": "ca_2", "toolkit": {"slug": "gmail"}, "status": "EXPIRED"},
                    {"id": "ca_3", "toolkit": {"slug": "slack"}, "status": "INITIATED"},
                    {"id": "ca_5", "toolkit": {"slug": "com espaço"}, "status": "ACTIVE"},
                    {"id": "ca_6", "status": "ACTIVE"}
                ], "next_cursor": "p2"}),
                OUTRA => json!({"items": [{"id": "ca_9", "toolkit": {"slug": "notion"}, "status": "ACTIVE"}]}),
                SEM_FIM => json!({"items": [{"id": "ca_7", "toolkit": {"slug": "github"}, "status": "ACTIVE"}], "next_cursor": "mais"}),
                "fora-do-ar-0000" => {
                    return (axum::http::StatusCode::SERVICE_UNAVAILABLE, axum::Json(json!({}))).into_response();
                }
                // A recusa repete a chave no corpo: o Hub nunca o lê.
                _ => {
                    return (axum::http::StatusCode::UNAUTHORIZED, axum::Json(json!({"error": chave}))).into_response();
                }
            };
            axum::Json(corpo).into_response()
        }
    });
    let escuta = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", escuta.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(escuta, app).await.unwrap() });
    (url, pedidos)
}

fn hub_de_prova() -> Arc<Hub> {
    let dir = crate::store::private_fixture_dir("composio-propria");
    let store = Store::open(&dir.join("test.db")).unwrap();
    *store.secret_key.locked() = Some(Zeroizing::new(vec![7; 32]));
    Hub::new(store, "test".into(), Identity::load_or_create(&dir).unwrap(), "test".into(), 1)
}

async fn chamar(hub: &Arc<Hub>, url: &str, method: &str, body: Value) -> Result<Value> {
    cliente::TEST_API.scope(url.to_owned(), call(hub, &Caller::Local, method, body)).await
}

#[tokio::test]
async fn sem_chave_o_space_fica_no_modo_gerenciado() {
    let hub = hub_de_prova();
    let (url, pedidos) = api().await;
    let estado = chamar(&hub, &url, "composioPropria", json!({})).await.unwrap();
    assert_eq!(estado["modo"], "gerenciada");
    assert_eq!(estado["configurada"], false);
    assert_eq!(estado["spaceId"], PESSOAL);
    assert!(matches!(rota(&hub.store, PESSOAL).unwrap(), Rota::Gerenciada));
    assert_eq!(pedidos.load(Ordering::SeqCst), 0, "sem chave, nada vai ao Composio");
}

#[tokio::test]
async fn chave_valida_e_guardada_selada_e_lista_os_apps_por_conexao() {
    let hub = hub_de_prova();
    let (url, pedidos) = api().await;
    let salvo = chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": format!("  {VALIDA}\n")})).await.unwrap();
    assert_eq!(salvo["modo"], "propria");
    assert_eq!(salvo["configurada"], true);
    assert_eq!(salvo["final"], "A1b2");
    assert_eq!(
        salvo["apps"],
        json!([
            {"toolkit": "gmail", "nome": "Gmail", "ativas": 1, "expiradas": 1},
            {"toolkit": "google_calendar", "nome": "Google Calendar", "ativas": 1, "expiradas": 0},
        ]),
        "junta por app, segue a próxima página e deixa fora quem ainda está entrando e o slug estranho"
    );
    assert!(!salvo.to_string().contains(VALIDA), "a chave nunca volta ao app");
    let selada = hub.store.kv_read(&slot("composio-propria", PESSOAL)).unwrap().unwrap();
    assert!(!selada.contains(VALIDA), "a chave fica selada no cofre");
    assert_eq!(
        crate::market::vault::read(&hub.store, &slot("composio-propria", PESSOAL)).unwrap().as_deref(),
        Some(VALIDA)
    );
    let Rota::Propria { chave, .. } = rota(&hub.store, PESSOAL).unwrap() else { panic!("a chave da pessoa ganha") };
    assert_eq!(chave.as_str(), VALIDA);

    let antes = pedidos.load(Ordering::SeqCst);
    let estado = chamar(&hub, &url, "composioPropria", json!({})).await.unwrap();
    assert_eq!(estado, salvo, "a leitura recente da mesma chave serve à tela");
    assert_eq!(pedidos.load(Ordering::SeqCst), antes, "sem ir de novo ao Composio dentro da validade");
}

#[tokio::test]
async fn lista_que_passa_do_limite_de_paginas_e_erro_e_nada_e_guardado() {
    let hub = hub_de_prova();
    let (url, pedidos) = api().await;
    let erro = chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": SEM_FIM})).await.unwrap_err().to_string();
    assert!(erro.starts_with("resposta_invalida"), "{erro}");
    assert_eq!(pedidos.load(Ordering::SeqCst), cliente::MAX_PAGINAS, "para no limite em vez de seguir sem fim");
    assert!(
        hub.store.kv_read(&slot("composio-propria", PESSOAL)).unwrap().is_none(),
        "lista incompleta não guarda a chave"
    );
}

#[tokio::test]
async fn chave_recusada_nao_e_guardada_e_o_erro_nao_repete_a_chave() {
    let hub = hub_de_prova();
    let (url, _) = api().await;
    let erro = chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": REVOGADA})).await.unwrap_err().to_string();
    assert!(erro.starts_with("chave_recusada"), "{erro}");
    assert!(!erro.contains(REVOGADA));
    let erro =
        chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": "fora-do-ar-0000"})).await.unwrap_err().to_string();
    assert!(erro.starts_with("composio_indisponivel"), "{erro}");
    assert_eq!(hub.store.kv_read(&slot("composio-propria", PESSOAL)).unwrap(), None);
    for texto in ["curta", "com espaço no meio", "com\"aspas\"longas"] {
        let erro = chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": texto})).await.unwrap_err().to_string();
        assert!(erro.starts_with("chave_formato") && !erro.contains(texto), "{erro}");
    }
    let erro = chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": VALIDA, "extra": 1})).await.unwrap_err();
    assert!(erro.to_string().starts_with("pedido_invalido"));
}

#[tokio::test]
async fn chave_revogada_depois_de_guardada_e_erro_sem_volta_ao_gerenciado() {
    let hub = hub_de_prova();
    let (url, _) = api().await;
    let geracao = gravar(&hub.store, PESSOAL, REVOGADA).unwrap();
    let estado = chamar(&hub, &url, "composioPropria", json!({})).await.unwrap();
    assert_eq!(estado["modo"], "propria", "a chave guardada continua mandando");
    assert_eq!(estado["erro"], "chave_recusada");
    assert_eq!(estado["apps"], json!([]));
    assert!(!estado.to_string().contains(REVOGADA));
    assert!(!CACHE.locked().contains_key(&geracao));
    assert!(matches!(rota(&hub.store, PESSOAL).unwrap(), Rota::Propria { .. }));

    *hub.store.secret_key.locked() = None;
    let erro = rota(&hub.store, PESSOAL).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(erro.starts_with("cofre_trancado"), "cofre trancado é erro, nunca o modo gerenciado: {erro}");
}

#[tokio::test]
async fn cada_space_tem_a_sua_chave_e_remover_apaga_chave_e_cache() {
    let hub = hub_de_prova();
    let (url, _) = api().await;
    let snap = crate::api::dispatch(&hub, &Caller::Local, "donnaSpaces", json!({"hubId": hub.host_id})).await.unwrap();
    crate::api::dispatch(
        &hub,
        &Caller::Local,
        "donnaSpaceCreate",
        json!({"hubId": hub.host_id, "expectedRevision": snap["revision"], "name": "Cliente",
            "tile": {"color": "oceano", "style": "soft", "symbol": {"kind": "letters", "value": "CL"}}}),
    )
    .await
    .unwrap();
    let cliente = hub.store.spaces().unwrap().spaces.into_iter().find(|s| s.id != PESSOAL).unwrap().id;

    chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": VALIDA})).await.unwrap();
    let outro = chamar(&hub, &url, "composioPropriaSalvar", json!({"spaceId": cliente, "chave": OUTRA})).await.unwrap();
    assert_eq!(outro["apps"], json!([{"toolkit": "notion", "nome": "Notion", "ativas": 1, "expiradas": 0}]));
    let pessoal = chamar(&hub, &url, "composioPropria", json!({"spaceId": PESSOAL})).await.unwrap();
    assert_eq!(pessoal["final"], "A1b2", "a chave de um Space não vaza para o outro");
    let erro = chamar(&hub, &url, "composioPropria", json!({"spaceId": "nao-existe"})).await.unwrap_err();
    assert!(erro.to_string().contains("space_not_found"));

    let geracao = hub.store.kv_read(&format!("composio-propria.geracao/{cliente}")).unwrap().unwrap();
    assert!(CACHE.locked().contains_key(&geracao));
    *hub.store.secret_key.locked() = None;
    let removido = chamar(&hub, &url, "composioPropriaRemover", json!({"spaceId": cliente})).await.unwrap();
    assert_eq!(removido["modo"], "gerenciada", "remover funciona com o cofre trancado");
    assert_eq!(hub.store.kv_read(&format!("composio-propria/{cliente}")).unwrap(), None);
    assert_eq!(hub.store.kv_read(&format!("composio-propria.geracao/{cliente}")).unwrap(), None);
    assert!(!CACHE.locked().contains_key(&geracao), "o cache das conexões sai com a chave");
    assert!(matches!(rota(&hub.store, &cliente).unwrap(), Rota::Gerenciada));
    assert!(hub.store.kv_read(&slot("composio-propria", PESSOAL)).unwrap().is_some(), "o outro Space fica como estava");
}

#[tokio::test]
async fn trocar_a_chave_descarta_o_cache_da_anterior() {
    let hub = hub_de_prova();
    let (url, _) = api().await;
    chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": VALIDA})).await.unwrap();
    let primeira = hub.store.kv_read(&slot("composio-propria.geracao", PESSOAL)).unwrap().unwrap();
    let trocada = chamar(&hub, &url, "composioPropriaSalvar", json!({"chave": OUTRA})).await.unwrap();
    assert_eq!(trocada["final"], "Z9y8");
    assert!(!CACHE.locked().contains_key(&primeira));
    let estado = chamar(&hub, &url, "composioPropria", json!({})).await.unwrap();
    assert_eq!(estado["apps"][0]["toolkit"], "notion");
}

#[tokio::test]
async fn redirect_do_composio_nao_leva_a_chave_para_outra_origem() {
    let hub = hub_de_prova();
    let (destino, pedidos_destino) = api().await;
    let alvo = format!("{destino}/connected_accounts");
    let app =
        axum::Router::new().fallback(move || {
            let alvo = alvo.clone();
            async move {
                (axum::http::StatusCode::TEMPORARY_REDIRECT, [(axum::http::header::LOCATION, alvo)]).into_response()
            }
        });
    let escuta = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origem = format!("http://{}", escuta.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(escuta, app).await.unwrap() });

    let erro = chamar(&hub, &origem, "composioPropriaSalvar", json!({"chave": VALIDA})).await.unwrap_err().to_string();
    assert!(erro.starts_with("composio_indisponivel"), "um 3xx é falha, não é seguido: {erro}");
    assert_eq!(pedidos_destino.load(Ordering::SeqCst), 0, "a chave não chega à outra origem");
    assert_eq!(hub.store.kv_read(&slot("composio-propria", PESSOAL)).unwrap(), None);
}

#[test]
fn salvamento_que_termina_depois_da_exclusao_do_space_nao_recria_o_registro() {
    let hub = hub_de_prova();
    let excluido = "33333333-3333-4333-8333-333333333333";
    let erro = gravar(&hub.store, excluido, VALIDA).unwrap_err();
    assert!(erro.to_string().contains("space_not_found"), "{erro}");
    assert_eq!(hub.store.kv_read(&slot("composio-propria", excluido)).unwrap(), None);
    assert_eq!(hub.store.kv_read(&slot("composio-propria.geracao", excluido)).unwrap(), None);
}

#[test]
fn apagar_do_space_tira_chave_geracao_e_cache_so_daquele_space() {
    let hub = hub_de_prova();
    let geracao = gravar(&hub.store, PESSOAL, VALIDA).unwrap();
    CACHE.locked().insert(geracao.clone(), Lida { apps: Vec::new(), em: Instant::now() });
    let outro = "44444444-4444-4444-8444-444444444444";
    hub.store.kv_set(&slot("composio-propria", outro), "selada-ficticia").unwrap();
    apagar_do_space(&hub.store.db.locked(), PESSOAL).unwrap();
    assert_eq!(hub.store.kv_read(&slot("composio-propria", PESSOAL)).unwrap(), None);
    assert_eq!(hub.store.kv_read(&slot("composio-propria.geracao", PESSOAL)).unwrap(), None);
    assert!(!CACHE.locked().contains_key(&geracao));
    assert!(hub.store.kv_read(&slot("composio-propria", outro)).unwrap().is_some());
}

#[test]
fn so_este_computador_chama_os_metodos() {
    use crate::api::devices::permit;
    use crate::store::Scope;
    let aparelho = Caller::Device { key: "k".into(), scopes: vec![Scope::Control, Scope::Screen], autoridade: None };
    for metodo in METHODS {
        assert!(permit(&Caller::Local, metodo).is_ok());
        assert!(permit(&aparelho, metodo).is_err(), "{metodo} não pode vir de um aparelho pareado");
    }
}
