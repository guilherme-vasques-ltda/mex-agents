//! A sessão MCP que o Hub serve para uma conta do Composio, sem processo nem rede até o Composio. Cada quadro passa
//! pela mesma mediação das outras contas do catálogo: a autorização antes de sair, o Guard e o filtro na volta.
use super::{Mediation, OpenMediation};
use crate::{
    fork::{
        composio_ferramentas::{self, Fonte, Propria},
        composio_propria,
        conectores::mcp_version,
    },
    guard_hub::mcp::http,
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub(super) struct Session<'a> {
    pub(super) mediation: OpenMediation<'a>,
    fonte: Propria,
    app: String,
}

impl<'a> Session<'a> {
    pub(super) fn new(mut mediation: OpenMediation<'a>) -> Result<Self> {
        let app = composio_ferramentas::app(&mediation.saved)?.to_owned();
        let fonte = composio_ferramentas::da_conta(&mediation.hub.store, &mediation.saved)?;
        mediation.secret(fonte.segredo());
        mediation.secrets.sort_unstable_by_key(|s| std::cmp::Reverse(s.len()));
        Ok(Self { mediation, fonte, app })
    }

    pub(super) async fn exchange(&mut self, frame: Value) -> Result<Option<Value>> {
        let mcp_method = http::method(&frame)?.to_owned();
        if mcp_method == "notifications/initialized" || mcp_method == "initialize" {
            self.autorizar(&frame, &mcp_method)?;
            if mcp_method == "notifications/initialized" {
                return Ok(None);
            }
        }
        let result = if mcp_method == "initialize" {
            json!({
                "protocolVersion": mcp_version::PREFERIDA.as_str(), "capabilities": {"tools": {}},
                "serverInfo": {"name": "composio", "version": "1"}
            })
        } else {
            let _operacao = composio_propria::operacao().await;
            self.chave_vigente()?;
            if mcp_method == "tools/list" {
                self.autorizar(&frame, &mcp_method)?;
                json!({"tools": self.fonte.listar(&self.app).await?})
            } else if mcp_method == "tools/call" {
                let ferramenta = frame["params"]["name"].as_str().context("Ferramenta MCP inválida")?;
                let conexao = self.fonte.conexao(&self.app).await?;
                self.autorizar(&frame, &mcp_method)?;
                self.fonte.executar(&conexao, ferramenta, &frame["params"]["arguments"]).await?
            } else {
                bail!("Método MCP indisponível no Composio")
            }
        };
        let response = json!({"jsonrpc": "2.0", "id": frame["id"], "result": result});
        self.mediation.observe(response, &mcp_method).await
    }

    /// Confere a aprovação (prazo, revogação, uso único e os mesmos argumentos) e a marca como usada. Numa chamada,
    /// roda depois da trava e da consulta à conexão, sem nenhuma espera até o envio ao Composio.
    fn autorizar(&mut self, frame: &Value, mcp_method: &str) -> Result<()> {
        let (generation, ()) = self.mediation.authorize_send(frame, mcp_method, || ())?;
        self.mediation.intent.validate_live(self.mediation.hub)?;
        self.mediation.record_send(mcp_method, generation);
        Ok(())
    }

    /// A chave desta sessão ainda é a do Space: removida ou trocada, nada mais sai por ela, nem uma ação já aprovada.
    fn chave_vigente(&self) -> Result<()> {
        let atual = composio_ferramentas::da_conta(&self.mediation.hub.store, &self.mediation.saved)?;
        if atual.segredo() != self.fonte.segredo() {
            bail!("composio_sem_chave: a chave do Composio deste Space mudou. Abra a conversa de novo.");
        }
        Ok(())
    }
}
