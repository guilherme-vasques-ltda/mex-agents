//! Regra da telemetria da Mexerica: o que pode sair do Hub para o `PostHog` em cada modo, o id com
//! hash e o destino. Sem token de projeto no ambiente ou no build, ou sem conta, nada sai
//! (fail-closed).
//! O que é coletado e o que nunca é: docs/usuarios/telemetria.mdx.

use super::Event;
use crate::LockExt as _;
use crate::hub::Hub;
use serde_json::{Map, Value, json};

/// Escolha do dono: "1" telemetria completa, "0" mínima. Ausente vale completa.
pub const KV_COMPLETA: &str = "telemetria_completa";
/// Último uso (mensagem enviada ou turno terminado), em segundos UNIX; só local.
const KV_ULTIMO_USO: &str = "telemetria_ultimo_uso";
/// Quem usou nas últimas 24 horas conta como ativo.
const JANELA_ATIVO: i64 = 24 * 60 * 60;
const HOST_PADRAO: &str = "https://us.i.posthog.com";

/// O interruptor do menu de ajustes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    /// Uso, erros, providers, modelos e tokens; nunca conteúdo.
    Completa,
    /// Só o hash do usuário com ativo ou inativo, e erros.
    Minima,
}

impl Modo {
    pub fn da_preferencia(valor: Option<&str>) -> Self {
        if valor == Some("0") { Self::Minima } else { Self::Completa }
    }
}

/// Para onde os eventos vão. O token do projeto é de envio (público por natureza), mas nunca fica
/// no repositório: vem de `POSTHOG_PROJECT_TOKEN` no ambiente do Hub ou no build.
#[derive(Clone)]
pub struct Destino {
    token: String,
    url: String,
}

impl Destino {
    pub fn do_ambiente() -> Option<Self> {
        let ler = |nome: &str, embutido: Option<&'static str>| {
            std::env::var(nome)
                .ok()
                .or(embutido.map(str::to_owned))
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let token = ler("POSTHOG_PROJECT_TOKEN", option_env!("POSTHOG_PROJECT_TOKEN"))?;
        let host = ler("POSTHOG_HOST", option_env!("POSTHOG_HOST")).unwrap_or_else(|| HOST_PADRAO.to_owned());
        Self::novo(token, &host)
    }

    /// Só HTTPS: um host sem TLS levaria o token e os eventos em claro.
    fn novo(token: String, host: &str) -> Option<Self> {
        let host = host.trim_end_matches('/');
        if !host.starts_with("https://") || token.chars().any(char::is_whitespace) {
            return None;
        }
        Some(Self { token, url: format!("{host}/batch/") })
    }

    #[cfg(test)]
    pub fn de_teste() -> Self {
        Self::novo("teste".into(), "https://posthog.example.invalid").expect("destino de teste")
    }

    /// Envia um lote; `true` quando o `PostHog` aceitou.
    pub async fn enviar(&self, lote: &[Value]) -> bool {
        let corpo = json!({"api_key": self.token, "batch": lote});
        match crate::http_fornecedor()
            .post(&self.url)
            .json(&corpo)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => true,
            Ok(r) => {
                tracing::warn!(status = %r.status(), "a telemetria foi recusada");
                false
            }
            Err(e) => {
                tracing::debug!(error = %e.without_url(), "a telemetria não saiu");
                false
            }
        }
    }
}

/// Se o evento pode sair no modo. Erros e o estado ativo saem sempre; o resto só na completa.
/// Sem braço genérico: um evento novo obriga a decidir aqui.
pub fn permitido(event: Event, modo: Modo) -> bool {
    match event {
        Event::Exception | Event::CallFailed | Event::VoiceCallFailed | Event::UserActive => true,
        Event::HostStarted
        | Event::AppOpened
        | Event::TurnFinished
        | Event::TokensProcessed
        | Event::VoiceCallStarted
        | Event::VoiceCallFinished
        | Event::SignedIn
        | Event::SignedOut
        | Event::DevicePaired
        | Event::PhoneConnected => modo == Modo::Completa,
        Event::WindowOpened
        | Event::OnboardingCompleted
        | Event::ComputerAccessFinished
        | Event::SignInStarted
        | Event::SignInFailed
        | Event::PairingCodeCreated
        | Event::AccessRequestDenied
        | Event::DeviceRevoked
        | Event::LinkOpened
        | Event::ScreenViewed
        | Event::BotCreated
        | Event::BotUpdated
        | Event::BotsReordered
        | Event::BotDeleted
        | Event::MessageSent
        | Event::TurnStopped
        | Event::SessionReset
        | Event::PermissionAnswered
        | Event::ReactionAdded
        | Event::HandoffAnswered
        | Event::MemoryEdited
        | Event::RoutineSaved
        | Event::RoutineToggled
        | Event::RoutineDeleted
        | Event::RoutineRun
        | Event::RemoteScreenOpened
        | Event::ScreenTakenOver
        | Event::ConnectorInstalled
        | Event::ConnectorsImported
        | Event::ConnectorRemoved
        | Event::ConnectorSigninStarted
        | Event::SkillInstalled
        | Event::SkillRemoved
        | Event::CredentialSaved
        | Event::AgentSetupStarted
        | Event::AgentSignedIn
        | Event::SettingChanged
        | Event::HostUpdateInstalled => false,
    }
}

/// Os nomes que podem sair na mínima, para descartar da fila o que entrou antes de desligar.
pub fn nome_minimo(nome: &str) -> bool {
    [Event::Exception, Event::CallFailed, Event::VoiceCallFailed, Event::UserActive].iter().any(|e| e.name() == nome)
}

/// Antes de enviar: sem conta a fila inteira cai, eventos de outra conta caem, e na mínima só
/// ficam os eventos mínimos, sem o que liga o evento ao computador, à sessão ou a um perfil.
pub fn preparar_fila(fila: &mut Vec<Value>, conta: Option<&str>, modo: Modo) {
    let Some(conta) = conta else {
        fila.clear();
        return;
    };
    fila.retain(|e| e["distinct_id"].as_str() == Some(conta));
    if modo == Modo::Completa {
        return;
    }
    fila.retain(|e| e["event"].as_str().is_some_and(nome_minimo));
    for e in fila.iter_mut() {
        if let Some(p) = e["properties"].as_object_mut() {
            p.remove("computer");
            p.remove("$session_id");
            p.insert("$process_person_profile".into(), false.into());
        }
    }
}

/// Propriedades que nunca saem, em nenhum modo e em nenhum nível do evento: conteúdo, identidade
/// pessoal, caminhos e chaves.
pub const NUNCA: [&str; 24] = [
    "text",
    "message",
    "prompt",
    "response",
    "content",
    "audio",
    "transcript",
    "file",
    "filename_original",
    "path",
    "url",
    "email",
    "name",
    "username",
    "phone",
    "$ip",
    "ip",
    "key",
    "token",
    "api_key",
    "secret",
    "password",
    "args",
    "output",
];

/// As propriedades de um evento permitido no modo, ou nada. Na mínima, só as chaves do próprio
/// erro ou do estado ativo; em todos os modos, sem nenhuma chave de `NUNCA`.
pub fn filtrar(event: Event, modo: Modo, mut p: Map<String, Value>) -> Option<Map<String, Value>> {
    if !permitido(event, modo) {
        return None;
    }
    if modo == Modo::Minima {
        let chaves: &[&str] = match event {
            Event::Exception => &["$exception_list", "$exception_level", "process"],
            Event::CallFailed => &["area", "error"],
            Event::VoiceCallFailed => &["engine"],
            Event::UserActive => &["active"],
            _ => &[],
        };
        p.retain(|k, _| chaves.contains(&k.as_str()));
    }
    limpar(&mut p);
    Some(p)
}

/// Tira de `p`, em qualquer profundidade, toda chave de `NUNCA`.
pub fn limpar(p: &mut Map<String, Value>) {
    p.retain(|k, _| !NUNCA.contains(&k.as_str()));
    for v in p.values_mut() {
        limpar_valor(v);
    }
}

fn limpar_valor(v: &mut Value) {
    match v {
        Value::Object(o) => limpar(o),
        Value::Array(a) => a.iter_mut().for_each(limpar_valor),
        _ => {}
    }
}

/// O id que sai: um hash do id da conta ou da instalação, nunca o id, o e-mail ou o nome.
pub fn id_com_hash(id: &str) -> String {
    use sha2::{Digest as _, Sha256};
    use std::fmt::Write as _;
    Sha256::digest(format!("mexerica-telemetria:{id}"))[..16].iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Um nome técnico (modelo, provider, agente): só caracteres de identificador, até 80.
pub fn nome_tecnico(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || "_.:-/@".contains(*c)).take(80).collect()
}

/// O provider de um modelo: o prefixo de `provider/modelo`, senão o agente que o roda.
pub fn provider(agente: &str, modelo: Option<&str>) -> String {
    let prefixo = modelo.and_then(|m| m.split_once('/')).map(|(p, _)| p).filter(|p| !p.is_empty());
    nome_tecnico(prefixo.unwrap_or(agente))
}

fn agora() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn ultimo_uso_salvo(store: &crate::store::Store) -> i64 {
    store.kv_get(KV_ULTIMO_USO).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Guarda que o usuário usou o app agora (para `user_active`), no máximo uma escrita por hora.
pub fn notar_uso(hub: &Hub, event: Event) {
    if !matches!(event, Event::MessageSent | Event::TurnFinished) {
        return;
    }
    let agora = agora();
    *hub.analytics.ultimo_uso.locked() = agora;
    {
        let mut gravado = hub.analytics.ultimo_gravado.locked();
        if agora - *gravado < 60 * 60 {
            return;
        }
        *gravado = agora;
    }
    if let Err(e) = hub.store.kv_set(KV_ULTIMO_USO, &agora.to_string()) {
        tracing::warn!(error = format!("{e:#}"), "não deu para guardar o último uso");
    }
}

/// `user_active`: o usuário (por hash) e se usou o app nas últimas 24 horas.
pub fn usuario_ativo(hub: &Hub) {
    let ativo = agora() - *hub.analytics.ultimo_uso.locked() < JANELA_ATIVO;
    let mut p = Map::new();
    p.insert("active".into(), ativo.into());
    super::capture(hub, Event::UserActive, p);
}

/// `tokens_processed`: o agente, o provider, o modelo e as contagens que o motor informou ao fim
/// do turno; nunca o texto.
pub fn tokens_processados(hub: &Hub, agente: &str, modelo: Option<&str>, uso: &crate::fork::custo::Tokens) {
    if uso.invalid {
        return;
    }
    let mut p = Map::new();
    p.insert("agent".into(), nome_tecnico(agente).into());
    p.insert("provider".into(), provider(agente, modelo).into());
    if let Some(m) = modelo {
        p.insert("model".into(), nome_tecnico(m).into());
    }
    for (chave, valor) in [
        ("input_tokens", uso.input),
        ("output_tokens", uso.output),
        ("cached_read_tokens", uso.read),
        ("cached_write_tokens", uso.write),
    ] {
        if let Some(n) = valor {
            p.insert(chave.into(), n.into());
        }
    }
    super::capture(hub, Event::TokensProcessed, p);
}

/// `call_failed`: uma chamada de modelo ou de voz falhou, pela categoria; nunca o texto do erro.
pub fn chamada_falhou(hub: &Hub, area: &str, erro: &str, extra: Map<String, Value>) {
    let mut p = extra;
    p.insert("area".into(), area.into());
    p.insert("error".into(), erro.into());
    super::capture(hub, Event::CallFailed, p);
}

/// Os métodos de voz do Hub cuja falha conta como `call_failed` de voz.
pub fn metodo_de_voz(metodo: &str) -> Option<&'static str> {
    ["voiceSession", "voiceTranscribe", "voiceSpeak", "voiceModels"].into_iter().find(|m| *m == metodo)
}

#[cfg(test)]
#[path = "fork_telemetria_tests.rs"]
mod tests;
