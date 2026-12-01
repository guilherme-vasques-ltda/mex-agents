//! A API do Composio com a chave da pessoa: as contas conectadas do projeto dono da chave, as ferramentas de um app e
//! a execução de uma ferramenta na conta do app. A chave só vai no cabeçalho `x-api-key`; nenhuma falha a repete nem
//! repete a resposta do Composio.
use super::App;
use serde_json::{Value, json};
use std::sync::LazyLock;
use std::time::Duration;

const API: &str = "https://backend.composio.dev/api/v3.1";
const TIMEOUT: Duration = Duration::from_secs(15);
/// A execução espera o app do outro lado (ler e-mails, buscar reuniões).
const TIMEOUT_EXECUTAR: Duration = Duration::from_secs(45);
/// Páginas de contas lidas no máximo (200 por página).
pub(super) const MAX_PAGINAS: usize = 10;

#[cfg(test)]
tokio::task_local! {
    pub(crate) static TEST_API: String;
}

fn api_base() -> String {
    #[cfg(test)]
    if let Ok(api) = TEST_API.try_with(Clone::clone) {
        return api;
    }
    API.into()
}

/// Por que a leitura falhou, sem dado da chave nem da resposta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Falha {
    /// 401 ou 403: chave errada, revogada ou sem acesso ao projeto.
    ChaveRecusada,
    /// Rede, limite de uso ou erro do lado do Composio.
    Indisponivel,
    /// O Composio respondeu algo que não é a lista de contas.
    RespostaInvalida,
    /// O app não tem conta ativa no projeto da chave.
    SemConta,
    /// O app tem mais de uma conta ativa: o Hub não escolhe por a pessoa.
    ContaAmbigua,
    /// O Composio recusou o pedido da ferramenta (ferramenta ou argumentos inválidos).
    PedidoRecusado,
}

impl Falha {
    pub(crate) fn codigo(self) -> &'static str {
        match self {
            Falha::ChaveRecusada => "chave_recusada",
            Falha::Indisponivel => "composio_indisponivel",
            Falha::RespostaInvalida => "resposta_invalida",
            Falha::SemConta => "app_sem_conta",
            Falha::ContaAmbigua => "app_com_varias_contas",
            Falha::PedidoRecusado => "pedido_recusado",
        }
    }

    pub(crate) fn mensagem(self) -> String {
        let texto = match self {
            Falha::ChaveRecusada => {
                "o Composio não aceitou esta chave. Confira se ela é do projeto certo e não foi revogada."
            }
            Falha::Indisponivel => "não deu para falar com o Composio agora. Tente de novo em instantes.",
            Falha::RespostaInvalida => "o Composio respondeu de um jeito inesperado. Tente de novo em instantes.",
            Falha::SemConta => "este app não tem conta ativa na sua conta do Composio. Conecte ou reconecte o app lá.",
            Falha::ContaAmbigua => {
                "este app tem mais de uma conta ativa na sua conta do Composio. Deixe só uma ativa para usar com os bots."
            }
            Falha::PedidoRecusado => "o Composio recusou o pedido desta ferramenta. Confira os argumentos.",
        };
        format!("{}: {texto}", self.codigo())
    }
}

pub(super) enum Situacao {
    Ativa,
    Expirada,
}

/// `ACTIVE` conta como ativa; `EXPIRED`, `FAILED` e `INACTIVE` pedem reconexão; quem ainda está entrando fica fora.
fn situacao(status: &str) -> Option<Situacao> {
    match status {
        "ACTIVE" => Some(Situacao::Ativa),
        "EXPIRED" | "FAILED" | "INACTIVE" => Some(Situacao::Expirada),
        _ => None,
    }
}

/// Os apps com conta no projeto da chave. Também é a validação: chave recusada é `ChaveRecusada`.
pub(super) async fn apps(chave: &str) -> Result<Vec<App>, Falha> {
    let mut contas = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGINAS {
        let mut consulta = vec![("limit", "200".to_owned()), ("account_type", "ALL".to_owned())];
        if let Some(cursor) = &cursor {
            consulta.push(("cursor", cursor.clone()));
        }
        let pagina = pagina(chave, &consulta).await?;
        let itens = pagina.get("items").and_then(Value::as_array).ok_or(Falha::RespostaInvalida)?;
        for item in itens {
            let toolkit = item.pointer("/toolkit/slug").and_then(Value::as_str);
            let status = item.get("status").and_then(Value::as_str);
            if let (Some(toolkit), Some(situacao)) = (toolkit, status.and_then(situacao))
                && slug_valido(toolkit)
            {
                contas.push((toolkit.to_ascii_lowercase(), situacao));
            }
        }
        cursor = pagina.get("next_cursor").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_owned);
        if cursor.is_none() {
            return Ok(super::agrupar(contas));
        }
    }
    Err(Falha::RespostaInvalida)
}

/// A conta ativa de um app no projeto da chave.
pub(crate) struct ContaAtiva {
    pub(crate) id: String,
    usuario: Option<String>,
}

/// A única conta ativa do app. Nenhuma é `SemConta`; mais de uma é `ContaAmbigua`.
pub(crate) async fn conta_ativa(chave: &str, app: &str) -> Result<ContaAtiva, Falha> {
    let mut ativas = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGINAS {
        let mut consulta =
            vec![("limit", "200".to_owned()), ("account_type", "ALL".to_owned()), ("toolkit_slugs", app.to_owned())];
        if let Some(cursor) = &cursor {
            consulta.push(("cursor", cursor.clone()));
        }
        let pagina = pagina(chave, &consulta).await?;
        let itens = pagina.get("items").and_then(Value::as_array).ok_or(Falha::RespostaInvalida)?;
        for item in itens {
            let do_app =
                item.pointer("/toolkit/slug").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case(app));
            let id = item.get("id").and_then(Value::as_str).filter(|id| slug_valido(id));
            if let (true, Some("ACTIVE"), Some(id)) = (do_app, item.get("status").and_then(Value::as_str), id) {
                let usuario = item.get("user_id").and_then(Value::as_str).filter(|u| !u.is_empty() && u.len() <= 256);
                ativas.push(ContaAtiva { id: id.to_owned(), usuario: usuario.map(str::to_owned) });
            }
        }
        cursor = pagina.get("next_cursor").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_owned);
        if cursor.is_none() {
            return match ativas.len() {
                0 => Err(Falha::SemConta),
                1 => ativas.pop().ok_or(Falha::SemConta),
                _ => Err(Falha::ContaAmbigua),
            };
        }
    }
    Err(Falha::RespostaInvalida)
}

/// As ferramentas do app como o Composio as descreve (`importantes`: só as marcadas como principais).
pub(crate) async fn ferramentas(chave: &str, app: &str, importantes: bool) -> Result<Vec<Value>, Falha> {
    let mut todas = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGINAS {
        let mut consulta = vec![("toolkit_slug", app.to_owned()), ("limit", "200".to_owned())];
        if importantes {
            consulta.push(("important", "true".to_owned()));
        }
        if let Some(cursor) = &cursor {
            consulta.push(("cursor", cursor.clone()));
        }
        let url = reqwest::Url::parse_with_params(&format!("{}/tools", api_base()), &consulta)
            .map_err(|_| Falha::Indisponivel)?;
        let pagina = resposta(http().get(url).header("x-api-key", chave).timeout(TIMEOUT)).await?;
        todas.extend(pagina.get("items").and_then(Value::as_array).ok_or(Falha::RespostaInvalida)?.iter().cloned());
        cursor = pagina.get("next_cursor").and_then(Value::as_str).filter(|c| !c.is_empty()).map(str::to_owned);
        if cursor.is_none() {
            return Ok(todas);
        }
    }
    Err(Falha::RespostaInvalida)
}

/// Executa a ferramenta na conta do app. A resposta é o corpo do Composio (`successful`, `data`, `error`).
pub(crate) async fn executar(
    chave: &str,
    ferramenta: &str,
    conta: &ContaAtiva,
    argumentos: &Value,
) -> Result<Value, Falha> {
    let mut url = reqwest::Url::parse(&format!("{}/tools/execute/", api_base())).map_err(|_| Falha::Indisponivel)?;
    url.path_segments_mut().map_err(|()| Falha::Indisponivel)?.pop_if_empty().push(ferramenta);
    let mut corpo = json!({"connected_account_id": conta.id, "arguments": argumentos});
    if let Some(usuario) = &conta.usuario {
        corpo["user_id"] = json!(usuario);
    }
    resposta(http().post(url).header("x-api-key", chave).json(&corpo).timeout(TIMEOUT_EXECUTAR)).await
}

pub(super) fn slug_valido(slug: &str) -> bool {
    (1..=64).contains(&slug.len()) && slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Sem seguir redirect: a chave vai no cabeçalho e não pode acompanhar um 3xx para outra origem. Um 3xx é
/// `Indisponivel`.
fn http() -> &'static reqwest::Client {
    static CLIENTE: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("TLS setup failed: install the ca-certificates package")
    });
    &CLIENTE
}

async fn pagina(chave: &str, consulta: &[(&str, String)]) -> Result<Value, Falha> {
    let url = reqwest::Url::parse_with_params(&format!("{}/connected_accounts", api_base()), consulta)
        .map_err(|_| Falha::Indisponivel)?;
    resposta(http().get(url).header("x-api-key", chave).timeout(TIMEOUT)).await
}

async fn resposta(pedido: reqwest::RequestBuilder) -> Result<Value, Falha> {
    let resposta = pedido.send().await.map_err(|_| Falha::Indisponivel)?;
    match resposta.status().as_u16() {
        200..=299 => resposta.json::<Value>().await.map_err(|_| Falha::RespostaInvalida),
        401 | 403 => Err(Falha::ChaveRecusada),
        400 | 404 | 422 => Err(Falha::PedidoRecusado),
        _ => Err(Falha::Indisponivel),
    }
}
