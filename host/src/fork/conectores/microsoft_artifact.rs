use anyhow::{Context, Result, anyhow, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

const PIN: &str = include_str!("../../../../packaging/softeria/pin.json");
const MAX_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pin {
    version: String,
    bundle_sha256: String,
    node_version: String,
    node_binaries: BTreeMap<String, String>,
}

pub(super) async fn preparar(raiz: PathBuf) -> Result<(tempfile::TempDir, tokio::process::Command)> {
    tokio::task::spawn_blocking(move || preparar_em(&raiz)).await?
}

pub(crate) async fn verificar_instalacao() -> Result<()> {
    verificar_instalacao_em(raiz_instalada()?).await
}

pub(crate) async fn verificar_instalacao_em(raiz: PathBuf) -> Result<()> {
    tokio::task::spawn_blocking(move || verificar_em(&raiz)).await?
}

fn arquivos(raiz: &Path) -> Result<(PathBuf, PathBuf, Pin, String)> {
    let plataforma = match std::env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        _ => anyhow::bail!("Softeria indisponível nesta plataforma"),
    };
    let arquitetura = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => anyhow::bail!("Softeria indisponível nesta arquitetura"),
    };
    let alvo = format!("{plataforma}-{arquitetura}");
    let pin: Pin = serde_json::from_str(PIN).context("Fixação do Softeria inválida")?;
    let node = pin.node_binaries.get(&alvo).ok_or_else(|| anyhow!("Runtime do Softeria não fixado"))?.clone();
    let runtime = raiz.join(format!("node-v{}-{alvo}.gz", pin.node_version));
    let pacote = raiz.join(format!("softeria-{}.tar.gz", pin.version));
    Ok((runtime, pacote, pin, node))
}

pub(crate) fn instalado() -> Result<()> {
    let (runtime, pacote, _, _) = arquivos(&raiz_instalada()?)?;
    abrir(&runtime)?;
    abrir(&pacote)?;
    Ok(())
}

fn raiz_instalada() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.parent().context("Instalação MCP indisponível")?.join("mcp-artifacts"))
}

fn verificar_em(raiz: &Path) -> Result<()> {
    let (runtime, pacote, pin, node) = arquivos(raiz)?;
    verificar(flate2::read::GzDecoder::new(abrir(&runtime)?), &node, io::sink())
        .context("Integridade do runtime Node inválida")?;
    verificar(abrir(&pacote)?, &pin.bundle_sha256, io::sink()).context("Integridade do pacote Softeria inválida")
}

fn preparar_em(raiz: &Path) -> Result<(tempfile::TempDir, tokio::process::Command)> {
    let (runtime, pacote, pin, node) = arquivos(raiz)?;
    let dir = tempfile::Builder::new().permissions(std::fs::Permissions::from_mode(0o700)).tempdir_in("/tmp")?;
    let exe = dir.path().join("node");
    let copia = OpenOptions::new().write(true).create_new(true).mode(0o500).open(&exe)?;
    verificar(flate2::read::GzDecoder::new(abrir(&runtime)?), &node, copia)?;
    let mut zip = Vec::new();
    verificar(abrir(&pacote)?, &pin.bundle_sha256, &mut zip)?;
    let app = dir.path().join("app");
    std::fs::create_dir(&app)?;
    desempacotar(&zip, &app)?;
    let mut command = tokio::process::Command::new(exe);
    command
        .env_clear()
        .env("HOME", dir.path())
        .current_dir(dir.path())
        .arg("--no-global-search-paths")
        .arg(app.join("dist/index.js"))
        .arg("--read-only");
    Ok((dir, command))
}

fn abrir(origem: &Path) -> Result<File> {
    let origem = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(origem)
        .context("Artefato Softeria não instalado")?;
    let metadata = origem.metadata()?;
    ensure!(metadata.is_file() && metadata.len() <= MAX_BYTES, "Artefato Softeria inválido");
    Ok(origem)
}

fn verificar(mut origem: impl Read, esperado: &str, mut destino: impl Write) -> Result<()> {
    let mut hash = Sha256::new();
    let mut bloco = vec![0; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let n = origem.read(&mut bloco)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= MAX_BYTES, "Artefato Softeria acima do limite");
        hash.update(&bloco[..n]);
        destino.write_all(&bloco[..n])?;
    }
    let hex = b"0123456789abcdef";
    let real = hash
        .finalize()
        .iter()
        .flat_map(|byte| [char::from(hex[usize::from(byte >> 4)]), char::from(hex[usize::from(byte & 0xf)])])
        .collect::<String>();
    ensure!(real == esperado, "Integridade do Softeria inválida");
    Ok(())
}

fn desempacotar(zip: &[u8], app: &Path) -> Result<()> {
    let mut total = 0_u64;
    let mut quantidade = 0_u32;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(zip));
    for item in tar.entries()? {
        let mut item = item?;
        let tipo = item.header().entry_type();
        let caminho = item.path()?;
        ensure!(
            caminho.components().all(|c| matches!(c, Component::Normal(_))) && (tipo.is_file() || tipo.is_dir()),
            "Entrada inválida no pacote Softeria"
        );
        total = total.checked_add(item.size()).ok_or_else(|| anyhow!("Pacote Softeria acima do limite"))?;
        quantidade += 1;
        ensure!(total <= MAX_BYTES && quantidade <= 20_000, "Pacote Softeria acima do limite");
        if tipo.is_dir() {
            std::fs::create_dir_all(app.join(caminho))?;
        } else {
            let destino = app.join(caminho);
            let pai = destino.parent().ok_or_else(|| anyhow!("Destino Softeria inválido"))?;
            std::fs::create_dir_all(pai)?;
            let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(destino)?;
            io::copy(&mut item, &mut file)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn microsoft_artifact_recusa_digest_incorreto_e_link() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let arquivo = dir.path().join("source");
        let link = dir.path().join("alias");
        let copia = dir.path().join("copy");
        std::fs::write(&arquivo, b"fixture-soft")?;
        let sha = crate::agent::registry::sha256_hex(b"fixture-soft");
        assert!(verificar(abrir(&arquivo)?, &"f".repeat(64), io::sink()).is_err());
        std::os::unix::fs::symlink(&arquivo, &link)?;
        assert!(abrir(&link).is_err());
        verificar(abrir(&arquivo)?, &sha, File::create(&copia)?)?;
        std::fs::write(&arquivo, b"alterado")?;
        assert_eq!(std::fs::read(copia)?, b"fixture-soft");
        Ok(())
    }

    #[tokio::test]
    async fn microsoft_artifact_recusa_ausencia_e_inicia_apenas_pacote_fixado() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(preparar(dir.path().to_owned()).await.is_err());
        if let Some(pasta) = std::env::var_os("MEXERICA_SOFTERIA_FIXTURE_ARTIFACTS") {
            let pasta = PathBuf::from(pasta);
            verificar_instalacao_em(pasta.clone()).await?;
            let (_private, mut command) = preparar(pasta).await?;
            assert_eq!(command.as_std().get_envs().count(), 1);
            let result = command.arg("--version").output().await?;
            assert!(result.status.success());
            assert_eq!(result.stdout, b"0.191.1\n");
        }
        Ok(())
    }

    #[tokio::test]
    async fn microsoft_artifact_emite_as_ferramentas_curadas_das_duas_fichas() -> Result<()> {
        use serde_json::json;
        use tokio::io::AsyncWriteExt;

        let Some(pasta) = std::env::var_os("MEXERICA_SOFTERIA_FIXTURE_ARTIFACTS") else { return Ok(()) };
        let pasta = PathBuf::from(pasta);
        for (id, total) in [("outlook", 16), ("microsoft-365", 24)] {
            let ficha = super::super::catalogo_servicos::servico(id).expect("ficha Microsoft");
            let tipo = &ficha.tipos[0];
            let grupos = tipo.grupos.iter().map(|grupo| grupo.id.to_owned()).collect::<Vec<_>>();
            let aprovadas = tipo.ferramentas_curadas(&grupos);
            assert_eq!(aprovadas.len(), total);
            let (_dir, mut cmd) = preparar(pasta.clone()).await?;
            let tools = aprovadas.keys().copied().collect::<Vec<_>>().join("|");
            cmd.env("MS365_MCP_OAUTH_TOKEN", "fixture-token").arg("--enabled-tools").arg(format!("^({tools})$"));
            if id == "microsoft-365" {
                cmd.arg("--org-mode");
            }
            let mut child = cmd
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()?;
            let mut input = child.stdin.take().context("Entrada do fixture")?;
            let mut frames = crate::guard_hub::mcp::stdio::Frames::with_limit(
                child.stdout.take().context("Saída do fixture")?,
                4 * 1024 * 1024,
            );
            let saida = tokio::time::timeout(std::time::Duration::from_secs(30), async {
                for (numero, metodo, params) in [
                    (1, "initialize", json!({"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"fixture","version":"0.0.0"}})),
                    (2, "tools/list", json!({})),
                ] {
                    input.write_all(format!("{}\n", json!({"jsonrpc":"2.0","id":numero,"method":metodo,"params":params})).as_bytes()).await?;
                    let resposta = loop {
                        match frames.read(&[]).await? {
                            Some(crate::guard_hub::mcp::stdio::Frame::Message(val)) if val["id"] == numero => break val,
                            Some(_) => (),
                            None => anyhow::bail!("Fixture terminou antes da resposta"),
                        }
                    };
                    if numero == 2 {
                        return Ok(resposta);
                    }
                    assert_eq!(resposta["result"]["protocolVersion"], "2025-03-26");
                    input.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n").await?;
                }
                anyhow::bail!("Sem descoberta no fixture")
            }).await??;
            child.kill().await?;
            let tools = saida["result"]["tools"].as_array().context("Lista MCP ausente")?;
            let medidas: BTreeMap<_, _> = tools
                .iter()
                .map(|tool| {
                    let visto = crate::market::ferramentas::ler_ferramenta(tool).expect("Ferramenta válida");
                    assert!(!visto.descricao_invalida && !visto.dica, "{}", visto.nome);
                    (visto.nome, visto.digest)
                })
                .collect();
            assert_eq!(tools.len(), total);
            assert_eq!(medidas.iter().map(|(n, d)| (n.as_str(), d.as_str())).collect::<BTreeMap<_, _>>(), aprovadas);
            let mediada = crate::guard_hub::mcp::mediar_lista_microsoft_para_teste(&saida)
                .context("O Guard reteve a lista do Softeria")?;
            let entregues = mediada["result"]["tools"].as_array().context("Lista MCP não mediada")?;
            assert_eq!(entregues.len(), total);
        }
        Ok(())
    }
}
