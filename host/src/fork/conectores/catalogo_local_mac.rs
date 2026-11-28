use anyhow::{Context, Result, ensure};
use std::{
    io::{self, Read, Write},
    mem::MaybeUninit,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    ptr,
    time::Duration,
};

pub(crate) const MODO: &str = "__mcp-catalog-watch";

pub(crate) struct Vigia {
    grupo: i32,
    pai: i32,
    filho: Child,
}

impl Vigia {
    #[cfg_attr(test, allow(dead_code, reason = "usado pelo binário do Hub e o teste de integração"))]
    pub(crate) fn iniciar(hub: &Path) -> Result<Self> {
        Self::lancar(hub, &[MODO, &std::process::id().to_string()])
    }

    #[cfg(test)]
    pub(crate) fn iniciar_teste() -> Result<Self> {
        let test = concat!(module_path!(), "::vigia_fixture");
        let (_, test) = test.split_once("::").context("Nome de teste inválido")?;
        Self::lancar(&std::env::current_exe()?, &["--ignored", "--exact", test])
    }

    fn lancar(hub: &Path, args: &[&str]) -> Result<Self> {
        let pai = i32::try_from(std::process::id()).context("PID do Hub inválido")?;
        let (mut pronto, sinal) = UnixStream::pair()?;
        pronto.set_read_timeout(Some(Duration::from_secs(2)))?;
        let sinal: OwnedFd = sinal.into();
        let filho = Command::new(hub)
            .args(args)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(sinal))
            .process_group(0)
            .spawn()
            .context("Vigia do MCP do catálogo indisponível")?;
        let grupo = i32::try_from(filho.id()).context("Vigia do MCP sem PID válido")?;
        let vigia = Self { grupo, pai, filho };
        let mut byte = [0];
        pronto.read_exact(&mut byte).context("Vigia não confirmou a proteção do MCP")?;
        ensure!(byte == *b"1", "Sinal do vigia MCP inválido");
        Ok(vigia)
    }

    pub(crate) fn juntar(&self, command: &mut Command) {
        let pai = self.pai;
        command.process_group(self.grupo);
        // SAFETY: a checagem usa só getppid; o grupo já foi atribuído antes do pre_exec.
        unsafe { command.pre_exec(move || conferir_pai(pai)) };
    }
}

#[cfg(test)]
#[test]
#[ignore = "executado como vigia em subprocesso"]
fn vigia_fixture() -> Result<()> {
    // SAFETY: consulta de PID sem mutar o estado do processo.
    vigiar(unsafe { libc::getppid() })
}

impl Drop for Vigia {
    fn drop(&mut self) {
        // SAFETY: este filho criou o grupo e ainda não foi recolhido.
        unsafe { libc::killpg(self.grupo, libc::SIGKILL) };
        let _ = self.filho.wait();
    }
}

fn conferir_pai(pai: i32) -> io::Result<()> {
    // SAFETY: consulta de PID; o argumento não basta para assumir autoridade sobre outro processo.
    if pai <= 1 || unsafe { libc::getppid() } != pai { Err(io::Error::from_raw_os_error(libc::ECHILD)) } else { Ok(()) }
}

fn esperar_pai(pai: i32) -> io::Result<()> {
    conferir_pai(pai)?;
    // SAFETY: kqueue retorna um descritor novo.
    let fd = unsafe { libc::kqueue() };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd é novo e ainda sem dono.
    let fila = unsafe { OwnedFd::from_raw_fd(fd) };
    let evento = libc::kevent {
        ident: pai as _,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: ptr::null_mut(),
    };
    // SAFETY: registra um evento inicializado, sem buffer de eventos de saída.
    if unsafe { libc::kevent(fila.as_raw_fd(), &evento, 1, ptr::null_mut(), 0, ptr::null()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    conferir_pai(pai)?;
    std::io::stderr().write_all(b"1")?;
    std::io::stderr().flush()?;
    let mut saida = MaybeUninit::<libc::kevent>::uninit();
    loop {
        // SAFETY: espera um evento em buffer válido, sem ler a saída.
        if unsafe { libc::kevent(fila.as_raw_fd(), ptr::null(), 0, saida.as_mut_ptr(), 1, ptr::null()) } >= 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

pub(crate) fn vigiar(pai: i32) -> Result<()> {
    // SAFETY: consultas de PID sem mutar o estado do processo.
    let (pid, grupo) = unsafe { (libc::getpid(), libc::getpgrp()) };
    ensure!(pid > 1 && pid == grupo, "Vigia MCP fora do próprio grupo");
    let _ = esperar_pai(pai);
    // SAFETY: só o grupo criado para este próprio vigia é sinalizado, nunca um PID fornecido.
    unsafe { libc::killpg(grupo, libc::SIGKILL) };
    Err(std::io::Error::last_os_error().into())
}
