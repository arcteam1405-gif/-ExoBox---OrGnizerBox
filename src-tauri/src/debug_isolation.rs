//! Fail-closed debug isolation for EXOBOX.
//!
//! On Windows, Tauri resolves `app_data_dir()` through the Windows Known Folder
//! API, so overriding `APPDATA`/`LOCALAPPDATA` alone does not move the data
//! root. When `EXOBOX_DEBUG_ROOT` is set, the application uses
//! `<EXOBOX_DEBUG_ROOT>/appdata` as its data root instead. The override is
//! validated strictly: an invalid or conflicting value is an error and never
//! falls back to the production folder.

use std::path::{Component, Path, PathBuf};

/// Resolve the application data directory, optionally redirected by a debug root.
///
/// `override_value` is the raw value of `EXOBOX_DEBUG_ROOT` (`None` when unset).
pub fn resolve_app_data_dir_from(
    override_value: Option<&str>,
    default_dir: &Path,
) -> Result<PathBuf, String> {
    let Some(raw) = override_value else {
        return Ok(default_dir.to_path_buf());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("EXOBOX_DEBUG_ROOT تنظیم شده ولی خالی است؛ اجرا متوقف شد تا داده تولید استفاده نشود.".to_string());
    }
    let root = PathBuf::from(trimmed);
    if !root.is_absolute() {
        return Err("EXOBOX_DEBUG_ROOT باید مسیر مطلق باشد؛ اجرا متوقف شد.".to_string());
    }
    if trimmed.contains("..") || root.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("EXOBOX_DEBUG_ROOT نباید شامل «..» باشد؛ اجرا متوقف شد.".to_string());
    }
    // Reject a debug root that is the production default or an ancestor of it:
    // that would make the "isolated" data folder live inside production data.
    if default_dir.starts_with(&root) {
        return Err(format!(
            "EXOBOX_DEBUG_ROOT با مسیر داده تولید هم‌پوشان است ({})؛ اجرا متوقف شد.",
            default_dir.display()
        ));
    }
    let debug_dir = root.join("appdata");
    if debug_dir.starts_with(default_dir) {
        return Err("مسیر داده دیباگ داخل مسیر داده تولید است؛ اجرا متوقف شد.".to_string());
    }
    std::fs::create_dir_all(&debug_dir)
        .map_err(|e| format!("ساخت مسیر داده دیباگ ناموفق بود ({}): {e}", debug_dir.display()))?;
    Ok(debug_dir)
}

/// Read `EXOBOX_DEBUG_ROOT` from the environment and resolve the app data dir.
pub fn resolve_app_data_dir(default_dir: &Path) -> Result<PathBuf, String> {
    match std::env::var("EXOBOX_DEBUG_ROOT") {
        Ok(value) => resolve_app_data_dir_from(Some(value.as_str()), default_dir),
        Err(_) => Ok(default_dir.to_path_buf()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prod() -> PathBuf {
        PathBuf::from(r"C:\Users\tester\AppData\Roaming\com.cinematec.organizer")
    }

    #[test]
    fn debug_unset_keeps_default_data_dir() {
        let resolved = resolve_app_data_dir_from(None, &prod()).unwrap();
        assert_eq!(resolved, prod());
    }

    #[test]
    fn debug_root_redirects_away_from_production() {
        let lab = std::env::temp_dir().join(format!("exobox-debug-root-{}", uuid::Uuid::new_v4()));
        let root = lab.to_string_lossy().to_string();
        let resolved = resolve_app_data_dir_from(Some(root.as_str()), &prod()).unwrap();
        assert_eq!(resolved, lab.join("appdata"));
        assert_ne!(resolved, prod());
        assert!(resolved.is_dir(), "debug data dir must be created");
        let _ = std::fs::remove_dir_all(&lab);
    }

    #[test]
    fn empty_or_relative_debug_root_fails_closed() {
        assert!(resolve_app_data_dir_from(Some("   "), &prod()).is_err());
        assert!(resolve_app_data_dir_from(Some("relative\\root"), &prod()).is_err());
    }

    #[test]
    fn debug_root_overlapping_production_fails_closed() {
        assert!(resolve_app_data_dir_from(Some(r"C:\Users\tester\AppData\Roaming"), &prod()).is_err());
        assert!(resolve_app_data_dir_from(Some(r"C:\Users\tester\AppData\Roaming\com.cinematec.organizer"), &prod()).is_err());
        assert!(resolve_app_data_dir_from(Some(r"C:\Users\tester\AppData\Roaming\com.cinematec.organizer\..\x"), &prod()).is_err());
    }
}
