#![allow(clippy::unwrap_used)]
use lopdf::{Document, Object, Stream, dictionary};
use std::{
    fs::File,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[test]
fn video_sintetico_passa_pelos_limites_do_worker_real() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/attachment-video.mp4");
    let output = Command::new(env!("CARGO_BIN_EXE_donnabot-host"))
        .args(["__prepare-attachment", "mp4"])
        .env_clear()
        .stdin(Stdio::from(File::open(fixture).unwrap()))
        .stderr(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success());
    let preview: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(preview["text"], "Vídeo: 3.0 s, 64 × 48 px. Sem áudio.");
    assert_eq!(preview["frames"].as_array().unwrap().len(), 3);
}

fn pdf_com_senha(senha: &str) -> Vec<u8> {
    let mut doc = Document::with_version("1.4");
    let tree = doc.new_object_id();
    let font = doc.add_object(dictionary! {"Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"});
    let contents =
        doc.add_object(Stream::new(dictionary! {}, b"BT /F1 18 Tf 20 40 Td (Saldo ficticio) Tj ET".to_vec()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => tree, "Contents" => contents,
        "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}},
        "MediaBox" => vec![0.into(), 0.into(), 120.into(), 120.into()],
    });
    doc.objects
        .insert(tree, Object::Dictionary(dictionary! {"Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1}));
    let catalog = doc.add_object(dictionary! {"Type" => "Catalog", "Pages" => tree});
    doc.trailer.set("Root", catalog);
    doc.trailer.set("ID", vec![Object::string_literal(vec![1u8; 16]), Object::string_literal(vec![1u8; 16])]);
    let state = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V2 {
        document: &doc,
        owner_password: "dono-ficticio",
        user_password: senha,
        key_length: 128,
        permissions: lopdf::Permissions::all(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut data = Vec::new();
    doc.save_to(&mut data).unwrap();
    data
}

fn preparar(args: &[&str], entrada: &[u8]) -> serde_json::Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_donnabot-host"))
        .arg("__prepare-attachment")
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(entrada).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn pdf_com_senha_passa_pelo_worker_real_so_com_o_cabecalho() {
    let senha = "senha-ficticia-42";
    let pdf = pdf_com_senha(senha);
    let sem_senha = preparar(&["pdf"], &pdf);
    assert_eq!(sem_senha["code"], "protegido_por_senha", "{sem_senha}");
    let mut entrada = u16::try_from(senha.len()).unwrap().to_be_bytes().to_vec();
    entrada.extend_from_slice(senha.as_bytes());
    entrada.extend_from_slice(&pdf);
    let liberado = preparar(&["pdf", "--senha"], &entrada);
    assert!(liberado["text"].as_str().unwrap_or_default().contains("Saldo ficticio"), "{liberado}");
}
