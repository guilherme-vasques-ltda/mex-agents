#[path = "src/fork/edicao/pasta.rs"]
mod pasta;

fn main() {
    println!("cargo:rerun-if-changed=src/screen/fork_mac_xpc.m");
    println!("cargo:rerun-if-changed=../enterprise/LICENSE");
    println!("cargo::rustc-check-cfg=cfg(mexerica_enterprise)");
    let manifesto = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    if manifesto.parent().is_some_and(pasta::presente) {
        println!("cargo::rustc-cfg=mexerica_enterprise");
    }
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new().file("src/screen/fork_mac_xpc.m").flag("-fobjc-arc").compile("mexerica_screen_xpc");
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=objc");
    }
}
