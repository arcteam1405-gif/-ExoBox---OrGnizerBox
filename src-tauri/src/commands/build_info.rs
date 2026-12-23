//! Build and release identification for development Windows builds.
//!
//! The workflow sets `EXOBOX_BUILD_SHA`, `EXOBOX_BUILD_NUMBER` and
//! `EXOBOX_RELEASE_CHANNEL`; local builds fall back to `dev` / `0` / `local`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppBuildInfo {
    /// Public application version (`Cargo.toml` / `tauri.conf.json`).
    pub version: String,
    /// Development build number (GitHub Actions run number; `0` locally).
    pub build_number: String,
    /// Full Git commit SHA of the build; `dev` locally.
    pub commit_sha: String,
    /// Release channel; `windows-latest` for development builds.
    pub channel: String,
    pub target: String,
    pub profile: String,
}

#[tauri::command]
pub fn app_build_info() -> AppBuildInfo {
    AppBuildInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        build_number: option_env!("EXOBOX_BUILD_NUMBER").unwrap_or("0").to_string(),
        commit_sha: option_env!("EXOBOX_BUILD_SHA").unwrap_or("dev").to_string(),
        channel: option_env!("EXOBOX_RELEASE_CHANNEL")
            .unwrap_or("local")
            .to_string(),
        target: option_env!("EXOBOX_BUILD_TARGET")
            .unwrap_or("")
            .to_string(),
        profile: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_has_public_version() {
        let info = app_build_info();
        assert!(!info.version.is_empty());
        assert!(!info.profile.is_empty());
    }
}
