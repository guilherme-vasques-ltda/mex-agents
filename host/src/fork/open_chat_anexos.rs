//! Arquivos anexados à mensagem da conversa da Open: o Codex da Open não tem shell nem leitura de arquivos, então o
//! Hub entrega o conteúdo no próprio turno. Texto entra inline, imagens vão como imagem do turno e o que não dá para
//! ler vira um aviso. O conteúdo é dado do usuário e não concede autoridade.
use crate::store::BotConfig;
use serde_json::Value;

/// O texto do turno com os arquivos de texto anexados e as imagens a enviar junto.
pub(crate) fn prepare(cfg: &BotConfig, attachments: &Value, text: &str) -> (String, Vec<(String, String)>) {
    let Some(list) = attachments.as_array().filter(|list| !list.is_empty()) else {
        return (text.to_owned(), Vec::new());
    };
    let root = crate::chat::uploads::root(cfg);
    (
        crate::chat::fork_attachments::append_prompt(&root, text, list),
        crate::chat::fork_attachments::visual_frames(&root, list),
    )
}

#[cfg(test)]
mod tests {
    use super::prepare;
    use serde_json::json;

    fn bot() -> crate::store::BotConfig {
        serde_json::from_value(json!({"id": "anexos", "name": "b", "backend": "codex", "cwd": "/tmp"})).unwrap()
    }

    #[test]
    fn sem_anexos_o_texto_segue_igual() {
        assert_eq!(prepare(&bot(), &json!(null), "oi"), ("oi".to_owned(), Vec::new()));
        assert_eq!(prepare(&bot(), &json!([]), "oi"), ("oi".to_owned(), Vec::new()));
    }

    #[test]
    fn anexo_inexistente_ou_com_id_invalido_nao_entra() {
        let (text, images) = prepare(&bot(), &json!([{"id": "nao-e-uuid", "name": "a.txt"}]), "oi");
        assert_eq!((text.as_str(), images.len()), ("oi", 0));
    }
}
