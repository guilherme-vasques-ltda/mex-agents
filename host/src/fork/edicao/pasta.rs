//! Detecção da pasta `enterprise/`, compartilhada com o `build.rs` (sem dependências do crate).
use std::path::Path;

/// A pasta conta como presente só com o `LICENSE` dela: é o arquivo que define os termos do código ali.
pub(crate) fn presente(raiz_do_repositorio: &Path) -> bool {
    raiz_do_repositorio.join("enterprise").join("LICENSE").is_file()
}
