#![allow(clippy::unwrap_used)]
//! Fronteiras das propostas do catálogo: nada nasce sem o dono, o bot não escolhe endereço nem bots, e a aprovação
//! reconfere cartão, prazo, Space, bots e ficha. Dados sintéticos; nenhuma rede, nenhum cofre real.
use super::{call_method, tools};
use crate::LockExt;
use crate::api::devices::Caller;
use crate::fork::conectores::oauth_binding::Origin;
use crate::fork::spaces::PERSONAL;
use crate::hub::Hub;
use crate::market::connectors;
use crate::store::{BotConfig, now_ms};
use serde_json::{Value, json};
use std::sync::Arc;

fn hub() -> Arc<Hub> {
    crate::fork::conectores::oauth_binding::tests::hub()
}

fn bot(hub: &Arc<Hub>, id: &str, space: &str) -> tokio::sync::mpsc::UnboundedReceiver<crate::agent::bot::Cmd> {
    let cfg: BotConfig = serde_json::from_value(json!({
        "id": id, "name": id, "spaceId": space, "backend": "fixture", "command": "true", "cwd": "/tmp",
        "forkEditor": {"engineAccountId": "conta-sintetica"}}))
    .unwrap();
    hub.store.save_bot(&cfg).unwrap();
    let comandos = hub.test_bot_commands(id);
    hub.store
        .db
        .locked()
        .execute(
            "INSERT OR IGNORE INTO donna_space_conversations(id,space_id,bot_id,title,revision,is_primary) VALUES(?1,?2,?1,'fixture',7,1)",
            rusqlite::params![id, space],
        )
        .unwrap();
    comandos
}

async fn novo_space(hub: &Arc<Hub>, nome: &str) -> String {
    let atual = hub.store.spaces().unwrap();
    let r = crate::api::dispatch(
        hub,
        &Caller::Local,
        "donnaSpaceCreate",
        json!({"hubId": hub.host_id, "expectedRevision": atual.revision, "name": nome,
            "tile": {"color": "oceano", "style": "soft", "symbol": {"kind": "letters", "value": "TR"}}}),
    )
    .await
    .unwrap();
    r["spaces"].as_array().unwrap().last().unwrap()["id"].as_str().unwrap().to_owned()
}

fn ferramenta(hub: &Arc<Hub>, bot: &str, name: &str, args: &Value) -> anyhow::Result<Value> {
    crate::market::requests::call(hub, bot, name, args)
}

fn cartao(hub: &Hub, id: &str) -> Value {
    let entry = hub.store.entry(id).unwrap();
    json!({"entryId": entry.id, "revisao": entry.rev, "proposta": entry.data["catalogProposal"]})
}

async fn responder(hub: &Arc<Hub>, caller: &Caller, metodo: &str, corpo: Value) -> anyhow::Result<Value> {
    Ok(call_method(hub, caller, metodo, &corpo).await?.unwrap())
}

fn propor_linear(hub: &Arc<Hub>, bot: &str) -> Value {
    let r = ferramenta(hub, bot, "propose_connection", &json!({"serviceId": "linear", "reason": "Ver as tarefas"}))
        .unwrap();
    assert_eq!(r["status"], "waitingForOwner");
    cartao(hub, r["proposalId"].as_str().unwrap())
}

fn aprovacao(c: &Value, bots: &[&str]) -> Value {
    json!({"entryId": c["entryId"], "revisao": c["revisao"], "tipo": "linear.oficial_oauth", "bots": bots})
}

/// Cartão pendente de conexão ao Linear na conversa principal de `bot`, para o teste-porta do dono.
pub(crate) fn cartao_de_conexao(hub: &Hub, bot: &str) -> Value {
    hub.store
        .db
        .locked()
        .execute(
            "INSERT OR IGNORE INTO donna_space_conversations(id,space_id,bot_id,title,revision,is_primary) VALUES(?1,?2,?1,'fixture',7,1)",
            rusqlite::params![bot, PERSONAL],
        )
        .unwrap();
    let ficha = crate::fork::conectores::catalogo_servicos::servico("linear").unwrap();
    let proposta = json!({"protocol": super::PROTOCOLO, "kind": "connection", "status": "pending", "botId": bot,
        "spaceId": PERSONAL, "serviceId": ficha.id, "title": ficha.nome, "digest": super::digest_da_ficha(ficha).unwrap(),
        "chatId": bot, "tipos": []});
    let (_, entry, _) = hub
        .store
        .insert_entry_once(
            &format!("proposta-sintetica:{bot}"),
            &crate::store::Lane::main(bot),
            crate::store::EntryKind::Notice,
            0,
            &json!({"text": "Motivo sintético", "catalogProposal": proposta}),
        )
        .unwrap();
    json!({"entryId": entry.id, "revisao": entry.rev})
}

fn erro<T: std::fmt::Debug>(r: anyhow::Result<T>) -> String {
    r.unwrap_err().to_string()
}

fn contas(hub: &Hub) -> usize {
    connectors(&hub.store).unwrap().len()
}

fn ligadas(hub: &Hub, bot: &str) -> Vec<String> {
    hub.store.bot(bot).unwrap().unwrap().config.connectors
}

#[test]
fn as_tres_ferramentas_so_aceitam_o_id_do_catalogo_e_o_motivo() {
    for t in tools() {
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        assert!(props.keys().all(|k| ["serviceId", "catalogId", "reason"].contains(&k.as_str())), "{t}");
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
    }
}

#[tokio::test]
async fn o_bot_so_lista_e_propoe_e_nada_nasce_sem_o_dono() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let lista = ferramenta(&hub, "ajudante", "list_catalog", &json!({})).unwrap();
    assert!(lista["servicos"].as_array().unwrap().iter().any(|s| s["id"] == "linear"));
    assert!(lista["skills"].as_array().unwrap().iter().any(|s| s["id"] == "brainstorming"));
    for extra in [
        json!({"serviceId": "linear", "reason": "x", "url": "https://mcp.example.invalid"}),
        json!({"serviceId": "linear", "reason": "x", "scope": "admin"}),
        json!({"serviceId": "linear", "reason": "x", "headers": {"Authorization": "x"}}),
        json!({"serviceId": "linear", "reason": "x", "bots": ["ajudante"]}),
        json!({"serviceId": "linear", "reason": "x", "liberacoes": []}),
    ] {
        assert!(
            erro(ferramenta(&hub, "ajudante", "propose_connection", &extra)).starts_with("proposta_argumento_invalido")
        );
    }
    let fora = ferramenta(
        &hub,
        "ajudante",
        "propose_connection",
        &json!({"serviceId": "https://mcp.example.invalid", "reason": "x"}),
    );
    assert!(erro(fora).starts_with("servico_fora_do_catalogo"));
    let skill = ferramenta(&hub, "ajudante", "propose_skill", &json!({"catalogId": "nao-existe", "reason": "x"}));
    assert!(erro(skill).starts_with("skill_fora_do_catalogo"));
    let c = propor_linear(&hub, "ajudante");
    assert_eq!(c["proposta"]["status"], "pending");
    assert_eq!(c["proposta"]["botId"], "ajudante");
    assert_eq!(c["proposta"]["chatId"], "ajudante");
    assert_eq!(contas(&hub), 0, "propor não cria conta");
    assert_eq!(ligadas(&hub, "ajudante"), Vec::<String>::new());
}

#[tokio::test]
async fn so_o_dono_aprova_com_o_cartao_atual_e_repetir_nao_cria_outra_conta() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let _outro = bot(&hub, "outro", PERSONAL);
    let c = propor_linear(&hub, "ajudante");
    let sem_autoridade = Caller::Device { key: "aparelho".into(), scopes: vec![], autoridade: None };
    assert!(responder(&hub, &sem_autoridade, "marketPropostaAprovar", aprovacao(&c, &["ajudante"])).await.is_err());
    let ponte = Caller::Ponte {
        bot: "ajudante".into(),
        sessao: "binding".into(),
        origem: crate::fork::ponte_credencial::Origem::ficticia(),
    };
    assert!(
        responder(&hub, &ponte, "marketPropostaAprovar", aprovacao(&c, &["ajudante"])).await.is_err(),
        "a ferramenta do bot nunca aprova o próprio cartão"
    );
    let mut velho = aprovacao(&c, &["ajudante"]);
    velho["revisao"] = json!(c["revisao"].as_i64().unwrap() - 1);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaAprovar", velho).await).starts_with("proposta_alterada")
    );
    let sem_bots = aprovacao(&c, &[]);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaAprovar", sem_bots).await).starts_with("bots_obrigatorio")
    );
    assert_eq!(contas(&hub), 0);

    let r = responder(&hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&c, &["ajudante"])).await.unwrap();
    assert_eq!(r["proposta"]["status"], "approved");
    let conta = r["proposta"]["result"]["contaId"].as_str().unwrap().to_owned();
    assert_eq!(r["proposta"]["result"]["proximoPasso"], "entrar");
    assert_eq!(contas(&hub), 1);
    assert_eq!(ligadas(&hub, "ajudante"), std::slice::from_ref(&conta));
    assert!(ligadas(&hub, "outro").is_empty(), "só o bot que o dono marcou ganha a conta");

    let de_novo = responder(&hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&c, &["ajudante", "outro"])).await;
    assert_eq!(de_novo.unwrap()["proposta"]["status"], "approved");
    assert_eq!(contas(&hub), 1, "repetir a aprovação não cria a segunda conta");
    assert!(ligadas(&hub, "outro").is_empty(), "cartão respondido não liga mais bots");
    let recusa = responder(
        &hub,
        &Caller::Local,
        "marketPropostaRecusar",
        json!({"entryId": c["entryId"], "revisao": r["revisao"]}),
    );
    assert!(erro(recusa.await).starts_with("proposta_concluida"));
}

/// O app do dono pareado, com Control, autenticado pelo canal.
fn aparelho(hub: &Arc<Hub>) -> (Caller, String) {
    use crate::store::{Device, DeviceSource, Scope};
    let device = Device {
        key: "mac-proposta".into(),
        name: "Mac".into(),
        platform: "macos".into(),
        source: DeviceSource::Local,
        grant_id: None,
        scopes: vec![Scope::Control],
        lease_until: None,
        created_at: now_ms(),
        last_seen_at: None,
    };
    hub.store.put_device(&device).unwrap();
    let (_, mac) = crate::fork::autoridade::autenticar(hub, &device.key).unwrap();
    (mac, device.key)
}

fn antes_da_gravacao(hub: &Arc<Hub>, f: impl FnOnce() + Send + 'static) {
    *hub.store.before_owner_write.lock().unwrap() = Some(Box::new(f));
}

#[tokio::test]
async fn cartao_mudado_antes_da_gravacao_desfaz_conta_e_vinculos() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let (mac, _) = aparelho(&hub);
    let c = propor_linear(&hub, "ajudante");
    let id = c["entryId"].as_str().unwrap().to_owned();
    {
        let hub2 = hub.clone();
        let id = id.clone();
        antes_da_gravacao(&hub, move || {
            let data = hub2.store.entry(&id).unwrap().data;
            hub2.set_entry(&id, &data).unwrap();
        });
    }
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", aprovacao(&c, &["ajudante"])).await;
    assert!(erro(r).starts_with("proposta_alterada"));
    assert_eq!(contas(&hub), 0, "nenhuma conta sobra de uma aprovação desfeita");
    assert!(ligadas(&hub, "ajudante").is_empty(), "nenhum vínculo sobra");
    assert_eq!(cartao(&hub, &id)["proposta"]["status"], "pending");
    let atual = cartao(&hub, &id);
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", aprovacao(&atual, &["ajudante"])).await.unwrap();
    assert_eq!(r["proposta"]["status"], "approved");
    assert_eq!(contas(&hub), 1);
    assert_eq!(ligadas(&hub, "ajudante"), vec![r["proposta"]["result"]["contaId"].as_str().unwrap().to_owned()]);
}

#[tokio::test]
async fn revogacao_antes_da_gravacao_nao_liga_skill_nem_baixa_o_cartao() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let _outro = bot(&hub, "outro", PERSONAL);
    let (mac, chave) = aparelho(&hub);
    let r = ferramenta(&hub, "ajudante", "propose_skill", &json!({"catalogId": "brainstorming", "reason": "Ideias"}))
        .unwrap();
    let id = r["proposalId"].as_str().unwrap().to_owned();
    let c = cartao(&hub, &id);
    let skills = |bot: &str| hub.store.bot(bot).unwrap().unwrap().config.skills;
    let antes = (skills("ajudante"), skills("outro"));
    {
        let hub2 = hub.clone();
        antes_da_gravacao(&hub, move || {
            hub2.revoke_device(&chave).unwrap();
        });
    }
    let corpo = json!({"entryId": c["entryId"], "revisao": c["revisao"], "bots": ["ajudante", "outro"]});
    assert!(crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", corpo).await.is_err());
    assert_eq!((skills("ajudante"), skills("outro")), antes, "aparelho revogado não liga a skill em bot nenhum");
    assert_eq!(cartao(&hub, &id)["proposta"]["status"], "pending");
    assert!(!skill_instalada(&hub), "aparelho revogado não deixa a skill instalada nem a pasta");
}

/// Registrada no catálogo ou com a pasta no disco.
fn skill_instalada(hub: &Hub) -> bool {
    let registrada = crate::fork::skill_catalog::open_catalog(&hub.store, || Ok(())).unwrap()["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["id"] == "brainstorming" && i["installed"] == true);
    registrada || hub.store.skills_root.join("brainstorming").exists()
}

#[tokio::test]
async fn cartao_de_skill_mudado_antes_da_gravacao_nao_deixa_skill_instalada() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let (mac, _) = aparelho(&hub);
    let r = ferramenta(&hub, "ajudante", "propose_skill", &json!({"catalogId": "brainstorming", "reason": "Ideias"}))
        .unwrap();
    let id = r["proposalId"].as_str().unwrap().to_owned();
    let c = cartao(&hub, &id);
    assert!(c["proposta"]["revisao"].as_str().is_some_and(|r| !r.is_empty()), "o cartão mostra a revisão");
    assert!(c["proposta"]["arquivos"].as_array().is_some_and(|a| a.iter().any(|f| f["path"] == "SKILL.md")));
    {
        let hub2 = hub.clone();
        let id = id.clone();
        antes_da_gravacao(&hub, move || {
            let data = hub2.store.entry(&id).unwrap().data;
            hub2.set_entry(&id, &data).unwrap();
        });
    }
    let corpo = json!({"entryId": c["entryId"], "revisao": c["revisao"], "bots": ["ajudante"]});
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", corpo).await;
    assert!(erro(r).starts_with("proposta_alterada"));
    assert!(!skill_instalada(&hub), "CAS falho no commit não deixa a skill instalada nem a pasta");
    assert_eq!(hub.store.bot("ajudante").unwrap().unwrap().config.skills, Vec::<String>::new());
    let atual = cartao(&hub, &id);
    let corpo = json!({"entryId": atual["entryId"], "revisao": atual["revisao"], "bots": ["ajudante"]});
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", corpo).await.unwrap();
    assert_eq!(r["proposta"]["status"], "approved");
    assert!(skill_instalada(&hub));
}

#[tokio::test]
async fn prazo_vencido_entre_a_leitura_e_o_commit_e_recusado_no_commit() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let (mac, _) = aparelho(&hub);
    let c = propor_linear(&hub, "ajudante");
    let id = c["entryId"].as_str().unwrap().to_owned();
    {
        let hub2 = hub.clone();
        let id = id.clone();
        antes_da_gravacao(&hub, move || {
            let antigo = now_ms() - super::PRAZO_MS - 1;
            hub2.store
                .db
                .locked()
                .execute("UPDATE entries SET created_at=?2 WHERE id=?1", rusqlite::params![id, antigo])
                .unwrap();
        });
    }
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", aprovacao(&c, &["ajudante"])).await;
    assert!(erro(r).starts_with("proposta_vencida"));
    assert_eq!(contas(&hub), 0);
    assert_eq!(ligadas(&hub, "ajudante"), Vec::<String>::new());
    assert_eq!(cartao(&hub, &id)["proposta"]["status"], "pending");
}

#[tokio::test]
async fn bot_que_propos_removido_antes_do_commit_e_recusado_no_commit() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let _outro = bot(&hub, "outro", PERSONAL);
    let (mac, _) = aparelho(&hub);
    let c = propor_linear(&hub, "ajudante");
    let id = c["entryId"].as_str().unwrap().to_owned();
    {
        let hub2 = hub.clone();
        antes_da_gravacao(&hub, move || {
            hub2.store.db.locked().execute("UPDATE bots SET deleted=1 WHERE id='ajudante'", []).unwrap();
        });
    }
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaAprovar", aprovacao(&c, &["outro"])).await;
    assert!(erro(r).starts_with("bot_removido"));
    assert_eq!(contas(&hub), 0);
    assert_eq!(ligadas(&hub, "outro"), Vec::<String>::new());
    assert_eq!(cartao(&hub, &id)["proposta"]["status"], "pending");
}

#[test]
fn efeito_que_falha_desfaz_a_conta_aprovada() {
    let hub = hub();
    let pedido = crate::market::contas::Pedido {
        servico: "linear",
        tipo: "linear.oficial_oauth",
        space: PERSONAL,
        nome: None,
        nome_primeira: None,
        liberacoes: None,
        aceita_credencial_com_escrita: false,
    };
    let r = crate::market::contas::conectar_aprovado(&hub.store, &pedido, "cartao-sintetico", |_, _| {
        anyhow::bail!("falha sintética")
    });
    assert_eq!(erro(r), "falha sintética");
    assert_eq!(contas(&hub), 0);
}

#[tokio::test]
async fn bot_fora_do_pessoal_nao_propoe_skill_e_cartao_so_oferece_login() {
    let hub = hub();
    let space = novo_space(&hub, "Trabalho").await;
    let _longe = bot(&hub, "longe", &space);
    let r = ferramenta(&hub, "longe", "propose_skill", &json!({"catalogId": "brainstorming", "reason": "Ideias"}));
    assert_eq!(r.unwrap_err().to_string(), "skills_personal_only");
    let lista = ferramenta(&hub, "longe", "list_catalog", &json!({})).unwrap();
    assert_eq!(lista["skills"], json!([]));
    assert!(!skill_instalada(&hub));
    let c = propor_linear(&hub, "longe");
    let tipos = c["proposta"]["tipos"].as_array().unwrap();
    assert!(!tipos.is_empty() && tipos.iter().all(|t| t["auth"] == "entrar"), "o cartão não oferece jeito por chave");
}

#[tokio::test]
async fn prazo_space_bots_e_ficha_sao_reconferidos_na_aprovacao() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let space = novo_space(&hub, "Trabalho").await;
    let _longe = bot(&hub, "longe", &space);

    let c = propor_linear(&hub, "ajudante");
    let longe = responder(&hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&c, &["longe"])).await;
    assert!(erro(longe).starts_with("conta_de_outro_space"));
    let repetido =
        responder(&hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&c, &["ajudante", "ajudante"])).await;
    assert!(erro(repetido).starts_with("bots_repetidos"));
    let mut tipo = aprovacao(&c, &["ajudante"]);
    tipo["tipo"] = json!("linear.inventado");
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaAprovar", tipo).await).starts_with("tipo_indisponivel")
    );

    let id = c["entryId"].as_str().unwrap();
    let mut data = hub.store.entry(id).unwrap().data;
    data["catalogProposal"]["digest"] = json!("0000");
    hub.set_entry(id, &data).unwrap();
    let mudou = cartao(&hub, id);
    let r = responder(&hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&mudou, &["ajudante"])).await;
    assert!(erro(r).starts_with("proposta_desatualizada"), "ficha diferente da aprovada pede nova proposta");

    let c = propor_linear(&hub, "ajudante");
    let id = c["entryId"].as_str().unwrap();
    let antigo = now_ms() - super::PRAZO_MS - 1;
    hub.store
        .db
        .locked()
        .execute("UPDATE entries SET created_at=?2 WHERE id=?1", rusqlite::params![id, antigo])
        .unwrap();
    let vencida =
        responder(&hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&cartao(&hub, id), &["ajudante"])).await;
    assert!(erro(vencida).starts_with("proposta_vencida"));
    assert_eq!(contas(&hub), 0);
}

#[tokio::test]
async fn recusar_baixa_o_cartao_sem_criar_nada() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let c = propor_linear(&hub, "ajudante");
    let corpo = json!({"entryId": c["entryId"], "revisao": c["revisao"]});
    let r = responder(&hub, &Caller::Local, "marketPropostaRecusar", corpo.clone()).await.unwrap();
    assert_eq!(r["proposta"]["status"], "declined");
    assert_eq!(
        responder(&hub, &Caller::Local, "marketPropostaRecusar", corpo).await.unwrap()["proposta"]["status"],
        "declined"
    );
    let aprovar = responder(
        &hub,
        &Caller::Local,
        "marketPropostaAprovar",
        aprovacao(&cartao(&hub, c["entryId"].as_str().unwrap()), &["ajudante"]),
    );
    assert!(erro(aprovar.await).starts_with("proposta_concluida"));
    assert_eq!(contas(&hub), 0);
}

#[tokio::test]
async fn skill_aprovada_instala_texto_e_liga_so_nos_bots_marcados() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let _outro = bot(&hub, "outro", PERSONAL);
    let r = ferramenta(&hub, "ajudante", "propose_skill", &json!({"catalogId": "brainstorming", "reason": "Ideias"}))
        .unwrap();
    let c = cartao(&hub, r["proposalId"].as_str().unwrap());
    assert_eq!(c["proposta"]["kind"], "skill");
    let instalada = |hub: &Hub| {
        crate::fork::skill_catalog::open_catalog(&hub.store, || Ok(())).unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "brainstorming" && i["installed"] == true)
    };
    assert!(!instalada(&hub), "propor não instala");
    let r = responder(
        &hub,
        &Caller::Local,
        "marketPropostaAprovar",
        json!({"entryId": c["entryId"], "revisao": c["revisao"], "bots": ["ajudante"]}),
    )
    .await
    .unwrap();
    assert_eq!(r["proposta"]["status"], "approved");
    assert!(instalada(&hub));
    let skills = |bot: &str| hub.store.bot(bot).unwrap().unwrap().config.skills;
    assert!(skills("ajudante").contains(&"brainstorming".to_owned()));
    assert!(!skills("outro").contains(&"brainstorming".to_owned()));
    assert!(ligadas(&hub, "ajudante").is_empty(), "skill não dá acesso a conta nenhuma");
}

/// Dois passos do login pelo cartão sem rede: a reserva da tentativa (início) e a candidata (retorno do navegador),
/// cada um na transação que sela as contas, como fazem o início e o retorno de verdade.
fn reservar_login(hub: &Hub, entry: &str, tentativa: &str) -> anyhow::Result<()> {
    let reserva = super::login::Reserva::de_teste(entry, tentativa, None);
    crate::market::update_connectors_com(
        &hub.store,
        |all| {
            let c = all.iter_mut().find(|c| c.cartao.as_deref() == Some(entry)).unwrap();
            c.candidata = None;
            c.oauth.get_or_insert_with(Default::default);
            Ok(c.clone())
        },
        |db, c| super::login::reservar(db, &reserva, c).map(|_| ()),
    )
    .map(|_| ())
}

fn candidatar_login(hub: &Hub, entry: &str, tentativa: &str, token: &str, agora: i64) -> anyhow::Result<String> {
    candidatar_login_de(hub, entry, tentativa, token, agora, &Origin::Local)
}

fn candidatar_login_de(
    hub: &Hub,
    entry: &str,
    tentativa: &str,
    token: &str,
    agora: i64,
    origem: &Origin,
) -> anyhow::Result<String> {
    use crate::fork::conectores::conta_do_cartao::{self, Licenca};
    let reserva = super::login::Reserva::de_teste(entry, tentativa, None);
    let id = connectors(&hub.store)?.into_iter().find(|c| c.cartao.as_deref() == Some(entry)).unwrap().id;
    let (_, cand) = conta_do_cartao::com_licenca(Licenca::Candidatar(id.clone()), || {
        crate::market::update_connectors_com(
            &hub.store,
            |all| {
                let c = all.iter_mut().find(|c| c.id == id).unwrap();
                let cand = conta_do_cartao::candidatar(c, tentativa, origem, &json!({"access_token": token}), agora)?;
                Ok((c.clone(), cand))
            },
            |db, (c, _)| super::login::candidatar(db, &reserva, c).map(|_| ()),
        )
    })?;
    Ok(cand.geracao)
}

fn conta_do(hub: &Hub, entry: &str) -> crate::market::Connector {
    connectors(&hub.store).unwrap().into_iter().find(|c| c.cartao.as_deref() == Some(entry)).unwrap()
}

async fn aprovado(hub: &Arc<Hub>, bot_id: &str) -> String {
    let c = propor_linear(hub, bot_id);
    responder(hub, &Caller::Local, "marketPropostaAprovar", aprovacao(&c, &[bot_id])).await.unwrap();
    c["entryId"].as_str().unwrap().to_owned()
}

fn confirmacao(hub: &Hub, entry: &str, geracao: &str, confirmar: bool) -> Value {
    json!({"entryId": entry, "revisao": hub.store.entry(entry).unwrap().rev, "geracao": geracao, "confirmar": confirmar})
}

fn avisos_de_login(hub: &Hub, bot_id: &str) -> usize {
    hub.store
        .entries_since(0, 10_000)
        .unwrap()
        .iter()
        .filter(|e| e.bot_id == bot_id && !e.data["catalogProposalLogin"].is_null())
        .count()
}

#[tokio::test]
async fn login_pelo_cartao_fica_candidata_ate_o_dono_confirmar_e_desfazer_so_apaga_a_propria_geracao() {
    let hub = hub();
    let mut comandos = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "entrando");
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-candidata", now_ms()).unwrap();

    let conta = conta_do(&hub, &entry);
    assert!(!conta.oauth.as_ref().unwrap().signed_in(), "a candidata não vira token ativo");
    let publica = conta.public().to_string();
    assert!(!publica.contains("fixture-candidata"), "a tela nunca vê os tokens da candidata");
    assert_ne!(conta.public()["auth"], "signedIn");
    assert_eq!(conta.public()["login"]["estado"], "confirmar");
    let c = cartao(&hub, &entry);
    assert_eq!(c["proposta"]["login"]["estado"], "confirmar");
    assert_eq!(c["proposta"]["login"]["geracao"], geracao.as_str());
    assert!(!c.to_string().contains("fixture-candidata"));

    let outra = confirmacao(&hub, &entry, "geracao-de-outra-tentativa", true);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", outra).await)
            .starts_with("login_alterado")
    );
    let mut velha = confirmacao(&hub, &entry, &geracao, true);
    velha["revisao"] = json!(velha["revisao"].as_i64().unwrap() - 1);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", velha).await)
            .starts_with("proposta_alterada")
    );
    assert_eq!(conta_do(&hub, &entry).candidata.as_ref().map(|c| c.geracao.clone()), Some(geracao.clone()));

    let desfazer = confirmacao(&hub, &entry, &geracao, false);
    responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", desfazer).await.unwrap();
    assert!(conta_do(&hub, &entry).candidata.is_none());
    let c = cartao(&hub, &entry);
    assert_eq!(c["proposta"]["login"]["estado"], "entrar");
    assert_eq!(c["proposta"]["result"]["proximoPasso"], "entrar");
    assert!(!conta_do(&hub, &entry).oauth.as_ref().unwrap().signed_in());
    assert_eq!(avisos_de_login(&hub, "ajudante"), 1, "o bot fica sabendo que o dono desfez");

    reservar_login(&hub, &entry, "tentativa-fixture-0002").unwrap();
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0002", "fixture-confirmada", now_ms()).unwrap();
    while comandos.try_recv().is_ok() {}
    let confirmar = confirmacao(&hub, &entry, &geracao, true);
    let r = responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", confirmar.clone()).await.unwrap();
    assert_eq!(r["proposta"]["login"]["estado"], "conectado");
    assert_eq!(r["proposta"]["result"]["proximoPasso"], "pronto");
    let conta = conta_do(&hub, &entry);
    assert!(conta.candidata.is_none());
    assert_eq!(conta.oauth.as_ref().unwrap().access_token, "fixture-confirmada");
    assert!(ligadas(&hub, "ajudante").contains(&conta.id));
    assert!(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", confirmar).await.is_err());
    assert_eq!(avisos_de_login(&hub, "ajudante"), 2, "um aviso por decisão do dono");
    while let Ok(cmd) = comandos.try_recv() {
        let nome = match cmd {
            crate::agent::bot::Cmd::RefreshTools => continue,
            crate::agent::bot::Cmd::Send { .. } => "Send",
            crate::agent::bot::Cmd::Routine(_) => "Routine",
            crate::agent::bot::Cmd::BotRequest(_) => "BotRequest",
            _ => "outro",
        };
        panic!("o aviso não abre turno: {nome}");
    }
}

#[tokio::test]
async fn retorno_de_outra_tentativa_ou_com_cartao_mudado_nao_grava_candidata() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    assert!(candidatar_login(&hub, &entry, "tentativa-fixture-0002", "fixture-x", now_ms()).is_err());
    assert!(conta_do(&hub, &entry).candidata.is_none(), "outra tentativa não grava nada");

    let conta = conta_do(&hub, &entry).id;
    let mut cfg = hub.store.bot("ajudante").unwrap().unwrap().config;
    cfg.connectors.retain(|c| *c != conta);
    hub.store.save_bot(&cfg).unwrap();
    assert!(candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms()).is_err());
    assert!(conta_do(&hub, &entry).candidata.is_none(), "conta fora do bot aprovado não grava nada");
}

#[tokio::test]
async fn prazo_do_cartao_vencido_recusa_o_retorno() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let mut data = hub.store.entry(&entry).unwrap().data;
    data["catalogProposal"]["result"]["aprovadoEm"] = json!(now_ms() - super::PRAZO_MS - 1);
    hub.set_entry(&entry, &data).unwrap();
    assert!(
        erro(candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms()))
            .starts_with("proposta_vencida")
    );
    assert!(conta_do(&hub, &entry).candidata.is_none());
}

#[tokio::test]
async fn candidata_vencida_nao_e_promovida_e_some_no_desbloqueio() {
    use crate::fork::conectores::conta_do_cartao::{self, CONFIRMAR_POR_MS};
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let antiga = now_ms() - CONFIRMAR_POR_MS - 1;
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-vencida", antiga).unwrap();
    let confirmar = confirmacao(&hub, &entry, &geracao, true);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", confirmar).await)
            .starts_with("login_alterado")
    );
    let conta = conta_do(&hub, &entry);
    assert!(conta.candidata.is_none() && !conta.oauth.as_ref().unwrap().signed_in(), "vencida não vira token ativo");
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "entrar");

    reservar_login(&hub, &entry, "tentativa-fixture-0002").unwrap();
    candidatar_login(&hub, &entry, "tentativa-fixture-0002", "fixture-vencida", antiga).unwrap();
    conta_do_cartao::limpar_vencidas(&hub.store).unwrap();
    assert!(conta_do(&hub, &entry).candidata.is_none());
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "entrar");
}

#[tokio::test]
async fn conta_do_cartao_nao_ganha_tokens_nem_muda_configuracao_por_outro_caminho() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    let id = conta_do(&hub, &entry).id;
    let direto = crate::market::update_connectors(&hub.store, |all| {
        let c = all.iter_mut().find(|c| c.id == id).unwrap();
        crate::market::oauth::store_tokens(c, &json!({"access_token": "fixture-direto"}));
        Ok(())
    });
    assert!(erro(direto).starts_with("conta_do_cartao"));
    let atual = conta_do(&hub, &entry);
    let por_vinculo = crate::fork::conectores::oauth_binding::change(
        &hub.store,
        &atual,
        None,
        || Ok(()),
        |c| {
            crate::market::oauth::store_tokens(
                c,
                &json!({"access_token": "fixture-vinculo", "refresh_token": "fixture-r"}),
            );
            Ok(())
        },
    );
    assert!(
        erro(por_vinculo).starts_with("conta_do_cartao"),
        "login Microsoft, renovação e proxy gravam por este caminho"
    );
    let campos = crate::api::dispatch(
        &hub,
        &Caller::Local,
        "credentialUpdateConnector",
        json!({"id": id, "fields": {"Authorization": "fixture"}}),
    )
    .await;
    assert!(campos.is_err(), "a chave ou o cabeçalho não entram por fora do cartão");
    let conta = conta_do(&hub, &entry);
    assert!(conta.oauth.as_ref().is_none_or(|o| !o.signed_in()));
    assert!(conta.headers.is_empty() && conta.env.is_empty());
}

#[tokio::test]
async fn entrar_e_confirmar_so_pelo_dono() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms()).unwrap();
    let sem_control = Caller::Device { key: "aparelho".into(), scopes: vec![], autoridade: None };
    let ponte = Caller::Ponte {
        bot: "ajudante".into(),
        sessao: "binding".into(),
        origem: crate::fork::ponte_credencial::Origem::ficticia(),
    };
    for caller in [&sem_control, &ponte] {
        let entrar = json!({"entryId": entry, "revisao": hub.store.entry(&entry).unwrap().rev, "tentativa": "tentativa-fixture-0003"});
        assert!(crate::api::dispatch(&hub, caller, "marketPropostaEntrar", entrar).await.is_err());
        let confirmar = confirmacao(&hub, &entry, &geracao, true);
        assert!(crate::api::dispatch(&hub, caller, "marketPropostaConfirmarLogin", confirmar).await.is_err());
    }
    let conta = conta_do(&hub, &entry);
    assert_eq!(conta.candidata.as_ref().map(|c| c.geracao.clone()), Some(geracao));
    assert!(!conta.oauth.as_ref().unwrap().signed_in());
}

#[tokio::test]
async fn revogacao_antes_da_gravacao_nao_confirma_o_login() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let (mac, key) = aparelho(&hub);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms()).unwrap();
    let revogou = Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let (revoker, revogou) = (hub.clone(), revogou.clone());
        antes_da_gravacao(&hub, move || {
            revoker.revoke_device(&key).unwrap();
            revogou.store(true, std::sync::atomic::Ordering::SeqCst);
        });
    }
    let r = crate::api::dispatch(&hub, &mac, "marketPropostaConfirmarLogin", confirmacao(&hub, &entry, &geracao, true))
        .await;
    assert!(r.is_err());
    assert!(revogou.load(std::sync::atomic::Ordering::SeqCst), "a revogação rodou na fronteira da gravação");
    let conta = conta_do(&hub, &entry);
    assert_eq!(conta.candidata.as_ref().map(|c| c.geracao.clone()), Some(geracao));
    assert!(!conta.oauth.as_ref().unwrap().signed_in());
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "confirmar");
}

#[tokio::test]
async fn aparelho_que_iniciou_o_login_revogado_depois_do_retorno_nao_confirma() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let (mac, key) = aparelho(&hub);
    let origem = Origin::capture(&hub, &mac).unwrap();
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let geracao = candidatar_login_de(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms(), &origem).unwrap();
    hub.revoke_device(&key).unwrap();
    let confirmar = confirmacao(&hub, &entry, &geracao, true);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", confirmar).await).contains("revogada")
    );
    let conta = conta_do(&hub, &entry);
    assert_eq!(conta.candidata.as_ref().map(|c| c.geracao.clone()), Some(geracao));
    assert!(!conta.oauth.as_ref().unwrap().signed_in());
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "confirmar");
}

#[tokio::test]
async fn conta_ligada_a_bot_que_o_cartao_nao_mostrou_nao_confirma() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let _outro = bot(&hub, "outro", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms()).unwrap();
    let id = conta_do(&hub, &entry).id;
    let mut cfg = hub.store.bot("outro").unwrap().unwrap().config;
    cfg.connectors.push(id);
    hub.store.save_bot(&cfg).unwrap();
    let confirmar = confirmacao(&hub, &entry, &geracao, true);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", confirmar).await)
            .starts_with("conta_do_cartao")
    );
    assert!(!conta_do(&hub, &entry).oauth.as_ref().unwrap().signed_in());
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "confirmar");
}

#[tokio::test]
async fn login_pendente_nao_e_apagado_por_outro_inicio_e_cancelar_depois_do_retorno_derruba_a_confirmacao() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    reservar_login(&hub, &entry, "tentativa-fixture-0001").unwrap();
    let geracao = candidatar_login(&hub, &entry, "tentativa-fixture-0001", "fixture-x", now_ms()).unwrap();
    assert!(erro(reservar_login(&hub, &entry, "tentativa-fixture-0002")).starts_with("login_pendente"));
    assert_eq!(conta_do(&hub, &entry).candidata.as_ref().map(|c| c.geracao.clone()), Some(geracao.clone()));

    super::login::cancelar(&hub, &Caller::Local, "tentativa-fixture-0009").unwrap();
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "confirmar", "outra tentativa não muda nada");
    assert!(conta_do(&hub, &entry).candidata.is_some(), "outra tentativa não apaga a candidata");
    super::login::cancelar(&hub, &Caller::Local, "tentativa-fixture-0001").unwrap();
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "entrar");
    assert!(conta_do(&hub, &entry).candidata.is_none(), "o cancelamento apaga a candidata da tentativa");
    let confirmar = confirmacao(&hub, &entry, &geracao, true);
    assert!(
        erro(responder(&hub, &Caller::Local, "marketPropostaConfirmarLogin", confirmar).await)
            .starts_with("login_alterado")
    );
    assert!(!conta_do(&hub, &entry).oauth.as_ref().unwrap().signed_in());

    reservar_login(&hub, &entry, "tentativa-fixture-0003").unwrap();
    super::login::cancelar(&hub, &Caller::Local, "tentativa-fixture-0003").unwrap();
    assert!(candidatar_login(&hub, &entry, "tentativa-fixture-0003", "fixture-y", now_ms()).is_err());
    assert!(conta_do(&hub, &entry).candidata.is_none(), "o retorno depois do cancelamento não vira candidata");
}

#[tokio::test]
async fn cancelar_pede_o_dono_com_autoridade_valida() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let (mac, key) = aparelho(&hub);
    let entry = aprovado(&hub, "ajudante").await;
    let tentativa = "tentativa-cancelar-recusado-0001";
    reservar_login(&hub, &entry, tentativa).unwrap();
    let ponte = Caller::Ponte {
        bot: "ajudante".into(),
        sessao: "binding".into(),
        origem: crate::fork::ponte_credencial::Origem::ficticia(),
    };
    let pedido = json!({"tentativa": tentativa, "error": "cancelado"});
    assert!(super::login::cancelar(&hub, &ponte, tentativa).is_err());
    assert!(crate::api::dispatch(&hub, &ponte, "connectorSignInFinish", pedido.clone()).await.is_err());
    hub.revoke_device(&key).unwrap();
    assert!(super::login::cancelar(&hub, &mac, tentativa).is_err());
    assert!(crate::api::dispatch(&hub, &mac, "connectorSignInFinish", pedido).await.is_err());
    crate::fork::conectores::oauth_tentativa::viva(Some(tentativa))
        .expect("cancelamento recusado não marca a tentativa");
    candidatar_login(&hub, &entry, tentativa, "fixture-x", now_ms()).unwrap();
    assert_eq!(cartao(&hub, &entry)["proposta"]["login"]["estado"], "confirmar");
}

#[tokio::test]
async fn conta_de_cartao_sem_marca_e_recusada_e_microsoft_por_codigo_fica_fora_da_oferta() {
    let hub = hub();
    let _ajudante = bot(&hub, "ajudante", PERSONAL);
    let entry = aprovado(&hub, "ajudante").await;
    let id = conta_do(&hub, &entry).id;
    let db = hub.store.db.locked();
    assert!(erro(super::login::recusar_sem_marca(&db, &id)).starts_with("conta_de_cartao_antigo"));
    super::login::recusar_sem_marca(&db, "conta-manual").unwrap();

    db.execute_batch("DELETE FROM contas_do_cartao; DELETE FROM kv WHERE k = 'contas_do_cartao';").unwrap();
    super::login::migrate(&db).unwrap();
    assert!(erro(super::login::recusar_sem_marca(&db, &id)).starts_with("conta_de_cartao_antigo"), "cartão antigo");
    db.execute("DELETE FROM entries WHERE id = ?1", [&entry]).unwrap();
    assert!(erro(super::login::recusar_sem_marca(&db, &id)).starts_with("conta_de_cartao_antigo"), "cartão apagado");
    drop(db);
    crate::market::remove_connector(&hub.store, &id).unwrap();
    assert!(super::login::contas_registradas(&hub.store.db.locked()).unwrap().contains(&id));

    let hoje = chrono::Utc::now().date_naive();
    for servico in ["outlook", "microsoft-365"] {
        if let Some(ficha) = crate::fork::conectores::catalogo_servicos::servico(servico) {
            assert!(super::tipos_propostos(ficha, hoje).is_empty(), "{servico}");
        }
    }
}
