//! Arquivos anexados à mensagem da conversa da Open: o Codex da Open não tem shell nem leitura de arquivos, então o
//! Hub entrega o conteúdo no próprio turno. Texto entra inline, imagens vão como imagem do turno e o que não dá para
//! ler vira um aviso. O conteúdo é dado do usuário e não concede autoridade.
use crate::store::BotConfig;
use serde_json::Value;
use std::fmt::Write as _;
use std::path::PathBuf;

const MAX_IMAGES: usize = 8;
const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// O texto do turno com os arquivos de texto anexados e as imagens a enviar junto.
pub(crate) fn prepare(cfg: &BotConfig, attachments: &Value, text: &str) -> (String, Vec<PathBuf>) {
    let Some(list) = attachments.as_array().filter(|list| !list.is_empty()) else {
        return (text.to_owned(), Vec::new());
    };
    let root = crate::chat::uploads::root(cfg);
    let (mut documents, mut images, mut skipped_images) = (Vec::new(), Vec::new(), 0);
    for meta in list {
        let Some(path) = crate::chat::uploads::path_of(&root, meta) else { continue };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            if images.len() < MAX_IMAGES && std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                images.push(path);
            } else {
                skipped_images += 1;
            }
        } else {
            documents.push(meta.clone());
        }
    }
    let mut out = crate::chat::fork_attachments::append_prompt(&root, text, &documents);
    if skipped_images > 0 {
        let _ = write!(
            out,
            "\n\n[{skipped_images} imagem(ns) não enviada(s): arquivo indisponível ou limite de {MAX_IMAGES}.]"
        );
    }
    (out, images)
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
