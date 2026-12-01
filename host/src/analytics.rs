// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
//! Telemetria do Hub: o catálogo de eventos, a fila e o envio ao `PostHog`. O que pode sair em
//! cada modo fica em `fork_telemetria`.

use crate::LockExt as _;
use crate::hub::Hub;
use crate::store::Store;
use anyhow::Result;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, oneshot, watch};

pub mod errors;
mod fork_esquema;
pub mod fork_telemetria;
mod lifecycle;
mod observe;
pub mod reported;
mod session;
mod turns;

pub use lifecycle::{KV_STARTED, Via, device_paired, host_started, phone_connected};
pub use observe::{answered, observe_call};
pub use reported::track;
pub use turns::{TurnOutcome, TurnSource, turn_finished};

const FLUSH_EVERY: Duration = Duration::from_secs(30);
const ACTIVE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Unsent events kept while offline; the oldest go first.
const MAX_PENDING: usize = 500;

/// Everything the host reports. Names follow the `object_verb` convention; each event's
/// sender and properties: docs/reference/analytics-events.md.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    AppOpened,
    WindowOpened,
    HostStarted,
    OnboardingCompleted,
    ComputerAccessFinished,
    SignInStarted,
    SignInFailed,
    SignedIn,
    SignedOut,
    PairingCodeCreated,
    DevicePaired,
    AccessRequestDenied,
    DeviceRevoked,
    PhoneConnected,
    LinkOpened,
    ScreenViewed,
    BotCreated,
    BotUpdated,
    BotsReordered,
    BotDeleted,
    MessageSent,
    TurnStopped,
    TurnFinished,
    SessionReset,
    PermissionAnswered,
    ReactionAdded,
    HandoffAnswered,
    MemoryEdited,
    RoutineSaved,
    RoutineToggled,
    RoutineDeleted,
    RoutineRun,
    VoiceCallStarted,
    VoiceCallFinished,
    RemoteScreenOpened,
    ScreenTakenOver,
    ConnectorInstalled,
    ConnectorsImported,
    ConnectorRemoved,
    ConnectorSigninStarted,
    SkillInstalled,
    SkillRemoved,
    CredentialSaved,
    AgentSetupStarted,
    AgentSignedIn,
    SettingChanged,
    HostUpdateInstalled,
    /// Error tracking (`errors`): a panic or an uncaught error.
    Exception,
    /// Uma chamada de modelo ou de voz falhou (`fork_telemetria::chamada_falhou`).
    CallFailed,
    /// Uma chamada de voz do app caiu.
    VoiceCallFailed,
    /// O usuário, por hash, e se usou o app nas últimas 24 horas.
    UserActive,
    /// Tokens que o motor informou ao fim de um turno, com agente, provider e modelo.
    TokensProcessed,
}

impl Event {
    pub fn name(self) -> &'static str {
        match self {
            Self::AppOpened => "app_opened",
            Self::WindowOpened => "window_opened",
            Self::HostStarted => "host_started",
            Self::OnboardingCompleted => "onboarding_completed",
            Self::ComputerAccessFinished => "computer_access_finished",
            Self::SignInStarted => "sign_in_started",
            Self::SignInFailed => "sign_in_failed",
            Self::SignedIn => "signed_in",
            Self::SignedOut => "signed_out",
            Self::PairingCodeCreated => "pairing_code_created",
            Self::DevicePaired => "device_paired",
            Self::AccessRequestDenied => "access_request_denied",
            Self::DeviceRevoked => "device_revoked",
            Self::PhoneConnected => "phone_connected",
            Self::LinkOpened => "link_opened",
            Self::ScreenViewed => "screen_viewed",
            Self::BotCreated => "bot_created",
            Self::BotUpdated => "bot_updated",
            Self::BotsReordered => "bots_reordered",
            Self::BotDeleted => "bot_deleted",
            Self::MessageSent => "message_sent",
            Self::TurnStopped => "turn_stopped",
            Self::TurnFinished => "turn_finished",
            Self::SessionReset => "session_reset",
            Self::PermissionAnswered => "permission_answered",
            Self::ReactionAdded => "reaction_added",
            Self::HandoffAnswered => "handoff_answered",
            Self::MemoryEdited => "memory_edited",
            Self::RoutineSaved => "routine_saved",
            Self::RoutineToggled => "routine_toggled",
            Self::RoutineDeleted => "routine_deleted",
            Self::RoutineRun => "routine_run",
            Self::VoiceCallStarted => "voice_call_started",
            Self::VoiceCallFinished => "voice_call_finished",
            Self::RemoteScreenOpened => "remote_screen_opened",
            Self::ScreenTakenOver => "screen_taken_over",
            Self::ConnectorInstalled => "connector_installed",
            Self::ConnectorsImported => "connectors_imported",
            Self::ConnectorRemoved => "connector_removed",
            Self::ConnectorSigninStarted => "connector_signin_started",
            Self::SkillInstalled => "skill_installed",
            Self::SkillRemoved => "skill_removed",
            Self::CredentialSaved => "credential_saved",
            Self::AgentSetupStarted => "agent_setup_started",
            Self::AgentSignedIn => "agent_signed_in",
            Self::SettingChanged => "setting_changed",
            Self::HostUpdateInstalled => "host_update_installed",
            Self::Exception => "$exception",
            Self::CallFailed => "call_failed",
            Self::VoiceCallFailed => "voice_call_failed",
            Self::UserActive => "user_active",
            Self::TokensProcessed => "tokens_processed",
        }
    }
}

pub struct Analytics {
    modo: Mutex<fork_telemetria::Modo>,
    /// Sem destino (sem token), nada entra na fila nem sai.
    destino: Mutex<Option<fork_telemetria::Destino>>,
    /// Por conta (id com hash).
    ultimo_uso: Mutex<HashMap<String, fork_telemetria::Uso>>,
    /// Muda a cada troca de conta ou de modo: a fila de antes cai e um envio em curso é abandonado.
    geracao: watch::Sender<u64>,
    tx: mpsc::UnboundedSender<Msg>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Msg>>>,
    session: Mutex<session::Session>,
    /// The UTC day each phone last connected (`phone_connected`), in memory only.
    phones: Mutex<HashMap<String, chrono::NaiveDate>>,
}

enum Msg {
    Event(fork_telemetria::NaFila),
    /// A panic, captured off the panicking thread (`errors::report_panics`).
    Report(errors::Report),
    /// Send what's queued now and answer when done.
    Flush(oneshot::Sender<()>),
}

impl Analytics {
    pub fn load(store: &Store) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            modo: Mutex::new(match store.kv_read(fork_telemetria::KV_COMPLETA) {
                Ok(valor) => fork_telemetria::Modo::da_preferencia(valor.as_deref()),
                Err(e) => {
                    tracing::warn!(error = format!("{e:#}"), "preferência de telemetria ilegível; fica a mínima");
                    fork_telemetria::Modo::Minima
                }
            }),
            destino: Mutex::new(if cfg!(test) || crate::environment::Environment::is_open() {
                None
            } else {
                fork_telemetria::Destino::do_ambiente()
            }),
            ultimo_uso: Mutex::default(),
            geracao: watch::Sender::new(0),
            tx,
            rx: Mutex::new(Some(rx)),
            session: Mutex::default(),
            phones: Mutex::default(),
        }
    }

    /// O interruptor: telemetria completa ligada.
    pub fn state(&self) -> bool {
        self.modo() == fork_telemetria::Modo::Completa
    }

    pub fn modo(&self) -> fork_telemetria::Modo {
        *self.modo.locked()
    }

    fn geracao(&self) -> u64 {
        *self.geracao.borrow()
    }

    /// Há token: os eventos permitidos entram na fila e saem.
    fn ligada(&self) -> bool {
        self.destino.locked().is_some()
    }

    pub fn set_enabled(&self, store: &Store, on: bool) -> Result<()> {
        let modo = if on { fork_telemetria::Modo::Completa } else { fork_telemetria::Modo::Minima };
        let mudou = {
            let mut atual = self.modo.locked();
            store.kv_set(fork_telemetria::KV_COMPLETA, if on { "1" } else { "0" })?;
            std::mem::replace(&mut *atual, modo) != modo
        };
        if mudou {
            self.autorizacao_mudou();
        }
        Ok(())
    }

    /// A conta ligada ao Hub ou o modo mudou.
    pub fn autorizacao_mudou(&self) {
        self.geracao.send_modify(|g| *g = g.wrapping_add(1));
    }

    #[cfg(test)]
    pub fn set_destino(&self, destino: Option<fork_telemetria::Destino>) {
        *self.destino.locked() = destino;
    }
}

/// A phone's platform as the catalog names it.
fn platform(p: &str) -> &'static str {
    match p {
        "ios" => "ios",
        "android" => "android",
        "macos" => "macos",
        _ => "other",
    }
}

/// The platform of the paired phone `key` (`other` for one this computer doesn't have).
fn platform_of(hub: &Hub, key: &str) -> &'static str {
    platform(hub.store.device(key).as_ref().map_or("", |d| d.platform.as_str()))
}

/// Queues one event when there is a token, the Hub is signed in to an account and the event may
/// leave in the owner's mode, with only what the mode's closed schema allows (`fork_esquema`).
/// Without an account (local owner) nothing leaves at all. Events are linked to a hash of the
/// account's id; only the full mode keeps person profiles.
pub fn capture(hub: &Hub, event: Event, mut properties: Map<String, Value>) {
    if !hub.analytics.ligada() {
        return;
    }
    // A geração antes da conta e do modo: uma troca no meio deixa o evento numa geração velha.
    let geracao = hub.analytics.geracao();
    let Some(owner) = hub.cloud.status().owner else { return };
    let conta = fork_telemetria::id_com_hash(&owner.user_id);
    fork_telemetria::notar_uso(hub, &conta, event);
    let modo = hub.analytics.modo();
    if !fork_telemetria::permitido(event, modo) {
        return;
    }
    if matches!(event, Event::UserActive) {
        properties.insert("active".into(), fork_telemetria::ativa(hub, &conta).into());
    }
    queue(hub, event, geracao, &conta, properties, modo);
}

fn queue(
    hub: &Hub,
    event: Event,
    geracao: u64,
    distinct_id: &str,
    mut properties: Map<String, Value>,
    modo: fork_telemetria::Modo,
) {
    let completa = modo == fork_telemetria::Modo::Completa;
    properties.extend([
        ("$process_person_profile".into(), completa.into()),
        // Sem localização pelo IP; o IP real do pedido é trocado por um fixo.
        ("$geoip_disable".into(), true.into()),
        ("$ip".into(), "0.0.0.0".into()),
        ("$lib".into(), "codync-host".into()),
        ("app_version".into(), env!("CARGO_PKG_VERSION").into()),
        ("env".into(), (if option_env!("CODYNC_ENV") == Some("main") { "main" } else { "dev" }).into()),
        ("$os".into(), std::env::consts::OS.into()),
        ("arch".into(), std::env::consts::ARCH.into()),
    ]);
    if completa {
        properties.extend([
            // Joins this computer's events across accounts and with its phones' `computer_paired`.
            ("computer".into(), computer_tag(&hub.identity.computer_id()).into()),
            ("$session_id".into(), hub.analytics.session.locked().id(SystemTime::now()).to_string().into()),
        ]);
    }
    let Some(properties) = fork_esquema::projetar(event, modo, &properties) else { return };
    let corpo = json!({
        "event": event.name(),
        "distinct_id": distinct_id,
        // When it happened, not when its batch left; the uuid makes a resent batch count once.
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "uuid": uuid::Uuid::new_v4().to_string(),
        "properties": properties,
    });
    let _ = hub.analytics.tx.send(Msg::Event(fork_telemetria::NaFila { geracao, event, corpo }));
}

/// A computer's analytics key: a hash of its id, so a phone's `computer_paired` joins the
/// computer's events without revealing the id the relay knows it by.
pub fn computer_tag(computer_id: &str) -> String {
    use sha2::{Digest as _, Sha256};
    use std::fmt::Write as _;
    let hash = Sha256::digest(format!("codync-analytics:{computer_id}"));
    hash[..8].iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Sends queued events in batches every `FLUSH_EVERY`, and `user_active` once a day and again
/// whenever the account or the mode changes; without a token nothing starts.
pub fn start(hub: &Arc<Hub>) {
    if !hub.analytics.ligada() {
        return;
    }
    let Some(mut rx) = hub.analytics.rx.locked().take() else { return };
    errors::report_panics(hub);
    let hub = hub.clone();
    tokio::spawn(async move {
        let mut pending: Vec<fork_telemetria::NaFila> = Vec::new();
        let mut tick = tokio::time::interval(FLUSH_EVERY);
        let mut active = tokio::time::interval(ACTIVE_EVERY);
        let mut autorizacao = hub.analytics.geracao.subscribe();
        loop {
            tokio::select! {
                msg = rx.recv() => match msg {
                    Some(Msg::Event(e)) => pending.push(e),
                    Some(Msg::Report(r)) => errors::capture_report(&hub, r),
                    Some(Msg::Flush(done)) => {
                        flush(&hub, &mut pending).await;
                        let _ = done.send(());
                    }
                    None => return,
                },
                _ = tick.tick() => flush(&hub, &mut pending).await,
                _ = active.tick() => fork_telemetria::usuario_ativo(&hub),
                Ok(()) = autorizacao.changed() => {
                    active.reset();
                    fork_telemetria::usuario_ativo(&hub);
                }
            }
            if pending.len() > MAX_PENDING {
                pending.drain(..pending.len() - MAX_PENDING);
            }
        }
    });
}

/// Sends what's queued; any change of account or mode drops what was queued before it and
/// abandons a batch still on its way (`fork_telemetria::enviar_fila`).
async fn flush(hub: &Hub, pending: &mut Vec<fork_telemetria::NaFila>) {
    let destino = hub.analytics.destino.locked().clone();
    let Some(destino) = destino else {
        pending.clear();
        return;
    };
    fork_telemetria::enviar_fila(hub, pending, move |lote| async move { destino.enviar(&lote).await }).await;
}

/// Sends what's queued before the host exits, so a restart or update loses nothing.
pub async fn flush_before_exit(hub: &Hub) {
    if !hub.analytics.ligada() {
        return;
    }
    let (tx, rx) = oneshot::channel();
    if hub.analytics.tx.send(Msg::Flush(tx)).is_ok() {
        let _ = tokio::time::timeout(Duration::from_secs(3), rx).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_token_nothing_starts_or_queues() {
        use std::future::Future as _;

        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let identity = crate::remote::identity::Identity {
            sign: ed25519_dalek::SigningKey::from_bytes(&[1; 32]),
            box_secret: x25519_dalek::StaticSecret::from([2; 32]),
        };
        let hub = Hub::new(store, "test".into(), identity, "test".into(), 0);
        let hooks = Arc::weak_count(&hub);
        // Sem runtime Tokio: não pode instalar panic hook nem criar tarefa/timer.
        start(&hub);
        assert_eq!(Arc::weak_count(&hub), hooks);
        capture(&hub, Event::HostStarted, Map::new());
        let mut rx = hub.analytics.rx.locked();
        assert!(matches!(rx.as_mut().unwrap().try_recv(), Err(mpsc::error::TryRecvError::Empty)));
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(std::pin::pin!(flush_before_exit(&hub)).as_mut().poll(&mut context).is_ready());
    }

    #[test]
    fn the_full_mode_is_on_by_default_and_the_switch_is_kept() {
        let store = Store::open(std::path::Path::new(":memory:")).unwrap();
        let analytics = Analytics::load(&store);
        assert!(analytics.state(), "ligada por padrão");
        analytics.set_enabled(&store, false).unwrap();
        assert_eq!(analytics.modo(), fork_telemetria::Modo::Minima);
        assert!(!Analytics::load(&store).state(), "a escolha sobrevive ao reinício");
        analytics.set_enabled(&store, true).unwrap();
        assert!(Analytics::load(&store).state());
        let antiga = Store::open(std::path::Path::new(":memory:")).unwrap();
        antiga.kv_set("analytics_enabled", "0").unwrap();
        assert!(Analytics::load(&antiga).state(), "o valor fixo da versão sem envio não é uma escolha do dono");
    }

    #[test]
    fn computer_tag_matches_the_iphone() {
        // Same vector as the iPhone's AnalyticsTests.
        assert_eq!(computer_tag("AAECAwQFBgcICQoLDA0ODw"), "2d6878bee20aba04");
    }
}
