//! Propostas do catálogo: o bot só aponta um serviço ou uma skill de texto do catálogo curado, com um motivo. O cartão
//! na conversa mostra o que o Hub leu da ficha ou do pacote, e só o dono aprova, escolhendo os bots. Nada é criado,
//! instalado ou ligado antes disso, e a aprovação reconfere autoridade, revisão do cartão, prazo, Space, bots e o
//! digest exato da ficha ou do pacote na hora do efeito.
//! Contrato para a tela: `docs/features/marketplace.md`, seção "Propostas do catálogo".
use crate::LockExt;
use crate::agent::bot::Cmd;
use crate::api::devices::Caller;
use crate::fork::autoridade::Autoridade;
use crate::fork::conectores::catalogo_servicos::{self as catalogo, Auth, Imposicao, Servico, TipoConexao};
use crate::fork::sessoes::ExecutionRef;
use crate::fork::{skill_catalog, skill_selection};
use crate::hub::Hub;
use crate::market::contas::{self, Pedido};
use crate::store::{BotConfig, BotRow, Entry, EntryKind, Lane, Store, now_ms};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rusqlite::Connection;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::sync::Arc;

pub(crate) mod login;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) const METHODS: &[&str] = &["marketPropostaAprovar", "marketPropostaRecusar"];
const PROTOCOLO: i64 = 1;
const PRAZO_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_BOTS: usize = 50;
/// Uma aprovação ou recusa por vez: a leitura do cartão, o efeito e a baixa do cartão não se intercalam.
static MUTATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) fn handles(name: &str) -> bool {
    matches!(name, "list_catalog" | "propose_connection" | "propose_skill")
}

pub(crate) fn tools() -> [Value; 3] {
    let motivo = json!({"type": "string", "description": "Por que este item ajuda no pedido da pessoa, em uma frase."});
    [
        json!({"name": "list_catalog", "description": "Lista os serviços e as skills de texto do catálogo curado do Hub que você pode propor ao dono. Não conecta, não instala e não liga nada.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}}),
        json!({"name": "propose_connection", "description": "Propõe ao dono conectar um serviço do catálogo (serviceId vindo de list_catalog). O cartão mostra a ficha curada pelo Hub e só o dono aprova e escolhe os bots que usam a conta. Endereço, permissões, credenciais e bots nunca vêm de você; link em mensagem não vale como ficha. Depois de propor, finalize o turno e aguarde o dono.",
            "inputSchema": {"type": "object", "properties": {"serviceId": {"type": "string"}, "reason": motivo}, "required": ["serviceId", "reason"], "additionalProperties": false}}),
        json!({"name": "propose_skill", "description": "Propõe ao dono instalar e ligar uma skill de texto do catálogo (catalogId vindo de list_catalog). Só o dono aprova e escolhe os bots. A skill é só orientação de texto: não roda script nem dá acesso a nada. Instalação por link ou repositório não existe por aqui. Depois de propor, finalize o turno e aguarde o dono.",
            "inputSchema": {"type": "object", "properties": {"catalogId": {"type": "string"}, "reason": motivo}, "required": ["catalogId", "reason"], "additionalProperties": false}}),
    ]
}

/// Ferramenta do bot. `row`, `lane` e `turn` já foram resolvidos pela execução viva em `requests::call_in_context`.
pub(crate) fn call(
    hub: &Arc<Hub>,
    row: &BotRow,
    name: &str,
    args: &Value,
    lane: &Lane,
    turn: i64,
    execution: &ExecutionRef,
) -> Result<Value> {
    let space = crate::fork::spaces::chat_space(hub, &lane.chat)?;
    ensure!(space == row.config.space_id, "proposta_fora_do_space");
    let hoje = catalogo::hoje();
    match name {
        "list_catalog" => {
            campos(args, &[])?;
            let servicos: Vec<Value> = catalogo::publico()
                .servicos
                .iter()
                .filter(|s| !tipos_propostos(s, hoje).is_empty())
                .map(|s| json!({"id": s.id, "nome": s.nome, "categoria": s.categoria, "descricao": s.descricao}))
                .collect();
            let skills = if space == crate::fork::spaces::PERSONAL {
                skill_catalog::open_catalog(&hub.store, || Ok(()))?["items"].clone()
            } else {
                json!([])
            };
            Ok(json!({"servicos": servicos, "skills": skills}))
        }
        "propose_connection" => {
            campos(args, &["serviceId", "reason"])?;
            let ficha = catalogo::servico(texto(args, "serviceId")?)
                .filter(|s| !tipos_propostos(s, hoje).is_empty())
                .ok_or_else(|| anyhow!("servico_fora_do_catalogo: use um serviceId de list_catalog."))?;
            let tipos: Vec<Value> = tipos_propostos(ficha, hoje)
                .into_iter()
                .map(|t| {
                    let liberacoes = t.liberacoes_validas(None).unwrap_or_default();
                    let permissoes: Vec<&str> =
                        t.grupos.iter().filter(|g| liberacoes.iter().any(|l| l == g.id)).map(|g| g.rotulo).collect();
                    json!({"id": t.id, "rotulo": t.rotulo, "recomendado": t.recomendado, "auth": auth(t),
                        "mantidoPor": t.mantido_por, "permissoes": permissoes, "escrita": t.exige_filtro(&liberacoes)})
                })
                .collect();
            let proposta = json!({"protocol": PROTOCOLO, "kind": "connection", "status": "pending", "botId": row.config.id,
                "spaceId": space, "serviceId": ficha.id, "title": ficha.nome, "description": ficha.descricao,
                "aviso": ficha.aviso, "digest": digest_da_ficha(ficha)?, "tipos": tipos});
            publicar(hub, lane, turn, args, proposta, execution)
        }
        "propose_skill" => {
            campos(args, &["catalogId", "reason"])?;
            ensure!(space == crate::fork::spaces::PERSONAL, "skills_personal_only");
            let id = texto(args, "catalogId")?;
            let item = skill_do_catalogo(hub, id, None)?;
            let proposta = json!({"protocol": PROTOCOLO, "kind": "skill", "status": "pending", "botId": row.config.id,
                "spaceId": space, "catalogId": id, "title": item["name"], "description": item["description"],
                "origem": item["source"], "licenca": item["license"], "requisitos": item["requirements"],
                "revisao": item["revision"], "arquivos": item["files"], "digest": item["digest"]});
            publicar(hub, lane, turn, args, proposta, execution)
        }
        _ => bail!("Unknown connection tool"),
    }
}

/// Os jeitos de conectar que um cartão pode oferecer: conectáveis, com a ficha em dia e por login no serviço, porque a
/// conta criada pelo cartão ainda não tem onde receber uma chave. A edição sem conta não conecta jeito que dependa do
/// filtro de ações, como `marketConectar`. A conta Microsoft por código de aparelho entra só pelo próprio fluxo local, fora
/// do cartão.
fn tipos_propostos(ficha: &'static Servico, hoje: chrono::NaiveDate) -> Vec<&'static TipoConexao> {
    if ficha.em_breve.is_some() || !ficha.conferencia_vigente(hoje) || crate::market::microsoft_device::ficha(ficha.id)
    {
        return Vec::new();
    }
    let open = crate::environment::Environment::is_open();
    ficha
        .tipos
        .iter()
        .filter(|t| t.conectavel() && !matches!(t.auth, Auth::Chave { .. }))
        .filter(|t| !open || !t.grupos.iter().any(|g| g.imposicao == Some(Imposicao::Filtro)))
        .collect()
}

fn auth(tipo: &TipoConexao) -> &'static str {
    match tipo.auth {
        Auth::Chave { .. } => "chave",
        Auth::Oauth { .. } | Auth::AppProprio { .. } => "entrar",
        Auth::ComposioPropria => "composio",
    }
}

fn digest_da_ficha(ficha: &Servico) -> Result<String> {
    use std::fmt::Write as _;
    let digest = Sha256::digest(serde_json::to_vec(ficha)?);
    Ok(digest.iter().fold(String::with_capacity(64), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

/// O item de texto permitido do catálogo de skills; com `digest`, só se o pacote atual for exatamente aquele.
fn skill_do_catalogo(hub: &Hub, id: &str, digest: Option<&str>) -> Result<Value> {
    let catalogo = skill_catalog::open_catalog(&hub.store, || Ok(()))?;
    let item = catalogo["items"]
        .as_array()
        .and_then(|items| items.iter().find(|i| i["id"] == id))
        .cloned()
        .ok_or_else(|| anyhow!("skill_fora_do_catalogo: use um catalogId de list_catalog."))?;
    ensure!(
        digest.is_none_or(|d| item["digest"] == d),
        "proposta_desatualizada: a skill mudou no catálogo; peça ao bot uma nova proposta."
    );
    Ok(item)
}

fn publicar(
    hub: &Hub,
    lane: &Lane,
    turn: i64,
    args: &Value,
    proposta: Value,
    execution: &ExecutionRef,
) -> Result<Value> {
    let motivo: String = texto(args, "reason")?.chars().take(400).collect();
    let mut proposta = proposta;
    proposta["chatId"] = json!(lane.chat);
    let entry = hub
        .add_entry_in_execution(
            lane,
            EntryKind::Notice,
            turn,
            &json!({"text": motivo, "catalogProposal": proposta}),
            Some(execution),
        )
        .ok_or_else(|| anyhow!("chamada vencida ou falha ao salvar a proposta"))?;
    Ok(json!({"proposalId": entry.id, "status": "waitingForOwner"}))
}

/// Intenções do dono pelo cartão. `None` quando o método não é daqui. Cada resposta é uma transação só, sob a
/// autoridade original do pedido: o cartão ainda pendente na revisão que o dono viu, os efeitos e a baixa do cartão
/// entram juntos ou nada entra, então repetir depois de uma falha recomeça do zero e uma revogação recusa tudo.
pub(crate) async fn call_method(hub: &Arc<Hub>, caller: &Caller, method: &str, b: &Value) -> Result<Option<Value>> {
    if !METHODS.contains(&method) && !login::METHODS.contains(&method) {
        return Ok(None);
    }
    if crate::environment::Environment::is_open() && !matches!(caller, Caller::Local) {
        return Err(crate::api::devices::Forbidden.into());
    }
    if method == "marketPropostaEntrar" {
        let callback = crate::api::oauth_callback(hub, caller, b)?;
        let tentativa = crate::fork::conectores::oauth_tentativa::do_pedido(b)?;
        let revisao = b["revisao"].as_i64().ok_or_else(|| anyhow!("{ALTERADA}"))?;
        return login::entrar(hub, caller, texto(b, "entryId")?, Some(revisao), callback, tentativa).await.map(Some);
    }
    if method == "marketPropostaConfirmarLogin" {
        return login::confirmar(hub, caller, b).await.map(Some);
    }
    Autoridade::capturar(hub, caller)?;
    let _guard = MUTATION.lock().await;
    let entry = hub.store.entry(texto(b, "entryId")?).ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    let proposta = entry
        .data
        .get("catalogProposal")
        .filter(|p| p["protocol"] == PROTOCOLO)
        .cloned()
        .ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    let aprovar = method == "marketPropostaAprovar";
    match (proposta["status"].as_str(), aprovar) {
        (Some("approved"), true) | (Some("declined"), false) => return Ok(Some(publico(&entry))),
        (Some("pending"), _) => {}
        _ => bail!("proposta_concluida: este cartão já foi respondido."),
    }
    ensure!(b["revisao"].as_i64() == Some(entry.rev), "{ALTERADA}");
    if !aprovar {
        let baixada =
            crate::fork::donna_fixa::pedido::gravar(&hub.store, |db| baixar(db, &entry, "declined", Value::Null))?;
        return Ok(Some(emitir(hub, &baixada)));
    }
    conferir_origem(&hub.store.db.locked(), &entry)?;
    let space = texto(&proposta, "spaceId")?.to_owned();
    let bots = bots_escolhidos(hub, b, &space)?;
    match proposta["kind"].as_str() {
        Some("connection") => {
            let baixada = conectar(hub, &entry, &proposta, &space, &bots, b).await?;
            Ok(Some(emitir(hub, &baixada)))
        }
        Some("skill") => {
            let (baixada, avisos) = ligar_skill(hub, &entry, &proposta, &space, &bots)?;
            let cartao = emitir(hub, &baixada);
            skill_selection::avisar(hub, &avisos);
            Ok(Some(cartao))
        }
        _ => bail!("proposta_desconhecida"),
    }
}

const ALTERADA: &str = "proposta_alterada: o cartão mudou desde que você o abriu; confira de novo.";

/// Os bots que o dono marcou, conferidos antes de qualquer efeito; a transação do efeito confere de novo.
fn bots_escolhidos(hub: &Hub, b: &Value, space: &str) -> Result<Vec<String>> {
    let itens = b["bots"].as_array().ok_or_else(|| anyhow!("bots_obrigatorio: escolha ao menos um bot."))?;
    ensure!(!itens.is_empty() && itens.len() <= MAX_BOTS, "bots_obrigatorio: escolha ao menos um bot.");
    let mut vistos = BTreeSet::new();
    for item in itens {
        let id = item.as_str().filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("`bots` must be text"))?;
        ensure!(vistos.insert(id.to_owned()), "bots_repetidos");
        conferir_bot(&hub.store.db.locked(), id, space)?;
    }
    Ok(vistos.into_iter().collect())
}

/// Bot que pode receber o efeito: existe, não é grupo, está no Space da conversa e não é principal de Space.
fn conferir_bot(db: &Connection, id: &str, space: &str) -> Result<BotConfig> {
    let row = Store::bot_on(db, id)?.filter(|r| !r.deleted).ok_or_else(|| anyhow!("unknown bot"))?;
    ensure!(!row.config.is_group(), "grupo não usa contas de serviço nem skills");
    ensure!(row.config.space_id == space, "conta_de_outro_space: o bot {id} é de outro Space.");
    ensure!(!crate::fork::spaces::is_space_principal(db, id)?, "space_principal_fixed");
    Ok(row.config)
}

/// Prazo e origem do cartão, conferidos antes dos efeitos e de novo na transação do commit: a proposta não venceu, a
/// conversa continua no Space do cartão e o bot que propôs ainda existe nele. O cartão não depende do turno nem da sessão
/// do bot: ele fica à espera do dono depois que o turno acaba.
fn conferir_origem(db: &Connection, entry: &Entry) -> Result<()> {
    ensure!(now_ms() - entry.created_at <= PRAZO_MS, "proposta_vencida: peça ao bot uma nova proposta.");
    conferir_conversa(db, entry)
}

/// A conversa do cartão continua no Space dele e o bot que propôs ainda existe nele.
fn conferir_conversa(db: &Connection, entry: &Entry) -> Result<()> {
    let proposta = &entry.data["catalogProposal"];
    let space = texto(proposta, "spaceId")?;
    ensure!(crate::fork::spaces::chat_space_on(db, texto(proposta, "chatId")?)? == space, "proposta_fora_do_space");
    let bot = Store::bot_on(db, texto(proposta, "botId")?)?
        .filter(|r| !r.deleted)
        .ok_or_else(|| anyhow!("bot_removido: o bot que propôs foi removido."))?;
    ensure!(bot.config.space_id == space, "proposta_fora_do_space");
    Ok(())
}

/// Na transação do efeito: o cartão continua pendente e na revisão que o dono aprovou ou recusou; numa aprovação, o
/// prazo e a origem também.
fn baixar(db: &Connection, lida: &Entry, status: &str, resultado: Value) -> Result<Entry> {
    let atual = Store::entry_on(db, &lida.id)?.ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    ensure!(atual.rev == lida.rev && atual.data["catalogProposal"]["status"] == "pending", "{ALTERADA}");
    if status == "approved" {
        conferir_origem(db, &atual)?;
    }
    let mut data = atual.data;
    data["catalogProposal"]["status"] = json!(status);
    data["catalogProposal"]["result"] = resultado;
    Store::update_entry_on(db, &lida.id, &data, None)?.ok_or_else(|| anyhow!("falha ao salvar o cartão"))
}

fn emitir(hub: &Hub, entry: &Entry) -> Value {
    {
        let _g = hub.emit_lock.locked();
        let _ = hub.events.send(json!({"type": "entry", "rev": entry.rev, "entry": entry}));
    }
    publico(entry)
}

/// Conta, vínculos e baixa do cartão numa transação. A conta nasce sem entrar: a chave ou o login vêm depois, pelo app.
async fn conectar(
    hub: &Arc<Hub>,
    entry: &Entry,
    proposta: &Value,
    space: &str,
    bots: &[String],
    b: &Value,
) -> Result<Entry> {
    let ficha = catalogo::servico(texto(proposta, "serviceId")?).ok_or_else(|| anyhow!("servico_fora_do_catalogo"))?;
    ensure!(
        proposta["digest"] == digest_da_ficha(ficha)?.as_str(),
        "proposta_desatualizada: a ficha mudou; peça ao bot uma nova proposta."
    );
    let tipo_id = texto(b, "tipo")?;
    let tipo = tipos_propostos(ficha, catalogo::hoje())
        .into_iter()
        .find(|t| t.id == tipo_id)
        .ok_or_else(|| anyhow!("tipo_indisponivel: escolha um jeito de conectar mostrado no cartão."))?;
    let pedido = Pedido {
        servico: ficha.id,
        tipo: tipo.id,
        space,
        nome: texto_opcional(b, "nome")?,
        nome_primeira: texto_opcional(b, "nomePrimeira")?,
        liberacoes: None,
        aceita_credencial_com_escrita: b["aceitaCredencialComEscrita"] == true,
    };
    let _equipe = hub.store.team_lock.lock().await;
    let mut baixada = None;
    contas::conectar_aprovado(&hub.store, &pedido, &entry.id, |db, conta| {
        login::registrar_conta(db, conta)?;
        for bot in bots {
            let mut cfg = conferir_bot(db, bot, space)?;
            cfg.connectors.push(conta.to_owned());
            crate::fork::donna_fixa::como_dono(db, |db| crate::store::bots::save_bot(db, &cfg))?;
        }
        let resultado = json!({"contaId": conta, "tipo": tipo.id, "proximoPasso": auth(tipo), "bots": bots, "aprovadoEm": now_ms()});
        baixada = Some(baixar(db, entry, "approved", resultado)?);
        Ok(())
    })?;
    for bot in bots {
        if !crate::environment::Environment::is_open()
            && let Some(row) = hub.store.bot(bot)?
            && let Err(error) = hub.send_cmd(bot, Cmd::Reconfigure(Box::new(row.config)))
        {
            tracing::warn!(%error, bot, "conta aprovada no cartão; reconfiguração do bot pendente");
        }
        if let Err(error) = hub.send_cmd(bot, Cmd::RefreshTools) {
            tracing::warn!(%error, bot, "conta aprovada no cartão; atualização das ferramentas pendente");
        }
        hub.emit_bot(bot);
    }
    baixada.context("cartão sem baixa")
}

/// O registro da skill, os vínculos nos bots e a baixa do cartão entram numa transação só: até lá a skill não existe
/// para bot nenhum, e uma recusa no commit não deixa nada instalado. Devolve o cartão baixado e os avisos dos bots, que
/// saem depois do cartão.
fn ligar_skill(
    hub: &Hub,
    entry: &Entry,
    proposta: &Value,
    space: &str,
    bots: &[String],
) -> Result<(Entry, Vec<(String, bool)>)> {
    let id = texto(proposta, "catalogId")?;
    let digest = texto(proposta, "digest")?;
    skill_do_catalogo(hub, id, Some(digest))?;
    let versoes = bots
        .iter()
        .map(|bot| {
            let versao = hub
                .store
                .bot(bot)?
                .and_then(|row| skill_selection::valid_version(row.skills_version))
                .context(skill_selection::UNSUPPORTED)?;
            Ok((bot.clone(), versao))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut baixada = None;
    let avisos = skill_selection::enable_approved(hub, id, digest, &versoes, |db| {
        for bot in bots {
            conferir_bot(db, bot, space)?;
        }
        baixada = Some(baixar(db, entry, "approved", json!({"skillId": id, "bots": bots}))?);
        Ok(())
    })?;
    Ok((baixada.context("cartão sem baixa")?, avisos))
}

fn publico(entry: &Entry) -> Value {
    json!({"entryId": entry.id, "revisao": entry.rev, "proposta": entry.data["catalogProposal"]})
}

/// Só as chaves esperadas: endereço, escopo, cabeçalho, liberações ou bots vindos do bot recusam a chamada.
fn campos(args: &Value, permitidos: &[&str]) -> Result<()> {
    ensure!(
        args.as_object().is_some_and(|o| o.keys().all(|k| permitidos.contains(&k.as_str()))),
        "proposta_argumento_invalido: só o ID do catálogo e o motivo."
    );
    Ok(())
}

fn texto<'a>(v: &'a Value, campo: &str) -> Result<&'a str> {
    v[campo].as_str().filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("`{campo}` is required"))
}

fn texto_opcional<'a>(b: &'a Value, campo: &str) -> Result<Option<&'a str>> {
    match b.get(campo) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => bail!("`{campo}` must be text"),
    }
}
