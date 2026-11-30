//! Edição do Hub. A edição aberta (Apache-2.0) é o padrão; a enterprise depende da pasta
//! `enterprise/` (Elastic License 2.0) e de uma licença assinada com Ed25519, verificada offline.
//!
//! Garantia que não pode quebrar (fail-closed): sem a pasta, sem chave, com chave malformada,
//! assinatura inválida ou licença vencida, a edição é a aberta. Nada é escondido do usuário e
//! nenhum dado é apagado: só os recursos de `Recurso` ficam desligados.
#![allow(dead_code, reason = "Trava publicada antes dos recursos enterprise; ainda sem consumidor.")]

pub(crate) mod pasta;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use std::{path::Path, sync::OnceLock};

/// Variável de ambiente com a chave de licença. Tem prioridade sobre o arquivo.
pub(crate) const VARIAVEL: &str = "MEXERICA_LICENSE_KEY";
/// Arquivo com a chave de licença, na pasta de dados do Hub.
pub(crate) const ARQUIVO: &str = "license.key";
const PREFIXO: &str = "mex1";
const LIMITE_BYTES: usize = 8 * 1024;

/// Chave pública Ed25519 que assina as licenças. `None` enquanto nenhuma licença foi emitida:
/// toda chave é recusada e o Hub roda a edição aberta.
const CHAVE_PUBLICA: Option<[u8; 32]> = None;

static EDICAO: OnceLock<Edicao> = OnceLock::new();

/// Recursos de organização que moram em `enterprise/`. Id fora desta lista nunca é liberado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recurso {
    Sso,
    Admin,
    Assentos,
    Auditoria,
    TetoOrganizacao,
    MarcaBranca,
}

impl Recurso {
    const TODOS: [Self; 6] =
        [Self::Sso, Self::Admin, Self::Assentos, Self::Auditoria, Self::TetoOrganizacao, Self::MarcaBranca];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Sso => "sso",
            Self::Admin => "admin",
            Self::Assentos => "assentos",
            Self::Auditoria => "auditoria",
            Self::TetoOrganizacao => "teto_organizacao",
            Self::MarcaBranca => "marca_branca",
        }
    }

    pub(crate) fn do_id(id: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|recurso| recurso.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motivo {
    SemPasta,
    SemChave,
    SemChavePublica,
    Malformada,
    AssinaturaInvalida,
    Vencida,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Licenca {
    pub(crate) cliente: String,
    pub(crate) recursos: Vec<Recurso>,
    /// Fim da validade, em segundos Unix (UTC).
    pub(crate) vence_em: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Edicao {
    Aberta(Motivo),
    Enterprise(Licenca),
}

impl Edicao {
    pub(crate) fn liberado(&self, id: &str, agora: i64) -> bool {
        let Self::Enterprise(licenca) = self else { return false };
        licenca.vence_em > agora && Recurso::do_id(id).is_some_and(|recurso| licenca.recursos.contains(&recurso))
    }
}

/// Conteúdo assinado da licença: `mex1.<base64url(JSON)>.<base64url(assinatura Ed25519)>`,
/// com a assinatura sobre os bytes de `mex1.<base64url(JSON)>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaracao {
    cliente: String,
    recursos: Vec<String>,
    vence_em: i64,
}

pub(crate) fn avaliar(
    pasta_presente: bool,
    chave: Option<&str>,
    chave_publica: Option<&VerifyingKey>,
    agora: i64,
) -> Edicao {
    if !pasta_presente {
        return Edicao::Aberta(Motivo::SemPasta);
    }
    let Some(chave) = chave.map(str::trim).filter(|chave| !chave.is_empty()) else {
        return Edicao::Aberta(Motivo::SemChave);
    };
    let Some(chave_publica) = chave_publica else { return Edicao::Aberta(Motivo::SemChavePublica) };
    match verificar(chave, chave_publica) {
        Err(motivo) => Edicao::Aberta(motivo),
        Ok(licenca) if licenca.vence_em <= agora => Edicao::Aberta(Motivo::Vencida),
        Ok(licenca) => Edicao::Enterprise(licenca),
    }
}

fn verificar(chave: &str, chave_publica: &VerifyingKey) -> Result<Licenca, Motivo> {
    if chave.len() > LIMITE_BYTES {
        return Err(Motivo::Malformada);
    }
    let mut partes = chave.split('.');
    let (Some(PREFIXO), Some(corpo), Some(assinatura), None) =
        (partes.next(), partes.next(), partes.next(), partes.next())
    else {
        return Err(Motivo::Malformada);
    };
    let assinatura = URL_SAFE_NO_PAD
        .decode(assinatura)
        .ok()
        .and_then(|bytes| Signature::from_slice(&bytes).ok())
        .ok_or(Motivo::Malformada)?;
    let assinado = &chave[..PREFIXO.len() + 1 + corpo.len()];
    chave_publica.verify_strict(assinado.as_bytes(), &assinatura).map_err(|_| Motivo::AssinaturaInvalida)?;
    let corpo = URL_SAFE_NO_PAD.decode(corpo).map_err(|_| Motivo::Malformada)?;
    let declaracao: Declaracao = serde_json::from_slice(&corpo).map_err(|_| Motivo::Malformada)?;
    let recursos = declaracao.recursos.iter().filter_map(|id| Recurso::do_id(id)).collect();
    Ok(Licenca { cliente: declaracao.cliente, recursos, vence_em: declaracao.vence_em })
}

fn ler_chave(pasta_de_dados: &Path) -> Option<String> {
    if let Some(valor) = std::env::var_os(VARIAVEL) {
        return valor.into_string().ok();
    }
    let caminho = pasta_de_dados.join(ARQUIVO);
    match std::fs::metadata(&caminho) {
        Ok(meta) if meta.len() <= LIMITE_BYTES as u64 => std::fs::read_to_string(&caminho).ok(),
        Ok(_) => Some(String::new()),
        Err(_) => None,
    }
}

fn agora() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Decide a edição uma vez, na partida do Hub. Não grava nem apaga nada.
pub(crate) fn iniciar(pasta_de_dados: &Path) {
    let chave_publica = CHAVE_PUBLICA.and_then(|bytes| VerifyingKey::from_bytes(&bytes).ok());
    let edicao =
        avaliar(cfg!(mexerica_enterprise), ler_chave(pasta_de_dados).as_deref(), chave_publica.as_ref(), agora());
    match &edicao {
        Edicao::Aberta(motivo) => tracing::info!(edicao = "aberta", ?motivo, "edição do Hub"),
        Edicao::Enterprise(licenca) => {
            let recursos: Vec<&str> = licenca.recursos.iter().map(|recurso| recurso.id()).collect();
            tracing::info!(edicao = "enterprise", ?recursos, vence_em = licenca.vence_em, "edição do Hub");
        }
    }
    let _ = EDICAO.set(edicao);
}

/// Diz se um recurso enterprise está liberado agora. Nega id desconhecido, Hub sem edição
/// decidida e licença que venceu depois da partida.
pub(crate) fn entitled(id: &str) -> bool {
    EDICAO.get().is_some_and(|edicao| edicao.liberado(id, agora()))
}

#[cfg(test)]
mod tests;
