fn main() {
    for name in [
        "EXOBOX_BUILD_SHA",
        "EXOBOX_BUILD_NUMBER",
        "EXOBOX_RELEASE_CHANNEL",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    println!(
        "cargo:rustc-env=EXOBOX_BUILD_SHA={}",
        std::env::var("EXOBOX_BUILD_SHA").unwrap_or_else(|_| "dev".to_string())
    );
    println!(
        "cargo:rustc-env=EXOBOX_BUILD_NUMBER={}",
        std::env::var("EXOBOX_BUILD_NUMBER").unwrap_or_else(|_| "0".to_string())
    );
    println!(
        "cargo:rustc-env=EXOBOX_RELEASE_CHANNEL={}",
        std::env::var("EXOBOX_RELEASE_CHANNEL").unwrap_or_else(|_| "local".to_string())
    );
    println!(
        "cargo:rustc-env=EXOBOX_BUILD_TARGET={}",
        std::env::var("TARGET").unwrap_or_default()
    );
    tauri_build::build()
}
