//! Composio com a conta da própria pessoa: ela cola a chave de API do projeto dela, por Space, e o Hub lê as
//! conexões que ela já tem lá. O modo gerenciado continua o padrão; com a chave guardada no Space, a chave dela ganha
//! e nada passa pela conta Mexerica. Se a chave falhar ou for revogada, o erro aparece: não há volta silenciosa para o
//! modo gerenciado.
//!
//! A chave fica selada no cofre (`composio-propria/<space>`) e nunca volta ao app, a log, a erro nem ao espelho: a
//! tela recebe só a projeção (`configurada`, os quatro últimos caracteres e os apps conectados). A geração
//! (`composio-propria.geracao/<space>`) muda a cada troca e prende o cache das conexões à chave que as leu.
pub(crate) mod cliente;
#[cfg(test)]
mod tests;

use crate::{LockExt, api::devices::Caller, hub::Hub, store::Store};
use anyhow::{Result, anyhow, ensure};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub(crate) use cliente::Falha;

/// Métodos do app.
pub(crate) const METHODS: [&str; 4] =
    ["composioPropria", "composioPropriaSalvar", "composioPropriaRemover", "composioPropriaConectar"];

const MIN_CHAVE: usize = 8;
const MAX_CHAVE: usize = 256;
/// Por quanto tempo a lista de conexões lida vale antes de perguntar de novo ao Composio.
const VALIDADE_CACHE: Duration = Duration::from_secs(60);

/// Uma troca de chave por vez: uma validação lenta não grava por cima de uma remoção feita enquanto esperava.
static OPERACAO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Segura a troca e a remoção da chave enquanto um pedido dos bots confere a chave e fala com o Composio: uma remoção
/// espera o pedido em andamento, e um pedido que começa depois dela já vê a chave nova ou nenhuma.
pub(crate) async fn operacao() -> tokio::sync::MutexGuard<'static, ()> {
    OPERACAO.lock().await
}

/// Conexões lidas, por geração da chave. A geração é aleatória a cada gravação, então uma entrada nunca serve a outra
/// chave ou outro Space.
static CACHE: LazyLock<Mutex<HashMap<String, Lida>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

struct Lida {
    apps: Vec<App>,
    em: Instant,
}

fn slot_chave(space: &str) -> String {
    format!("composio-propria/{space}")
}

fn slot_geracao(space: &str) -> String {
    format!("composio-propria.geracao/{space}")
}

/// Um app com conexão no projeto da pessoa, sem ID de conta nem dado do fornecedor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct App {
    toolkit: String,
    nome: String,
    ativas: usize,
    expiradas: usize,
}

/// De onde sai a credencial do Composio neste Space.
pub(crate) enum Rota {
    /// Sem chave da pessoa: a conta Mexerica, pelo serviço gerenciado.
    Gerenciada,
    /// A chave da pessoa. Uma falha dela é erro, nunca motivo para usar a gerenciada.
    Propria { chave: Zeroizing<String>, geracao: String },
}

/// A rota do Space. Com chave guardada e cofre trancado ou ilegível, é erro, nunca `Gerenciada`. Chave e geração saem
/// da mesma leitura: uma gravação no meio não junta a chave antiga com a geração nova.
pub(crate) fn rota(store: &Store, space: &str) -> Result<Rota> {
    let slot = slot_chave(space);
    let (selada, geracao) = {
        let db = store.db.locked();
        let ler = |k: &str| db.query_row("SELECT v FROM kv WHERE k = ?", [k], |r| r.get::<_, String>(0)).optional();
        (ler(&slot)?, ler(&slot_geracao(space))?)
    };
    let Some(selada) = selada else { return Ok(Rota::Gerenciada) };
    let chave = Zeroizing::new(
        crate::market::vault::open_ciphertext(store, &slot, &selada)
            .map_err(|_| anyhow!("cofre_trancado: destrave o cofre para usar a sua conta do Composio."))?,
    );
    Ok(Rota::Propria { chave, geracao: geracao.unwrap_or_default() })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pedido {
    #[serde(default)]
    #[allow(dead_code)]
    space_id: Option<Value>,
    #[serde(default)]
    chave: Option<String>,
    #[serde(default)]
    app: Option<String>,
}

/// O app do Composio como o Hub o guarda: o slug em minúsculas (`gmail`, `google_calendar`).
pub(crate) fn app_valido(app: &str) -> bool {
    cliente::slug_valido(app) && !app.chars().any(|c| c.is_ascii_uppercase())
}

/// A chave colada: sem espaços nas pontas, só ASCII visível, sem aspas nem barra invertida, de tamanho plausível. O
/// erro nunca a repete.
fn chave(texto: Option<&str>) -> Result<Zeroizing<String>> {
    let chave = texto.map(str::trim).unwrap_or_default();
    ensure!(
        (MIN_CHAVE..=MAX_CHAVE).contains(&chave.len())
            && chave.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\'),
        "chave_formato: o texto colado não parece uma chave de API do Composio."
    );
    Ok(Zeroizing::new(chave.to_owned()))
}

pub(crate) async fn call(hub: &Arc<Hub>, caller: &Caller, method: &str, body: Value) -> Result<Value> {
    let space = crate::market::contas::space_do_pedido(&hub.store, &body)?;
    let pedido: Pedido = serde_json::from_value(body)
        .map_err(|_| anyhow!("pedido_invalido: pedido da conta própria do Composio inválido."))?;
    match method {
        "composioPropria" => {
            if hub.store.kv_read(&slot_chave(&space))?.is_some() {
                crate::market::vault::unlock_para(hub.clone(), caller).await?;
            }
            estado(&hub.store, &space).await
        }
        "composioPropriaSalvar" => {
            let candidata = chave(pedido.chave.as_deref())?;
            let _operacao = OPERACAO.lock().await;
            let apps = cliente::apps(&candidata).await.map_err(|falha| anyhow!(falha.mensagem()))?;
            crate::market::vault::unlock_para(hub.clone(), caller).await?;
            let geracao = gravar(&hub.store, &space, &candidata)?;
            CACHE.locked().insert(geracao, Lida { apps: apps.clone(), em: Instant::now() });
            Ok(projecao(&space, Some(&fim(&candidata)), None, &apps))
        }
        "composioPropriaRemover" => {
            let _operacao = OPERACAO.lock().await;
            remover(&hub.store, &space)?;
            Ok(projecao(&space, None, None, &[]))
        }
        "composioPropriaConectar" => {
            let app = pedido
                .app
                .as_deref()
                .filter(|app| app_valido(app))
                .ok_or_else(|| anyhow!("pedido_invalido: app inválido."))?;
            if hub.store.kv_read(&slot_chave(&space))?.is_some() {
                crate::market::vault::unlock_para(hub.clone(), caller).await?;
            }
            let Rota::Propria { chave, .. } = rota(&hub.store, &space)? else {
                return Err(anyhow!("composio_sem_chave: guarde a chave de API do seu Composio neste Space antes."));
            };
            cliente::conta_ativa(&chave, app).await.map_err(|falha| anyhow!(falha.mensagem()))?;
            crate::market::contas::conectar_composio(&hub.store, &space, app, &nome_do_app(app))
        }
        _ => Err(anyhow!("{method} não é um método da conta própria do Composio")),
    }
}

/// O que a tela vê. Sem chave: modo gerenciado. Com chave: modo próprio, mesmo quando a chave falha (`erro`).
fn projecao(space: &str, fim: Option<&str>, erro: Option<Falha>, apps: &[App]) -> Value {
    json!({
        "spaceId": space,
        "modo": if fim.is_some() { "propria" } else { "gerenciada" },
        "configurada": fim.is_some(),
        "final": fim,
        "erro": erro.map(Falha::codigo),
        "apps": apps,
    })
}

fn fim(chave: &str) -> String {
    chave[chave.len().saturating_sub(4)..].to_owned()
}

/// A projeção do Space: lê as conexões com a chave guardada (ou usa a leitura recente da mesma geração).
async fn estado(store: &Store, space: &str) -> Result<Value> {
    let Rota::Propria { chave, geracao } = rota(store, space)? else {
        return Ok(projecao(space, None, None, &[]));
    };
    let fim = fim(&chave);
    let recente =
        CACHE.locked().get(&geracao).filter(|lida| lida.em.elapsed() < VALIDADE_CACHE).map(|lida| lida.apps.clone());
    if let Some(apps) = recente {
        return Ok(projecao(space, Some(&fim), None, &apps));
    }
    match cliente::apps(&chave).await {
        Ok(apps) => {
            if store.kv_read(&slot_geracao(space))?.as_deref() == Some(geracao.as_str()) {
                CACHE.locked().insert(geracao, Lida { apps: apps.clone(), em: Instant::now() });
            }
            Ok(projecao(space, Some(&fim), None, &apps))
        }
        Err(falha) => {
            CACHE.locked().remove(&geracao);
            Ok(projecao(space, Some(&fim), Some(falha), &[]))
        }
    }
}

/// Chave e geração nova na mesma transação que confere o Space: um salvamento que termina depois da exclusão do Space
/// não recria o registro. O cache da geração anterior sai junto.
fn gravar(store: &Store, space: &str, chave: &str) -> Result<String> {
    let selada = crate::market::vault::seal(store, &slot_chave(space), chave)?;
    let geracao = uuid::Uuid::new_v4().to_string();
    let anterior = store.kv_read(&slot_geracao(space))?;
    {
        let mut db = store.db.locked();
        let transacao = db.transaction()?;
        crate::fork::spaces::store::require_space(&transacao, space)?;
        crate::market::vault::write_sealed(&transacao, &slot_chave(space), &selada)?;
        transacao.execute(
            "INSERT INTO kv(k,v) VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=?2",
            rusqlite::params![slot_geracao(space), geracao],
        )?;
        transacao.commit()?;
    }
    if let Some(anterior) = anterior {
        CACHE.locked().remove(&anterior);
    }
    Ok(geracao)
}

/// Volta ao modo gerenciado: apaga a chave e a geração do Space e o cache das conexões lidas com ela. Não abre o
/// cofre: funciona com ele trancado.
fn remover(store: &Store, space: &str) -> Result<()> {
    let mut db = store.db.locked();
    let transacao = db.transaction()?;
    apagar_do_space(&transacao, space)?;
    transacao.commit()?;
    Ok(())
}

/// Apaga a chave, a geração e o cache do Space na transação de quem chama; a exclusão do Space usa a mesma.
pub(crate) fn apagar_do_space(c: &rusqlite::Connection, space: &str) -> Result<()> {
    let geracao: Option<String> =
        OptionalExtension::optional(c.query_row("SELECT v FROM kv WHERE k=?1", [slot_geracao(space)], |r| r.get(0)))?;
    c.execute("DELETE FROM kv WHERE k IN (?1, ?2)", rusqlite::params![slot_chave(space), slot_geracao(space)])?;
    if let Some(geracao) = geracao {
        CACHE.locked().remove(&geracao);
    }
    Ok(())
}

/// Junta as contas por app: `gmail` com duas ativas e uma expirada vira um item.
fn agrupar(contas: impl IntoIterator<Item = (String, cliente::Situacao)>) -> Vec<App> {
    let mut por_app: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (toolkit, situacao) in contas {
        let contagem = por_app.entry(toolkit).or_default();
        match situacao {
            cliente::Situacao::Ativa => contagem.0 += 1,
            cliente::Situacao::Expirada => contagem.1 += 1,
        }
    }
    por_app
        .into_iter()
        .map(|(toolkit, (ativas, expiradas))| App { nome: nome_do_app(&toolkit), toolkit, ativas, expiradas })
        .collect()
}

/// `google_calendar` → `Google Calendar`.
fn nome_do_app(toolkit: &str) -> String {
    toolkit
        .split(['_', '-'])
        .filter(|parte| !parte.is_empty())
        .map(|parte| {
            let mut letras = parte.chars();
            letras.next().map(|primeira| primeira.to_uppercase().chain(letras).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
