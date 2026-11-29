#![allow(clippy::unwrap_used)]
//! Fronteiras das propostas do catálogo: nada nasce sem o dono, o bot não escolhe endereço nem bots, e a aprovação
//! reconfere cartão, prazo, Space, bots e ficha. Dados sintéticos; nenhuma rede, nenhum cofre real.
use super::{call_method, tools};
use crate::LockExt;
use crate::api::devices::Caller;
use crate::fork::spaces::PERSONAL;
use crate::hub::Hub;
use crate::market::connectors;
use crate::store::BotConfig;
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
        created_at: crate::store::now_ms(),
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
            let antigo = crate::store::now_ms() - super::PRAZO_MS - 1;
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
    let r = crate::market::contas::conectar_aprovado(&hub.store, &pedido, |_, _| anyhow::bail!("falha sintética"));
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
    let antigo = crate::store::now_ms() - super::PRAZO_MS - 1;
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
