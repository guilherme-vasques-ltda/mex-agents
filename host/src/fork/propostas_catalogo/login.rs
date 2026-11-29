//! Login da conta criada pelo cartão. O cartão guarda o passo do login: `entrando` (a tentativa reservada antes da
//! rede), `confirmar` (a candidata cifrada à espera do dono, pela geração) e `conectado`. Cada passo é gravado na
//! mesma transação que sela a conta, e cada transação reconfere o cartão, o prazo, a conversa, a ficha e os bots.
//! Contrato para a tela: `docs/features/marketplace.md`, seção "Propostas do catálogo".
use super::{ALTERADA, MUTATION, PRAZO_MS, PROTOCOLO, conferir_bot, conferir_conversa, digest_da_ficha, emitir, texto};
use crate::LockExt;
use crate::api::devices::Caller;
use crate::fork::autoridade::Autoridade;
use crate::fork::conectores::catalogo_servicos as catalogo;
use crate::fork::conectores::conta_do_cartao::{self, GERACAO, Licenca};
use crate::fork::conectores::oauth_binding::Origin;
use crate::hub::Hub;
use crate::market::{Connector, oauth::Callback};
use crate::store::{Entry, EntryKind, Lane, Store, now_ms};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::Arc;

pub(crate) const METHODS: &[&str] = &["marketPropostaEntrar", "marketPropostaConfirmarLogin"];

const PRAZO_VENCIDO: &str =
    "proposta_vencida: o prazo para entrar por este cartão acabou; peça ao bot uma nova proposta.";
const SEM_LOGIN: &str = "login_indisponivel: este cartão não está no passo de entrar.";
const PENDENTE: &str = "login_pendente: um login deste cartão espera a confirmação do dono; confirme ou desfaça antes.";
const OUTROS_BOTS: &str = "conta_do_cartao: a conta está ligada a um bot que o cartão não mostrou; tire-a desse bot ou peça uma nova proposta.";
const SEM_MARCA: &str = "conta_de_cartao_antigo: esta conta veio de um cartão antigo; remova-a em Minhas contas e peça ao bot uma nova proposta.";

/// A tentativa reservada no cartão antes da rede. Transitória: só o resumo da tentativa vai para o cartão.
#[derive(Clone)]
pub(crate) struct Reserva {
    pub(crate) entry: String,
    tentativa: String,
    /// A revisão do cartão que o dono viu, quando o início veio do próprio cartão; conferida na transação da reserva.
    revisao: Option<i64>,
}

impl Reserva {
    #[cfg(test)]
    pub(crate) fn de_teste(entry: &str, tentativa: &str, revisao: Option<i64>) -> Self {
        Self { entry: entry.to_owned(), tentativa: tentativa.to_owned(), revisao }
    }

    pub(crate) fn tentativa(&self) -> &str {
        &self.tentativa
    }
}

fn resumo(tentativa: &str) -> String {
    crate::remote::crypto::b64(&crate::remote::crypto::sha256(&[tentativa.as_bytes()]))
}

fn proposta_de(entry: &Entry) -> Result<&Value> {
    let p = &entry.data["catalogProposal"];
    ensure!(p["protocol"] == PROTOCOLO && p["kind"] == "connection", "proposta_desconhecida");
    Ok(p)
}

/// A conta do cartão aprovado.
fn conta_id(entry: &Entry) -> Result<&str> {
    let p = proposta_de(entry)?;
    ensure!(p["status"] == "approved", SEM_LOGIN);
    texto(&p["result"], "contaId")
}

/// O cartão ainda autoriza entrar nesta conta: aprovado, no passo de entrar e no prazo; a conversa e o bot que propôs no
/// Space; a conta é a que o cartão criou, com a mesma ficha; e a conta está exatamente nos bots aprovados, todos ainda
/// elegíveis.
fn conferir_login(db: &Connection, entry: &Entry, conta: &Connector) -> Result<()> {
    let p = proposta_de(entry)?;
    let r = &p["result"];
    ensure!(p["status"] == "approved" && r["proximoPasso"] == "entrar", SEM_LOGIN);
    let aprovado = r["aprovadoEm"].as_i64().ok_or_else(|| anyhow!(SEM_LOGIN))?;
    ensure!(now_ms() - aprovado <= PRAZO_MS, PRAZO_VENCIDO);
    conferir_conversa(db, entry)?;
    let space = texto(p, "spaceId")?;
    ensure!(
        conta.id == texto(r, "contaId")?
            && conta.cartao.as_deref() == Some(entry.id.as_str())
            && conta.servico.as_deref() == p["serviceId"].as_str()
            && conta.tipo.as_deref() == r["tipo"].as_str()
            && conta.space == space,
        "conta_do_cartao: esta conta não é a que o cartão criou."
    );
    let ficha = catalogo::servico(texto(p, "serviceId")?).ok_or_else(|| anyhow!("servico_fora_do_catalogo"))?;
    ensure!(
        p["digest"] == digest_da_ficha(ficha)?.as_str(),
        "proposta_desatualizada: a ficha mudou; peça ao bot uma nova proposta."
    );
    let mut aprovados = r["bots"]
        .as_array()
        .filter(|b| !b.is_empty())
        .ok_or_else(|| anyhow!(SEM_LOGIN))?
        .iter()
        .map(|b| b.as_str().map(str::to_owned).ok_or_else(|| anyhow!(SEM_LOGIN)))
        .collect::<Result<Vec<_>>>()?;
    for bot in &aprovados {
        let cfg = conferir_bot(db, bot, space)?;
        ensure!(cfg.connectors.contains(&conta.id), "conta_do_cartao: a conta saiu de um bot aprovado no cartão.");
    }
    let mut com_a_conta: Vec<String> = Store::bots_on(db)?
        .into_iter()
        .filter(|b| !b.deleted && b.config.connectors.contains(&conta.id))
        .map(|b| b.config.id)
        .collect();
    aprovados.sort();
    aprovados.dedup();
    com_a_conta.sort();
    ensure!(com_a_conta == aprovados, OUTROS_BOTS);
    Ok(())
}

fn gravar_login(db: &Connection, entry: &Entry, login: Value, pronto: bool) -> Result<Entry> {
    let mut data = entry.data.clone();
    data["catalogProposal"]["login"] = login;
    if pronto {
        data["catalogProposal"]["result"]["proximoPasso"] = json!("pronto");
    }
    Store::update_entry_on(db, &entry.id, &data, None)?.ok_or_else(|| anyhow!("falha ao salvar o cartão"))
}

/// Na transação que limpa a conta no início do login: o cartão reserva esta tentativa. Um login que ainda espera o dono
/// recusa o início, para nenhum gesto apagar a candidata de outro; só a candidata vencida ou já fora do cartão some.
pub(crate) fn reservar(db: &Connection, reserva: &Reserva, conta: &Connector) -> Result<Entry> {
    let entry = Store::entry_on(db, &reserva.entry)?.ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    ensure!(reserva.revisao.is_none_or(|r| r == entry.rev), "{ALTERADA}");
    conferir_login(db, &entry, conta)?;
    let login = &entry.data["catalogProposal"]["login"];
    ensure!(!(login["estado"] == "confirmar" && login["expira"].as_i64().is_some_and(|fim| fim > now_ms())), PENDENTE);
    gravar_login(db, &entry, json!({"estado": "entrando", "tentativa": resumo(&reserva.tentativa)}), false)
}

/// Na transação que grava a candidata: só a tentativa reservada no cartão vira a candidata dele.
pub(crate) fn candidatar(db: &Connection, reserva: &Reserva, conta: &Connector) -> Result<Entry> {
    let entry = Store::entry_on(db, &reserva.entry)?.ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    conferir_login(db, &entry, conta)?;
    let login = &entry.data["catalogProposal"]["login"];
    ensure!(login["estado"] == "entrando" && login["tentativa"] == resumo(&reserva.tentativa).as_str(), GERACAO);
    let candidata = conta.candidata.as_ref().context("login sem candidata")?;
    gravar_login(
        db,
        &entry,
        json!({"estado": "confirmar", "geracao": candidata.geracao, "expira": candidata.expira,
            "tentativa": resumo(&reserva.tentativa)}),
        false,
    )
}

/// A candidata desta geração venceu: o cartão volta ao passo de entrar. Outra geração não muda nada.
pub(crate) fn vencer(db: &Connection, cartao: &str, geracao: &str) -> Result<()> {
    let Some(entry) = Store::entry_on(db, cartao)? else { return Ok(()) };
    let login = &entry.data["catalogProposal"]["login"];
    if login["estado"] == "confirmar" && login["geracao"] == geracao {
        gravar_login(db, &entry, json!({"estado": "entrar"}), false)?;
    }
    Ok(())
}

pub(crate) fn publicar(hub: &Hub, entry: &Entry) {
    emitir(hub, entry);
}

/// Cancela uma tentativa de login, de conta de cartão ou não. A autoridade do dono é reconferida na transação da baixa, e
/// a marca da tentativa só é gravada depois do commit, ainda com o banco travado. Quem grava a credencial confere a marca
/// na própria transação, com o mesmo banco travado: um pedido recusado não cancela nada, e um retorno ou termina antes
/// ou é recusado. No cartão, o passo de entrar ou a confirmação dela volta a `entrar`, e por isso o retorno que chega
/// depois não vira candidata e a candidata que já chegou não é mais confirmada.
pub(crate) fn cancelar(hub: &Hub, caller: &Caller, tentativa: &str) -> Result<()> {
    let resumo = resumo(tentativa);
    let baixados = Autoridade::capturar(hub, caller)?.commit_and_admit(
        hub,
        None,
        |tx| {
            let ids = tx
                .prepare(
                    "SELECT id FROM entries WHERE instr(data, ?1) > 0 \
                 AND json_extract(data, '$.catalogProposal.login.tentativa') = ?1",
                )?
                .query_map([&resumo], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut baixados = Vec::new();
            for id in ids {
                let Some(entry) = Store::entry_on(tx, &id)? else { continue };
                let login = &entry.data["catalogProposal"]["login"];
                if matches!(login["estado"].as_str(), Some("entrando" | "confirmar"))
                    && login["tentativa"] == resumo.as_str()
                {
                    baixados.push(gravar_login(tx, &entry, json!({"estado": "entrar"}), false)?);
                }
            }
            Ok(baixados)
        },
        |baixados| {
            crate::fork::conectores::oauth_tentativa::cancelar(tentativa);
            baixados
        },
    )?;
    crate::market::oauth::esquecer_tentativa(tentativa);
    if !baixados.is_empty() {
        let descartar = |all: &mut Vec<Connector>| {
            for c in all.iter_mut().filter(|c| c.candidata.as_ref().is_some_and(|cand| cand.tentativa == tentativa)) {
                c.candidata = None;
            }
            Ok(())
        };
        if let Err(error) = crate::market::update_connectors_com(&hub.store, descartar, |_, ()| Ok(())) {
            tracing::warn!(%error, "login cancelado; candidata não apagada");
        }
    }
    for entry in &baixados {
        emitir(hub, entry);
    }
    Ok(())
}

/// Registro durável das contas que um cartão criou, fora do cartão: apagar a conversa ou o bot não o apaga, e o ID
/// registrado nunca volta para outra conta. Na primeira abertura, recebe as contas dos cartões que ainda existem.
pub(crate) fn migrate(c: &Connection) -> Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS contas_do_cartao(conta TEXT PRIMARY KEY) WITHOUT ROWID;")?;
    let feito: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM kv WHERE k = 'contas_do_cartao')", [], |r| r.get(0))?;
    if feito {
        return Ok(());
    }
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO contas_do_cartao(conta) \
         SELECT json_extract(data, '$.catalogProposal.result.contaId') FROM entries \
         WHERE instr(data, ?1) > 0 AND json_valid(data) \
         AND json_extract(data, '$.catalogProposal.protocol') = ?1 \
         AND json_type(data, '$.catalogProposal.result.contaId') = 'text'",
        [PROTOCOLO],
    )?;
    tx.execute("INSERT INTO kv(k, v) VALUES('contas_do_cartao', '1')", [])?;
    tx.commit()?;
    Ok(())
}

/// Grava no registro, na transação da aprovação, a conta que o cartão criou.
pub(crate) fn registrar_conta(db: &Connection, conta: &str) -> Result<()> {
    db.execute("INSERT OR IGNORE INTO contas_do_cartao(conta) VALUES(?1)", [conta])?;
    Ok(())
}

/// IDs que um cartão já usou: nenhuma conta nova os recebe.
pub(crate) fn contas_registradas(db: &Connection) -> Result<Vec<String>> {
    let mut q = db.prepare("SELECT conta FROM contas_do_cartao")?;
    let ids = q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// Conta que um cartão criou não entra pelo login manual nem pelo código da Microsoft, com ou sem a marca na conta e
/// com ou sem o cartão ainda guardado.
pub(crate) fn recusar_sem_marca(db: &Connection, conta: &str) -> Result<()> {
    let do_cartao: bool =
        db.query_row("SELECT EXISTS(SELECT 1 FROM contas_do_cartao WHERE conta = ?1)", [conta], |r| r.get(0))?;
    ensure!(!do_cartao, SEM_MARCA);
    Ok(())
}

/// Início do login de uma conta de cartão, pelo cartão (`revisao` do cartão aberto) ou por Minhas contas (sem revisão).
pub(crate) async fn entrar(
    hub: &Arc<Hub>,
    caller: &Caller,
    entry_id: &str,
    revisao: Option<i64>,
    callback: Callback,
    tentativa: Option<String>,
) -> Result<Value> {
    Autoridade::capturar(hub, caller)?;
    let tentativa = tentativa.ok_or_else(|| anyhow!("O login pelo cartão precisa da tentativa do app."))?;
    let entry = hub.store.entry(entry_id).ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    ensure!(revisao.is_none_or(|r| r == entry.rev), "{ALTERADA}");
    let id = conta_id(&entry)?.to_owned();
    let conta = crate::market::connectors(&hub.store)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| anyhow!("conta_do_cartao: a conta do cartão foi removida."))?;
    conferir_login(&hub.store.db.locked(), &entry, &conta)?;
    let reserva = Reserva { entry: entry.id.clone(), tentativa: tentativa.clone(), revisao };
    let intent = crate::fork::conectores::oauth_binding::StartIntent::capture(hub, caller, &id)?.pelo_cartao(reserva);
    crate::market::oauth::start(hub, intent, callback, Some(tentativa)).await
}

enum Desfecho {
    Conectado(Origin),
    Desfeito,
    Vencido,
}

/// O dono confirma ou desfaz o login de uma geração. A candidata, a conta e o cartão mudam numa transação só, pela
/// geração (CAS): outra tentativa, cancelamento ou vencimento no meio recusa sem mexer em nada.
pub(crate) async fn confirmar(hub: &Arc<Hub>, caller: &Caller, b: &Value) -> Result<Value> {
    Autoridade::capturar(hub, caller)?;
    let _guard = MUTATION.lock().await;
    let entry = hub.store.entry(texto(b, "entryId")?).ok_or_else(|| anyhow!("proposta_desconhecida"))?;
    ensure!(b.get("revisao").is_none_or(|r| r.is_null() || r.as_i64() == Some(entry.rev)), "{ALTERADA}");
    let geracao = texto(b, "geracao")?.to_owned();
    let confirmar = b["confirmar"].as_bool().ok_or_else(|| anyhow!("`confirmar` is required"))?;
    let id = conta_id(&entry)?.to_owned();
    let login = &entry.data["catalogProposal"]["login"];
    ensure!(login["estado"] == "confirmar" && login["geracao"] == geracao.as_str(), GERACAO);
    let mudar = |all: &mut Vec<Connector>| -> Result<(Desfecho, Connector)> {
        let agora = now_ms();
        let c = all.iter_mut().find(|c| c.id == id).ok_or_else(|| anyhow!(GERACAO))?;
        let vencida =
            c.candidata.as_ref().filter(|cand| cand.geracao == geracao).ok_or_else(|| anyhow!(GERACAO))?.vencida(agora);
        let desfecho = if vencida {
            conta_do_cartao::descartar(c, &geracao)?;
            Desfecho::Vencido
        } else if confirmar {
            Desfecho::Conectado(conta_do_cartao::promover(c, &geracao, agora)?)
        } else {
            conta_do_cartao::descartar(c, &geracao)?;
            Desfecho::Desfeito
        };
        Ok((desfecho, c.clone()))
    };
    let mut baixada = None;
    let gravar = |db: &Connection, (desfecho, conta): &(Desfecho, Connector)| -> Result<()> {
        let atual = Store::entry_on(db, &entry.id)?.ok_or_else(|| anyhow!("proposta_desconhecida"))?;
        let login = &atual.data["catalogProposal"]["login"];
        ensure!(login["estado"] == "confirmar" && login["geracao"] == geracao.as_str(), GERACAO);
        let novo = match desfecho {
            Desfecho::Conectado(origem) => {
                let agora = now_ms();
                let segundos = u64::try_from(agora / 1000).unwrap_or_default();
                ensure!(
                    login["expira"].as_i64().is_some_and(|fim| fim > agora)
                        && conta.oauth.as_ref().and_then(|o| o.expires_at).is_none_or(|fim| fim > segundos),
                    GERACAO
                );
                origem.validate(hub, db)?;
                conferir_login(db, &atual, conta)?;
                gravar_login(db, &atual, json!({"estado": "conectado"}), true)?
            }
            Desfecho::Desfeito | Desfecho::Vencido => gravar_login(db, &atual, json!({"estado": "entrar"}), false)?,
        };
        baixada = Some(novo);
        Ok(())
    };
    let (desfecho, _) = if confirmar {
        conta_do_cartao::com_licenca(Licenca::Promover(id.clone()), || {
            crate::market::update_connectors_com(&hub.store, mudar, gravar)
        })?
    } else {
        crate::market::update_connectors_com(&hub.store, mudar, gravar)?
    };
    let baixada = baixada.context("cartão sem baixa")?;
    let cartao = emitir(hub, &baixada);
    match desfecho {
        Desfecho::Vencido => bail!(GERACAO),
        Desfecho::Desfeito => avisar(hub, &baixada, &geracao, false),
        Desfecho::Conectado(_) => avisar(hub, &baixada, &geracao, true),
    }
    Ok(cartao)
}

/// O bot fica sabendo só do status, uma vez por geração, sem abrir turno.
fn avisar(hub: &Hub, entry: &Entry, geracao: &str, conectado: bool) {
    if conectado {
        let bots = entry.data["catalogProposal"]["result"]["bots"].as_array().cloned().unwrap_or_default();
        for bot in bots.iter().filter_map(Value::as_str) {
            if let Err(error) = hub.send_cmd(bot, crate::agent::bot::Cmd::RefreshTools) {
                tracing::warn!(%error, bot, "login confirmado no cartão; atualização das ferramentas pendente");
            }
            hub.emit_bot(bot);
        }
    }
    let servico = entry.data["catalogProposal"]["title"].as_str().unwrap_or_default();
    let (texto, status) = if conectado {
        (format!("Conta de {servico} conectada pelo dono."), "conectado")
    } else {
        (format!("O dono desfez o login na conta de {servico}; a conta segue sem acesso."), "cancelado")
    };
    let lane =
        Lane { chat: entry.bot_id.clone(), session: Some(entry.session_id.clone()).filter(|s| *s != entry.bot_id) };
    let aviso = json!({"text": texto, "catalogProposalLogin": {"entryId": entry.id, "status": status}});
    let chave = format!("{}-login-{geracao}", entry.id);
    if let Err(error) = hub.add_entry_once(&chave, &lane, EntryKind::Notice, entry.turn, &aviso) {
        tracing::warn!(%error, "login decidido no cartão; aviso ao bot não gravado");
    }
}
