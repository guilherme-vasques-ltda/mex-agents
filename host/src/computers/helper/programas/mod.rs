//! Programas de linha de comando que o dono liberou neste computador.
//!
//! A liberação é local: nome, caminho absoluto resolvido e SHA-256 do binário. O Hub só conhece o nome anunciado.
//! Cada execução ainda pede a confirmação do dono no cartão deste executor; sem resposta, sem terminal ou com
//! binário diferente do liberado, nada roda.
pub mod liberar;
pub mod pedido;
pub mod processo;

use super::policy::Refusal;
use super::state::ProgramGrant;
use serde_json::Value;
use sha2::Digest as _;
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

pub const MAX_ARGS: usize = 64;
pub const MAX_ARG_CHARS: usize = 4096;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_TIMEOUT: Duration = Duration::from_secs(120);
const CODE_DIGITS: &[u8] = b"ACDEFHJKMNPRTUVWXY34679";

fn no<T>(code: &'static str, message: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal { code, message: message.into() })
}

/// Nome pelo qual o Hub e o bot pedem o programa: letras, números, ponto, hífen e sublinhado, sem começar com ponto.
pub fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// No Windows, `CreateProcess` entrega `.bat` e `.cmd` ao cmd.exe, que reinterpreta os argumentos. Só `.exe` com
/// cabeçalho PE roda direto.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_direct(path: &Path, head: &[u8]) -> Result<(), Refusal> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("bat" | "cmd") => no("program_unsupported", "arquivos .bat e .cmd passam pelo cmd.exe; não são aceitos"),
        Some("exe") if head.starts_with(b"MZ") => Ok(()),
        _ => no("program_unsupported", "no Windows só programas .exe são aceitos"),
    }
}

/// O arquivo como está agora: caminho canônico e SHA-256 do conteúdo.
#[derive(Debug, PartialEq, Eq)]
pub struct Binary {
    pub path: PathBuf,
    pub sha256: String,
}

pub fn inspect(path: &Path) -> Result<Binary, Refusal> {
    if !path.is_absolute() {
        return no("program_path_invalid", "o caminho do programa precisa ser absoluto");
    }
    let Ok(canonical) = path.canonicalize() else {
        return no("program_missing", "o programa não existe mais nesse caminho");
    };
    let Ok(mut file) = std::fs::File::open(&canonical) else {
        return no("program_missing", "não consegui abrir o programa");
    };
    let Ok(meta) = file.metadata() else { return no("program_missing", "não consegui ler o programa") };
    if !meta.is_file() {
        return no("program_path_invalid", "o caminho não é um arquivo");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if meta.permissions().mode() & 0o111 == 0 {
            return no("program_unsupported", "o arquivo não é executável");
        }
    }
    let mut hasher = sha2::Sha256::new();
    let mut head = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => return no("program_missing", "não consegui ler o programa"),
        };
        if head.len() < 2 {
            head.extend_from_slice(&buf[..n.min(2)]);
        }
        hasher.update(&buf[..n]);
    }
    #[cfg(windows)]
    windows_direct(&canonical, &head)?;
    #[cfg(not(windows))]
    let _ = head;
    Ok(Binary { path: canonical, sha256: crate::computers::xlsx::hex(&hasher.finalize()) })
}

/// Procura um nome simples nas pastas do PATH de quem está liberando (só no comando local do dono).
pub fn which(name: &str, path_var: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let file = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(&path_var?).filter(|dir| dir.is_absolute()).map(|dir| dir.join(&file)).find(|c| c.is_file())
}

/// Nome padrão: o nome do arquivo, sem `.exe`.
pub fn default_name(path: &Path) -> Option<String> {
    let file = path.file_name()?.to_str()?;
    let name = if file.to_ascii_lowercase().ends_with(".exe") { &file[..file.len() - 4] } else { file };
    valid_name(name).then(|| name.to_owned())
}

/// O pedido conferido contra a liberação local. Caminho e hash vêm da liberação, nunca do Hub.
#[derive(Debug)]
pub struct Run {
    pub grant: ProgramGrant,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub timeout: Duration,
}

pub fn plan(
    spec: &Value,
    granted: &[ProgramGrant],
    home: Option<&Path>,
    exec_timeout_ms: Option<u64>,
) -> Result<Run, Refusal> {
    let Some(fields) = spec.as_object() else { return no("unsupported_job", "pedido inválido; nada foi feito") };
    if fields.iter().any(|(k, v)| !matches!(k.as_str(), "program" | "args" | "cwd") && !v.is_null()) {
        return no("unsupported_job", "este executor só aceita programa, argumentos e pasta; nada foi feito");
    }
    let Some(name) = spec["program"].as_str().filter(|n| valid_name(n)) else {
        return no("program_not_allowed", "nome de programa inválido");
    };
    let Some(grant) = granted.iter().find(|g| g.name == name) else {
        return no("program_not_allowed", format!("o dono não liberou {name} neste computador"));
    };
    let args = match &spec["args"] {
        Value::Null => Vec::new(),
        Value::Array(items) if items.len() <= MAX_ARGS => {
            let mut args = Vec::with_capacity(items.len());
            for item in items {
                match item.as_str() {
                    Some(a) if a.chars().count() <= MAX_ARG_CHARS && !a.contains('\0') => args.push(a.to_owned()),
                    _ => return no("bad_arguments", "argumento inválido"),
                }
            }
            args
        }
        _ => return no("bad_arguments", "argumentos inválidos"),
    };
    let cwd = match &spec["cwd"] {
        Value::Null => match home {
            Some(h) => match local_prefix(h) {
                Ok(()) => h.to_path_buf(),
                Err(why) => return no("cwd_invalid", why),
            },
            None => return no("cwd_invalid", "pasta pessoal desconhecida"),
        },
        Value::String(s) => match local_dir(s) {
            Ok(p) => p,
            Err(why) => return no("cwd_invalid", why),
        },
        _ => return no("cwd_invalid", "a pasta de trabalho precisa ser absoluta"),
    };
    let timeout = exec_timeout_ms.map_or(DEFAULT_TIMEOUT, Duration::from_millis).min(MAX_TIMEOUT);
    Ok(Run { grant: grant.clone(), args, cwd, timeout })
}

/// Só depois da confirmação do dono: confere no disco que a pasta existe e que o programa é o mesmo arquivo liberado.
/// `plan` não toca o disco, então nada do que o Hub pediu é aberto antes do consentimento.
pub fn ready(run: &mut Run) -> Result<(), Refusal> {
    let Some(cwd) = run.cwd.canonicalize().ok().filter(|p| p.is_dir()) else {
        return no("cwd_invalid", "a pasta de trabalho não existe");
    };
    run.cwd = cwd;
    unchanged(&run.grant)
}

/// O binário precisa ser o mesmo arquivo, no mesmo caminho, com o mesmo SHA-256 que o dono liberou.
pub fn unchanged(grant: &ProgramGrant) -> Result<(), Refusal> {
    let now = inspect(Path::new(&grant.path))?;
    if now.path != Path::new(&grant.path) || now.sha256 != grant.sha256 {
        return no("program_changed", "o programa mudou desde que você o liberou; libere de novo neste computador");
    }
    Ok(())
}

/// Texto com caracteres de controle e de direção escapados: um argumento não consegue reescrever o cartão.
pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control()
            || matches!(
                c,
                '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
            )
        {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

pub fn card(run: &Run, origin: &Value, code: &str, seconds: u64) -> String {
    let mut out = String::from("\n===== PEDIDO PARA RODAR UM PROGRAMA NESTE COMPUTADOR =====\n");
    if let Some(bot) = origin["botName"].as_str() {
        let _ = writeln!(out, "Quem pede: {}", shown(bot));
    }
    if let Some(reason) = origin["reason"].as_str().filter(|r| !r.is_empty()) {
        let _ = writeln!(out, "Motivo informado: {}", shown(reason));
    }
    let _ = writeln!(out, "Programa: {}", shown(&run.grant.path));
    let _ = writeln!(out, "Argumentos ({}):", run.args.len());
    for (i, arg) in run.args.iter().enumerate() {
        let _ = writeln!(out, "  [{}] «{}»", i + 1, shown(arg));
    }
    let _ = writeln!(out, "Pasta de trabalho: {}", shown(&run.cwd.to_string_lossy()));
    let _ = writeln!(
        out,
        "Tempo máximo: {} s. Sem shell: cada argumento chega ao programa exatamente como está acima.",
        run.timeout.as_secs()
    );
    let _ = writeln!(
        out,
        "Para PERMITIR só esta execução, digite: RODAR {code}\nQualquer outra resposta, ou nada em {seconds} s, NEGA."
    );
    out
}

pub fn approval_code() -> String {
    crate::remote::crypto::random::<4>()
        .iter()
        .map(|b| char::from(CODE_DIGITS[usize::from(*b) % CODE_DIGITS.len()]))
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Approved,
    Denied,
    Expired,
    Unavailable,
}

/// Onde o dono confirma: o terminal do executor e o cartão do app de desktop deste computador, que lê os pedidos da
/// pasta `aprovacoes` do estado e grava ali a resposta. Sem terminal e sem o app aberto, tudo é negado.
pub struct Prompt {
    terminal: Option<UnboundedReceiver<String>>,
    app: Option<PathBuf>,
    shown: Option<String>,
}

/// Confere a pasta pedida pelo Hub só como texto, antes de qualquer acesso ao disco: caminho de rede (UNC) ou de
/// dispositivo (`\\?\`, `\\.\`), relativo, com `..` ou, no Windows, numa unidade que não é local nunca chega a ser
/// consultado, porque no Windows abrir um caminho remoto já faz o sistema acessar a rede e mandar credenciais.
fn local_dir(s: &str) -> Result<PathBuf, &'static str> {
    if s.starts_with(['\\', '/']) && s.chars().nth(1).is_some_and(|c| c == '\\' || c == '/') {
        return Err("a pasta de trabalho não pode ser de rede nem de dispositivo");
    }
    let path = Path::new(s);
    if s.contains('\0') || !path.is_absolute() {
        return Err("a pasta de trabalho precisa ser absoluta");
    }
    if path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err("a pasta de trabalho não pode ter ..");
    }
    local_prefix(path)?;
    Ok(path.to_path_buf())
}

/// No Windows, só letra de unidade local; `\\?\C:\` chega aqui apenas pela pasta pessoal canonicalizada, porque o texto
/// do pedido com duas barras no início já foi recusado.
#[cfg_attr(not(windows), allow(clippy::unnecessary_wraps))]
fn local_prefix(path: &Path) -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        use std::path::Prefix::{Disk, VerbatimDisk};
        let Some(std::path::Component::Prefix(prefix)) = path.components().next() else {
            return Err("a pasta de trabalho precisa começar pela letra de uma unidade");
        };
        let (Disk(letter) | VerbatimDisk(letter)) = prefix.kind() else {
            return Err("a pasta de trabalho não pode ser de rede nem de dispositivo");
        };
        if !local_drive(letter) {
            return Err("a pasta de trabalho precisa estar numa unidade local");
        }
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

/// `GetDriveTypeW` lê o tipo da unidade na tabela local do Windows, sem abrir nada nela; unidade de rede mapeada,
/// desconhecida ou inexistente não conta como local.
#[cfg(windows)]
fn local_drive(letter: u8) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE};
    let root: Vec<u16> = format!("{}:\\", char::from(letter)).encode_utf16().chain([0]).collect();
    // SAFETY: `root` é uma string UTF-16 terminada em zero que vive até o fim da chamada.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    matches!(kind, DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_RAMDISK)
}

/// O terminal só confirma num computador sem interface gráfica (Linux sem sessão gráfica). Com interface, quem confirma
/// é o cartão do app de desktop; com o app fechado, nada roda, porque ninguém olha o terminal de um executor em
/// segundo plano.
fn terminal_allowed(os: &str, display: bool) -> bool {
    os != "macos" && os != "windows" && !display
}

/// O app de desktop aberto regrava `app.json` a cada segundo; sem sinal recente, ele não conta como cartão disponível.
const APP_FRESH: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(250);
const MAX_ANSWER: u64 = 4096;

impl Prompt {
    pub fn local(approvals: Option<PathBuf>) -> Self {
        let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin());
        let display = ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|s| !s.is_empty()));
        // O build de depuração (testes automatizados) aceita entrada redirecionada; o distribuído exige terminal.
        if !terminal_allowed(std::env::consts::OS, display) || (!interactive && !cfg!(debug_assertions)) {
            return Self { terminal: None, app: approvals, shown: None };
        }
        let (tx, rx) = unbounded_channel();
        std::thread::spawn(move || {
            use std::io::BufRead as _;
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self { terminal: Some(rx), app: approvals, shown: None }
    }
    #[cfg(test)]
    pub fn none() -> Self {
        Self { terminal: None, app: None, shown: None }
    }
    #[cfg(test)]
    pub fn channel() -> (tokio::sync::mpsc::UnboundedSender<String>, Self) {
        let (tx, rx) = unbounded_channel();
        (tx, Self { terminal: Some(rx), app: None, shown: None })
    }
    /// Descarta o que foi digitado antes do cartão: uma resposta só vale para o cartão que está na tela.
    pub fn drain(&mut self) {
        if let Some(rx) = &mut self.terminal {
            while rx.try_recv().is_ok() {}
        }
    }
    /// Publica o cartão para o app de desktop: `<chave>.pedido.json` com o código que a resposta precisa repetir.
    pub fn show(&mut self, code: &str, card: &Value) {
        self.close();
        let Some(dir) = &self.app else { return };
        let key = crate::computers::xlsx::hex(&crate::remote::crypto::random::<8>());
        let mut request = card.clone();
        request["versao"] = Value::from(1);
        request["chave"] = Value::from(key.clone());
        request["codigo"] = Value::from(code);
        match super::state::private_write(&dir.join(format!("{key}.pedido.json")), request.to_string().as_bytes()) {
            Ok(()) => self.shown = Some(key),
            Err(e) => println!("o cartão do app não pôde ser publicado ({e:#}); só o terminal responde"),
        }
    }
    /// Tira o cartão do app: o pedido e a resposta somem da pasta.
    pub fn close(&mut self) {
        if let (Some(dir), Some(key)) = (&self.app, self.shown.take()) {
            let _ = std::fs::remove_file(dir.join(format!("{key}.pedido.json")));
            let _ = std::fs::remove_file(dir.join(format!("{key}.resposta.json")));
            let _ = std::fs::remove_file(dir.join(format!("{key}.visto.json")));
        }
    }
    /// O app grava `<chave>.visto.json` antes de abrir o cartão: no macOS, o cartão sem janela-mãe trava o app até a
    /// resposta e o `app.json` para de ser regravado, mas o cartão continua na tela até o prazo.
    fn app_showing(&self) -> bool {
        let (Some(dir), Some(key)) = (&self.app, &self.shown) else { return false };
        std::fs::symlink_metadata(dir.join(format!("{key}.visto.json"))).is_ok_and(|m| m.is_file())
    }
    fn app_open(&self) -> bool {
        self.app.as_ref().is_some_and(|dir| {
            std::fs::symlink_metadata(dir.join("app.json"))
                .and_then(|m| m.modified())
                .is_ok_and(|at| at.elapsed().unwrap_or(Duration::ZERO) < APP_FRESH)
        })
    }
    fn app_answer(&self, code: &str) -> Option<Decision> {
        let (dir, key) = (self.app.as_ref()?, self.shown.as_ref()?);
        let path = dir.join(format!("{key}.resposta.json"));
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MAX_ANSWER {
            return Some(Decision::Denied);
        }
        let answer: Value = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok())?;
        let approved = answer["chave"] == key.as_str() && answer["codigo"] == code && answer["decisao"] == "permitir";
        Some(if approved { Decision::Approved } else { Decision::Denied })
    }
    /// Espera uma resposta por no máximo `slice`. `None`: ainda sem resposta e o prazo não acabou.
    pub async fn next(&mut self, code: &str, deadline: tokio::time::Instant, slice: Duration) -> Option<Decision> {
        let end = (tokio::time::Instant::now() + slice).min(deadline);
        loop {
            if let Some(decision) = self.app_answer(code) {
                return Some(decision);
            }
            if self.terminal.is_none() && !self.app_open() && !self.app_showing() {
                return Some(Decision::Unavailable);
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return Some(Decision::Expired);
            }
            if now >= end {
                return None;
            }
            let tick = (end - now).min(TICK);
            if let Some(rx) = &mut self.terminal {
                match tokio::time::timeout(tick, rx.recv()).await {
                    Ok(Some(line)) => {
                        return Some(if line.trim() == format!("RODAR {code}") {
                            Decision::Approved
                        } else {
                            Decision::Denied
                        });
                    }
                    Ok(None) => self.terminal = None,
                    Err(_) => {}
                }
            } else {
                tokio::time::sleep(tick).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use serde_json::json;

    pub(super) fn tmp(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().canonicalize().unwrap_or_else(|_| std::env::temp_dir());
        let dir = base.join(format!("mexerica-programas-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[cfg(unix)]
    fn program(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.canonicalize().unwrap()
    }
    #[cfg(unix)]
    fn grant_for(path: &Path, name: &str) -> ProgramGrant {
        let b = inspect(path).unwrap();
        ProgramGrant { name: name.into(), path: b.path.to_string_lossy().into_owned(), sha256: b.sha256, at: 1 }
    }

    #[test]
    fn names_are_plain_and_bounded() {
        for ok in ["gh", "my-tool", "tool_2", "a.b"] {
            assert!(valid_name(ok), "{ok}");
        }
        let long = "a".repeat(65);
        for bad in ["", ".hidden", "a/b", "a\\b", "a b", "x;y", "ç", long.as_str()] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert_eq!(default_name(Path::new("/usr/bin/gh")).as_deref(), Some("gh"));
        assert_eq!(default_name(Path::new("/x/Tool.EXE")).as_deref(), Some("Tool"));
    }

    #[test]
    fn windows_runs_only_real_exe_files_never_bat_or_cmd() {
        for path in ["C:/x/run.bat", "C:/x/RUN.CMD", "C:/x/run.Bat"] {
            assert_eq!(windows_direct(Path::new(path), b"MZ").unwrap_err().code, "program_unsupported", "{path}");
        }
        for path in ["C:/x/run.ps1", "C:/x/run.vbs", "C:/x/run.com", "C:/x/run"] {
            assert_eq!(windows_direct(Path::new(path), b"MZ").unwrap_err().code, "program_unsupported", "{path}");
        }
        assert_eq!(windows_direct(Path::new("C:/x/fake.exe"), b"@e").unwrap_err().code, "program_unsupported");
        assert!(windows_direct(Path::new("C:/x/tool.exe"), b"MZ\x90").is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_batch_file_cannot_be_inspected_as_a_program() {
        let dir = tmp("bat");
        for name in ["run.bat", "run.cmd", "run.ps1"] {
            let path = dir.join(name);
            std::fs::write(&path, "@echo off\r\necho oi\r\n").unwrap();
            assert_eq!(inspect(&path).unwrap_err().code, "program_unsupported", "{name}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_program_the_owner_did_not_allow_is_refused() {
        let dir = tmp("naolib");
        let path = program(&dir, "tool", "#!/bin/sh\necho oi\n");
        let granted = vec![grant_for(&path, "tool")];
        let refused = plan(&json!({"program":"other","args":[]}), &granted, Some(&dir), None).unwrap_err();
        assert_eq!(refused.code, "program_not_allowed");
        assert_eq!(plan(&json!({"program":"tool"}), &[], Some(&dir), None).unwrap_err().code, "program_not_allowed");
        assert!(plan(&json!({"program":"tool","args":["x"]}), &granted, Some(&dir), None).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_binary_with_a_different_hash_loses_the_permission() {
        let dir = tmp("hash");
        let path = program(&dir, "tool", "#!/bin/sh\necho oi\n");
        let granted = vec![grant_for(&path, "tool")];
        let mut run = plan(&json!({"program":"tool"}), &granted, Some(&dir), None).unwrap();
        assert!(ready(&mut run).is_ok());
        std::fs::write(&path, "#!/bin/sh\necho trocado\n").unwrap();
        assert_eq!(ready(&mut run).unwrap_err().code, "program_changed");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(ready(&mut run).unwrap_err().code, "program_missing");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn only_program_args_and_cwd_are_accepted_and_cwd_must_exist() {
        let dir = tmp("campos");
        let path = program(&dir, "tool", "#!/bin/sh\n");
        let granted = vec![grant_for(&path, "tool")];
        for extra in [json!({"secretEnv":{"A":"b"}}), json!({"template":"x"}), json!({"shell":"login"})] {
            let mut spec = json!({"program":"tool"});
            spec.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            assert_eq!(plan(&spec, &granted, Some(&dir), None).unwrap_err().code, "unsupported_job", "{extra}");
        }
        let code = |spec: Value| plan(&spec, &granted, Some(&dir), None).unwrap_err().code;
        assert_eq!(code(json!({"program":"tool","cwd":"relativa"})), "cwd_invalid");
        let mut missing =
            plan(&json!({"program":"tool","cwd":dir.join("nao-existe")}), &granted, Some(&dir), None).unwrap();
        assert_eq!(ready(&mut missing).unwrap_err().code, "cwd_invalid");
        assert_eq!(code(json!({"program":"tool","args":["a\u{0}b"]})), "bad_arguments");
        assert_eq!(code(json!({"program":"tool","args":"texto"})), "bad_arguments");
        let run = plan(&json!({"program":"tool","cwd":dir}), &granted, None, Some(500_000)).unwrap();
        assert_eq!((run.cwd, run.timeout), (dir.clone(), MAX_TIMEOUT));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_file_without_execute_permission_is_not_a_program() {
        let dir = tmp("semx");
        let path = dir.join("dados");
        std::fs::write(&path, "x").unwrap();
        assert_eq!(inspect(&path).unwrap_err().code, "program_unsupported");
        assert_eq!(inspect(Path::new("relativo")).unwrap_err().code, "program_path_invalid");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_card_shows_path_args_and_folder_and_escapes_terminal_controls() {
        let run = Run {
            grant: ProgramGrant { name: "tool".into(), path: "/opt/tool".into(), sha256: "0".repeat(64), at: 1 },
            args: vec!["a; rm -rf ~".into(), "\u{1b}[2J\rRODAR XXXX".into(), "\u{202e}txt".into()],
            cwd: PathBuf::from("/home/usuario"),
            timeout: Duration::from_secs(30),
        };
        let text = card(&run, &json!({"botName":"Bot\u{1b}[31m","reason":"listar"}), "AC34", 90);
        assert!(text.contains("Programa: /opt/tool") && text.contains("Pasta de trabalho: /home/usuario"));
        assert!(text.contains("[1] «a; rm -rf ~»"));
        assert!(!text.contains('\u{1b}') && !text.contains('\r') && !text.contains('\u{202e}'));
        assert!(text.contains("\\u{1b}[2J\\u{d}RODAR XXXX") && text.contains("RODAR AC34"));
    }

    #[test]
    fn nothing_is_read_from_disk_before_approval() {
        let gone = std::env::temp_dir().join("mexerica-programas-nao-existe");
        let grant = ProgramGrant {
            name: "tool".into(),
            path: gone.join("tool").to_string_lossy().into(),
            sha256: "0".repeat(64),
            at: 1,
        };
        let spec = json!({"program":"tool","cwd":gone.join("pasta")});
        let mut run = plan(&spec, std::slice::from_ref(&grant), None, None).unwrap();
        assert_eq!(run.cwd, gone.join("pasta"));
        assert_eq!(ready(&mut run).unwrap_err().code, "cwd_invalid");
        let other = json!({"program":"other","cwd":r"\\servidor\pasta"});
        assert_eq!(plan(&other, &[grant], None, None).unwrap_err().code, "program_not_allowed");
    }

    #[test]
    fn remote_device_relative_and_parent_paths_are_refused_as_text() {
        for bad in [
            r"\\servidor\pasta",
            "//servidor/pasta",
            r"\\?\C:\Users",
            r"\\?\UNC\servidor\pasta",
            r"\\.\PhysicalDrive0",
            "//?/C:/x",
            "relativa",
            "",
            "/tmp/../etc",
            r"C:\tmp\..\Windows",
        ] {
            assert!(local_dir(bad).is_err(), "{bad:?}");
        }
        let good = if cfg!(windows) { r"C:\Users" } else { "/home/usuario" };
        assert_eq!(local_dir(good).unwrap(), PathBuf::from(good));
        #[cfg(windows)]
        assert!(local_dir(r"C:relativa").is_err() && local_dir(r"\Users").is_err());
    }

    #[test]
    fn the_terminal_confirms_only_without_a_graphical_session() {
        assert!(terminal_allowed("linux", false));
        assert!(!terminal_allowed("linux", true));
        assert!(!terminal_allowed("macos", false));
        assert!(!terminal_allowed("windows", false));
    }

    #[tokio::test]
    async fn the_app_card_approves_only_its_own_request() {
        let dir = tmp("app");
        let deadline = || tokio::time::Instant::now() + Duration::from_millis(400);
        let slice = Duration::from_secs(5);
        let mut prompt = Prompt { terminal: None, app: Some(dir.clone()), shown: None };
        prompt.show("AC34", &json!({"programa": "tool"}));
        assert_eq!(
            prompt.next("AC34", deadline(), slice).await,
            Some(Decision::Unavailable),
            "app fechado e sem terminal"
        );

        let key = prompt.shown.clone().unwrap();
        let seen = dir.join(format!("{key}.visto.json"));
        std::fs::write(&seen, "{}").unwrap();
        assert_eq!(
            prompt.next("AC34", deadline(), slice).await,
            Some(Decision::Expired),
            "cartão na tela com o app travado espera o prazo"
        );
        std::fs::write(dir.join("app.json"), "{}").unwrap();
        let request: Value =
            serde_json::from_slice(&std::fs::read(dir.join(format!("{key}.pedido.json"))).unwrap()).unwrap();
        assert_eq!(
            (request["versao"].as_i64(), request["codigo"].as_str(), request["programa"].as_str()),
            (Some(1), Some("AC34"), Some("tool"))
        );
        assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Expired), "app aberto, sem resposta");

        let answer = dir.join(format!("{key}.resposta.json"));
        for wrong in [
            json!({"chave": key, "codigo": "AC34", "decisao": "negar"}),
            json!({"chave": key, "codigo": "ZZZZ", "decisao": "permitir"}),
            json!({"chave": "0000000000000000", "codigo": "AC34", "decisao": "permitir"}),
            json!({"chave": key, "codigo": "AC34"}),
        ] {
            std::fs::write(&answer, wrong.to_string()).unwrap();
            assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Denied), "{wrong}");
        }
        std::fs::write(&answer, "x".repeat(5000)).unwrap();
        assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Denied), "grande demais");
        std::fs::write(&answer, json!({"chave": key, "codigo": "AC34", "decisao": "permitir"}).to_string()).unwrap();
        assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Approved));

        prompt.close();
        assert!(!dir.join(format!("{key}.pedido.json")).exists() && !answer.exists() && !seen.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn without_an_explicit_approval_nothing_is_approved() {
        let deadline = || tokio::time::Instant::now() + Duration::from_millis(300);
        let slice = Duration::from_secs(5);
        assert_eq!(Prompt::none().next("AC34", deadline(), slice).await, Some(Decision::Unavailable));

        let (tx, mut prompt) = Prompt::channel();
        assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Expired));

        tx.send("RODAR AC34".into()).unwrap();
        prompt.drain();
        assert_eq!(
            prompt.next("AC34", deadline(), slice).await,
            Some(Decision::Expired),
            "digitado antes do cartão não vale"
        );

        for wrong in ["", "s", "sim", "RODAR", "RODAR ZZZZ", "rodar ac34"] {
            tx.send(wrong.into()).unwrap();
            assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Denied), "{wrong:?}");
        }
        tx.send("  RODAR AC34 ".into()).unwrap();
        assert_eq!(prompt.next("AC34", deadline(), slice).await, Some(Decision::Approved));

        let long = tokio::time::Instant::now() + Duration::from_secs(60);
        assert_eq!(prompt.next("AC34", long, Duration::from_millis(50)).await, None, "ainda esperando");
        drop(tx);
        assert_eq!(prompt.next("AC34", long, slice).await, Some(Decision::Unavailable), "terminal fechado nega");
    }

    #[test]
    fn approval_codes_vary_and_use_unambiguous_characters() {
        let codes: std::collections::HashSet<String> = (0..50).map(|_| approval_code()).collect();
        assert!(codes.len() > 40);
        assert!(codes.iter().all(|c| c.len() == 4 && c.bytes().all(|b| CODE_DIGITS.contains(&b))));
    }

    #[test]
    fn which_finds_only_files_in_absolute_path_entries() {
        let dir = tmp("which");
        let name = if cfg!(windows) { "tool.exe" } else { "tool" };
        std::fs::write(dir.join(name), "x").unwrap();
        let path = std::env::join_paths([PathBuf::from("relativa"), dir.clone()]).unwrap();
        assert_eq!(which("tool", Some(path.clone())), Some(dir.join(name)));
        assert_eq!(which("outro", Some(path)), None);
        assert_eq!(which("tool", None), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
