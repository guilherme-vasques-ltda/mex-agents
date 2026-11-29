//! Cópia selada do login em arquivo do Codex deste computador, para a conta fora do Hub que uma aba ou uma tarefa
//! de fundo usa. O Hub só lê o `auth.json` de origem, sem gravar nem renovar, e a cópia leva só o token de acesso e a
//! identidade que o Codex exige para abrir o arquivo; o token de renovação nunca sai da origem, então só o chat principal
//! renova o login. A identidade é provada na própria cópia antes de ela chegar à pasta que o executor usa: o executor
//! nunca lê um login que não foi provado como o da conta escolhida.
use super::{Account, Backend, LaunchReference, Registry, State, probe};
use anyhow::{Result, anyhow, ensure};
use base64::Engine as _;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub(crate) const EXPIRED: &str =
    "account_token_expired: o login do Codex deste computador venceu; abra o chat principal para renovar.";
pub(crate) const UNPROVEN: &str = "account_identity_unproven: o login deste computador mudou; confira em Contas de IA.";
const UNREADABLE: &str =
    "account_unavailable: não deu para ler o login do Codex deste computador; entre de novo pelo chat principal.";
const SEPARATE: &str = "account_unavailable: com o motor em usuário separado, use uma conta conectada em Contas de IA.";
pub(crate) const API_KEY: &str = "account_unavailable: o Codex deste computador entrou com chave de API; para abas e tarefas de fundo, conecte a chave em Contas de IA.";
/// Codex 0.x (`codex-rs/core/src/auth.rs`, `TOKEN_REFRESH_INTERVAL`): com `last_refresh` mais antigo que 8 dias o CLI
/// tenta renovar o login, o que a cópia sem token de renovação não consegue.
const REFRESH_INTERVAL_SECS: i64 = 8 * 24 * 60 * 60;
/// Uma cópia por vez: quem lê a origem depois publica depois, então a cópia publicada nunca é mais velha que a lida.
static PUBLISH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Folga antes do vencimento: um token que vence no meio da rodada conta como vencido.
const MARGIN_SECS: i64 = 120;

pub(crate) struct Sealed {
    /// A pasta `CODEX_HOME` da cópia, com só o `auth.json` selado.
    pub(crate) home: PathBuf,
    /// Muda quando o login copiado muda; o executor reaproveitado reinicia por ele.
    pub(crate) fingerprint: String,
    pub(crate) bytes: zeroize::Zeroizing<Vec<u8>>,
}

/// A conta usa cópia selada: login do Codex fora do Hub, num perfil CLI que não é cópia do próprio Hub.
pub(crate) fn applies(account: &Account) -> bool {
    account.backend == Backend::Codex
        && account.managed.is_none()
        && matches!(account.launch, LaunchReference::CliProfile { .. })
        && !super::managed::migrated_legacy(account)
}

/// O conteúdo da cópia a partir do `auth.json` de origem: sem token de renovação nem chave de API. Token de acesso
/// vencido (ou sem vencimento legível) recusa com o aviso de renovar no chat principal.
pub(crate) fn sealed_bytes(source: &[u8], now: i64) -> Result<zeroize::Zeroizing<Vec<u8>>> {
    let value: zeroize::Zeroizing<String> =
        zeroize::Zeroizing::new(String::from_utf8(source.to_vec()).map_err(|_| anyhow!(UNREADABLE))?);
    let value: Value = serde_json::from_str(&value).map_err(|_| anyhow!(UNREADABLE))?;
    ensure!(value.get("OPENAI_API_KEY").is_none_or(Value::is_null), API_KEY);
    let tokens = value.get("tokens").and_then(Value::as_object).ok_or_else(|| anyhow!(UNREADABLE))?;
    let text = |key: &str| tokens.get(key).and_then(Value::as_str).filter(|token| !token.is_empty());
    let access = text("access_token").ok_or_else(|| anyhow!(UNREADABLE))?;
    let id_token = text("id_token").ok_or_else(|| anyhow!(UNREADABLE))?;
    ensure!(expiry(access).is_some_and(|exp| exp > now + MARGIN_SECS), EXPIRED);
    if let Some(last) = value.get("last_refresh").filter(|last| !last.is_null()) {
        let last = last
            .as_str()
            .and_then(|last| chrono::DateTime::parse_from_rfc3339(last).ok())
            .ok_or_else(|| anyhow!(UNREADABLE))?;
        ensure!(last.timestamp() > now - REFRESH_INTERVAL_SECS, EXPIRED);
    }
    let sealed = json!({
        "OPENAI_API_KEY": null,
        "tokens": {
            "id_token": id_token,
            "access_token": access,
            "refresh_token": "",
            "account_id": tokens.get("account_id").cloned().unwrap_or(Value::Null),
        },
        "last_refresh": value.get("last_refresh").cloned().unwrap_or(Value::Null),
    });
    Ok(zeroize::Zeroizing::new(serde_json::to_vec(&sealed)?))
}

/// `exp` do JWT, em segundos desde a época; sem a assinatura conferida, só para recusar cedo um token vencido.
fn expiry(token: &str) -> Option<i64> {
    let payload = token.split('.').nth(1)?;
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice::<Value>(&raw).ok()?.get("exp")?.as_i64()
}

fn root() -> PathBuf {
    crate::service::data_dir().join("engine-accounts").join("sealed")
}

/// Sela o login da conta `account` para um lançamento. A cópia só chega à pasta do executor depois de a sondagem
/// feita nela mesma comprovar o ID da conta; a mesma cópia, já provada, é reaproveitada sem sondar de novo.
pub(crate) async fn seal(registry: &Registry, account: &Account) -> Result<Sealed> {
    let LaunchReference::CliProfile { executable, directory } = &account.launch else {
        return Err(anyhow!(UNREADABLE));
    };
    ensure!(!crate::fork::motor_exec::configured(), SEPARATE);
    let _publishing = PUBLISH.lock().await;
    let source = zeroize::Zeroizing::new(std::fs::read(directory.join("auth.json")).map_err(|_| anyhow!(UNREADABLE))?);
    let bytes = sealed_bytes(&source, chrono::Utc::now().timestamp())?;
    let fingerprint = registry.fingerprint(Backend::Codex, "sealed", &String::from_utf8_lossy(&bytes));
    let base = root().join(&account.id);
    let home = base.join(".codex");
    let auth = home.join("auth.json");
    if std::fs::read(&auth).is_ok_and(|current| current == *bytes) {
        return Ok(Sealed { home, fingerprint, bytes });
    }
    private_dir(&base)?;
    let trial = Trial(base.join(format!(".prova-{}", uuid::Uuid::new_v4())));
    private_dir(&trial.0)?;
    let trial_home = trial.0.join(".codex");
    private_dir(&trial_home)?;
    write_private(&trial_home.join("auth.json"), &bytes)?;
    let observation = probe::inspect(Backend::Codex, executable, &trial_home).await;
    ensure!(
        observation.state == State::Connected
            && observation.identity.is_some()
            && registry.observed_id(&observation) == account.id,
        UNPROVEN
    );
    drop(trial);
    private_dir(&home)?;
    let staged = home.join(format!(".auth-{}", uuid::Uuid::new_v4()));
    write_private(&staged, &bytes)?;
    std::fs::rename(&staged, &auth).inspect_err(|_| {
        let _ = std::fs::remove_file(&staged);
    })?;
    Ok(Sealed { home, fingerprint, bytes })
}

/// Pasta da sondagem, apagada ao sair, com ou sem prova.
struct Trial(PathBuf);

impl Drop for Trial {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, "não foi possível apagar a pasta de prova do login");
        }
    }
}

fn private_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(path)?;
    Ok(())
}

pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(exp: i64) -> String {
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json!({"exp": exp}).to_string());
        format!("e30.{payload}.assinatura")
    }

    fn origem(exp: i64) -> Vec<u8> {
        json!({"OPENAI_API_KEY": null, "tokens": {"id_token": jwt(exp), "access_token": jwt(exp),
            "refresh_token": "renovacao-secreta", "account_id": "conta-1"}, "last_refresh": "2026-11-01T00:00:00Z"})
        .to_string()
        .into_bytes()
    }

    #[test]
    fn copia_leva_so_o_token_de_acesso_e_nunca_o_de_renovacao() {
        let bytes = sealed_bytes(&origem(10_000), 1_000).unwrap();
        let copia: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(copia["tokens"]["refresh_token"], "");
        assert_eq!(copia["tokens"]["access_token"], jwt(10_000));
        assert_eq!(copia["tokens"]["account_id"], "conta-1");
        assert!(!String::from_utf8_lossy(&bytes).contains("renovacao-secreta"));
    }

    #[test]
    fn token_vencido_ou_ilegivel_recusa_com_aviso_de_renovar_no_chat_principal() {
        for agora in [10_000, 10_000 - MARGIN_SECS] {
            let erro = sealed_bytes(&origem(10_000), agora).unwrap_err().to_string();
            assert_eq!(erro, EXPIRED);
        }
        let sem_exp = json!({"tokens": {"id_token": "x", "access_token": "sem-jwt"}}).to_string();
        assert_eq!(sealed_bytes(sem_exp.as_bytes(), 0).unwrap_err().to_string(), EXPIRED);
    }

    #[test]
    fn login_sem_renovar_ha_mais_de_8_dias_recusa_com_aviso_de_renovar_no_chat_principal() {
        let renovado = chrono::DateTime::parse_from_rfc3339("2026-11-01T00:00:00Z").unwrap().timestamp();
        assert!(sealed_bytes(&origem(renovado + 30 * 86_400), renovado + 7 * 86_400).is_ok());
        let erro = sealed_bytes(&origem(renovado + 30 * 86_400), renovado + 8 * 86_400).unwrap_err().to_string();
        assert_eq!(erro, EXPIRED);
    }

    #[test]
    fn chave_de_api_ou_arquivo_sem_login_nao_vira_copia() {
        let chave = json!({"OPENAI_API_KEY": "chave-ficticia", "tokens": null}).to_string();
        assert_eq!(sealed_bytes(chave.as_bytes(), 0).unwrap_err().to_string(), API_KEY);
        assert_eq!(sealed_bytes(b"{}", 0).unwrap_err().to_string(), UNREADABLE);
        assert_eq!(sealed_bytes(b"nao e json", 0).unwrap_err().to_string(), UNREADABLE);
    }
}
