//! Conta criada pelo cartão de uma proposta: a marca do cartão e o login à espera da confirmação do dono.
//!
//! Garantia de segurança: o navegador não prova qual conta do fornecedor entrou. Por isso o login de uma conta de
//! cartão nunca grava tokens ativos: grava só uma candidata cifrada, que o dono confirma ou desfaz. A marca do cartão
//! nasce só na aprovação e não muda depois; os tokens ativos de uma conta de cartão sem login só vêm da candidata
//! confirmada. `conferir` impõe as duas regras em toda gravação do registro das contas, e recusa o resto.
use super::oauth_binding::{Origin, resumo_do_alvo};
use crate::market::Connector;
use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;

/// Quanto tempo a candidata espera a confirmação do dono.
pub(crate) const CONFIRMAR_POR_MS: i64 = 30 * 60 * 1000;

const MARCA: &str = "conta_do_cartao: a marca do cartão só nasce na aprovação e não muda.";
const CONFIGURACAO: &str = "conta_do_cartao: a configuração desta conta vem do cartão aprovado e não muda.";
const SEM_CONFIRMACAO: &str = "conta_do_cartao: o login desta conta só vale depois da confirmação do dono no cartão.";
pub(crate) const GERACAO: &str = "login_alterado: este login mudou ou venceu; entre de novo pelo cartão.";
const CONCESSAO: &str = "login_alterado: a conexão desta conta mudou depois do login; entre de novo pelo cartão.";
const TOKEN_VENCIDO: &str = "login_alterado: o acesso deste login já venceu; entre de novo pelo cartão.";

/// Tokens de um login pelo navegador ainda não confirmado. Nunca entram no ACP, no proxy nem na renovação.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Candidata {
    pub(crate) geracao: String,
    pub(crate) tentativa: String,
    /// Milissegundos desde a época.
    pub(crate) expira: i64,
    /// A autoridade que iniciou o login, reconferida na confirmação.
    origem: Origin,
    /// `resumo_do_alvo` da conta quando o login voltou: outra concessão, app ou endereço recusa a confirmação.
    alvo: String,
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_at: Option<u64>,
}

/// O `Debug` nunca imprime os tokens.
impl std::fmt::Debug for Candidata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Candidata")
            .field("geracao", &self.geracao)
            .field("expira", &self.expira)
            .finish_non_exhaustive()
    }
}

impl Candidata {
    pub(crate) fn vencida(&self, agora: i64) -> bool {
        agora >= self.expira
    }
}

/// O que a gravação em curso pode fazer numa conta de cartão, além de limpar.
#[derive(Clone, PartialEq)]
pub(crate) enum Licenca {
    /// A conta nova com esta marca nasce na aprovação do cartão.
    Aprovar(String),
    /// A conta com este ID recebe a candidata do login.
    Candidatar(String),
    /// A candidata da conta com este ID vira os tokens ativos.
    Promover(String),
    /// A renovação troca os tokens ativos da conta com este ID pelos que o fornecedor devolveu.
    Renovar(String),
}

thread_local! {
    static LICENCA: RefCell<Option<Licenca>> = const { RefCell::new(None) };
}

struct Escopo(Option<Licenca>);

impl Drop for Escopo {
    fn drop(&mut self) {
        LICENCA.with(|l| *l.borrow_mut() = self.0.take());
    }
}

/// Roda `f` com a licença valendo só nesta thread e só até `f` voltar; as gravações do registro são síncronas.
pub(crate) fn com_licenca<T>(licenca: Licenca, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let anterior = LICENCA.with(|l| l.borrow_mut().replace(licenca));
    let _escopo = Escopo(anterior);
    f()
}

fn ativa(c: &Connector) -> bool {
    c.oauth.as_ref().is_some_and(|o| !o.access_token.is_empty() || o.refresh_token.is_some())
}

fn tokens(c: &Connector) -> Option<(&str, Option<&str>)> {
    c.oauth.as_ref().map(|o| (o.access_token.as_str(), o.refresh_token.as_deref()))
}

/// O que o cartão aprovou não muda por outro caminho (chave, cabeçalho, comando, ficha ou Space). A URL só muda pelas
/// liberações conferidas na ficha.
fn mesma_configuracao(a: &Connector, b: &Connector) -> bool {
    a.command == b.command
        && a.args == b.args
        && a.env == b.env
        && a.headers == b.headers
        && a.servico == b.servico
        && a.tipo == b.tipo
        && a.space == b.space
}

/// Confere a mudança do registro antes de selar. Conta manual (sem marca) segue como sempre.
pub(crate) fn conferir(antes: &[Connector], depois: &[Connector]) -> Result<()> {
    let licenca = LICENCA.with(|l| l.borrow().clone());
    for c in depois {
        let anterior = antes.iter().find(|o| o.id == c.id);
        match anterior {
            Some(o) => {
                ensure!(o.cartao == c.cartao, MARCA);
                ensure!(c.cartao.is_none() || mesma_configuracao(o, c), CONFIGURACAO);
            }
            None => ensure!(
                c.cartao.is_none() || matches!(&licenca, Some(Licenca::Aprovar(e)) if c.cartao.as_ref() == Some(e)),
                MARCA
            ),
        }
        if c.cartao.is_none() {
            ensure!(c.candidata.is_none(), MARCA);
            continue;
        }
        if ativa(c) && anterior.map(tokens) != Some(tokens(c)) {
            let pode = match anterior {
                Some(o) if ativa(o) => licenca == Some(Licenca::Renovar(c.id.clone())),
                _ => licenca == Some(Licenca::Promover(c.id.clone())),
            };
            ensure!(pode, SEM_CONFIRMACAO);
        }
        if let Some(nova) = &c.candidata
            && anterior.and_then(|o| o.candidata.as_ref()) != Some(nova)
        {
            ensure!(licenca == Some(Licenca::Candidatar(c.id.clone())) && !ativa(c), SEM_CONFIRMACAO);
        }
    }
    Ok(())
}

/// Guarda o login como candidata, com os tokens ativos vazios, presa à autoridade que o iniciou e à concessão atual.
pub(crate) fn candidatar(
    c: &mut Connector,
    tentativa: &str,
    origem: &Origin,
    resposta: &Value,
    agora: i64,
) -> Result<Candidata> {
    ensure!(c.cartao.is_some(), MARCA);
    let mut provisoria = Connector { oauth: None, candidata: None, ..c.clone() };
    crate::market::oauth::store_tokens(&mut provisoria, resposta);
    let tokens = provisoria.oauth.take().ok_or_else(|| anyhow!("login sem tokens"))?;
    ensure!(!tokens.access_token.is_empty(), "login sem tokens");
    let oauth = c.oauth.as_mut().ok_or_else(|| anyhow!("Conta sem login"))?;
    oauth.access_token.clear();
    oauth.refresh_token = None;
    oauth.expires_at = None;
    let candidata = Candidata {
        geracao: crate::remote::crypto::b64(&crate::remote::crypto::random::<16>()),
        tentativa: tentativa.to_owned(),
        expira: agora + CONFIRMAR_POR_MS,
        origem: origem.clone(),
        alvo: resumo_do_alvo(c)?,
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token,
        expires_at: tokens.expires_at,
    };
    c.candidata = Some(candidata.clone());
    Ok(candidata)
}

/// A candidata desta geração vira os tokens ativos e devolve a autoridade que iniciou o login, para a transação
/// reconferir. Outra geração, candidata vencida, token vencido ou concessão trocada recusa sem mexer em nada.
pub(crate) fn promover(c: &mut Connector, geracao: &str, agora: i64) -> Result<Origin> {
    let candidata = c
        .candidata
        .as_ref()
        .filter(|cand| cand.geracao == geracao && !cand.vencida(agora))
        .cloned()
        .ok_or_else(|| anyhow!(GERACAO))?;
    ensure!(resumo_do_alvo(c)? == candidata.alvo, CONCESSAO);
    let segundos = u64::try_from(agora / 1000).unwrap_or_default();
    ensure!(candidata.expires_at.is_none_or(|fim| fim > segundos), TOKEN_VENCIDO);
    let oauth = c.oauth.as_mut().ok_or_else(|| anyhow!("Conta sem login"))?;
    oauth.access_token = candidata.access_token;
    oauth.refresh_token = candidata.refresh_token;
    oauth.expires_at = candidata.expires_at;
    c.candidata = None;
    Ok(candidata.origem)
}

/// Apaga só a candidata desta geração; a de outra tentativa fica.
pub(crate) fn descartar(c: &mut Connector, geracao: &str) -> Result<()> {
    ensure!(c.candidata.as_ref().is_some_and(|cand| cand.geracao == geracao), GERACAO);
    c.candidata = None;
    Ok(())
}

/// Apaga as candidatas vencidas e devolve os cartões delas ao passo de entrar, na mesma transação. Roda no desbloqueio do
/// cofre, a primeira leitura das contas em cada execução do Hub.
pub(crate) fn limpar_vencidas(store: &crate::store::Store) -> Result<()> {
    let agora = crate::store::now_ms();
    let vencida = |c: &Connector| c.candidata.as_ref().is_some_and(|cand| cand.vencida(agora));
    if !crate::market::connectors(store)?.iter().any(vencida) {
        return Ok(());
    }
    crate::market::update_connectors_com(
        store,
        |all| {
            let mut vencidas = Vec::new();
            for c in all.iter_mut().filter(|c| vencida(c)) {
                if let (Some(cartao), Some(cand)) = (c.cartao.clone(), c.candidata.take()) {
                    vencidas.push((cartao, cand.geracao));
                }
            }
            Ok(vencidas)
        },
        |db, vencidas: &Vec<(String, String)>| {
            for (cartao, geracao) in vencidas.clone() {
                crate::fork::propostas_catalogo::login::vencer(db, &cartao, &geracao)?;
            }
            Ok(())
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn conta(id: &str, cartao: Option<&str>) -> Connector {
        let mut c: Connector =
            serde_json::from_value(json!({"id": id, "name": id, "url": "https://servico.example.invalid/mcp"}))
                .unwrap();
        c.cartao = cartao.map(str::to_owned);
        c.oauth = Some(crate::market::oauth::OAuth::default());
        c
    }

    #[test]
    fn marca_so_nasce_com_licenca_e_nunca_muda() {
        let nova = conta("a", Some("cartao-1"));
        assert!(conferir(&[], std::slice::from_ref(&nova)).is_err());
        assert!(com_licenca(Licenca::Aprovar("outro".into()), || conferir(&[], std::slice::from_ref(&nova))).is_err());
        com_licenca(Licenca::Aprovar("cartao-1".into()), || conferir(&[], std::slice::from_ref(&nova))).unwrap();
        let mut sem = nova.clone();
        sem.cartao = None;
        assert!(conferir(std::slice::from_ref(&nova), std::slice::from_ref(&sem)).is_err());
        assert!(conferir(std::slice::from_ref(&sem), std::slice::from_ref(&nova)).is_err());
        assert!(LICENCA.with(|l| l.borrow().is_none()), "a licença não sobra depois do escopo");
    }

    #[test]
    fn conta_de_cartao_so_ganha_tokens_ativos_pela_candidata_confirmada() {
        let antes = conta("a", Some("cartao-1"));
        let mut direto = antes.clone();
        crate::market::oauth::store_tokens(&mut direto, &json!({"access_token": "fixture-direto"}));
        assert!(conferir(std::slice::from_ref(&antes), std::slice::from_ref(&direto)).is_err());

        let mut staged = antes.clone();
        let cand =
            candidatar(&mut staged, "tentativa-fixture-0001", &Origin::Local, &json!({"access_token": "fixture-a"}), 0)
                .unwrap();
        assert!(!staged.oauth.as_ref().unwrap().signed_in());
        assert!(conferir(std::slice::from_ref(&antes), std::slice::from_ref(&staged)).is_err());
        com_licenca(Licenca::Candidatar("a".into()), || {
            conferir(std::slice::from_ref(&antes), std::slice::from_ref(&staged))
        })
        .unwrap();

        let mut promovida = staged.clone();
        assert!(promover(&mut promovida, "outra", 1).is_err());
        assert!(promover(&mut promovida.clone(), &cand.geracao, CONFIRMAR_POR_MS).is_err(), "vencida");
        promover(&mut promovida, &cand.geracao, 1).unwrap();
        assert!(conferir(std::slice::from_ref(&staged), std::slice::from_ref(&promovida)).is_err());
        com_licenca(Licenca::Promover("a".into()), || {
            conferir(std::slice::from_ref(&staged), std::slice::from_ref(&promovida))
        })
        .unwrap();
        assert_eq!(promovida.oauth.as_ref().unwrap().access_token, "fixture-a");

        let mut manual = conta("m", None);
        let antes_manual = manual.clone();
        crate::market::oauth::store_tokens(&mut manual, &json!({"access_token": "fixture-m"}));
        conferir(std::slice::from_ref(&antes_manual), std::slice::from_ref(&manual)).unwrap();
    }

    #[test]
    fn promover_recusa_concessao_trocada_e_token_vencido() {
        let mut c = conta("a", Some("cartao-1"));
        let resposta = json!({"access_token": "fixture-a"});
        let cand = candidatar(&mut c, "tentativa-fixture-0001", &Origin::Local, &resposta, 0).unwrap();
        let mut outro_app = c.clone();
        outro_app.oauth.as_mut().unwrap().client_id = "outro-app".into();
        assert_eq!(promover(&mut outro_app, &cand.geracao, 1).unwrap_err().to_string(), CONCESSAO);
        assert!(outro_app.candidata.is_some() && !ativa(&outro_app));
        let mut outro_endereco = c.clone();
        outro_endereco.url = Some("https://outro.example.invalid/mcp".into());
        assert_eq!(promover(&mut outro_endereco, &cand.geracao, 1).unwrap_err().to_string(), CONCESSAO);

        let agora = crate::store::now_ms();
        let mut curto = conta("b", Some("cartao-2"));
        let resposta = json!({"access_token": "fixture-b", "expires_in": 60});
        let cand = candidatar(&mut curto, "tentativa-fixture-0002", &Origin::Local, &resposta, agora).unwrap();
        assert_eq!(promover(&mut curto.clone(), &cand.geracao, agora + 61_000).unwrap_err().to_string(), TOKEN_VENCIDO);
        assert_eq!(promover(&mut curto, &cand.geracao, agora).unwrap(), Origin::Local);
    }

    #[test]
    fn desfazer_so_apaga_a_propria_geracao() {
        let mut c = conta("a", Some("cartao-1"));
        let cand =
            candidatar(&mut c, "tentativa-fixture-0001", &Origin::Local, &json!({"access_token": "fixture-a"}), 0)
                .unwrap();
        assert!(descartar(&mut c, "outra").is_err());
        assert!(c.candidata.is_some());
        descartar(&mut c, &cand.geracao).unwrap();
        assert!(c.candidata.is_none());
        assert!(!format!("{cand:?}").contains("fixture-a"));
    }
}
