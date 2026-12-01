//! Execução direta, sem shell: o binário liberado recebe cada argumento como está, num ambiente enxuto, com prazo e
//! saída limitada. No prazo, o grupo de processos (no Unix) ou o job object (no Windows) é encerrado.
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt as _};

pub const STDOUT_CAP: usize = 16 * 1024;
pub const STDERR_CAP: usize = crate::computers::MAX_STDIO - STDOUT_CAP;
const DRAIN_GRACE: Duration = Duration::from_secs(2);

#[cfg(unix)]
const KEEP: &[&str] = &["PATH", "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "LC_MESSAGES", "TMPDIR", "TZ"];
#[cfg(windows)]
const KEEP: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SystemDrive",
    "windir",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "USERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "CommonProgramFiles",
];

/// Só variáveis de sistema e de idioma passam: nada do ambiente de quem iniciou o executor (tokens, chaves, Hub).
pub fn lean_env(lookup: impl Fn(&str) -> Option<OsString>) -> Vec<(String, OsString)> {
    KEEP.iter().filter_map(|k| lookup(k).map(|v| ((*k).to_owned(), v))).collect()
}

#[derive(Debug, Default)]
pub struct Output {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

/// O programa já pode ter rodado quando a falha vem depois de criado: quem chama não pode dizer que ele não iniciou.
#[derive(Debug)]
pub enum Failed {
    NotStarted(std::io::Error),
    AfterStart(std::io::Error),
}

pub async fn run(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env: &[(String, OsString)],
    timeout: Duration,
) -> Result<Output, Failed> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().map_err(Failed::NotStarted)?;
    let tree = Tree::adopt(&child).map_err(Failed::AfterStart)?;
    let out = tokio::spawn(capped(child.stdout.take(), STDOUT_CAP));
    let err = tokio::spawn(capped(child.stderr.take(), STDERR_CAP));
    let (exit_code, timed_out) = if let Ok(status) = tokio::time::timeout(timeout, child.wait()).await {
        (status.map_err(Failed::AfterStart)?.code(), false)
    } else {
        tree.kill();
        let _ = child.wait().await;
        (None, true)
    };
    tree.kill();
    let (stdout, stdout_truncated) = drained(out).await;
    let (stderr, stderr_truncated) = drained(err).await;
    Ok(Output { exit_code, timed_out, stdout, stderr, stdout_truncated, stderr_truncated })
}

async fn drained(task: tokio::task::JoinHandle<(String, bool)>) -> (String, bool) {
    let abort = task.abort_handle();
    if let Ok(Ok(done)) = tokio::time::timeout(DRAIN_GRACE, task).await {
        done
    } else {
        abort.abort();
        (String::new(), true)
    }
}

/// Guarda até `cap` bytes de texto e continua lendo (descartando) para o programa nunca travar com o pipe cheio.
async fn capped(pipe: Option<impl AsyncRead + Unpin>, cap: usize) -> (String, bool) {
    let Some(mut pipe) = pipe else { return (String::new(), false) };
    let mut kept = Vec::new();
    let mut extra = false;
    let mut buf = [0u8; 8192];
    loop {
        match pipe.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let room = (cap + 4).saturating_sub(kept.len());
                kept.extend_from_slice(&buf[..n.min(room)]);
                extra |= n > room;
            }
        }
    }
    let text = String::from_utf8_lossy(&kept);
    let mut end = text.len().min(cap);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), extra || text.len() > cap)
}

#[cfg(unix)]
struct Tree(Option<i32>);
#[cfg(unix)]
impl Tree {
    #[allow(clippy::unnecessary_wraps)]
    fn adopt(child: &tokio::process::Child) -> std::io::Result<Self> {
        Ok(Self(child.id().and_then(|p| i32::try_from(p).ok())))
    }
    fn kill(&self) {
        if let Some(pgid) = self.0 {
            // SAFETY: kill(2) com pid negativo só envia o sinal ao grupo criado para este programa (process_group(0)).
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
        }
    }
}

#[cfg(windows)]
struct Tree(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)]
unsafe impl Send for Tree {}
#[cfg(windows)]
impl Tree {
    /// Job object com KILL_ON_JOB_CLOSE: os filhos que o programa criar entram no mesmo job e morrem com ele.
    fn adopt(child: &tokio::process::Child) -> std::io::Result<Self> {
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        let Some(process) = child.raw_handle() else { return Err(std::io::Error::other("processo sem handle")) };
        // SAFETY: chamadas Win32 com ponteiros válidos durante a chamada; o handle do job é fechado em Drop.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let tree = Self(job);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = u32::try_from(size_of_val(&info)).unwrap_or(u32::MAX);
            if SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::from_ref(&info).cast(), size)
                == 0
                || AssignProcessToJobObject(job, process.cast()) == 0
            {
                let e = std::io::Error::last_os_error();
                tree.kill();
                return Err(e);
            }
            Ok(tree)
        }
    }
    fn kill(&self) {
        // SAFETY: o handle do job é deste objeto e continua aberto até o Drop.
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0, 1);
        }
    }
}
#[cfg(windows)]
impl Drop for Tree {
    fn drop(&mut self) {
        // SAFETY: fecha o handle criado em adopt; com KILL_ON_JOB_CLOSE, o que ainda roda no job morre.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;

    fn script(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("prog");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    fn env() -> Vec<(String, OsString)> {
        lean_env(|k| std::env::var_os(k))
    }

    #[test]
    fn the_environment_keeps_only_system_variables() {
        let kept = lean_env(|k| match k {
            "PATH" => Some("/usr/bin".into()),
            "MEXERICA_TOKEN" | "AWS_SECRET_ACCESS_KEY" => Some("segredo".into()),
            _ => None,
        });
        assert_eq!(kept, vec![("PATH".to_owned(), OsString::from("/usr/bin"))]);
    }

    #[tokio::test]
    async fn shell_metacharacters_reach_the_program_literally() {
        let dir = super::super::tests::tmp("meta");
        let prog = script(&dir, "for a in \"$@\"; do printf '%s\\n' \"$a\"; done");
        let args: Vec<String> =
            ["a; touch PWNED", "$(touch PWNED2)", "`touch PWNED3`", "*", "| cat", "&& x", "$HOME", "'q\""]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
        let out = run(&prog, &args, &dir, &env(), Duration::from_secs(10)).await.unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert_eq!(out.stdout, args.iter().fold(String::new(), |s, a| s + a + "\n"));
        for f in ["PWNED", "PWNED2", "PWNED3"] {
            assert!(!dir.join(f).exists(), "{f}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn exit_code_stderr_cwd_and_lean_environment_come_back() {
        let dir = super::super::tests::tmp("saida");
        let prog = script(&dir, "pwd; env; echo erro >&2; exit 7");
        let mut env = env();
        env.retain(|(k, _)| k == "PATH");
        let out = run(&prog, &[], &dir, &env, Duration::from_secs(10)).await.unwrap();
        assert_eq!(out.exit_code, Some(7));
        assert!(!out.timed_out);
        assert!(out.stdout.starts_with(&format!("{}\n", dir.display())), "{}", out.stdout);
        assert!(!out.stdout.contains("CARGO") && !out.stdout.contains("HOME="), "{}", out.stdout);
        assert_eq!(out.stderr, "erro\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn output_is_truncated_without_blocking_the_program() {
        let dir = super::super::tests::tmp("trunc");
        let prog = script(
            &dir,
            "head -c 300000 /dev/zero | tr '\\000' a; head -c 50000 /dev/zero | tr '\\000' b >&2; echo fim",
        );
        let out = run(&prog, &[], &dir, &env(), Duration::from_secs(20)).await.unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert!(out.stdout_truncated && out.stderr_truncated);
        assert_eq!((out.stdout.len(), out.stderr.len()), (STDOUT_CAP, STDERR_CAP));
        assert!(out.stdout.len() + out.stderr.len() <= crate::computers::MAX_STDIO);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_truncated_multibyte_character_never_passes_the_cap() {
        let dir = super::super::tests::tmp("utf8");
        let prog = script(&dir, "i=0; while [ $i -lt 9000 ]; do printf 'ção'; i=$((i+1)); done");
        let out = run(&prog, &[], &dir, &env(), Duration::from_secs(20)).await.unwrap();
        assert!(out.stdout_truncated && out.stdout.len() <= STDOUT_CAP && out.stdout.starts_with("ção"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn alive(pid: i32) -> bool {
        // SAFETY: sinal 0 só consulta se o processo existe.
        if unsafe { libc::kill(pid, 0) } != 0 {
            return false;
        }
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map_or(true, |s| s.rsplit(')').next().is_none_or(|rest| !rest.trim_start().starts_with('Z')))
    }

    #[tokio::test]
    async fn the_timeout_kills_the_whole_process_tree() {
        let dir = super::super::tests::tmp("prazo");
        let prog = script(&dir, "sleep 60 & echo $! > neto.pid; sleep 60 & wait");
        let started = std::time::Instant::now();
        let out = run(&prog, &[], &dir, &env(), Duration::from_millis(700)).await.unwrap();
        assert!(out.timed_out && out.exit_code.is_none());
        assert!(started.elapsed() < Duration::from_secs(10));
        let pid: i32 = std::fs::read_to_string(dir.join("neto.pid")).unwrap().trim().parse().unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while alive(pid) && std::time::Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!alive(pid), "o processo neto {pid} continuou vivo");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
