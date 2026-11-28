use anyhow::{Context, Result, ensure};
use std::{
    io::{self, Read, Write},
    mem::MaybeUninit,
    net::Shutdown,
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
pub(crate) const ANCORA: &str = "__mcp-catalog-anchor";

pub(crate) struct Vigia {
    grupo: i32,
    pai: i32,
    filho: Child,
    controle: UnixStream,
}

impl Vigia {
    #[cfg_attr(test, allow(dead_code, reason = "usado pelo binário do Hub e o teste de integração"))]
    pub(crate) fn iniciar(hub: &Path) -> Result<Self> {
        Self::lancar(hub, &[MODO, &std::process::id().to_string()])
    }

    #[cfg(test)]
    pub(crate) fn iniciar_teste() -> Result<Self> {
        Self::lancar(&std::env::current_exe()?, &args_fixture(concat!(module_path!(), "::vigia_fixture"))?)
    }

    fn lancar(hub: &Path, args: &[&str]) -> Result<Self> {
        let pai = i32::try_from(std::process::id()).context("PID do Hub inválido")?;
        let (controle, sinal) = UnixStream::pair()?;
        controle.set_read_timeout(Some(Duration::from_secs(2)))?;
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
        let mut vigia = Self { grupo: 0, pai, filho, controle };
        let mut byte = [0];
        let mut grupo = [0; size_of::<i32>()];
        vigia.controle.read_exact(&mut byte).context("Vigia não confirmou a proteção do MCP")?;
        ensure!(byte == *b"1", "Sinal do vigia MCP inválido");
        vigia.controle.read_exact(&mut grupo).context("Grupo do MCP ausente")?;
        vigia.grupo = i32::from_ne_bytes(grupo);
        ensure!(vigia.grupo > 1, "Grupo do MCP inválido");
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
fn args_fixture(nome: &str) -> Result<[&str; 3]> {
    let (_, nome) = nome.split_once("::").context("Nome de teste inválido")?;
    Ok(["--ignored", "--exact", nome])
}

#[cfg(test)]
#[test]
#[ignore = "executado como vigia em subprocesso"]
fn vigia_fixture() -> Result<()> {
    // SAFETY: consulta de PID sem mutar o estado do processo.
    vigiar_com(
        unsafe { libc::getppid() },
        &std::env::current_exe()?,
        &args_fixture(concat!(module_path!(), "::ancora_fixture"))?,
    )
}

#[cfg(test)]
#[test]
#[ignore = "executado como âncora em subprocesso"]
fn ancora_fixture() -> Result<()> {
    ancorar()
}

impl Drop for Vigia {
    fn drop(&mut self) {
        let _ = self.controle.shutdown(Shutdown::Write);
        let _ = self.filho.wait();
    }
}

fn conferir_pai(pai: i32) -> io::Result<()> {
    // SAFETY: consulta de PID; o argumento não basta para assumir autoridade sobre outro processo.
    if pai <= 1 || unsafe { libc::getppid() } != pai { Err(io::Error::from_raw_os_error(libc::ECHILD)) } else { Ok(()) }
}

fn esperar_encerramento(pai: i32, grupo: i32) -> io::Result<()> {
    conferir_pai(pai)?;
    // SAFETY: kqueue retorna um descritor novo.
    let fd = unsafe { libc::kqueue() };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd é novo e ainda sem dono.
    let fila = unsafe { OwnedFd::from_raw_fd(fd) };
    let eventos = [
        libc::kevent {
            ident: pai as _,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: ptr::null_mut(),
        },
        libc::kevent {
            ident: libc::STDERR_FILENO as _,
            filter: libc::EVFILT_READ,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: 0,
            data: 0,
            udata: ptr::null_mut(),
        },
    ];
    // SAFETY: registra os dois eventos inicializados, sem buffer de saída.
    if unsafe { libc::kevent(fila.as_raw_fd(), eventos.as_ptr(), 2, ptr::null_mut(), 0, ptr::null()) } < 0 {
        return Err(io::Error::last_os_error());
    }
    conferir_pai(pai)?;
    let mut sinal = io::stderr().lock();
    sinal.write_all(b"1")?;
    sinal.write_all(&grupo.to_ne_bytes())?;
    sinal.flush()?;
    drop(sinal);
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
    vigiar_com(pai, &std::env::current_exe()?, &[ANCORA])
}

pub(crate) fn ancorar() -> Result<()> {
    io::copy(&mut io::stdin().lock(), &mut io::sink())?;
    Ok(())
}

fn vigiar_com(pai: i32, executavel: &Path, args: &[&str]) -> Result<()> {
    // SAFETY: consultas de PID sem mutar o estado do processo.
    let (pid, grupo) = unsafe { (libc::getpid(), libc::getpgrp()) };
    ensure!(pid > 1 && pid == grupo, "Vigia MCP fora do próprio grupo");
    conferir_pai(pai)?;
    let mut ancora = Command::new(executavel)
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .context("Âncora do grupo MCP indisponível")?;
    let grupo = i32::try_from(ancora.id()).context("Grupo da âncora inválido")?;
    let espera = esperar_encerramento(pai, grupo);
    let limpeza = loop {
        // SAFETY: somente o grupo do próprio filho, cujo PID não é recolhido entre as passagens.
        if unsafe { libc::killpg(grupo, libc::SIGKILL) } == 0 {
            // Darwin sinaliza uma lista instantânea; um filho criado durante a passagem pode ficar vivo.
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        let erro = io::Error::last_os_error();
        break if erro.raw_os_error() == Some(libc::ESRCH) { Ok(()) } else { Err(erro) };
    };
    let recolhido = ancora.wait();
    espera.and(limpeza).and(recolhido)?;
    Ok(())
}
