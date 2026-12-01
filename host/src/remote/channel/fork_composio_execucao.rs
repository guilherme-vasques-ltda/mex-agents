use super::{Channel, CloseWith, Via, close};
use serde_json::{Value, json};

pub(super) use crate::fork::composio_nuvem::inscricao::execucao::{Pendente, VinculoPendente};

pub(super) fn destino(via: &Via, v: &Value) -> bool {
    matches!(via, Via::ExecucaoComposio(_) | Via::VinculoComposio(_))
        || matches!(
            v["m"].as_str(),
            Some("composioExecutionChallenge" | "composioExecutionAuthorize" | "composioExecutionBindSpace")
        )
}

impl Channel {
    pub(super) async fn composio_execucao(&mut self, id: u64, mut v: Value) -> Result<(), CloseWith> {
        let protocolo = (close::PROTOCOL, "protocolError");
        let negado = (close::UNAUTHORIZED, "rejected");
        if !self.relay || v.as_object().is_none_or(|o| o.len() != 3 || !o.contains_key("b")) {
            return Err(protocolo);
        }
        match v["m"].as_str() {
            Some("composioExecutionChallenge") if matches!(self.via, Via::Inicial) => {
                let limite = (*self.prazo.borrow()).ok_or(negado)?;
                let (pendente, resposta) =
                    Pendente::iniciar(&self.hub, &self.caller, self.epoch, limite.expira_em_ms(), v["b"].take())
                        .map_err(|_| negado)?;
                self.via = Via::ExecucaoComposio(Box::new(pendente));
                self.send(json!({"id": id, "ok": resposta})).await;
                Ok(())
            }
            Some("composioExecutionAuthorize") => {
                let Via::ExecucaoComposio(pendente) = std::mem::replace(&mut self.via, Via::Inicial) else {
                    return Err(protocolo);
                };
                let (pendente, resposta) = pendente.autorizar(&self.hub, v["b"].take()).map_err(|_| negado)?;
                self.via = Via::VinculoComposio(Box::new(pendente));
                self.send(json!({"id": id, "ok": resposta})).await;
                Ok(())
            }
            Some("composioExecutionBindSpace") => {
                let Via::VinculoComposio(pendente) = std::mem::replace(&mut self.via, Via::Inicial) else {
                    return Err(protocolo);
                };
                pendente.confirmar(&self.hub, v["b"].take()).map_err(|_| negado)?;
                self.send(json!({"id": id, "ok": {}})).await;
                Err((close::NORMAL, ""))
            }
            _ => Err(protocolo),
        }
    }
}
