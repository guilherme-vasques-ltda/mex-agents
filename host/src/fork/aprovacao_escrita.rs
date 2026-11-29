//! Concessão de uso único para as ações de escrita das contas do catálogo.
//!
//! Contrato, igual para qualquer ficha:
//! - `conceder` roda na mesma transação que confirma o cartão aprovado pela pessoa e prende a concessão ao bot, à
//!   conversa, à execução, à conta, à ferramenta e ao digest dos argumentos exatos, com prazo curto.
//! - `admitir` roda sob a guarda síncrona de quem vai enviar. Na fase `Consumir`, um UPDATE condicional
//!   `aprovada → em_envio` prende a concessão a um único pedido. Sem concessão válida, a chamada é recusada.
//! - `assentar` registra o desfecho (`concluida`, `falha` ou `incerta`) e só sai de `em_envio`.
//! - `varrer` vence as concessões não usadas e marca como `incerta` o envio sem resposta. Uma concessão incerta gera
//!   aviso na conversa e nunca é reenviada: uma nova chamada exige um novo cartão.
//! - `revogar_conta` roda na transação que troca ou remove o vínculo da conta.
use crate::{LockExt, hub::Hub, store::EntryKind, store::Lane};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};
use std::{sync::Arc, time::Duration};

/// Prazo entre a aprovação no cartão e o envio ao fornecedor.
pub(crate) const PRAZO_APROVACAO_MS: i64 = 120_000;
/// Prazo de resposta depois do envio; passado ele, o desfecho fica incerto.
pub(crate) const PRAZO_ENVIO_MS: i64 = 15 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fase {
    /// Confere que existe concessão para o pedido, sem consumi-la.
    Conferir,
    /// Última admissão antes do envio: consome a concessão.
    Consumir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Desfecho {
    Concluida,
    Falha,
    Incerta,
}

impl Desfecho {
    fn codigo(self) -> &'static str {
        match self {
            Self::Concluida => "concluida",
            Self::Falha => "falha",
            Self::Incerta => "incerta",
        }
    }

    /// Desfecho declarado por uma resposta JSON-RPC a `tools/call`. `None`: o frame não é uma resposta.
    pub(crate) fn do_frame(frame: &Value) -> Option<Self> {
        if frame.get("error").is_some() || frame["result"]["isError"] == true {
            return Some(Self::Falha);
        }
        frame.get("result").map(|_| Self::Concluida)
    }
}

/// A chamada que a concessão autoriza.
pub(crate) struct Pedido<'a> {
    pub bot: &'a str,
    pub lane: &'a str,
    pub run: Option<&'a str>,
    /// Vínculo da execução do motor (`ExecutionRef::acp_binding`) a que o cartão pertence.
    pub execucao: &'a str,
    pub conta: &'a str,
    /// Geração do vínculo OAuth da conta (`oauth_binding::geracao`) quando o cartão foi mostrado.
    pub geracao: &'a str,
    pub ferramenta: &'a str,
    pub argumentos: &'a Value,
}

/// Quem aprovou o cartão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Aprovador {
    Hub,
    Dono,
}

impl Aprovador {
    fn codigo(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Dono => "dono",
        }
    }
}

pub(crate) fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS mexerica_concessoes_escrita(
            id TEXT PRIMARY KEY, cartao TEXT NOT NULL UNIQUE, bot TEXT NOT NULL, lane TEXT NOT NULL,
            sessao TEXT NOT NULL DEFAULT '', run TEXT NOT NULL DEFAULT '', execucao TEXT NOT NULL,
            conta TEXT NOT NULL, geracao TEXT NOT NULL,
            ferramenta TEXT NOT NULL, argumentos TEXT NOT NULL, aprovador TEXT NOT NULL,
            estado TEXT NOT NULL CHECK(estado IN ('aprovada','em_envio','concluida','falha','incerta','vencida','revogada')),
            requisicao TEXT, criada_em INTEGER NOT NULL, expira_em INTEGER NOT NULL, enviada_em INTEGER,
            assentada_em INTEGER, avisada INTEGER NOT NULL DEFAULT 0);
        CREATE UNIQUE INDEX IF NOT EXISTS mexerica_concessoes_escrita_requisicao
            ON mexerica_concessoes_escrita(requisicao) WHERE requisicao IS NOT NULL;
        CREATE INDEX IF NOT EXISTS mexerica_concessoes_escrita_busca
            ON mexerica_concessoes_escrita(conta,bot,ferramenta,estado);",
    )?;
    Ok(())
}

pub(crate) fn on_bot_deleted(db: &Connection, bot: &str) -> Result<()> {
    db.execute("DELETE FROM mexerica_concessoes_escrita WHERE bot=?1", [bot])?;
    Ok(())
}

fn canonico(valor: &Value) -> Value {
    match valor {
        Value::Object(campos) => {
            let mut chaves: Vec<_> = campos.keys().collect();
            chaves.sort();
            Value::Object(chaves.into_iter().map(|k| (k.clone(), canonico(&campos[k]))).collect::<Map<_, _>>())
        }
        Value::Array(itens) => Value::Array(itens.iter().map(canonico).collect()),
        outro => outro.clone(),
    }
}

/// Digest dos argumentos exatos, sem depender da ordem das chaves. Argumento ausente vale como objeto vazio.
pub(crate) fn digest(argumentos: &Value) -> String {
    let normal = if argumentos.is_null() { json!({}) } else { canonico(argumentos) };
    crate::agent::registry::sha256_hex(normal.to_string().as_bytes())
}

/// Maior valor que o cartão mostra inteiro; acima dele a projeção fica incompleta e aprovar não é oferecido.
pub(crate) const LIMITE_CAMPO: usize = 4000;

const CHAVES_SENSIVEIS: &[&str] = &[
    "token",
    "secret",
    "segredo",
    "senha",
    "password",
    "passwd",
    "apikey",
    "accesskey",
    "privatekey",
    "chaveprivada",
    "bearer",
    "sessionid",
    "authorization",
    "cookie",
    "credential",
];

fn sensivel(chave: &str) -> bool {
    let normal: String = chave.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    CHAVES_SENSIVEIS.iter().any(|s| normal.contains(s))
}

fn guarda_sensivel(valor: &Value) -> bool {
    match valor {
        Value::Object(campos) => campos.iter().any(|(chave, valor)| sensivel(chave) || guarda_sensivel(valor)),
        Value::Array(itens) => itens.iter().any(guarda_sensivel),
        _ => false,
    }
}

/// Campo `escrita` do cartão (contrato com o app): `{conta, acao, campos: [{rotulo, valor}], completo}`. A tela mostra
/// tudo, sem corte, antes dos botões. `completo == false` tira as opções de aprovar no Hub. Valor grande demais ou de
/// chave com cara de credencial não é gravado no cartão (fica `valor: null`) e também tira a aprovação: nada que não
/// possa ser mostrado inteiro vai para o histórico, e nada que não foi mostrado pode ser aprovado.
pub(crate) fn projecao(conta: &str, ferramenta: &str, argumentos: &Value) -> Value {
    let itens = match argumentos {
        Value::Null => Map::new(),
        Value::Object(itens) => itens.clone(),
        _ => return json!({"conta": conta, "acao": ferramenta, "campos": [], "completo": false}),
    };
    let mut chaves: Vec<_> = itens.keys().collect();
    chaves.sort();
    let mut completo = true;
    let campos = chaves
        .into_iter()
        .map(|chave| {
            let valor = match &itens[chave] {
                Value::String(texto) => texto.clone(),
                outro => canonico(outro).to_string(),
            };
            let mostra = !sensivel(chave) && !guarda_sensivel(&itens[chave]) && valor.chars().count() <= LIMITE_CAMPO;
            completo &= mostra;
            json!({"rotulo": chave, "valor": mostra.then_some(valor)})
        })
        .collect::<Vec<_>>();
    json!({"conta": conta, "acao": ferramenta, "campos": campos, "completo": completo})
}

/// Grava a concessão do cartão `cartao`. Chame na transação que confirma a aprovação.
pub(crate) fn conceder(
    c: &Connection,
    cartao: &str,
    sessao: Option<&str>,
    pedido: &Pedido,
    aprovador: Aprovador,
    agora: i64,
) -> Result<()> {
    ensure!(pedido.argumentos.is_object() || pedido.argumentos.is_null(), "concessao_argumentos_invalidos");
    c.execute(
        "INSERT INTO mexerica_concessoes_escrita(id,cartao,bot,lane,sessao,run,conta,ferramenta,argumentos,aprovador,
            estado,criada_em,expira_em,execucao,geracao)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'aprovada',?11,?12,?13,?14)",
        params![
            uuid::Uuid::new_v4().to_string(),
            cartao,
            pedido.bot,
            pedido.lane,
            sessao.unwrap_or_default(),
            pedido.run.unwrap_or_default(),
            pedido.conta,
            pedido.ferramenta,
            digest(pedido.argumentos),
            aprovador.codigo(),
            agora,
            agora + PRAZO_APROVACAO_MS,
            pedido.execucao,
            pedido.geracao,
        ],
    )?;
    Ok(())
}

const CASA: &str = "bot=?1 AND lane=?2 AND run=?3 AND conta=?4 AND ferramenta=?5 AND argumentos=?6 AND execucao=?7
    AND geracao=?8";

/// `true` = o pedido `requisicao` tem concessão. `Consumir` passa uma concessão livre a `em_envio` presa a ele, uma
/// vez só: repetir `Consumir` do mesmo pedido é recusado, então o mesmo pedido não é enviado duas vezes. `Conferir`
/// não muda nada; de um pedido já enviado continua valendo depois do desfecho, para que a revalidação após a resposta
/// não perca o resultado. Chame sob a guarda síncrona de quem envia.
pub(crate) fn admitir(c: &Connection, pedido: &Pedido, requisicao: &str, fase: Fase, agora: i64) -> Result<bool> {
    ensure!(uuid::Uuid::parse_str(requisicao).is_ok(), "concessao_pedido_invalido");
    ensure!(!pedido.execucao.is_empty(), "concessao_sem_execucao");
    let digest = digest(pedido.argumentos);
    let run = pedido.run.unwrap_or_default();
    let base = params![
        pedido.bot,
        pedido.lane,
        run,
        pedido.conta,
        pedido.ferramenta,
        digest,
        pedido.execucao,
        pedido.geracao,
        requisicao,
        agora
    ];
    let preso: Option<String> = c
        .query_row(
            &format!("SELECT estado FROM mexerica_concessoes_escrita WHERE {CASA} AND requisicao=?9 AND ?10=?10"),
            base,
            |r| r.get(0),
        )
        .optional()?;
    if let Some(estado) = preso {
        return Ok(match fase {
            Fase::Consumir => false,
            Fase::Conferir => matches!(estado.as_str(), "em_envio" | "concluida" | "falha" | "incerta"),
        });
    }
    let livre = format!(
        "SELECT id FROM mexerica_concessoes_escrita WHERE {CASA} AND ?9=?9 AND estado='aprovada' AND requisicao IS NULL
         AND expira_em>?10 ORDER BY criada_em LIMIT 1"
    );
    match fase {
        Fase::Conferir => Ok(c.query_row(&livre, base, |r| r.get::<_, String>(0)).optional()?.is_some()),
        Fase::Consumir => {
            let mudou = c.execute(
                &format!(
                    "UPDATE mexerica_concessoes_escrita SET estado='em_envio', requisicao=?9, enviada_em=?10
                     WHERE estado='aprovada' AND id=({livre})"
                ),
                base,
            )?;
            Ok(mudou == 1)
        }
    }
}

/// Registra o desfecho do pedido `requisicao`. Só sai de `em_envio`: um desfecho já gravado não muda.
pub(crate) fn assentar(c: &Connection, requisicao: &str, desfecho: Desfecho, agora: i64) -> Result<bool> {
    let mudou = c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado=?2, assentada_em=?3 WHERE requisicao=?1 AND estado='em_envio'",
        params![requisicao, desfecho.codigo(), agora],
    )?;
    Ok(mudou == 1)
}

/// Fecha as concessões ainda não usadas de uma ferramenta. Chame na transação que liga ou desliga a ferramenta.
pub(crate) fn revogar_ferramenta(c: &Connection, bot: &str, conta: &str, ferramenta: &str) -> Result<()> {
    c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado='revogada'
         WHERE bot=?1 AND conta=?2 AND ferramenta=?3 AND estado='aprovada'",
        [bot, conta, ferramenta],
    )?;
    Ok(())
}

/// Fecha as concessões ainda não usadas da conversa. Chame quando o turno termina: a aprovação vale só para o turno
/// em que o cartão foi respondido.
pub(crate) fn revogar_turno(c: &Connection, bot: &str, lane: &str) -> Result<()> {
    c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado='revogada' WHERE bot=?1 AND lane=?2 AND estado='aprovada'",
        [bot, lane],
    )?;
    Ok(())
}

/// Fecha a concessão do cartão `cartao` se ainda não foi usada. Chame quando a resposta do cartão não chega ao motor.
pub(crate) fn revogar_cartao(c: &Connection, cartao: &str) -> Result<()> {
    c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado='revogada' WHERE cartao=?1 AND estado='aprovada'",
        [cartao],
    )?;
    Ok(())
}

/// Fecha as concessões ainda não usadas da conta. Chame na transação que troca ou remove o vínculo.
pub(crate) fn revogar_conta(c: &Connection, conta: &str) -> Result<()> {
    c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado='revogada' WHERE conta=?1 AND estado='aprovada'",
        [conta],
    )?;
    Ok(())
}

/// Uma ação cujo desfecho ficou incerto e ainda não foi avisada.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Incerta {
    pub id: String,
    pub bot: String,
    pub lane: String,
    pub sessao: Option<String>,
    pub ferramenta: String,
}

/// Vence as concessões não usadas, marca como incerto o envio sem resposta no prazo (ou todos, depois de reiniciar o
/// Hub) e devolve o que ainda precisa de aviso.
pub(crate) fn varrer(c: &Connection, agora: i64, reinicio: bool) -> Result<Vec<Incerta>> {
    c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado='vencida' WHERE estado='aprovada' AND (expira_em<=?1 OR ?2)",
        params![agora, reinicio],
    )?;
    c.execute(
        "UPDATE mexerica_concessoes_escrita SET estado=?4, assentada_em=?1
         WHERE estado='em_envio' AND (enviada_em+?2<=?1 OR ?3)",
        params![agora, PRAZO_ENVIO_MS, reinicio, Desfecho::Incerta.codigo()],
    )?;
    let mut st = c.prepare(
        "SELECT id,bot,lane,sessao,ferramenta FROM mexerica_concessoes_escrita
         WHERE estado='incerta' AND avisada=0 ORDER BY assentada_em",
    )?;
    let linhas = st
        .query_map([], |r| {
            let sessao: String = r.get(3)?;
            Ok(Incerta {
                id: r.get(0)?,
                bot: r.get(1)?,
                lane: r.get(2)?,
                sessao: (!sessao.is_empty()).then_some(sessao),
                ferramenta: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(linhas)
}

fn marcar_avisada(c: &Connection, id: &str) -> Result<()> {
    c.execute("UPDATE mexerica_concessoes_escrita SET avisada=1 WHERE id=?1", [id])?;
    Ok(())
}

pub(crate) fn texto_aviso(ferramenta: &str) -> String {
    format!(
        "Não deu para confirmar se a ação «{ferramenta}» foi feita na conta conectada. Confira no serviço antes de pedir \
         de novo: o Mexerica não repete a ação sozinho."
    )
}

/// Publica na conversa o aviso das ações incertas.
pub(crate) fn avisar(hub: &Hub, reinicio: bool) {
    let pendentes = varrer(&hub.store.db.locked(), crate::store::now_ms(), reinicio);
    let pendentes = match pendentes {
        Ok(pendentes) => pendentes,
        Err(error) => {
            tracing::warn!(%error, "varredura das concessões de escrita falhou");
            return;
        }
    };
    for incerta in pendentes {
        let lane = Lane { chat: incerta.lane.clone(), session: incerta.sessao.clone() };
        let mut data = json!({"text": texto_aviso(&incerta.ferramenta), "style": "info", "author": incerta.bot});
        if let Some(sessao) = &incerta.sessao {
            data["session"] = json!(sessao);
        }
        if hub.add_entry(&lane, EntryKind::Notice, hub.store.max_turn(&lane.chat), &data).is_none() {
            tracing::warn!(bot = %incerta.bot, "aviso de ação incerta não publicado");
            continue;
        }
        if let Err(error) = marcar_avisada(&hub.store.db.locked(), &incerta.id) {
            tracing::warn!(%error, "aviso de ação incerta não marcado");
        }
    }
}

/// Depois de reiniciar o Hub, vence toda concessão não usada e marca como incerto todo envio aberto. Chame antes de
/// iniciar os bots, rotinas e tarefas, para que nada retomado consuma uma concessão de antes do reinício.
pub(crate) fn recuperar(hub: &Hub) -> Result<()> {
    varrer(&hub.store.db.locked(), crate::store::now_ms(), true)?;
    Ok(())
}

/// Publica os avisos pendentes e segue a varredura periódica.
pub(crate) fn start(hub: &Arc<Hub>) {
    avisar(hub, false);
    let weak = Arc::downgrade(hub);
    tokio::spawn(async move {
        let mut relogio = tokio::time::interval(Duration::from_secs(30));
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        relogio.tick().await;
        loop {
            relogio.tick().await;
            let Some(hub) = weak.upgrade() else { break };
            if hub.routines.stopping() {
                break;
            }
            avisar(&hub, false);
        }
    });
}

#[cfg(test)]
#[path = "aprovacao_escrita_tests.rs"]
mod tests;
