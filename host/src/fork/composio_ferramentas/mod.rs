//! As ferramentas dos apps do Composio para os bots, sem código de nenhum app. O Hub é dono das regras (quais
//! ferramentas cada bot pode usar, o cartão de cada chamada) e o Composio só executa. Cada conta do catálogo é um app que
//! a pessoa conectou no Composio, e os bots a usam pelo mesmo caminho das outras contas MCP do catálogo.
//!
//! `Fonte` tem os dois lados que o Hub precisa: listar as ferramentas do app e executar uma delas na conta conectada.
//! Hoje só existe a fonte da chave própria do Space; o modo gerenciado entra como outra implementação.
use crate::fork::composio_propria::{Rota, cliente, rota};
use crate::market::Connector;
use crate::store::Store;
use anyhow::{Context, Result, anyhow, ensure};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use zeroize::Zeroizing;

/// Teto da lista que o Hub mostra ao bot: abaixo dos 64 KiB que o Guard aceita num quadro, com folga para o envelope.
const LISTA_MAX: usize = 56 * 1024;
/// Teto do texto de cada descrição. Uma descrição maior desligaria a ferramenta para sempre.
const DESCRICAO_MAX: usize = 2 * 1024;
/// Teto do resultado devolvido ao bot. O texto vai escapado dentro do quadro e pode dobrar de tamanho: o dobro
/// ainda cabe nos 64 KiB do Guard.
const RESULTADO_MAX: usize = 30 * 1024;
const PROFUNDIDADE_MAX: usize = 10;

pub(crate) trait Fonte {
    /// A conexão do app em que uma ferramenta roda.
    type Conexao;
    /// As ferramentas do app, no formato MCP (`name`, `title`, `description`, `inputSchema`), sempre na mesma ordem.
    async fn listar(&self, app: &str) -> Result<Vec<Value>>;
    /// A conexão ativa do app, lida antes do envio: só consulta, nada é executado.
    async fn conexao(&self, app: &str) -> Result<Self::Conexao>;
    /// Executa a ferramenta na conexão e devolve o resultado MCP (`content`, `isError`).
    async fn executar(&self, conexao: &Self::Conexao, ferramenta: &str, argumentos: &Value) -> Result<Value>;
}

/// A fonte da conta: a chave própria do Space da conta. Sem chave, é erro: não há volta para a conta gerenciada.
pub(crate) fn da_conta(store: &Store, conta: &Connector) -> Result<Propria> {
    ensure!(conta.composio_app.is_some(), "Conta do Composio sem app");
    match rota(store, &conta.space)? {
        Rota::Propria { chave, .. } => Ok(Propria { chave }),
        Rota::Gerenciada => Err(anyhow!("composio_sem_chave: guarde a chave de API do seu Composio neste Space.")),
    }
}

pub(crate) struct Propria {
    chave: Zeroizing<String>,
}

impl Propria {
    /// O que a mediação precisa tirar de qualquer texto que volte ao bot.
    pub(crate) fn segredo(&self) -> &str {
        &self.chave
    }
}

impl Fonte for Propria {
    type Conexao = cliente::ContaAtiva;

    async fn listar(&self, app: &str) -> Result<Vec<Value>> {
        let falha = |f: cliente::Falha| anyhow!(f.mensagem());
        cliente::conta_ativa(&self.chave, app).await.map_err(falha)?;
        let importantes = cliente::ferramentas(&self.chave, app, true).await.map_err(falha)?;
        let todas = cliente::ferramentas(&self.chave, app, false).await.map_err(falha)?;
        Ok(montar_lista(app, &importantes, &todas))
    }

    async fn conexao(&self, app: &str) -> Result<cliente::ContaAtiva> {
        cliente::conta_ativa(&self.chave, app).await.map_err(|f| anyhow!(f.mensagem()))
    }

    async fn executar(&self, conexao: &cliente::ContaAtiva, ferramenta: &str, argumentos: &Value) -> Result<Value> {
        ensure!(nome_valido(ferramenta) && argumentos.is_object(), "Ferramenta do Composio inválida");
        let resposta =
            cliente::executar(&self.chave, ferramenta, conexao, argumentos).await.map_err(|f| anyhow!(f.mensagem()))?;
        Ok(resultado(&resposta))
    }
}

/// As principais primeiro (como o Composio as marca), depois as outras, cada grupo por nome. Para no teto da lista:
/// a mesma resposta do Composio dá sempre a mesma lista.
fn montar_lista(app: &str, importantes: &[Value], todas: &[Value]) -> Vec<Value> {
    let do_app = |item: &&Value| {
        item.pointer("/toolkit/slug").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case(app))
    };
    let ordenar = |itens: &[Value]| {
        let mut lista: Vec<Value> = itens.iter().filter(do_app).filter_map(ferramenta_mcp).collect();
        lista.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        lista
    };
    let mut vistas = BTreeSet::new();
    let mut tamanho = 0;
    let mut lista = Vec::new();
    for ferramenta in ordenar(importantes).into_iter().chain(ordenar(todas)) {
        let nome = ferramenta["name"].as_str().unwrap_or_default().to_owned();
        if !vistas.insert(nome) {
            continue;
        }
        tamanho += ferramenta.to_string().len() + 1;
        if tamanho > LISTA_MAX {
            break;
        }
        lista.push(ferramenta);
    }
    lista
}

fn nome_valido(nome: &str) -> bool {
    (1..=64).contains(&nome.len()) && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn profundidade(valor: &Value) -> usize {
    match valor {
        Value::Object(campos) => 1 + campos.values().map(profundidade).max().unwrap_or(0),
        Value::Array(itens) => 1 + itens.iter().map(profundidade).max().unwrap_or(0),
        _ => 0,
    }
}

fn cortar(texto: &str, limite: usize) -> String {
    if texto.len() <= limite {
        return texto.to_owned();
    }
    let mut fim = limite.saturating_sub('…'.len_utf8());
    while !texto.is_char_boundary(fim) {
        fim -= 1;
    }
    format!("{}…", &texto[..fim])
}

/// Uma ferramenta do Composio como o bot a vê. Sem nome válido, obsoleta ou com entrada funda demais, fica fora.
fn ferramenta_mcp(item: &Value) -> Option<Value> {
    let nome = item.get("slug").and_then(Value::as_str).filter(|n| nome_valido(n))?;
    if item.get("is_deprecated") == Some(&Value::Bool(true)) {
        return None;
    }
    let mut entrada = item.get("input_parameters").filter(|e| e.is_object()).cloned().unwrap_or_else(|| json!({}));
    if entrada.get("type").is_none() {
        entrada["type"] = json!("object");
    }
    if entrada["type"] != "object" || profundidade(&entrada) > PROFUNDIDADE_MAX {
        return None;
    }
    let mut ferramenta = json!({"name": nome, "inputSchema": entrada});
    if let Some(titulo) = item.get("name").and_then(Value::as_str) {
        ferramenta["title"] = json!(cortar(titulo, 200));
    }
    if let Some(descricao) = item.get("description").and_then(Value::as_str) {
        ferramenta["description"] = json!(cortar(descricao, DESCRICAO_MAX));
    }
    Some(ferramenta)
}

/// O corpo do Composio como resultado MCP: os dados (ou o erro) em texto, com teto.
fn resultado(resposta: &Value) -> Value {
    let ok = resposta.get("successful") == Some(&Value::Bool(true));
    let corpo =
        if ok { resposta.get("data").cloned().unwrap_or(Value::Null) } else { json!({"error": resposta.get("error")}) };
    let texto = cortar(&corpo.to_string(), RESULTADO_MAX);
    json!({"content": [{"type": "text", "text": texto}], "isError": !ok})
}

/// O app da conta, já conferido.
pub(crate) fn app(conta: &Connector) -> Result<&str> {
    conta
        .composio_app
        .as_deref()
        .filter(|a| crate::fork::composio_propria::app_valido(a))
        .context("Conta do Composio sem app")
}
