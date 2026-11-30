//! Cópia selada do login em arquivo do Codex deste computador, para a conta fora do Hub que uma aba ou uma tarefa
//! de fundo usa. O Hub só lê o `auth.json` de origem, sem gravar nem renovar, e a cópia leva só o token de acesso e a
//! identidade que o Codex exige para abrir o arquivo; o token de renovação nunca sai da origem, então só o chat principal
//! renova o login. A identidade é provada na própria cópia antes de ela chegar à pasta que o executor usa: o executor
//! nunca lê um login que não foi provado como o da conta escolhida.
use super::{Account, Backend, LaunchReference, Registry, State, probe};
use crate::store::Store;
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
/// A varredura nunca roda entre a conferência do cadastro atual e a gravação da cópia: um logout no meio da sondagem
/// ou impede a gravação ou apaga a cópia logo depois dela.
static REMOVING: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Folga antes do vencimento, que cobre o teto do job de fundo e a preparação: um token ou um login que vence no meio
/// da rodada conta como vencido.
const MARGIN_SECS: i64 = crate::fork::background_executor::TIMEOUT.as_secs().cast_signed() + 120;
/// Idade a partir da qual uma pasta de prova ou de job é sobra de uma queda: a sondagem e o job de fundo terminam bem
/// antes (o job tem teto de 180 s).
pub(crate) const STALE: std::time::Duration = std::time::Duration::from_secs(600);
/// Intervalo da varredura do Hub: um logout ou uma troca de login feitos fora do Hub, ou uma sobra de queda, tiram a
/// cópia do disco em até um minuto depois de detectados.
const SWEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Teto do `auth.json` de origem; o do Codex tem poucos KB.
const SOURCE_LIMIT: u64 = 64 * 1024;

/// Quais pastas de prova e de publicação a varredura apaga.
#[derive(Clone, Copy)]
enum Leftovers {
    /// Só as mais velhas que `STALE`: uma sondagem ou uma publicação pode estar em andamento.
    Stale,
    /// Todas: na partida do Hub nenhuma está em andamento, porque a pasta de dados é de um Hub só.
    All,
}

pub(crate) struct Sealed {
    /// A pasta `CODEX_HOME` da cópia, com só o `auth.json` selado.
    pub(crate) home: PathBuf,
    /// Muda quando o login copiado muda; o executor reaproveitado reinicia por ele.
    pub(crate) fingerprint: String,
    pub(crate) bytes: zeroize::Zeroizing<Vec<u8>>,
}

/// A conta usa cópia selada: login do Codex fora do Hub, num perfil CLI que não é cópia do próprio Hub. Só em Unix,
/// onde a pasta da cópia tem dono, modo e ausência de link conferidos; nos demais sistemas o login deste computador
/// não é copiado, e nem a aba nova nem a tarefa de fundo o usam sem escolha do dono.
pub(crate) fn applies(account: &Account) -> bool {
    cfg!(unix)
        && account.backend == Backend::Codex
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
        ensure!(last.timestamp() > now - REFRESH_INTERVAL_SECS + MARGIN_SECS, EXPIRED);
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
/// feita nela mesma comprovar o ID da conta; a mesma cópia, já provada, é reaproveitada sem sondar de novo. Qualquer
/// recusa (logout, troca, token vencido) apaga a cópia anterior da conta.
pub(crate) async fn seal(store: &Store, registry: &Registry, account: &Account) -> Result<Sealed> {
    seal_in(&root(), store, registry, account).await
}

async fn seal_in(root: &Path, store: &Store, registry: &Registry, account: &Account) -> Result<Sealed> {
    let _publishing = PUBLISH.lock().await;
    let sealed = match Registry::load(store) {
        Ok(current) => {
            {
                let _removing = removing();
                sweep_in(root, &current, Leftovers::Stale);
            }
            publish(root, store, registry, account).await
        }
        Err(error) => Err(error),
    };
    if sealed.is_err() && trusted_root(root) {
        remove(&root.join(&account.id));
    }
    sealed
}

/// Apaga a cópia das contas que deixaram de ser login conectado deste computador (logout, troca ou remoção), a cópia
/// que não bate mais com o login de origem (logout ou troca feitos fora do Hub, token perto de vencer) e as sobras de
/// prova e de publicação que uma queda deixou.
pub(crate) fn sweep(registry: &Registry) {
    let _removing = removing();
    sweep_in(&root(), registry, Leftovers::Stale);
}

/// A varredura da partida do Hub: além do que `sweep` apaga, todas as sobras de prova e de publicação, até as novas.
pub(crate) fn recover(registry: &Registry) {
    let _removing = removing();
    sweep_in(&root(), registry, Leftovers::All);
}

/// Varre a cada minuto as cópias e as pastas de job do fundo, sem esperar outra selagem ou outra gravação do cadastro.
pub(crate) fn start(hub: &std::sync::Arc<crate::hub::Hub>) {
    let hub = hub.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(SWEEP_EVERY);
        loop {
            every.tick().await;
            if hub.routines.stopping() {
                break;
            }
            let hub = hub.clone();
            let swept = tokio::task::spawn_blocking(move || {
                if let Err(error) = sweep_current(&root(), &hub.store) {
                    tracing::warn!(error = format!("{error:#}"), "varredura da cópia selada adiada");
                }
                crate::fork::background_isolation::sweep_stale();
            })
            .await;
            if let Err(error) = swept {
                tracing::warn!(%error, "varredura da cópia selada não rodou");
            }
        }
    });
}

/// Lê o cadastro já com `REMOVING`: uma reconexão e a cópia publicada antes da varredura entram no cadastro que ela usa.
fn sweep_current(root: &Path, store: &Store) -> Result<()> {
    let _removing = removing();
    sweep_in(root, &Registry::load(store)?, Leftovers::Stale);
    Ok(())
}

fn removing() -> std::sync::MutexGuard<'static, ()> {
    REMOVING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn connected<'a>(registry: &'a Registry, id: &str) -> Option<&'a Account> {
    registry.accounts.iter().find(|a| a.state == State::Connected && applies(a) && a.id == id)
}

fn kept(registry: &Registry, id: &str) -> bool {
    connected(registry, id).is_some()
}

/// Lê o `auth.json` de origem com as cercas do destino: cada pasta sem link e sem escrita de terceiros, e o arquivo
/// comum, do usuário do Hub, em 0600, sem link nem hardlink e dentro de `SOURCE_LIMIT`.
#[cfg(unix)]
fn read_source(directory: &Path) -> Result<zeroize::Zeroizing<Vec<u8>>> {
    crate::fork::private_fs::read_limited(&directory.join("auth.json"), SOURCE_LIMIT)
        .ok()
        .flatten()
        .map(zeroize::Zeroizing::new)
        .ok_or_else(|| anyhow!(UNREADABLE))
}

/// A cópia ainda é a que o login de origem de agora daria: a origem existe, passa nas cercas, não vence durante a
/// rodada e não mudou de conta nem de token.
#[cfg(unix)]
fn fresh(account: &Account, copy: &[u8]) -> bool {
    let LaunchReference::CliProfile { directory, .. } = &account.launch else { return false };
    read_source(directory)
        .and_then(|source| sealed_bytes(&source, chrono::Utc::now().timestamp()))
        .is_ok_and(|sealed| *sealed == *copy)
}

#[cfg(not(unix))]
fn fresh(_: &Account, _: &[u8]) -> bool {
    false
}

/// Grava a cópia provada em `auth` só se o cadastro de agora ainda tem a conta conectada e o login de origem de agora
/// ainda dá a mesma cópia; senão nada fica gravado.
fn commit(current: &Registry, id: &str, bytes: &[u8], staged: &Path, auth: &Path) -> Result<()> {
    let result = if connected(current, id).is_some_and(|account| fresh(account, bytes)) {
        std::fs::rename(staged, auth).map_err(Into::into)
    } else {
        Err(anyhow!(UNPROVEN))
    };
    if result.is_err() {
        let _ = std::fs::remove_file(staged);
    }
    result
}

fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// A raiz e cada pasta acima dela são pastas de verdade, sem link: a varredura nunca apaga em outra árvore.
#[cfg(unix)]
fn trusted_root(root: &Path) -> bool {
    crate::fork::private_fs::Directory::open(root, false).is_ok()
}

#[cfg(not(unix))]
fn trusted_root(root: &Path) -> bool {
    real_dir(root)
}

fn sweep_in(root: &Path, registry: &Registry, leftovers: Leftovers) {
    if !trusted_root(root) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let base = entry.path();
        let account = entry.file_name().to_str().and_then(|id| connected(registry, id));
        let Some(account) = account.filter(|_| real_dir(&base)) else {
            remove(&base);
            continue;
        };
        if real_dir(&base.join(".codex")) {
            stale_copy(account, &base.join(".codex").join("auth.json"));
        }
        for (dir, prefix) in [(base.clone(), ".prova-"), (base.join(".codex"), ".auth-")] {
            if !real_dir(&dir) {
                continue;
            }
            for leftover in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let stale = leftover.file_name().to_str().is_some_and(|n| n.starts_with(prefix))
                    && (matches!(leftovers, Leftovers::All)
                        || leftover
                            .metadata()
                            .ok()
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|age| age > STALE));
                if stale {
                    remove(&leftover.path());
                }
            }
        }
    }
}

/// Apaga a cópia da conta conectada que não bate mais com o login de origem; a pasta da conta fica para a próxima cópia.
#[cfg(unix)]
fn stale_copy(account: &Account, auth: &Path) {
    let copy = crate::fork::private_fs::read(auth).map(|copy| copy.map(zeroize::Zeroizing::new));
    match copy {
        Ok(None) => {}
        Ok(Some(copy)) if fresh(account, &copy) => {}
        _ => remove(auth),
    }
}

#[cfg(not(unix))]
fn stale_copy(_: &Account, auth: &Path) {
    remove(auth);
}

fn remove(path: &Path) {
    let result = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        tracing::warn!(%error, "não foi possível apagar a cópia selada do login");
    }
}

#[cfg(not(unix))]
async fn publish(_: &Path, _: &Store, _: &Registry, _: &Account) -> Result<Sealed> {
    Err(anyhow!(UNREADABLE))
}

#[cfg(unix)]
async fn publish(root: &Path, store: &Store, registry: &Registry, account: &Account) -> Result<Sealed> {
    let LaunchReference::CliProfile { executable, directory } = &account.launch else {
        return Err(anyhow!(UNREADABLE));
    };
    ensure!(!crate::fork::motor_exec::configured(), SEPARATE);
    let source = read_source(directory)?;
    let bytes = sealed_bytes(&source, chrono::Utc::now().timestamp())?;
    let fingerprint = registry.fingerprint(Backend::Codex, "sealed", &String::from_utf8_lossy(&bytes));
    let base = root.join(&account.id);
    let home = base.join(".codex");
    let auth = home.join("auth.json");
    private_dir(&home)?;
    {
        let _removing = removing();
        if crate::fork::private_fs::read(&auth).ok().flatten().is_some_and(|current| current == *bytes) {
            ensure!(kept(&Registry::load(store)?, &account.id), UNPROVEN);
            return Ok(Sealed { home, fingerprint, bytes });
        }
    }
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
    let staged = home.join(format!(".auth-{}", uuid::Uuid::new_v4()));
    write_private(&staged, &bytes)?;
    let _removing = removing();
    commit(&Registry::load(store)?, &account.id, &bytes, &staged, &auth)?;
    Ok(Sealed { home, fingerprint, bytes })
}

/// Pasta da sondagem, apagada ao sair, com ou sem prova.
#[cfg(unix)]
struct Trial(PathBuf);

#[cfg(unix)]
impl Drop for Trial {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, "não foi possível apagar a pasta de prova do login");
        }
    }
}

/// Cria ou confere a pasta: cada ancestral sem link e sem escrita de terceiros, a pasta do usuário do Hub em 0700.
#[cfg(unix)]
fn private_dir(path: &Path) -> Result<()> {
    crate::fork::private_fs::Directory::open(path, true).map(drop)
}

#[cfg(not(unix))]
pub(crate) fn write_private(_: &Path, _: &[u8]) -> Result<()> {
    Err(anyhow!(UNREADABLE))
}

/// Grava um arquivo novo 0600 numa pasta conferida como `private_dir`, sem seguir link nem sobrescrever.
#[cfg(unix)]
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path.parent().ok_or_else(|| anyhow!("pasta ausente"))?;
    let name = path.file_name().ok_or_else(|| anyhow!("nome ausente"))?;
    let directory = crate::fork::private_fs::Directory::open(parent, true)?;
    let mut file = directory.file(name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL)?;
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
        assert!(sealed_bytes(&origem(10_000), 10_000 - MARGIN_SECS - 1).is_ok());
        let sem_exp = json!({"tokens": {"id_token": "x", "access_token": "sem-jwt"}}).to_string();
        assert_eq!(sealed_bytes(sem_exp.as_bytes(), 0).unwrap_err().to_string(), EXPIRED);
    }

    #[test]
    fn login_sem_renovar_ha_mais_de_8_dias_recusa_com_aviso_de_renovar_no_chat_principal() {
        let renovado = chrono::DateTime::parse_from_rfc3339("2026-11-01T00:00:00Z").unwrap().timestamp();
        assert!(sealed_bytes(&origem(renovado + 30 * 86_400), renovado + 7 * 86_400).is_ok());
        for agora in [renovado + 8 * 86_400, renovado + 8 * 86_400 - MARGIN_SECS] {
            let erro = sealed_bytes(&origem(renovado + 30 * 86_400), agora).unwrap_err().to_string();
            assert_eq!(erro, EXPIRED, "o limite de 8 dias não pode passar durante o job");
        }
    }

    #[cfg(unix)]
    fn conta(id: &str, state: &str, directory: &Path) -> Value {
        json!({"id":id,"backend":"codex","billing":"subscription","state":state,
            "launch":{"kind":"cli_profile","executable":"/bin/false","directory":directory},
            "scope":"owner","quotaIdentity":null,"verifiedAt":1,"subscriptionProof":null,"models":[]})
    }

    #[cfg(unix)]
    fn cadastro(contas: &[Value]) -> Registry {
        serde_json::from_value(json!({"salt":"sal-ficticio","accounts":contas})).unwrap()
    }

    /// Raiz temporária já resolvida: no macOS o `TMPDIR` passa por `/var`, um link que `private_dir` recusa.
    #[cfg(unix)]
    fn temporaria(nome: &str) -> PathBuf {
        std::env::temp_dir().canonicalize().unwrap().join(format!("{nome}-{}", uuid::Uuid::new_v4()))
    }

    #[cfg(unix)]
    fn id_valido() -> String {
        format!("ac_{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
    }

    #[cfg(unix)]
    fn guardar(contas: &[Value]) -> Store {
        let store = Store::open(Path::new(":memory:")).unwrap();
        let cadastro = json!({"salt": uuid::Uuid::new_v4().to_string(), "accounts": contas});
        store.kv_set(super::super::SLOT, &cadastro.to_string()).unwrap();
        store
    }

    /// Grava um login de origem em 0600, renovado agora, e devolve o conteúdo dele.
    #[cfg(unix)]
    fn escrever_login(pasta: &Path, exp: i64) -> Vec<u8> {
        let mut login: Value = serde_json::from_slice(&origem(exp)).unwrap();
        login["last_refresh"] = json!(chrono::Utc::now().to_rfc3339());
        private_dir(pasta).unwrap();
        let _ = std::fs::remove_file(pasta.join("auth.json"));
        write_private(&pasta.join("auth.json"), login.to_string().as_bytes()).unwrap();
        login.to_string().into_bytes()
    }

    /// Grava um login de origem válido e devolve a cópia que ele dá.
    #[cfg(unix)]
    fn gravar_login(pasta: &Path, exp: i64) -> zeroize::Zeroizing<Vec<u8>> {
        sealed_bytes(&escrever_login(pasta, exp), chrono::Utc::now().timestamp()).unwrap()
    }

    #[cfg(unix)]
    fn envelhecer(path: &Path) {
        let antes = std::time::SystemTime::now() - STALE - std::time::Duration::from_secs(60);
        std::fs::File::open(path).unwrap().set_modified(antes).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn varredura_apaga_copia_de_conta_desconectada_ou_removida_e_sobras_de_queda() {
        let raiz = temporaria("copia-selada");
        let login = temporaria("copia-selada-login");
        let copia = gravar_login(&login, chrono::Utc::now().timestamp() + 3_600);
        for conta in ["viva", "desconectada", "removida"] {
            private_dir(&raiz.join(conta).join(".codex")).unwrap();
            write_private(&raiz.join(conta).join(".codex").join("auth.json"), &copia).unwrap();
        }
        let viva = raiz.join("viva");
        for sobra in [viva.join(".prova-velha"), viva.join(".prova-nova")] {
            private_dir(&sobra).unwrap();
        }
        write_private(&viva.join(".codex").join(".auth-velho"), b"copia").unwrap();
        envelhecer(&viva.join(".prova-velha"));
        envelhecer(&viva.join(".codex").join(".auth-velho"));

        sweep_in(
            &raiz,
            &cadastro(&[conta("viva", "connected", &login), conta("desconectada", "disconnected", &raiz)]),
            Leftovers::Stale,
        );

        assert!(viva.join(".codex").join("auth.json").exists());
        assert!(viva.join(".prova-nova").exists(), "prova em andamento fica");
        assert!(!viva.join(".prova-velha").exists());
        assert!(!viva.join(".codex").join(".auth-velho").exists());
        assert!(!raiz.join("desconectada").exists(), "logout apaga a cópia");
        assert!(!raiz.join("removida").exists(), "conta removida do cadastro apaga a cópia");

        sweep_in(&raiz, &cadastro(&[conta("viva", "connected", &login)]), Leftovers::All);
        assert!(viva.join(".codex").join("auth.json").exists());
        assert!(!viva.join(".prova-nova").exists(), "na partida do Hub nenhuma sobra fica, nem a nova");
        std::fs::remove_dir_all(raiz).unwrap();
        std::fs::remove_dir_all(login).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn varredura_apaga_a_copia_quando_o_login_de_origem_sai_muda_ou_vence_com_o_cadastro_ainda_conectado() {
        let raiz = temporaria("copia-selada-origem-mudou");
        let agora = chrono::Utc::now().timestamp();
        let mut contas = Vec::new();
        let mut casos = Vec::new();
        for caso in ["igual", "saiu", "mudou", "venceu", "link", "aberta"] {
            let login = raiz.join(format!("login-{caso}"));
            let copia = gravar_login(&login, agora + 3_600);
            let id = id_valido();
            private_dir(&raiz.join("seladas").join(&id).join(".codex")).unwrap();
            write_private(&raiz.join("seladas").join(&id).join(".codex").join("auth.json"), &copia).unwrap();
            match caso {
                "saiu" => std::fs::remove_file(login.join("auth.json")).unwrap(),
                "mudou" => drop(gravar_login(&login, agora + 7_200)),
                "venceu" => drop(escrever_login(&login, agora + MARGIN_SECS - 1)),
                "link" => {
                    let real = raiz.join("login-real");
                    std::fs::rename(&login, &real).unwrap();
                    std::os::unix::fs::symlink(&real, &login).unwrap();
                }
                "aberta" => {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(login.join("auth.json"), std::fs::Permissions::from_mode(0o644)).unwrap();
                }
                _ => {}
            }
            contas.push(conta(&id, "connected", &login));
            casos.push((caso, id));
        }

        sweep_in(&raiz.join("seladas"), &cadastro(&contas), Leftovers::Stale);

        for (caso, id) in casos {
            let copia = raiz.join("seladas").join(&id).join(".codex").join("auth.json");
            assert_eq!(
                copia.exists(),
                caso == "igual",
                "{caso}: a cópia só fica se bate com o login de origem de agora"
            );
        }
        std::fs::remove_dir_all(raiz).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn origem_so_e_lida_sem_link_comum_privada_do_dono_e_pequena() {
        use std::os::unix::fs::PermissionsExt;
        let fora = temporaria("copia-selada-leitura");
        let agora = chrono::Utc::now().timestamp();
        let real = fora.join("real");
        drop(gravar_login(&real, agora + 3_600));
        let grande = fora.join("grande");
        private_dir(&grande).unwrap();
        let mut login: Value = serde_json::from_slice(&origem(agora + 3_600)).unwrap();
        login["last_refresh"] = json!(chrono::Utc::now().to_rfc3339());
        login["sobra"] = json!("x".repeat(usize::try_from(SOURCE_LIMIT).unwrap()));
        write_private(&grande.join("auth.json"), login.to_string().as_bytes()).unwrap();
        let aberta = fora.join("aberta");
        drop(gravar_login(&aberta, agora + 3_600));
        std::fs::set_permissions(aberta.join("auth.json"), std::fs::Permissions::from_mode(0o644)).unwrap();
        let arquivo_link = fora.join("arquivo-link");
        private_dir(&arquivo_link).unwrap();
        std::os::unix::fs::symlink(real.join("auth.json"), arquivo_link.join("auth.json")).unwrap();
        let pasta_link = fora.join("pasta-link");
        std::os::unix::fs::symlink(&real, &pasta_link).unwrap();
        let dura = fora.join("dura");
        drop(gravar_login(&fora.join("dura-origem"), agora + 3_600));
        private_dir(&dura).unwrap();
        std::fs::hard_link(fora.join("dura-origem").join("auth.json"), dura.join("auth.json")).unwrap();
        let valida = fora.join("valida");
        drop(gravar_login(&valida, agora + 3_600));

        for (pasta, esperado) in [
            (&arquivo_link, UNREADABLE),
            (&pasta_link, UNREADABLE),
            (&aberta, UNREADABLE),
            (&grande, UNREADABLE),
            (&dura, UNREADABLE),
            (&valida, UNPROVEN),
        ] {
            let id = id_valido();
            let conectada = conta(&id, "connected", pasta);
            let store = guardar(std::slice::from_ref(&conectada));
            let registry = cadastro(&[conectada]);
            let raiz = fora.join("seladas");
            let erro = seal_in(&raiz, &store, &registry, registry.account(&id).unwrap()).await.err().unwrap();
            assert_eq!(erro.to_string(), esperado, "{}", pasta.display());
            assert!(!raiz.join(&id).exists());
        }
        std::fs::remove_dir_all(fora).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn copia_provada_so_e_gravada_se_a_conta_segue_conectada_no_cadastro_de_agora() {
        let raiz = temporaria("copia-selada-gravar");
        private_dir(&raiz).unwrap();
        let login = raiz.join("login");
        let agora = chrono::Utc::now().timestamp();
        let copia = gravar_login(&login, agora + 3_600);
        let (staged, auth) = (raiz.join(".auth-nova"), raiz.join("auth.json"));
        write_private(&staged, &copia).unwrap();
        let erro = commit(&cadastro(&[conta("ac_saiu", "disconnected", &login)]), "ac_saiu", &copia, &staged, &auth);
        assert_eq!(erro.unwrap_err().to_string(), UNPROVEN, "logout no meio da sondagem não grava a cópia");
        assert!(!staged.exists() && !auth.exists());
        drop(gravar_login(&login, agora + 7_200));
        write_private(&staged, &copia).unwrap();
        let erro = commit(&cadastro(&[conta("ac_viva", "connected", &login)]), "ac_viva", &copia, &staged, &auth);
        assert_eq!(erro.unwrap_err().to_string(), UNPROVEN, "login trocado fora do Hub no meio da sondagem não grava");
        assert!(!staged.exists() && !auth.exists());
        let copia = gravar_login(&login, agora + 3_600);
        write_private(&staged, &copia).unwrap();
        commit(&cadastro(&[conta("ac_viva", "connected", &login)]), "ac_viva", &copia, &staged, &auth).unwrap();
        assert_eq!(std::fs::read(&auth).unwrap(), *copia);
        std::fs::remove_dir_all(raiz).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn varredura_e_recusa_nao_entram_em_outra_arvore_por_link_numa_pasta_acima_da_raiz() {
        let base = temporaria("copia-selada-acima");
        private_dir(&base.join("alvo").join("sealed").join("ac_de_outra_arvore")).unwrap();
        std::os::unix::fs::symlink(base.join("alvo"), base.join("link")).unwrap();

        let pelo_link = base.join("link").join("sealed");
        sweep_in(&pelo_link, &cadastro(&[]), Leftovers::Stale);
        let registry = cadastro(&[conta("ac_de_outra_arvore", "connected", &base.join("sem-login"))]);
        let store = Store::open(Path::new(":memory:")).unwrap();
        assert!(seal_in(&pelo_link, &store, &registry, registry.account("ac_de_outra_arvore").unwrap()).await.is_err());

        assert!(base.join("alvo").join("sealed").join("ac_de_outra_arvore").exists(), "nada do alvo do link é apagado");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn varredura_nao_segue_link_da_pasta_da_conta_nem_da_copia() {
        let raiz = temporaria("copia-selada-links");
        let fora = temporaria("copia-selada-fora");
        std::fs::create_dir_all(&fora).unwrap();
        for sobra in [".auth-velho", ".prova-velha"] {
            std::fs::write(fora.join(sobra), "de-fora").unwrap();
            envelhecer(&fora.join(sobra));
        }
        private_dir(&raiz.join("ac_copia")).unwrap();
        std::os::unix::fs::symlink(&fora, raiz.join("ac_copia").join(".codex")).unwrap();
        std::os::unix::fs::symlink(&fora, raiz.join("ac_conta")).unwrap();

        sweep_in(
            &raiz,
            &cadastro(&[conta("ac_copia", "connected", &raiz), conta("ac_conta", "connected", &raiz)]),
            Leftovers::Stale,
        );

        assert!(
            fora.join(".auth-velho").exists() && fora.join(".prova-velha").exists(),
            "nada fora da cópia é apagado"
        );
        assert!(std::fs::symlink_metadata(raiz.join("ac_conta")).is_err(), "pasta de conta que é link sai");
        assert!(std::fs::symlink_metadata(raiz.join("ac_copia").join(".codex")).is_ok());
        std::fs::remove_dir_all(raiz).unwrap();
        std::fs::remove_dir_all(fora).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn recusa_apaga_a_copia_anterior_e_pasta_com_link_nao_recebe_a_copia() {
        let fora = temporaria("copia-selada-origem");
        std::fs::create_dir_all(fora.join("sem-login")).unwrap();
        let raiz = fora.join("seladas");
        let saiu = id_valido();
        private_dir(&raiz.join(&saiu).join(".codex")).unwrap();
        write_private(&raiz.join(&saiu).join(".codex").join("auth.json"), b"copia-antiga").unwrap();
        let conectada = conta(&saiu, "connected", &fora.join("sem-login"));
        let store = guardar(std::slice::from_ref(&conectada));
        let registry = cadastro(&[conectada]);
        assert!(Registry::load(&store).is_ok_and(|atual| kept(&atual, &saiu)), "a varredura mantém a conta");
        let erro = seal_in(&raiz, &store, &registry, registry.account(&saiu).unwrap()).await.err().unwrap().to_string();
        assert_eq!(erro, UNREADABLE);
        assert!(!raiz.join(&saiu).exists(), "logout no chat principal apaga a cópia anterior");

        drop(gravar_login(&fora.join("login"), chrono::Utc::now().timestamp() + 3_600));
        let alvo = fora.join("alvo");
        std::fs::create_dir_all(&alvo).unwrap();
        let ligada = id_valido();
        private_dir(&raiz.join(&ligada)).unwrap();
        std::os::unix::fs::symlink(&alvo, raiz.join(&ligada).join(".codex")).unwrap();
        let conectada = conta(&ligada, "connected", &fora.join("login"));
        let store = guardar(std::slice::from_ref(&conectada));
        let registry = cadastro(&[conectada]);
        let erro = seal_in(&raiz, &store, &registry, registry.account(&ligada).unwrap()).await.err().unwrap();
        assert!(
            matches!(
                erro.downcast_ref::<std::io::Error>().and_then(std::io::Error::raw_os_error),
                Some(libc::ELOOP | libc::ENOTDIR)
            ),
            "a recusa vem da abertura da pasta com link, antes da sondagem: {erro}"
        );
        assert_eq!(std::fs::read_dir(&alvo).unwrap().count(), 0, "a cópia nunca segue o link");
        assert!(!raiz.join(&ligada).exists());
        std::fs::remove_dir_all(fora).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn varredura_da_selagem_usa_o_cadastro_de_agora_e_nao_apaga_a_copia_de_conta_que_acabou_de_conectar() {
        let fora = temporaria("copia-selada-origem");
        std::fs::create_dir_all(fora.join("sem-login")).unwrap();
        let (ligou, outra) = (id_valido(), id_valido());
        let raiz = fora.join("seladas");
        let copia = gravar_login(&fora.join("login"), chrono::Utc::now().timestamp() + 3_600);
        private_dir(&raiz.join(&ligou).join(".codex")).unwrap();
        write_private(&raiz.join(&ligou).join(".codex").join("auth.json"), &copia).unwrap();
        let agora = json!({"salt": uuid::Uuid::new_v4().to_string(), "accounts": [
            conta(&ligou, "connected", &fora.join("login")), conta(&outra, "connected", &fora.join("sem-login"))]});
        let store = Store::open(Path::new(":memory:")).unwrap();
        store.kv_set(super::super::SLOT, &agora.to_string()).unwrap();
        let antigo =
            cadastro(&[conta(&ligou, "disconnected", &fora), conta(&outra, "connected", &fora.join("sem-login"))]);

        let erro = seal_in(&raiz, &store, &antigo, antigo.account(&outra).unwrap()).await.err().unwrap().to_string();

        assert_eq!(erro, UNREADABLE);
        assert!(raiz.join(&ligou).join(".codex").join("auth.json").exists(), "o cadastro antigo não apaga a cópia");
        std::fs::remove_dir_all(fora).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn varredura_periodica_le_o_cadastro_ja_com_a_trava_e_mantem_a_copia_de_conta_que_reconectou() {
        let fora = temporaria("copia-selada-periodica");
        let (ligou, saiu) = (id_valido(), id_valido());
        let raiz = fora.join("seladas");
        let copia = gravar_login(&fora.join("login"), chrono::Utc::now().timestamp() + 3_600);
        for id in [&ligou, &saiu] {
            private_dir(&raiz.join(id).join(".codex")).unwrap();
            write_private(&raiz.join(id).join(".codex").join("auth.json"), &copia).unwrap();
        }
        let store = guardar(&[
            conta(&ligou, "connected", &fora.join("login")),
            conta(&saiu, "disconnected", &fora.join("login")),
        ]);

        sweep_current(&raiz, &store).unwrap();

        assert!(
            raiz.join(&ligou).join(".codex").join("auth.json").exists(),
            "a conta conectada no cadastro mantém a cópia"
        );
        assert!(!raiz.join(&saiu).exists(), "a conta desconectada perde a cópia");
        std::fs::remove_dir_all(fora).unwrap();
    }

    #[test]
    fn chave_de_api_ou_arquivo_sem_login_nao_vira_copia() {
        let chave = json!({"OPENAI_API_KEY": "chave-ficticia", "tokens": null}).to_string();
        assert_eq!(sealed_bytes(chave.as_bytes(), 0).unwrap_err().to_string(), API_KEY);
        assert_eq!(sealed_bytes(b"{}", 0).unwrap_err().to_string(), UNREADABLE);
        assert_eq!(sealed_bytes(b"nao e json", 0).unwrap_err().to_string(), UNREADABLE);
    }
}
