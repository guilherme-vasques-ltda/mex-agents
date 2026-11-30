use serde::Serialize;
use serde_json::Value;

#[expect(dead_code, reason = "inscrição sem transporte até existir provisionamento confiável")]
mod inscricao;
#[cfg(test)]
pub(crate) mod simulacao;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CatalogoNuvem {
    disponivel: bool,
    substituicoes: Vec<Substituicao>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Substituicao {
    gerenciado: &'static str,
    proprios: &'static [&'static str],
}

pub(crate) trait Worker {
    fn catalogo(&self) -> Result<&[&str], Indisponivel>;
    #[cfg(test)]
    fn executar(&self, pedido: &simulacao::PedidoWorker<'_>) -> Result<Value, simulacao::Falha>;
}

pub(crate) struct Indisponivel;

pub(crate) struct WorkerDesligado;

impl Worker for WorkerDesligado {
    fn catalogo(&self) -> Result<&[&str], Indisponivel> {
        Err(Indisponivel)
    }

    #[cfg(test)]
    fn executar(&self, _: &simulacao::PedidoWorker<'_>) -> Result<Value, simulacao::Falha> {
        Err(simulacao::Falha::Indisponivel)
    }
}

pub(crate) fn catalogo(worker: &impl Worker, servicos: &[Value]) -> CatalogoNuvem {
    let Ok(toolkits) = worker.catalogo() else {
        return CatalogoNuvem { disponivel: false, substituicoes: vec![] };
    };
    let mut substituicoes = vec![];
    for (toolkit, id, proprios) in [
        (
            "googlesuper",
            "google-gerenciado",
            &["gmail", "google-agenda", "google-drive", "google-docs", "google-planilhas"][..],
        ),
        ("microsoft", "microsoft-gerenciado", &["outlook", "microsoft-365"][..]),
    ] {
        if toolkits.contains(&toolkit)
            && servicos.iter().any(|s| {
                s["id"] == id
                    && s["fonte"] == "composio"
                    && s["conectavel"] == true
                    && s["conferenciaVigente"] == true
                    && s["emBreve"].is_null()
            })
        {
            substituicoes.push(Substituicao { gerenciado: id, proprios });
        }
    }
    CatalogoNuvem { disponivel: true, substituicoes }
}
