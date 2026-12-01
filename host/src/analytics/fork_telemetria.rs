//! Regra da telemetria da Mexerica: o que pode sair do Hub para o `PostHog` em cada modo, o id com
//! hash e o destino. Sem token de projeto no ambiente ou no build, ou sem conta, nada sai
//! (fail-closed).
//! O que é coletado e o que nunca é: docs/usuarios/telemetria.mdx.

use super::Event;
use crate::LockExt as _;
use crate::hub::Hub;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// Escolha do dono: "1" telemetria completa, "0" mínima. Ausente vale completa.
pub const KV_COMPLETA: &str = "telemetria_completa";
/// Prefixo do último uso de cada conta (mensagem enviada ou turno terminado), em segundos UNIX; só local.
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

/// Um evento na fila, com a geração da autorização (conta e modo) em que foi capturado.
#[derive(Clone, Debug)]
pub struct NaFila {
    pub geracao: u64,
    pub event: Event,
    pub corpo: Value,
}

/// Antes de enviar: sem conta a fila inteira cai; caem os eventos de outra geração (a conta ou o
/// modo mudou, inclusive sair e voltar à mesma conta) e os de outra conta; o resto é refeito pelo
/// esquema do modo atual.
pub fn preparar_fila(fila: &mut Vec<NaFila>, geracao: u64, conta: Option<&str>, modo: Modo) {
    let Some(conta) = conta else {
        fila.clear();
        return;
    };
    fila.retain_mut(|e| {
        if e.geracao != geracao || e.corpo["distinct_id"].as_str() != Some(conta) {
            return false;
        }
        let Some(p) = e.corpo["properties"].as_object_mut() else { return false };
        p.insert("$process_person_profile".into(), (modo == Modo::Completa).into());
        match super::fork_esquema::projetar(e.event, modo, p) {
            Some(projetadas) => {
                *p = projetadas;
                true
            }
            None => false,
        }
    });
}

/// Envia a fila preparada por `enviar`, a menos que a conta ou o modo mudem antes da resposta: aí o
/// envio é abandonado e a fila é refeita sob a nova autorização no próximo ciclo.
pub async fn enviar_fila<F, Fut>(hub: &Hub, fila: &mut Vec<NaFila>, enviar: F)
where
    F: FnOnce(Vec<Value>) -> Fut,
    Fut: Future<Output = bool>,
{
    let mut mudou = hub.analytics.geracao.subscribe();
    let geracao = *mudou.borrow_and_update();
    let conta = hub.cloud.status().owner.map(|o| id_com_hash(&o.user_id));
    preparar_fila(fila, geracao, conta.as_deref(), hub.analytics.modo());
    if fila.is_empty() {
        return;
    }
    let lote = fila.iter().map(|e| e.corpo.clone()).collect();
    tokio::select! {
        biased;
        _ = mudou.changed() => tracing::debug!("a autorização da telemetria mudou durante o envio"),
        enviado = enviar(lote) => if enviado { fila.clear() },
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

/// O último uso de uma conta: visto em memória e gravado no Store no máximo uma vez por hora.
#[derive(Clone, Copy)]
pub struct Uso {
    visto: i64,
    gravado: i64,
}

fn kv_uso(conta: &str) -> String {
    format!("{KV_ULTIMO_USO}:{conta}")
}

/// O uso da conta `conta` (id com hash), lido do Store na primeira vez.
fn uso_da_conta<'a>(hub: &Hub, usos: &'a mut HashMap<String, Uso>, conta: &str) -> &'a mut Uso {
    usos.entry(conta.to_owned()).or_insert_with(|| Uso {
        visto: hub.store.kv_get(&kv_uso(conta)).and_then(|v| v.parse().ok()).unwrap_or(0),
        gravado: 0,
    })
}

/// Guarda que a conta `conta` usou o app agora (para `user_active`), no máximo uma escrita por hora.
pub fn notar_uso(hub: &Hub, conta: &str, event: Event) {
    if !matches!(event, Event::MessageSent | Event::TurnFinished) {
        return;
    }
    let agora = agora();
    {
        let mut usos = hub.analytics.ultimo_uso.locked();
        let uso = uso_da_conta(hub, &mut usos, conta);
        uso.visto = agora;
        if agora - uso.gravado < 60 * 60 {
            return;
        }
        uso.gravado = agora;
    }
    if let Err(e) = hub.store.kv_set(&kv_uso(conta), &agora.to_string()) {
        tracing::warn!(error = format!("{e:#}"), "não deu para guardar o último uso");
    }
}

/// Se a conta `conta` usou o app nas últimas 24 horas.
pub fn ativa(hub: &Hub, conta: &str) -> bool {
    agora() - uso_da_conta(hub, &mut hub.analytics.ultimo_uso.locked(), conta).visto < JANELA_ATIVO
}

/// `user_active`: o usuário (por hash) e se ele usou o app nas últimas 24 horas; `capture` mede
/// a atividade da conta que está ligada ao Hub na hora.
pub fn usuario_ativo(hub: &Hub) {
    super::capture(hub, Event::UserActive, Map::new());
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
