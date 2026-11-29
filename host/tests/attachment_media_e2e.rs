use std::{
    fs::File,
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
