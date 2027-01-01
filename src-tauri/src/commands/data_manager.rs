//! EXOBOX Data Manager — Phase 1.
//!
//! One authoritative catalog location, explicit drive selection, stable volume
//! identity, offline-drive detection, integrity checks and atomic catalog backup.
//!
//! Safety rules:
//! * The catalog database is always opened read-only (`open_catalog_ro`).
//! * A missing or offline configured drive is never treated as an empty catalog.
//! * No new/empty `catalog.sqlite3` is ever created here.
//! * Backups are written to a new file; the source catalog is never modified.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use tauri_plugin_dialog::DialogExt;

use super::catalog::CATALOG_DB;
use super::settings::{self, SettingsFile};
use crate::state::AppState;

pub const CATALOG_BACKUPS_DIR: &str = "Backups";
pub const CATALOG_LOGS_DIR: &str = "Logs";
const ORGANIZER_STATE_FILE: &str = "organizer_state.json";

/// Result of resolving the catalog directory (filesystem-level, no DB open).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogLocation {
    pub dir: PathBuf,
    pub configured: bool,
    /// `configured` | `app-default` | `discovered`
    pub source: String,
    /// `ok` | `missing` | `offline` | `volume_mismatch`
    pub state: String,
    pub message: String,
}

/// Full status shown in the UI for the central data location.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DataManagerStatus {
    /// `ok` | `missing` | `offline` | `volume_mismatch` | `invalid`
    pub state: String,
    pub message: String,
    pub configured: bool,
    pub source: String,
    pub storage_setting: Option<String>,
    pub catalog_dir: String,
    pub catalog_db_path: String,
    pub catalog_exists: bool,
    pub catalog_size_bytes: u64,
    pub is_sqlite: bool,
    pub integrity_checked: bool,
    pub integrity_ok: Option<bool>,
    pub schema_version: String,
    pub titles: i64,
    pub volume_id: Option<String>,
    pub saved_volume_id: Option<String>,
    pub volume_matches: Option<bool>,
    pub volume_connected: bool,
    pub volume_root: String,
    pub free_bytes: u64,
    pub library_db_path: String,
    pub organizer_state_path: String,
    pub backups_dir: String,
    pub logs_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBackupResult {
    pub path: String,
    pub backup_dir: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub titles: i64,
    pub integrity_ok: bool,
    pub message: String,
}

/// Root volume of a path (e.g. `D:\` on Windows, `/` on Unix).
pub fn volume_root_of(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            let mut root = PathBuf::from(prefix.as_os_str());
            if root.to_string_lossy().ends_with(':') {
                root.push(std::path::MAIN_SEPARATOR.to_string());
            }
            return root;
        }
    }
    if path.is_absolute() {
        if let Some(Component::RootDir) = path.components().next() {
            return PathBuf::from(std::path::MAIN_SEPARATOR.to_string());
        }
    }
    path.to_path_buf()
}

fn configured_storage_dir(app_dir: &Path, settings: &SettingsFile) -> Option<PathBuf> {
    let raw = settings.storage_dir.as_deref().map(str::trim)?;
    if raw.is_empty() {
        return None;
    }
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        Some(path)
    } else {
        Some(app_dir.join(path))
    }
}

fn identity_is_stable(stable_id: &str) -> bool {
    !stable_id.trim().is_empty() && !stable_id.starts_with("unknown:")
}

/// Result of comparing the saved stable volume identity with the current drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedIdentityCheck {
    Match,
    Mismatch,
    /// The current drive identity cannot be determined reliably.
    Unavailable,
}

/// Compare a saved stable identity with the current volume probe.
/// Fail closed: an unverifiable identity is never treated as a match.
pub fn check_saved_identity(
    saved: &str,
    probe: &super::disk_identity::VolumeSnapshot,
) -> SavedIdentityCheck {
    let current = probe.stable_id.trim();
    let available = (probe.identity_confirmed || identity_is_stable(current))
        && identity_is_stable(current);
    if !available {
        return SavedIdentityCheck::Unavailable;
    }
    if saved.trim().eq_ignore_ascii_case(current) {
        SavedIdentityCheck::Match
    } else {
        SavedIdentityCheck::Mismatch
    }
}

/// Remap a configured catalog directory to another mount root that has the same
/// stable volume identity (changed drive letter). The tail of the path is kept.
pub fn remap_catalog_dir(
    configured_dir: &Path,
    saved_id: &str,
    candidates: &[(PathBuf, String)],
) -> Option<PathBuf> {
    let old_root = volume_root_of(configured_dir);
    let tail = configured_dir
        .strip_prefix(&old_root)
        .ok()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    for (root, id) in candidates {
        if id.trim().eq_ignore_ascii_case(saved_id.trim()) && identity_is_stable(id) {
            return Some(root.join(&tail));
        }
    }
    None
}

/// Existing volume roots (Windows drive letters) with confirmed stable ids.
fn remap_candidates(exclude_root: &Path) -> Vec<(PathBuf, String)> {
    #[cfg(windows)]
    {
        let excluded = exclude_root.to_string_lossy().to_lowercase();
        let mut out = Vec::new();
        for letter in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if !root.exists() {
                continue;
            }
            if root.to_string_lossy().to_lowercase() == excluded {
                continue;
            }
            let probe = super::disk_identity::probe_root(&root);
            if probe.identity_confirmed && identity_is_stable(&probe.stable_id) {
                out.push((root, probe.stable_id.trim().to_string()));
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        let _ = exclude_root;
        Vec::new()
    }
}

fn catalog_state_in(dir: &Path, source: &str, remapped: bool) -> CatalogLocation {
    if dir.join(CATALOG_DB).is_file() {
        CatalogLocation {
            dir: dir.to_path_buf(),
            configured: true,
            source: source.to_string(),
            state: "ok".to_string(),
            message: if remapped {
                "کاتالوگ با همان هویت درایو روی حرف جدید پیدا شد.".to_string()
            } else {
                "کاتالوگ در مسیر داده تنظیم‌شده پیدا شد.".to_string()
            },
        }
    } else {
        CatalogLocation {
            dir: dir.to_path_buf(),
            configured: true,
            source: source.to_string(),
            state: "missing".to_string(),
            message: "در مسیر داده تنظیم‌شده پایگاه‌داده catalog.sqlite3 پیدا نشد. کاتالوگ جدید ساخته نشد.".to_string(),
        }
    }
}

/// Resolve the single authoritative catalog directory with injectable probe and
/// remap candidates (used by tests and by `resolve_catalog`).
///
/// If the user configured a storage directory, that location is authoritative:
/// a missing or offline drive is reported and NEVER silently replaced by
/// another catalog (app default or project catalog). If a stable volume id was
/// saved, the drive must be verified; an unverified drive fails closed.
pub fn resolve_catalog_using<F>(
    app_dir: &Path,
    settings: &SettingsFile,
    probe: F,
    candidates: &[(PathBuf, String)],
) -> CatalogLocation
where
    F: Fn(&Path) -> super::disk_identity::VolumeSnapshot,
{
    if let Some(configured_dir) = configured_storage_dir(app_dir, settings) {
        let saved = settings
            .storage_volume_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty() && identity_is_stable(value));
        let root = volume_root_of(&configured_dir);
        if !root.exists() {
            if let Some(saved_id) = saved {
                if let Some(remapped) = remap_catalog_dir(&configured_dir, saved_id, candidates) {
                    return catalog_state_in(&remapped, "configured-remapped", true);
                }
            }
            return CatalogLocation {
                dir: configured_dir,
                configured: true,
                source: "configured".to_string(),
                state: "offline".to_string(),
                message: "درایو یا مسیر داده کاتالوگ در دسترس نیست (آفلاین). هیچ کاتالوگ جدیدی ساخته نشد و مسیر دیگری جایگزین نشد.".to_string(),
            };
        }
        // Stable volume identity check (drive letter can be reused by another disk).
        if let Some(saved_id) = saved {
            let current = probe(&root);
            match check_saved_identity(saved_id, &current) {
                SavedIdentityCheck::Match => {}
                SavedIdentityCheck::Unavailable => {
                    return CatalogLocation {
                        dir: configured_dir,
                        configured: true,
                        source: "configured".to_string(),
                        state: "volume_unverified".to_string(),
                        message: "هویت درایو فعلی قابل تشخیص مطمئن نیست؛ برای جلوگیری از استفاده از کاتالوگ اشتباه، خواندن متوقف شد.".to_string(),
                    };
                }
                SavedIdentityCheck::Mismatch => {
                    if let Some(remapped) =
                        remap_catalog_dir(&configured_dir, saved_id, candidates)
                    {
                        return catalog_state_in(&remapped, "configured-remapped", true);
                    }
                    return CatalogLocation {
                        dir: configured_dir,
                        configured: true,
                        source: "configured".to_string(),
                        state: "volume_mismatch".to_string(),
                        message: "هویت درایو فعلی با هویت ثبت‌شده برای داده کاتالوگ یکسان نیست. برای جلوگیری از استفاده از کاتالوگ اشتباه، خواندن متوقف شد.".to_string(),
                    };
                }
            }
        }
        return catalog_state_in(&configured_dir, "configured", false);
    }

    // No explicit storage directory: use the app default, then (development
    // only) a discovered project/installation catalog. Nothing is created.
    let default_dir = app_dir.join("catalog");
    if default_dir.join(CATALOG_DB).is_file() {
        return CatalogLocation {
            dir: default_dir,
            configured: false,
            source: "app-default".to_string(),
            state: "ok".to_string(),
            message: "کاتالوگ در پوشه پیش‌فرض برنامه پیدا شد.".to_string(),
        };
    }
    if let Some(root) = super::catalog::find_catalog_root(app_dir) {
        let project_dir = root.join("catalog");
        if project_dir.join(CATALOG_DB).is_file() {
            return CatalogLocation {
                dir: project_dir,
                configured: false,
                source: "discovered".to_string(),
                state: "ok".to_string(),
                message: "کاتالوگ پروژه یا نصب پیدا شد.".to_string(),
            };
        }
    }
    CatalogLocation {
        dir: default_dir,
        configured: false,
        source: "app-default".to_string(),
        state: "missing".to_string(),
        message: "پایگاه‌داده کاتالوگ پیدا نشد. برای جلوگیری از ساخته‌شدن کاتالوگ خالی، مسیر داده را انتخاب کنید.".to_string(),
    }
}

const CATALOG_HINT_FILE: &str = "catalog_location.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CatalogHint {
    dir: String,
    #[serde(default)]
    volume_id: Option<String>,
}

/// Remember the last user-confirmed catalog location so a later loss of
/// `settings.json` never forces re-picking the folder.
fn write_catalog_hint(app_dir: &Path, dir: &Path, volume_id: Option<&str>) {
    let hint = CatalogHint {
        dir: dir.to_string_lossy().to_string(),
        volume_id: volume_id.map(str::to_string),
    };
    if let Ok(raw) = serde_json::to_string(&hint) {
        let _ = std::fs::write(app_dir.join(CATALOG_HINT_FILE), raw);
    }
}

fn read_catalog_hint(app_dir: &Path) -> Option<CatalogHint> {
    let raw = std::fs::read_to_string(app_dir.join(CATALOG_HINT_FILE)).ok()?;
    serde_json::from_str::<CatalogHint>(&raw)
        .ok()
        .filter(|hint| !hint.dir.trim().is_empty())
}

fn resolve_catalog_with(app_dir: &Path, settings: &SettingsFile) -> CatalogLocation {
    if let Some(configured_dir) = configured_storage_dir(app_dir, settings) {
        let root = volume_root_of(&configured_dir);
        let candidates = remap_candidates(&root);
        resolve_catalog_using(
            app_dir,
            settings,
            |path| super::disk_identity::probe_root(path),
            &candidates,
        )
    } else {
        resolve_catalog_using(
            app_dir,
            settings,
            |path| super::disk_identity::probe_root(path),
            &[],
        )
    }
}

/// Resolve the single authoritative catalog directory.
pub fn resolve_catalog(app_dir: &Path, settings: &SettingsFile) -> CatalogLocation {
    let configured = configured_storage_dir(app_dir, settings);
    // A durable hint supplies the location when settings.json is missing or
    // empty; it goes through the same identity checks (including drive-letter
    // remapping), and never overrides an explicit setting that resolves.
    let hint = read_catalog_hint(app_dir).and_then(|hint| {
        let target = PathBuf::from(hint.dir.trim());
        let already_explicit = configured.as_deref() == Some(target.as_path());
        if already_explicit && configured.is_some() {
            return None;
        }
        let mut recovered = settings.clone();
        recovered.storage_dir = Some(target.to_string_lossy().to_string());
        if recovered.storage_volume_id.is_none() {
            recovered.storage_volume_id = hint.volume_id.clone();
        }
        Some(recovered)
    });
    if configured.is_none() {
        if let Some(recovered) = hint {
            let retry = resolve_catalog_with(app_dir, &recovered);
            if retry.state == "ok" {
                let _ = settings::save_settings(app_dir, &recovered);
                return retry;
            }
        }
        return resolve_catalog_with(app_dir, settings);
    }
    let location = resolve_catalog_with(app_dir, settings);
    if location.state == "ok" {
        return location;
    }
    if let Some(recovered) = hint {
        let retry = resolve_catalog_with(app_dir, &recovered);
        if retry.state == "ok" {
            let _ = settings::save_settings(app_dir, &recovered);
            return retry;
        }
    }
    location
}

fn is_sqlite_header(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 16];
    match file.read_exact(&mut header) {
        Ok(()) => &header == b"SQLite format 3\0",
        Err(_) => false,
    }
}

async fn open_ro(db_path: &Path) -> Result<SqlitePool, String> {
    super::catalog::open_catalog_ro(db_path).await
}

async fn quick_check_ok(pool: &SqlitePool) -> Result<bool, String> {
    let rows = sqlx::query("PRAGMA quick_check")
        .fetch_all(pool)
        .await
        .map_err(|error| format!("اجرای بررسی یکپارچگی ناموفق بود: {error}"))?;
    Ok(!rows.is_empty()
        && rows.iter().all(|row| {
            row.try_get::<String, _>(0)
                .map(|value| value.eq_ignore_ascii_case("ok"))
                .unwrap_or(false)
        }))
}

async fn read_schema_version(pool: &SqlitePool) -> String {
    let from_meta = sqlx::query_scalar::<_, String>(
        "SELECT value FROM meta WHERE key = 'schema_version' LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten();
    if let Some(value) = from_meta.filter(|value| !value.trim().is_empty()) {
        return value;
    }
    sqlx::query_scalar::<_, i64>("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .map(|value| value.to_string())
        .unwrap_or_else(|_| "0".to_string())
}

/// Build full data-manager status for the given settings.
pub async fn status_at(
    app_dir: &Path,
    settings: &SettingsFile,
    check_integrity: bool,
) -> DataManagerStatus {
    let location = resolve_catalog(app_dir, settings);
    let db_path = location.dir.join(CATALOG_DB);
    let exists = db_path.is_file();
    let size = if exists {
        std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    let vroot = volume_root_of(&location.dir);
    let connected = vroot.exists();
    let mut volume_id: Option<String> = None;
    let mut free_bytes: u64 = 0;
    if connected {
        let probe = super::disk_identity::probe_root(&vroot);
        free_bytes = probe.free_bytes;
        if probe.identity_confirmed || identity_is_stable(&probe.stable_id) {
            volume_id = Some(probe.stable_id);
        }
    }
    let saved_volume_id = settings
        .storage_volume_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let volume_matches = match (&saved_volume_id, &volume_id) {
        (Some(saved), Some(current)) if identity_is_stable(saved) => {
            Some(saved.eq_ignore_ascii_case(current))
        }
        _ => None,
    };

    let mut state = location.state.clone();
    let mut message = location.message.clone();
    let mut is_sqlite = false;
    let mut integrity_checked = false;
    let mut integrity_ok: Option<bool> = None;
    let mut schema_version = String::new();
    let mut titles: i64 = 0;

    if state == "ok" && exists {
        is_sqlite = is_sqlite_header(&db_path);
        if !is_sqlite {
            state = "invalid".to_string();
            message = "فایل کاتالوگ یک پایگاه‌داده SQLite معتبر نیست.".to_string();
        } else {
            match open_ro(&db_path).await {
                Ok(pool) => {
                    let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM titles")
                        .fetch_one(&pool)
                        .await;
                    match count {
                        Ok(value) => {
                            titles = value;
                            schema_version = read_schema_version(&pool).await;
                            if check_integrity {
                                integrity_checked = true;
                                match quick_check_ok(&pool).await {
                                    Ok(ok) => {
                                        integrity_ok = Some(ok);
                                        if !ok {
                                            state = "invalid".to_string();
                                            message = "بررسی یکپارچگی کاتالوگ ناموفق بود. قبل از هر عملیات، از پشتیبان سالم استفاده کنید.".to_string();
                                        }
                                    }
                                    Err(error) => {
                                        integrity_ok = Some(false);
                                        state = "invalid".to_string();
                                        message = error;
                                    }
                                }
                            }
                            if state == "ok" {
                                message = format!("کاتالوگ محلی متصل است: {} عنوان.", titles);
                            }
                        }
                        Err(error) => {
                            state = "invalid".to_string();
                            message = format!(
                                "ساختار کاتالوگ معتبر نیست (جدول titles خوانده نشد): {error}"
                            );
                        }
                    }
                    let _ = pool.close().await;
                }
                Err(error) => {
                    state = "invalid".to_string();
                    message = format!("بازکردن کاتالوگ به‌صورت فقط‌خواندنی ناموفق بود: {error}");
                }
            }
        }
    }

    DataManagerStatus {
        state,
        message,
        configured: location.configured,
        source: location.source,
        storage_setting: settings.storage_dir.clone(),
        catalog_dir: location.dir.to_string_lossy().to_string(),
        catalog_db_path: db_path.to_string_lossy().to_string(),
        catalog_exists: exists,
        catalog_size_bytes: size,
        is_sqlite,
        integrity_checked,
        integrity_ok,
        schema_version,
        titles,
        volume_id,
        saved_volume_id,
        volume_matches,
        volume_connected: connected,
        volume_root: vroot.to_string_lossy().to_string(),
        free_bytes,
        library_db_path: crate::db::db_path(app_dir).to_string_lossy().to_string(),
        organizer_state_path: app_dir
            .join(ORGANIZER_STATE_FILE)
            .to_string_lossy()
            .to_string(),
        backups_dir: location
            .dir
            .join(CATALOG_BACKUPS_DIR)
            .to_string_lossy()
            .to_string(),
        logs_dir: location
            .dir
            .join(CATALOG_LOGS_DIR)
            .to_string_lossy()
            .to_string(),
    }
}

/// Validate and persist an explicit catalog data directory. Never creates a
/// database and never writes into the catalog.
pub async fn select_catalog_at(
    app_dir: &Path,
    dir_text: &str,
) -> Result<DataManagerStatus, String> {
    let trimmed = dir_text.trim();
    if trimmed.is_empty() {
        return Err("مسیر پوشه داده خالی است.".to_string());
    }
    let raw = PathBuf::from(trimmed);
    let base = if raw.is_absolute() {
        raw
    } else {
        app_dir.join(raw)
    };
    let candidates = [
        base.clone(),
        base.join("Catalog"),
        base.join("catalog"),
    ];
    let catalog_dir = candidates
        .into_iter()
        .find(|path| path.join(CATALOG_DB).is_file())
        .ok_or_else(|| {
            "در این مسیر پایگاه‌داده catalog.sqlite3 پیدا نشد؛ هیچ پایگاه‌داده جدیدی ساخته نشد."
                .to_string()
        })?;
    let db_path = catalog_dir.join(CATALOG_DB);
    if !is_sqlite_header(&db_path) {
        return Err("فایل catalog.sqlite3 یک پایگاه‌داده SQLite معتبر نیست؛ مسیر ذخیره نشد.".to_string());
    }
    let pool = open_ro(&db_path)
        .await
        .map_err(|error| format!("بازکردن کاتالوگ فقط‌خواندنی ناموفق بود: {error}"))?;
    let check = async {
        let _titles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles")
            .fetch_one(&pool)
            .await
            .map_err(|error| {
                format!("جدول titles در کاتالوگ پیدا نشد یا خواندن آن ناموفق بود: {error}")
            })?;
        if !quick_check_ok(&pool).await? {
            return Err("بررسی یکپارچگی کاتالوگ ناموفق بود؛ مسیر ذخیره نشد.".to_string());
        }
        Ok::<_, String>(())
    }
    .await;
    let _ = pool.close().await;
    check?;

    let mut file = settings::load_settings(app_dir);
    file.storage_dir = Some(catalog_dir.to_string_lossy().to_string());
    let vroot = volume_root_of(&catalog_dir);
    let probe = super::disk_identity::probe_root(&vroot);
    file.storage_volume_id = if probe.identity_confirmed || identity_is_stable(&probe.stable_id) {
        Some(probe.stable_id)
    } else {
        None
    };
    settings::save_settings(app_dir, &file)?;
    write_catalog_hint(app_dir, &catalog_dir, file.storage_volume_id.as_deref());
    Ok(status_at(app_dir, &file, false).await)
}

/// Record the stable volume identity of the currently connected catalog drive.
pub async fn bind_volume_at(app_dir: &Path) -> Result<DataManagerStatus, String> {
    let mut file = settings::load_settings(app_dir);
    let location = resolve_catalog(app_dir, &file);
    if location.state != "ok" {
        return Err(location.message);
    }
    let vroot = volume_root_of(&location.dir);
    let probe = super::disk_identity::probe_root(&vroot);
    if !(probe.identity_confirmed || identity_is_stable(&probe.stable_id)) {
        return Err("هویت پایدار درایو داده قابل تشخیص نیست؛ چیزی ثبت نشد.".to_string());
    }
    file.storage_volume_id = Some(probe.stable_id);
    settings::save_settings(app_dir, &file)?;
    write_catalog_hint(app_dir, &location.dir, file.storage_volume_id.as_deref());
    Ok(status_at(app_dir, &file, false).await)
}

/// Create a consistent, verified backup copy of the catalog without modifying it.
pub async fn backup_catalog_at(
    db_path: &Path,
    backup_dir: &Path,
) -> Result<CatalogBackupResult, String> {
    if !db_path.is_file() {
        return Err("فایل کاتالوگ برای پشتیبان‌گیری پیدا نشد.".to_string());
    }
    if !is_sqlite_header(db_path) {
        return Err("فایل کاتالوگ یک پایگاه‌داده SQLite معتبر نیست.".to_string());
    }
    std::fs::create_dir_all(backup_dir)
        .map_err(|error| format!("ساخت پوشه پشتیبان ناموفق بود: {error}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let suffix = &uuid::Uuid::new_v4().simple().to_string()[..8];
    let target = backup_dir.join(format!("catalog-backup-{stamp}-{suffix}.sqlite3"));
    if target.exists() {
        return Err("فایل پشتیبان از قبل وجود دارد؛ از بازنویسی جلوگیری شد.".to_string());
    }

    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .read_only(true)
        .busy_timeout(Duration::from_secs(15));
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|error| format!("اتصال فقط‌خواندنی به کاتالوگ ناموفق بود: {error}"))?;
    // Read the source title count BEFORE the backup. A failed query is an
    // error, never a silent zero.
    let source_titles_result = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM titles")
        .fetch_one(&pool)
        .await;
    let source_titles = match source_titles_result {
        Ok(count) => count,
        Err(error) => {
            let _ = pool.close().await;
            return Err(format!(
                "خواندن تعداد عنوان‌های کاتالوگ منبع ناموفق بود؛ پشتیبان‌گیری لغو شد: {error}"
            ));
        }
    };
    let escaped = target.to_string_lossy().replace('\'', "''");
    let outcome = sqlx::raw_sql(&format!("VACUUM INTO '{escaped}'"))
        .execute(&pool)
        .await;
    let _ = pool.close().await;
    if let Err(error) = outcome {
        let _ = std::fs::remove_file(&target);
        return Err(format!("پشتیبان‌گیری از کاتالوگ ناموفق بود: {error}"));
    }

    match verify_backup_target(&target, source_titles).await {
        Ok((size_bytes, sha256)) => Ok(CatalogBackupResult {
            path: target.to_string_lossy().to_string(),
            backup_dir: backup_dir.to_string_lossy().to_string(),
            size_bytes,
            sha256,
            titles: source_titles,
            integrity_ok: true,
            message: format!("پشتیبان سالم کاتالوگ ساخته شد ({} عنوان).", source_titles),
        }),
        Err(error) => {
            let _ = std::fs::remove_file(&target);
            Err(format!("بررسی پشتیبان تازه ناموفق بود؛ فایل ناقص حذف شد: {error}"))
        }
    }
}

/// Verify a fresh backup file: integrity, title count against the source,
/// non-zero size and SHA-256. The caller removes the file on any error.
async fn verify_backup_target(
    target: &Path,
    expected_titles: i64,
) -> Result<(u64, String), String> {
    let backup = open_ro(target)
        .await
        .map_err(|error| format!("بازکردن پشتیبان ناموفق بود: {error}"))?;
    let result = async {
        let ok = quick_check_ok(&backup).await?;
        if !ok {
            return Err("پشتیبان ساخته‌شده سالم نیست.".to_string());
        }
        let titles: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles")
            .fetch_one(&backup)
            .await
            .map_err(|error| format!("خواندن تعداد عنوان‌های پشتیبان ناموفق بود: {error}"))?;
        Ok::<i64, String>(titles)
    }
    .await;
    let _ = backup.close().await;
    let backup_titles = result?;
    if backup_titles != expected_titles {
        return Err(format!(
            "تعداد عنوان‌های پشتیبان ({backup_titles}) با منبع ({expected_titles}) یکسان نیست."
        ));
    }
    let size_bytes = std::fs::metadata(target)
        .map_err(|error| format!("خواندن اندازه پشتیبان ناموفق بود: {error}"))?
        .len();
    if size_bytes == 0 {
        return Err("اندازه فایل پشتیبان صفر است.".to_string());
    }
    let sha256 = crate::db::backup::sha256_file(target)?;
    if sha256.len() != 64 {
        return Err("هش SHA-256 پشتیبان معتبر نیست.".to_string());
    }
    Ok((size_bytes, sha256))
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn data_manager_status(
    state: tauri::State<'_, AppState>,
) -> Result<DataManagerStatus, String> {
    let file = settings::load_settings(&state.app_dir);
    Ok(status_at(&state.app_dir, &file, false).await)
}

#[tauri::command]
pub async fn data_manager_check_integrity(
    state: tauri::State<'_, AppState>,
) -> Result<DataManagerStatus, String> {
    let file = settings::load_settings(&state.app_dir);
    Ok(status_at(&state.app_dir, &file, true).await)
}

#[tauri::command]
pub async fn data_manager_select_catalog_dir(
    state: tauri::State<'_, AppState>,
    dir: String,
) -> Result<DataManagerStatus, String> {
    select_catalog_at(&state.app_dir, &dir).await
}

#[tauri::command]
pub async fn data_manager_pick_catalog_dir(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<DataManagerStatus>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب پوشه داده کاتالوگ (شامل catalog.sqlite3)")
        .blocking_pick_folder();
    let Some(folder) = picked else {
        return Ok(None);
    };
    let path = folder
        .into_path()
        .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}"))?;
    Ok(Some(
        select_catalog_at(&state.app_dir, &path.to_string_lossy()).await?,
    ))
}

#[tauri::command]
pub async fn data_manager_bind_volume(
    state: tauri::State<'_, AppState>,
) -> Result<DataManagerStatus, String> {
    bind_volume_at(&state.app_dir).await
}

#[tauri::command]
pub async fn data_manager_backup_catalog(
    state: tauri::State<'_, AppState>,
) -> Result<CatalogBackupResult, String> {
    let file = settings::load_settings(&state.app_dir);
    let location = resolve_catalog(&state.app_dir, &file);
    if location.state != "ok" {
        return Err(location.message);
    }
    let db_path = location.dir.join(CATALOG_DB);
    backup_catalog_at(&db_path, &location.dir.join(CATALOG_BACKUPS_DIR)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqliteJournalMode;

    async fn make_catalog(dir: &Path, rows: i64) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(CATALOG_DB);
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);\
             CREATE TABLE titles (id TEXT PRIMARY KEY, title_en TEXT);",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::raw_sql("INSERT INTO meta VALUES ('schema_version', '3')")
            .execute(&pool)
            .await
            .unwrap();
        for index in 0..rows {
            sqlx::query("INSERT INTO titles (id, title_en) VALUES (?, ?)")
                .bind(format!("t-{index}"))
                .bind(format!("Title {index}"))
                .execute(&pool)
                .await
                .unwrap();
        }
        let _ = pool.close().await;
        path
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("exo-data-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn volume_root_extracts_drive_or_root() {
        #[cfg(windows)]
        {
            assert_eq!(
                volume_root_of(Path::new("D:\\DOWNBOX\\data")),
                PathBuf::from("D:\\")
            );
        }
        #[cfg(not(windows))]
        {
            assert_eq!(volume_root_of(Path::new("/mnt/data")), PathBuf::from("/"));
        }
    }

    #[tokio::test]
    async fn configured_path_is_authoritative_and_never_falls_back() {
        let app_dir = temp_dir("app");
        let configured = temp_dir("configured-empty");
        // A second catalog exists in the app default; it must NOT be used.
        make_catalog(&app_dir.join("catalog"), 4).await;

        let settings = SettingsFile {
            storage_dir: Some(configured.to_string_lossy().to_string()),
            ..Default::default()
        };
        let location = resolve_catalog(&app_dir, &settings);
        assert_eq!(location.state, "missing");
        assert_eq!(location.dir, configured);
        assert!(location.configured);
        assert_eq!(location.source, "configured");

        let status = status_at(&app_dir, &settings, false).await;
        assert_eq!(status.state, "missing");
        assert!(!status.catalog_exists);
        assert_eq!(status.titles, 0);
        // Never create an empty database at the configured location.
        assert!(!configured.join(CATALOG_DB).exists());
        assert_eq!(status.catalog_dir, configured.to_string_lossy());
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&configured).unwrap();
    }

    #[tokio::test]
    async fn status_reports_valid_catalog_and_integrity_without_writes() {
        let app_dir = temp_dir("app");
        let data_dir = temp_dir("data");
        let db_path = make_catalog(&data_dir, 2).await;
        let before = std::fs::read(&db_path).unwrap();

        let settings = SettingsFile {
            storage_dir: Some(data_dir.to_string_lossy().to_string()),
            ..Default::default()
        };
        let status = status_at(&app_dir, &settings, false).await;
        assert_eq!(status.state, "ok");
        assert!(status.catalog_exists);
        assert_eq!(status.titles, 2);
        assert_eq!(status.schema_version, "3");
        assert!(status.integrity_ok.is_none());
        assert!(!status.integrity_checked);

        let checked = status_at(&app_dir, &settings, true).await;
        assert_eq!(checked.state, "ok");
        assert!(checked.integrity_checked);
        assert_eq!(checked.integrity_ok, Some(true));

        let after = std::fs::read(&db_path).unwrap();
        assert_eq!(before, after, "catalog bytes must not change");
        assert!(!app_dir.join("catalog").join(CATALOG_DB).exists());
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn unconfigured_detects_app_default_catalog() {
        let app_dir = temp_dir("app");
        make_catalog(&app_dir.join("catalog"), 1).await;
        let status = status_at(&app_dir, &SettingsFile::default(), true).await;
        assert_eq!(status.state, "ok");
        assert_eq!(status.source, "app-default");
        assert!(!status.configured);
        assert_eq!(status.titles, 1);
        std::fs::remove_dir_all(&app_dir).unwrap();
    }

    #[tokio::test]
    async fn garbage_catalog_is_invalid_and_not_rewritten() {
        let app_dir = temp_dir("app");
        let data_dir = temp_dir("data");
        std::fs::write(data_dir.join(CATALOG_DB), b"this is not sqlite").unwrap();
        let settings = SettingsFile {
            storage_dir: Some(data_dir.to_string_lossy().to_string()),
            ..Default::default()
        };
        let status = status_at(&app_dir, &settings, true).await;
        assert_eq!(status.state, "invalid");
        assert!(!status.is_sqlite);
        assert_eq!(
            std::fs::read(data_dir.join(CATALOG_DB)).unwrap(),
            b"this is not sqlite"
        );
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn select_catalog_rejects_missing_and_invalid_without_creating() {
        let app_dir = temp_dir("app");
        let empty = temp_dir("empty");

        let missing = select_catalog_at(&app_dir, &empty.to_string_lossy()).await;
        assert!(missing.is_err());
        assert!(!empty.join(CATALOG_DB).exists());
        assert!(!app_dir.join("catalog").join(CATALOG_DB).exists());

        let bad = temp_dir("bad");
        std::fs::write(bad.join(CATALOG_DB), b"garbage").unwrap();
        assert!(select_catalog_at(&app_dir, &bad.to_string_lossy()).await.is_err());
        assert_eq!(std::fs::read(bad.join(CATALOG_DB)).unwrap(), b"garbage");

        let valid = temp_dir("valid");
        make_catalog(&valid, 3).await;
        let status = select_catalog_at(&app_dir, &valid.to_string_lossy())
            .await
            .unwrap();
        assert_eq!(status.state, "ok");
        assert_eq!(status.titles, 3);
        let saved = settings::load_settings(&app_dir);
        assert_eq!(
            saved.storage_dir.as_deref(),
            Some(valid.to_string_lossy().as_ref())
        );

        // A nested "Catalog" layout is also accepted.
        let nested = temp_dir("nested");
        make_catalog(&nested.join("Catalog"), 1).await;
        let nested_status = select_catalog_at(&app_dir, &nested.to_string_lossy())
            .await
            .unwrap();
        assert_eq!(nested_status.catalog_dir, nested.join("Catalog").to_string_lossy());

        std::fs::remove_dir_all(&app_dir).unwrap();
        for dir in [&empty, &bad, &valid, &nested] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[tokio::test]
    async fn backup_catalog_creates_verified_copy_and_keeps_source() {
        let data_dir = temp_dir("data");
        let db_path = make_catalog(&data_dir, 3).await;
        let before = std::fs::read(&db_path).unwrap();
        let backup_dir = data_dir.join(CATALOG_BACKUPS_DIR);

        let result = backup_catalog_at(&db_path, &backup_dir).await.unwrap();
        assert!(result.integrity_ok);
        assert_eq!(result.titles, 3);
        assert!(result.size_bytes > 0);
        assert_eq!(result.sha256.len(), 64);
        let backup_path = PathBuf::from(&result.path);
        assert!(backup_path.is_file());
        assert!(backup_path.starts_with(&backup_dir));

        let pool = open_ro(&backup_path).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM titles")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 3);
        let _ = pool.close().await;

        assert_eq!(before, std::fs::read(&db_path).unwrap());
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn volume_identity_mismatch_blocks_catalog_use() {
        let app_dir = temp_dir("app");
        let data_dir = temp_dir("data");
        make_catalog(&data_dir, 1).await;
        let root = volume_root_of(&data_dir);
        let probe = super::super::disk_identity::probe_root(&root);
        if !(probe.identity_confirmed || identity_is_stable(&probe.stable_id)) {
            std::fs::remove_dir_all(&app_dir).unwrap();
            std::fs::remove_dir_all(&data_dir).unwrap();
            return;
        }
        let settings = SettingsFile {
            storage_dir: Some(data_dir.to_string_lossy().to_string()),
            storage_volume_id: Some("vol:definitely-not-this-volume".to_string()),
            ..Default::default()
        };
        let location = resolve_catalog(&app_dir, &settings);
        assert_eq!(location.state, "volume_mismatch");

        // Binding must refuse while the saved identity still points at another
        // volume. The test supplies the settings explicitly because a source
        // checkout can expose a discoverable project catalog.
        settings::save_settings(&app_dir, &settings).unwrap();
        let bound = bind_volume_at(&app_dir).await;
        assert!(bound.is_err(), "a volume mismatch must block binding");
        let selected = select_catalog_at(&app_dir, &data_dir.to_string_lossy())
            .await
            .unwrap();
        assert_eq!(selected.state, "ok");
        assert!(selected.saved_volume_id.is_some());
        assert_eq!(selected.volume_matches, Some(true));

        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    fn snapshot_with(stable_id: &str, confirmed: bool) -> super::super::disk_identity::VolumeSnapshot {
        super::super::disk_identity::VolumeSnapshot {
            stable_id: stable_id.to_string(),
            identity_confirmed: confirmed,
            connected: true,
            ..Default::default()
        }
    }

    fn free_drive_letter_path(tag: &str) -> Option<PathBuf> {
        #[cfg(windows)]
        {
            for letter in b'A'..=b'Z' {
                let root = PathBuf::from(format!("{}:\\", letter as char));
                if !root.exists() {
                    return Some(root.join(format!("exo-{tag}-{}", uuid::Uuid::new_v4().simple())));
                }
            }
            None
        }
        #[cfg(not(windows))]
        {
            let _ = tag;
            None
        }
    }

    #[tokio::test]
    async fn saved_identity_matching_allows_catalog_use() {
        let app_dir = temp_dir("app");
        let data_dir = temp_dir("data");
        make_catalog(&data_dir, 1).await;
        let settings = SettingsFile {
            storage_dir: Some(data_dir.to_string_lossy().to_string()),
            storage_volume_id: Some("vol:saved-match".to_string()),
            ..Default::default()
        };
        let location = resolve_catalog_using(
            &app_dir,
            &settings,
            |_| snapshot_with("vol:saved-match", true),
            &[],
        );
        assert_eq!(location.state, "ok");
        assert_eq!(location.dir, data_dir);
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn saved_identity_mismatch_blocks_catalog_use() {
        let app_dir = temp_dir("app");
        let data_dir = temp_dir("data");
        make_catalog(&data_dir, 1).await;
        let settings = SettingsFile {
            storage_dir: Some(data_dir.to_string_lossy().to_string()),
            storage_volume_id: Some("vol:saved-one".to_string()),
            ..Default::default()
        };
        let location = resolve_catalog_using(
            &app_dir,
            &settings,
            |_| snapshot_with("vol:other-disk", true),
            &[],
        );
        assert_eq!(location.state, "volume_mismatch");
        assert_eq!(check_saved_identity("vol:a", &snapshot_with("vol:b", true)), SavedIdentityCheck::Mismatch);
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn saved_identity_with_unavailable_current_identity_fails_closed() {
        let app_dir = temp_dir("app");
        let data_dir = temp_dir("data");
        make_catalog(&data_dir, 1).await;
        let settings = SettingsFile {
            storage_dir: Some(data_dir.to_string_lossy().to_string()),
            storage_volume_id: Some("vol:saved-one".to_string()),
            ..Default::default()
        };
        // Unknown stable id, identity not confirmed -> must fail closed.
        let unknown = resolve_catalog_using(
            &app_dir,
            &settings,
            |_| snapshot_with("unknown:c:\\", false),
            &[],
        );
        assert_eq!(unknown.state, "volume_unverified");
        assert_ne!(unknown.state, "ok");
        // Empty stable id is also unavailable.
        let empty = resolve_catalog_using(
            &app_dir,
            &settings,
            |_| snapshot_with("", false),
            &[],
        );
        assert_eq!(empty.state, "volume_unverified");
        assert_eq!(
            check_saved_identity("vol:a", &snapshot_with("unknown:x:\\", false)),
            SavedIdentityCheck::Unavailable
        );
        // The catalog file itself must never be modified by resolution.
        assert!(data_dir.join(CATALOG_DB).is_file());
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn offline_drive_is_reported_and_never_falls_back() {
        let Some(configured) = free_drive_letter_path("offline") else {
            return;
        };
        let app_dir = temp_dir("app");
        // A catalog in the app default must never replace the offline drive.
        make_catalog(&app_dir.join("catalog"), 4).await;
        let settings = SettingsFile {
            storage_dir: Some(configured.to_string_lossy().to_string()),
            storage_volume_id: Some("vol:offline-disk".to_string()),
            ..Default::default()
        };
        let location = resolve_catalog_using(
            &app_dir,
            &settings,
            |_| snapshot_with("vol:offline-disk", true),
            &[],
        );
        assert_eq!(location.state, "offline");
        assert_eq!(location.dir, configured);
        assert!(location.configured);
        let status = status_at(&app_dir, &settings, false).await;
        assert_eq!(status.state, "offline");
        assert_eq!(status.titles, 0);
        assert!(!status.catalog_exists);
        std::fs::remove_dir_all(&app_dir).unwrap();
    }

    #[tokio::test]
    async fn changed_drive_letter_with_same_identity_remaps_catalog() {
        let Some(old_dir) = free_drive_letter_path("olddrive") else {
            return;
        };
        // Configured path: <missing letter>:\Archive\data
        let configured = old_dir.parent().unwrap().to_path_buf().join("Archive").join("data");
        let new_root = temp_dir("newroot");
        let remapped_dir = new_root.join("Archive").join("data");
        make_catalog(&remapped_dir, 2).await;
        let app_dir = temp_dir("app");
        let settings = SettingsFile {
            storage_dir: Some(configured.to_string_lossy().to_string()),
            storage_volume_id: Some("vol:moved-disk".to_string()),
            ..Default::default()
        };
        let candidates = vec![(new_root.clone(), "vol:moved-disk".to_string())];
        let location = resolve_catalog_using(
            &app_dir,
            &settings,
            |_| snapshot_with("vol:moved-disk", true),
            &candidates,
        );
        assert_eq!(location.state, "ok");
        assert_eq!(location.dir, remapped_dir);
        assert_eq!(location.source, "configured-remapped");

        // Pure remap helper keeps the path tail.
        assert_eq!(
            remap_catalog_dir(
                Path::new(r"E:\Archive\data"),
                "vol:moved-disk",
                &[(PathBuf::from(r"J:\"), "vol:moved-disk".to_string())]
            ),
            Some(PathBuf::from(r"J:\Archive\data"))
        );
        // A candidate with another identity is never used.
        assert_eq!(
            remap_catalog_dir(
                Path::new(r"E:\Archive\data"),
                "vol:moved-disk",
                &[(PathBuf::from(r"J:\"), "vol:other".to_string())]
            ),
            None
        );
        std::fs::remove_dir_all(&app_dir).unwrap();
        std::fs::remove_dir_all(&new_root).unwrap();
    }

    async fn make_db_without_titles(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(CATALOG_DB);
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        sqlx::raw_sql("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT)")
            .execute(&pool)
            .await
            .unwrap();
        let _ = pool.close().await;
        path
    }

    #[tokio::test]
    async fn backup_fails_without_titles_table_and_cleans_up() {
        let data_dir = temp_dir("data-notitles");
        let db_path = make_db_without_titles(&data_dir).await;
        let before = std::fs::read(&db_path).unwrap();
        let backup_dir = data_dir.join(CATALOG_BACKUPS_DIR);
        let result = backup_catalog_at(&db_path, &backup_dir).await;
        assert!(result.is_err());
        let leftovers: Vec<_> = std::fs::read_dir(&backup_dir)
            .map(|entries| entries.flatten().collect())
            .unwrap_or_default();
        assert!(leftovers.is_empty(), "incomplete backup must be removed");
        assert_eq!(before, std::fs::read(&db_path).unwrap());
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn backup_missing_source_creates_nothing() {
        let data_dir = temp_dir("data-missing");
        let db_path = data_dir.join(CATALOG_DB);
        let backup_dir = data_dir.join(CATALOG_BACKUPS_DIR);
        let result = backup_catalog_at(&db_path, &backup_dir).await;
        assert!(result.is_err());
        assert!(!backup_dir.exists());
        std::fs::remove_dir_all(&data_dir).unwrap();
    }

    #[tokio::test]
    async fn backup_verification_rejects_title_count_mismatch() {
        let data_dir = temp_dir("data-mismatch");
        let db_path = make_catalog(&data_dir, 3).await;
        let before = std::fs::read(&db_path).unwrap();
        // Correct count passes.
        let ok = verify_backup_target(&db_path, 3).await.unwrap();
        assert!(ok.0 > 0);
        assert_eq!(ok.1.len(), 64);
        // Wrong count fails and the caller-side cleanup removes the copy.
        let bad_dir = temp_dir("data-mismatch-copy");
        let copy = bad_dir.join("copy.sqlite3");
        std::fs::copy(&db_path, &copy).unwrap();
        let result = verify_backup_target(&copy, 5).await;
        assert!(result.is_err());
        let _ = std::fs::remove_file(&copy);
        assert!(!copy.exists());
        assert_eq!(before, std::fs::read(&db_path).unwrap());
        std::fs::remove_dir_all(&data_dir).unwrap();
        std::fs::remove_dir_all(&bad_dir).unwrap();
    }
}
