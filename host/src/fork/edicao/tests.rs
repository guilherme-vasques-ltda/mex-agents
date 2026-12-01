use super::*;
use ed25519_dalek::{Signer as _, SigningKey};
use std::path::PathBuf;

const AGORA: i64 = 1_800_000_000;

fn par_novo() -> (SigningKey, VerifyingKey) {
    let mut semente = [0u8; 32];
    getrandom::fill(&mut semente).unwrap();
    let assinante = SigningKey::from_bytes(&semente);
    let publica = assinante.verifying_key();
    (assinante, publica)
}

fn emitir(assinante: &SigningKey, json: &str) -> String {
    let assinado = format!("{PREFIXO}.{}", URL_SAFE_NO_PAD.encode(json));
    let assinatura = assinante.sign(assinado.as_bytes());
    format!("{assinado}.{}", URL_SAFE_NO_PAD.encode(assinatura.to_bytes()))
}

fn licenca_valida(assinante: &SigningKey) -> String {
    emitir(
        assinante,
        &format!(
            r#"{{"cliente":"Empresa Exemplo","recursos":["sso","auditoria","futuro"],"vence_em":{}}}"#,
            AGORA + 60
        ),
    )
}

#[test]
fn licenca_valida_libera_so_os_recursos_assinados() {
    let (assinante, publica) = par_novo();
    let edicao = avaliar(true, Some(&licenca_valida(&assinante)), Some(&publica), AGORA);
    let Edicao::Enterprise(licenca) = &edicao else { panic!("esperava enterprise: {edicao:?}") };
    assert_eq!(licenca.recursos, vec![Recurso::Sso, Recurso::Auditoria]);
    assert!(edicao.liberado("sso", AGORA));
    assert!(edicao.liberado("auditoria", AGORA));
    assert!(!edicao.liberado("admin", AGORA));
    assert!(!edicao.liberado("futuro", AGORA), "id desconhecido nunca libera, mesmo assinado");
    assert!(!edicao.liberado("", AGORA));
    assert!(!edicao.liberado("SSO", AGORA));
}

#[test]
fn sem_pasta_e_sempre_aberta_mesmo_com_chave_valida() {
    let (assinante, publica) = par_novo();
    let edicao = avaliar(false, Some(&licenca_valida(&assinante)), Some(&publica), AGORA);
    assert_eq!(edicao, Edicao::Aberta(Motivo::SemPasta));
    assert!(!edicao.liberado("sso", AGORA));
}

#[test]
fn sem_chave_ou_sem_chave_publica_e_aberta() {
    let (assinante, publica) = par_novo();
    for chave in [None, Some(""), Some("  \n")] {
        assert_eq!(avaliar(true, chave, Some(&publica), AGORA), Edicao::Aberta(Motivo::SemChave));
    }
    assert_eq!(avaliar(true, Some(&licenca_valida(&assinante)), None, AGORA), Edicao::Aberta(Motivo::SemChavePublica));
}

#[test]
fn assinatura_de_outra_chave_ou_corpo_alterado_e_recusada() {
    let (assinante, publica) = par_novo();
    let (intruso, _) = par_novo();
    assert_eq!(
        avaliar(true, Some(&licenca_valida(&intruso)), Some(&publica), AGORA),
        Edicao::Aberta(Motivo::AssinaturaInvalida)
    );
    let valida = licenca_valida(&assinante);
    let mut partes: Vec<&str> = valida.split('.').collect();
    let trocado = URL_SAFE_NO_PAD.encode(format!(
        r#"{{"cliente":"Empresa Exemplo","recursos":["sso","admin","assentos","auditoria","teto_organizacao","marca_branca"],"vence_em":{}}}"#,
        AGORA + 60
    ));
    partes[1] = &trocado;
    assert_eq!(
        avaliar(true, Some(&partes.join(".")), Some(&publica), AGORA),
        Edicao::Aberta(Motivo::AssinaturaInvalida)
    );
}

#[test]
fn chave_malformada_e_recusada() {
    let (assinante, publica) = par_novo();
    let valida = licenca_valida(&assinante);
    let sem_prefixo = valida.replacen(PREFIXO, "mex2", 1);
    let grande = "a".repeat(LIMITE_BYTES + 1);
    let sem_json = emitir(&assinante, "isto nao e json");
    let campo_extra =
        emitir(&assinante, &format!(r#"{{"cliente":"x","recursos":[],"vence_em":{},"tudo":true}}"#, AGORA + 60));
    for chave in [
        "mex1",
        "mex1.a",
        "mex1.a.b.c",
        "mex1.e30.!!!",
        &format!("{valida}."),
        &sem_prefixo,
        &grande,
        &sem_json,
        &campo_extra,
    ] {
        assert_eq!(
            avaliar(true, Some(chave), Some(&publica), AGORA),
            Edicao::Aberta(Motivo::Malformada),
            "{chave:.40}"
        );
    }
}

#[test]
fn licenca_vencida_e_aberta_e_vencer_depois_da_partida_desliga_tudo() {
    let (assinante, publica) = par_novo();
    let vencida = emitir(&assinante, &format!(r#"{{"cliente":"x","recursos":["sso"],"vence_em":{AGORA}}}"#));
    assert_eq!(avaliar(true, Some(&vencida), Some(&publica), AGORA), Edicao::Aberta(Motivo::Vencida));
    let edicao = avaliar(true, Some(&licenca_valida(&assinante)), Some(&publica), AGORA);
    assert!(edicao.liberado("sso", AGORA + 59));
    assert!(!edicao.liberado("sso", AGORA + 60));
}

#[test]
fn hub_sem_edicao_decidida_e_sem_chave_publica_nega_tudo() {
    assert!(CHAVE_PUBLICA.is_none(), "chave pública de produção ainda não emitida");
    for recurso in Recurso::TODOS {
        assert_eq!(Recurso::do_id(recurso.id()), Some(recurso));
        assert!(!Edicao::Aberta(Motivo::SemChave).liberado(recurso.id(), AGORA));
    }
    if EDICAO.get().is_none() {
        assert!(!entitled("sso"));
    }
}

#[test]
fn deteccao_da_pasta_exige_o_license() {
    let raiz = tempfile::tempdir().unwrap();
    assert!(!pasta::presente(raiz.path()));
    std::fs::create_dir(raiz.path().join("enterprise")).unwrap();
    assert!(!pasta::presente(raiz.path()), "pasta vazia não conta");
    std::fs::write(raiz.path().join("enterprise").join("LICENSE"), "termos").unwrap();
    assert!(pasta::presente(raiz.path()));
}

#[test]
fn ler_chave_do_arquivo_nao_altera_a_pasta_de_dados() {
    let dados = tempfile::tempdir().unwrap();
    if std::env::var_os(VARIAVEL).is_some() {
        return;
    }
    assert_eq!(ler_chave(dados.path()), None);
    std::fs::write(dados.path().join(ARQUIVO), "mex1.a.b\n").unwrap();
    assert_eq!(ler_chave(dados.path()).as_deref(), Some("mex1.a.b\n"));
    std::fs::write(dados.path().join(ARQUIVO), "a".repeat(LIMITE_BYTES + 1)).unwrap();
    assert_eq!(ler_chave(dados.path()).as_deref(), Some(""));
    let arquivos: Vec<PathBuf> = std::fs::read_dir(dados.path()).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(arquivos, vec![dados.path().join(ARQUIVO)]);
}

/// O Hub compila sem `enterprise/`: nenhum arquivo do Hub inclui código, texto ou crate da pasta.
/// A única leitura dela é a detecção em `pasta.rs`, feita pelo `build.rs`.
#[test]
fn hub_nao_depende_de_arquivos_da_pasta_enterprise() {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut arquivos = vec![raiz.join("Cargo.toml"), raiz.join("build.rs")];
    let mut pendentes = vec![raiz.join("src"), raiz.join("crates"), raiz.join("tests")];
    while let Some(pasta) = pendentes.pop() {
        for entrada in std::fs::read_dir(&pasta).unwrap() {
            let caminho = entrada.unwrap().path();
            if caminho.is_dir() {
                pendentes.push(caminho);
            } else if caminho.extension().is_some_and(|ext| ext == "rs" || ext == "toml") {
                arquivos.push(caminho);
            }
        }
    }
    let inclusoes = ["#[path", "include!", "include_str!", "include_bytes!", "path ="];
    let mut achados = Vec::new();
    for arquivo in arquivos {
        let texto = std::fs::read_to_string(&arquivo).unwrap();
        for (numero, linha) in texto.lines().enumerate() {
            if linha.contains("enterprise") && inclusoes.iter().any(|marca| linha.contains(marca)) {
                achados.push(format!("{}:{}", arquivo.display(), numero + 1));
            }
        }
    }
    assert!(achados.is_empty(), "o Hub não pode depender de arquivos de enterprise/: {achados:?}");
    let build = std::fs::read_to_string(raiz.join("build.rs")).unwrap();
    assert!(build.contains("mod pasta;") && build.contains("cargo::rustc-check-cfg=cfg(mexerica_enterprise)"));
}
