use super::{Channel, CloseWith, Via, close};
use crate::fork::composio_nuvem::inscricao::execucao::{AUTORIZAR, DESAFIAR};
use serde_json::{Value, json};

pub(super) use crate::fork::composio_nuvem::inscricao::execucao::Pendente;

pub(super) fn destino(via: &Via, v: &Value) -> bool {
    matches!(via, Via::ExecucaoComposio(_)) || matches!(v["m"].as_str(), Some(DESAFIAR | AUTORIZAR))
}

impl Channel {
    pub(super) async fn composio_execucao(&mut self, id: u64, mut v: Value) -> Result<(), CloseWith> {
        let protocolo = (close::PROTOCOL, "protocolError");
        let negado = (close::UNAUTHORIZED, "rejected");
        if !self.relay || v.as_object().is_none_or(|o| o.len() != 3 || !o.contains_key("b")) {
            return Err(protocolo);
        }
        match v["m"].as_str() {
            Some(DESAFIAR) if matches!(self.via, Via::Inicial) => {
                let (pendente, resposta) =
                    Pendente::iniciar(&self.hub, &self.caller, self.epoch, v["b"].take()).map_err(|_| negado)?;
                self.via = Via::ExecucaoComposio(Box::new(pendente));
                self.send(json!({"id": id, "ok": resposta})).await;
                Ok(())
            }
            Some(AUTORIZAR) => {
                let Via::ExecucaoComposio(pendente) = std::mem::replace(&mut self.via, Via::Inicial) else {
                    return Err(protocolo);
                };
                pendente.autorizar(&self.hub, v["b"].take()).map_err(|_| negado)?;
                self.send(json!({"id": id, "ok": {}})).await;
                Err((close::NORMAL, ""))
            }
            _ => Err(protocolo),
        }
    }
}
