//! Comandos locais do dono: liberar e retirar programas neste computador. Só o dono, no terminal, libera.
use super::super::auth_state_unchanged;
use super::super::state::{Home, ProgramGrant};
use super::{default_name, inspect, valid_name, which};
use anyhow::{Result, anyhow, ensure};
use std::io::BufRead as _;
use std::path::{Path, PathBuf};

/// Shells e interpretadores de comando ficam de fora: liberar um deles seria ligar um shell com outro nome.
const SHELLS: &[&str] =
    &["sh", "bash", "zsh", "fish", "dash", "ksh", "csh", "tcsh", "nu", "cmd", "powershell", "pwsh", "wsl"];

pub fn is_shell(path: &Path) -> bool {
    default_name(path).is_some_and(|n| SHELLS.contains(&n.to_ascii_lowercase().as_str()))
}

pub fn allow(home: &Home, program: &str, name: Option<&str>) -> Result<()> {
    let candidate = if Path::new(program).is_absolute() {
        PathBuf::from(program)
    } else {
        ensure!(valid_name(program), "informe o caminho absoluto do programa ou só o nome dele");
        which(program, std::env::var_os("PATH"))
            .ok_or_else(|| anyhow!("não achei {program} no PATH; informe o caminho absoluto"))?
    };
    let binary = inspect(&candidate).map_err(|r| anyhow!(r.message))?;
    ensure!(!is_shell(&binary.path), "shells não podem ser liberados: o bot não ganha um terminal por aqui");
    let name = match name {
        Some(n) => {
            ensure!(valid_name(n), "nome inválido: use letras, números, ponto, hífen e sublinhado (até 64)");
            n.to_owned()
        }
        None => default_name(&binary.path).ok_or_else(|| anyhow!("escolha um nome com --name"))?,
    };
    let (initial_link, initial_auth_epoch) = {
        let _lock = home.lock()?;
        (home.link().ok(), home.auth_epoch()?)
    };
    println!(
        "Você está liberando o bot a PEDIR para rodar este programa neste computador:\n  nome: {name}\n  programa: {}\n  SHA-256: {}\nCada execução ainda mostra aqui um cartão com os argumentos e a pasta, e só roda se você digitar o código dele. Se o arquivo mudar (atualização, troca), a liberação deixa de valer até você liberar de novo.",
        binary.path.display(),
        binary.sha256
    );
    #[cfg(not(debug_assertions))]
    ensure!(
        std::io::IsTerminal::is_terminal(&std::io::stdin()),
        "a liberação precisa ser confirmada por você, digitando no terminal; entrada redirecionada não vale"
    );
    println!("Para confirmar, digite LIBERAR e Enter (qualquer outra coisa cancela):");
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    ensure!(line.trim() == "LIBERAR", "cancelado; nada foi liberado");
    let _lock = home.lock()?;
    auth_state_unchanged(
        home,
        initial_link.as_ref(),
        &initial_auth_epoch,
        "o vínculo ou as liberações mudaram enquanto você confirmava; nada foi liberado",
    )?;
    ensure!(
        inspect(&binary.path).ok().as_ref() == Some(&binary),
        "o programa mudou enquanto você confirmava; nada foi liberado"
    );
    let mut auth = home.authorized()?;
    home.bump_auth_epoch()?;
    auth.programs.retain(|g| g.name != name);
    auth.programs.push(ProgramGrant {
        name: name.clone(),
        path: binary.path.to_string_lossy().into_owned(),
        sha256: binary.sha256,
        at: crate::store::now_ms(),
    });
    home.save_authorized(&auth)?;
    println!("Liberado: {name}. Para retirar: disallow-program --name {name}.");
    Ok(())
}

pub fn disallow(home: &Home, name: &str) -> Result<()> {
    let _lock = home.lock()?;
    let mut auth = home.authorized()?;
    let before = auth.programs.len();
    auth.programs.retain(|g| g.name != name);
    ensure!(auth.programs.len() != before, "{name} não estava liberado");
    home.bump_auth_epoch()?;
    home.save_authorized(&auth)?;
    println!("Liberação de {name} removida. Pedidos para ele serão recusados.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shells_are_never_accepted_as_programs() {
        for shell in
            ["/bin/sh", "/bin/bash", "/usr/bin/zsh", "C:/Windows/System32/cmd.exe", "/x/pwsh", "/x/PowerShell.exe"]
        {
            assert!(is_shell(Path::new(shell)), "{shell}");
        }
        for tool in ["/usr/bin/gh", "/usr/local/bin/rg", "C:/x/tool.exe"] {
            assert!(!is_shell(Path::new(tool)), "{tool}");
        }
    }
}
