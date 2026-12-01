//! Esquema fechado do que sai para o `PostHog`: por evento e por modo, as únicas chaves que podem
//! sair e o formato de cada valor. Vale na captura e de novo antes de cada envio, no modo da hora;
//! o que não cabe no esquema não sai. A lista: docs/usuarios/telemetria.mdx.

use super::Event;
use super::errors::MOTIVOS_DO_ELECTRON;
use super::fork_telemetria::{Modo, permitido};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy)]
enum Valor {
    Booleano,
    Verdadeiro,
    Inteiro,
    Um(&'static [&'static str]),
    /// Nome de modelo, provider ou agente.
    Tecnico,
    Versao,
    Hex,
    Uuid,
    /// `$exception_list`, refeita campo a campo.
    Erros,
}

const APP: Valor = Valor::Um(&["desktop", "tui", "other"]);
const ENGINE: Valor = Valor::Um(&["on_device", "openai", "gemini", "cloud", "other"]);
const PLATAFORMA: Valor = Valor::Um(&["ios", "android", "macos", "other"]);
const ERRO: Valor =
    Valor::Um(&["not_installed", "timeout", "exited", "sign_in", "agent_error", "io", "other", "call_error"]);
const AREA: Valor = Valor::Um(&["model", "voice"]);

const ENVELOPE: [(&str, Valor); 8] = [
    ("$lib", Valor::Um(&["codync-host"])),
    ("app_version", Valor::Versao),
    ("env", Valor::Um(&["main", "dev"])),
    ("$os", Valor::Tecnico),
    ("arch", Valor::Tecnico),
    ("$geoip_disable", Valor::Verdadeiro),
    ("$ip", Valor::Um(&["0.0.0.0"])),
    ("$process_person_profile", Valor::Booleano),
];

/// O que liga o evento ao computador e à sessão: só na completa.
const SO_NA_COMPLETA: [(&str, Valor); 2] = [("computer", Valor::Hex), ("$session_id", Valor::Uuid)];

fn chaves(event: Event, modo: Modo) -> &'static [(&'static str, Valor)] {
    let completa = modo == Modo::Completa;
    match event {
        Event::Exception => &[
            ("$exception_list", Valor::Erros),
            ("$exception_level", Valor::Um(&["fatal", "error"])),
            ("process", Valor::Um(&["host", "tui", "desktop-main", "desktop-renderer"])),
        ],
        Event::CallFailed if completa => &[
            ("area", AREA),
            ("error", ERRO),
            ("agent", Valor::Tecnico),
            ("method", Valor::Um(&["voiceSession", "voiceTranscribe", "voiceSpeak", "voiceModels"])),
        ],
        Event::CallFailed => &[("area", AREA), ("error", ERRO)],
        Event::VoiceCallFailed if completa => &[("app", APP), ("engine", ENGINE)],
        Event::VoiceCallFailed => &[("engine", ENGINE)],
        Event::UserActive => &[("active", Valor::Booleano)],
        Event::HostStarted => {
            &[("first_run", Valor::Booleano), ("updated_from", Valor::Versao), ("service", Valor::Booleano)]
        }
        Event::AppOpened => &[("app", APP), ("at_login", Valor::Booleano)],
        Event::TurnFinished => &[
            ("agent", Valor::Tecnico),
            ("outcome", Valor::Um(&["done", "stopped", "failed", "incomplete"])),
            (
                "stop_reason",
                Valor::Um(&[
                    "end_turn",
                    "cancelled",
                    "max_tokens",
                    "max_turn_requests",
                    "refusal",
                    "error",
                    "start_failed",
                    "other",
                ]),
            ),
            ("source", Valor::Um(&["user", "routine", "group", "bot"])),
            ("seconds", Valor::Inteiro),
            ("error", ERRO),
            ("rpc_code", Valor::Inteiro),
            ("agent_reason", Valor::Tecnico),
        ],
        Event::TokensProcessed => &[
            ("agent", Valor::Tecnico),
            ("provider", Valor::Tecnico),
            ("model", Valor::Tecnico),
            ("input_tokens", Valor::Inteiro),
            ("output_tokens", Valor::Inteiro),
            ("cached_read_tokens", Valor::Inteiro),
            ("cached_write_tokens", Valor::Inteiro),
        ],
        Event::VoiceCallStarted => &[("app", APP), ("engine", ENGINE)],
        Event::VoiceCallFinished => &[("seconds", Valor::Inteiro), ("client", Valor::Um(&["local", "remote"]))],
        Event::SignedIn => &[("app", APP), ("provider", Valor::Um(&["apple", "google", "hosted", "other"]))],
        Event::SignedOut => &[("app", APP)],
        Event::DevicePaired => {
            &[("via", Valor::Um(&["qr", "account"])), ("platform", PLATAFORMA), ("automatic", Valor::Booleano)]
        }
        Event::PhoneConnected => &[("platform", PLATAFORMA)],
        _ => &[],
    }
}

/// As propriedades que saem do evento no modo, ou nada quando o evento não sai nesse modo.
pub fn projetar(event: Event, modo: Modo, p: &Map<String, Value>) -> Option<Map<String, Value>> {
    if !permitido(event, modo) {
        return None;
    }
    let extras: &[(&str, Valor)] = if modo == Modo::Completa { &SO_NA_COMPLETA } else { &[] };
    let mut saida = Map::new();
    for &(chave, tipo) in chaves(event, modo).iter().chain(&ENVELOPE).chain(extras) {
        if let Some(v) = p.get(chave).and_then(|v| valor(tipo, v)) {
            saida.insert(chave.into(), v);
        }
    }
    Some(saida)
}

fn valor(tipo: Valor, v: &Value) -> Option<Value> {
    let texto = v.as_str();
    let cabe = match tipo {
        Valor::Booleano => v.is_boolean(),
        Valor::Verdadeiro => *v == Value::Bool(true),
        Valor::Inteiro => v.is_i64() || v.is_u64(),
        Valor::Um(nomes) => texto.is_some_and(|t| nomes.contains(&t)),
        Valor::Tecnico => texto.is_some_and(tecnico),
        Valor::Versao => texto.is_some_and(versao),
        Valor::Hex => texto.is_some_and(|t| (8..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit())),
        Valor::Uuid => texto.is_some_and(|t| uuid::Uuid::parse_str(t).is_ok()),
        Valor::Erros => return erros(v),
    };
    cabe.then(|| v.clone())
}

/// Um nome técnico: caracteres de identificador, sem forma de caminho nem de e-mail.
fn tecnico(t: &str) -> bool {
    let email = t.split_once('@').is_some_and(|(_, dominio)| dominio.contains('.'));
    !t.is_empty()
        && t.len() <= 80
        && t.chars().all(|c| c.is_ascii_alphanumeric() || "_.:-/@".contains(c))
        && !t.starts_with(['/', '.', '-'])
        && !t.contains("..")
        && !t.contains("//")
        && !email
}

fn versao(t: &str) -> bool {
    t.len() <= 40
        && t.starts_with(|c: char| c.is_ascii_digit())
        && t.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
}

/// Os únicos tipos de erro que saem pelo nome: os padrão do JavaScript e os da plataforma. Qualquer
/// outro sai como `Other`.
const TIPOS: [&str; 12] = [
    "Error",
    "TypeError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "EvalError",
    "URIError",
    "AggregateError",
    "Panic",
    "RendererGone",
    "ChildProcessGone",
    "NonError",
];
const MECANISMOS: [&str; 7] = [
    "panic",
    "onerror",
    "unhandledrejection",
    "uncaught",
    "window-import",
    "render-process-gone",
    "child-process-gone",
];

/// A `$exception_list` com um erro, refeita só com categorias de listas fechadas: o tipo, o
/// mecanismo e, no app, o motivo do Electron. Nome de arquivo, de função ou de classe e a pilha
/// nunca saem, venham de onde vierem.
fn erros(v: &Value) -> Option<Value> {
    let [e] = v.as_array()?.as_slice() else { return None };
    let tipo = e["type"].as_str().filter(|t| TIPOS.contains(t)).unwrap_or("Other");
    let valor = e["value"].as_str().filter(|v| MOTIVOS_DO_ELECTRON.contains(v)).unwrap_or_default();
    let mecanismo = e["mechanism"]["type"].as_str().filter(|m| MECANISMOS.contains(m)).unwrap_or("generic");
    Some(json!([{
        "type": tipo,
        "value": valor,
        "mechanism": {"type": mecanismo, "handled": false, "synthetic": false},
    }]))
}
