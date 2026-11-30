#[path = "codex-intro/build.rs"]
mod codex_intro;

fn main() {
    codex_intro::prepare();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/antigravity_ax.m");
        cc::Build::new()
            .file("src/antigravity_ax.m")
            .flag("-fobjc-arc")
            .compile("antigravity_ax");
        println!("cargo:rustc-link-lib=framework=AppKit");
        println!("cargo:rustc-link-lib=framework=ApplicationServices");
    }
    let commands = &[
        "desktop",
        "world_event",
        "auth_candidate",
        "check_update",
        "install_update",
        "dismiss_update",
    ];
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(commands)),
    )
    .expect("failed to build Tauri application");
}
