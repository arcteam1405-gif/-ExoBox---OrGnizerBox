//! ابزارهای مسیر ویندوز: بررسی واقعی وجود مسیر مبدأ و باز کردن پوشه در Explorer.
//!
//! این فرمان‌ها جایگزین فرض‌های وب‌مانند (File API) هستند و وضعیت واقعی دیسک را
//! برمی‌گردانند تا «مسیر مبدأ در دسترس نیست» با تشخیص دقیق نمایش داده شود.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::state::{db_error, AppState};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathStatus {
    pub path: String,
    pub exists: bool,
    pub is_directory: bool,
    pub is_file: bool,
    /// available | missing | offline | permission_denied | unknown
    pub state: String,
    pub message: String,
    pub size_bytes: Option<u64>,
    pub modified_ms: Option<i64>,
}

/// Root of the volume/drive that owns a path (for example `J:\`).
fn volume_root_of(path: &Path) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(prefix)) = path.components().next() {
            return match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    Some(PathBuf::from(format!("{}:\\", letter as char)))
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    let mut root = std::ffi::OsString::from(r"\\");
                    root.push(server);
                    root.push("\\");
                    root.push(share);
                    Some(PathBuf::from(root))
                }
                _ => Some(PathBuf::from(prefix.as_os_str())),
            };
        }
    }
    let _ = path;
    None
}

/// True when the path lives on a drive/volume that is not present now.
fn drive_unavailable(path: &Path) -> Option<String> {
    let root = volume_root_of(path)?;
    if root.exists() {
        None
    } else {
        Some(root.to_string_lossy().to_string())
    }
}

/// Map a failed path check to a stable state and a Persian message.
fn classify_failure(
    trimmed: &str,
    error: &std::io::Error,
    missing_drive: Option<&str>,
) -> (String, String) {
    if let Some(root) = missing_drive {
        return (
            "offline".to_string(),
            format!(
                "درایو یا هارد {root} در دسترس نیست (آفلاین یا جدا شده). فایل: {trimmed}"
            ),
        );
    }
    match error.kind() {
        std::io::ErrorKind::NotFound => (
            "missing".to_string(),
            format!("فایل یا پوشه والد وجود ندارد یا حذف شده است: {trimmed}"),
        ),
        std::io::ErrorKind::PermissionDenied => (
            "permission_denied".to_string(),
            format!("دسترسی به این مسیر مجاز نیست: {trimmed}"),
        ),
        _ => (
            "unknown".to_string(),
            format!("وضعیت مسیر قابل تشخیص نیست ({error}): {trimmed}"),
        ),
    }
}

fn inspect_one(raw: &str) -> PathStatus {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PathStatus {
            path: String::new(),
            exists: false,
            is_directory: false,
            is_file: false,
            state: "missing".to_string(),
            message: "مسیری برای این اثر ثبت نشده است.".to_string(),
            size_bytes: None,
            modified_ms: None,
        };
    }

    let path = PathBuf::from(trimmed);
    match std::fs::metadata(&path) {
        Ok(metadata) => {
            let is_directory = metadata.is_dir();
            let is_file = metadata.is_file();
            let modified_ms = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_millis() as i64);
            PathStatus {
                path: trimmed.to_string(),
                exists: true,
                is_directory,
                is_file,
                state: "available".to_string(),
                message: if is_directory {
                    "پوشه در دسترس است.".to_string()
                } else {
                    "فایل در دسترس است.".to_string()
                },
                size_bytes: if is_file { Some(metadata.len()) } else { None },
                modified_ms,
            }
        }
        Err(error) => {
            let missing_drive = drive_unavailable(&path);
            let (state, message) = classify_failure(trimmed, &error, missing_drive.as_deref());
            PathStatus {
                path: trimmed.to_string(),
                exists: false,
                is_directory: false,
                is_file: false,
                state,
                message,
                size_bytes: None,
                modified_ms: None,
            }
        }
    }
}

/// Validate a path before Explorer is started. Returns a precise Persian error
/// instead of silently opening another folder.
fn validate_reveal_target(raw: &str) -> Result<PathBuf, String> {
    let cleaned = raw.trim();
    if cleaned.is_empty() {
        return Err("مسیری برای باز کردن مشخص نیست.".to_string());
    }
    let status = inspect_one(cleaned);
    if status.exists {
        return Ok(PathBuf::from(cleaned));
    }
    Err(match status.state.as_str() {
        "offline" => format!(
            "درایو یا هارد آفلاین است؛ ابتدا آن را وصل کنید. {}",
            status.message
        ),
        "missing" => format!(
            "پوشه یا فایل روی دیسک وجود ندارد؛ مسیر قدیمی یا حذف شده است. {}",
            status.message
        ),
        "permission_denied" => format!("دسترسی به مسیر مجاز نیست. {}", status.message),
        _ => status.message,
    })
}

/// بررسی دسته‌ای مسیرها؛ فرانت یک‌بار برای کل کتابخانه صدا می‌زند.
#[tauri::command]
pub fn inspect_paths(paths: Vec<String>) -> Vec<PathStatus> {
    paths.iter().map(|path| inspect_one(path)).collect()
}

#[tauri::command]
pub fn inspect_path(path: String) -> PathStatus {
    inspect_one(&path)
}

/// باز کردن مسیر در Explorer ویندوز (یا فایل‌منیجر سیستم).
/// فایل موجود در Explorer انتخاب می‌شود؛ پوشه موجود باز می‌شود؛ مسیر ناموجود
/// یا درایو آفلاین با خطای فارسی و دقیق برگردانده می‌شود.
#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let target = validate_reveal_target(&path)?;
    let target = target.as_path();

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = Command::new("explorer.exe");
        if target.is_file() {
            // Explorer needs the /select argument quoted as one switch when the
            // path contains spaces or Persian names.
            command.raw_arg(format!("/select,\"{}\"", target.display()));
        } else {
            command.arg(target);
        }
        command.creation_flags(CREATE_NO_WINDOW);
        command
            .spawn()
            .map_err(|error| format!("باز کردن Windows Explorer ناموفق بود: {error}"))?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|error| format!("باز کردن فایل‌منیجر ناموفق بود: {error}"))?;
    }

    Ok(())
}

/// باز کردن یک نشانی وب در مرورگر پیش‌فرض سیستم.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let cleaned = url.trim();
    if !(cleaned.starts_with("http://") || cleaned.starts_with("https://")) {
        return Err("فقط نشانی‌های http و https باز می‌شوند.".to_string());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", cleaned])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| format!("باز کردن مرورگر ناموفق بود: {error}"))?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(cleaned)
            .spawn()
            .map_err(|error| format!("باز کردن مرورگر ناموفق بود: {error}"))?;
    }
    Ok(())
}

/// اصلاح وضعیت «منتقل‌شده»های تقلبی/قدیمی.
///
/// هر آیتمی که در پایگاه‌داده moved است ولی نه پوشه مقصد و نه فایل مقصدش روی
/// دیسک وجود ندارد، به «آماده انتقال» برگردانده می‌شود تا دکمه/برچسب منتقل‌شده
/// هرگز بدون انتقال واقعی نمایش داده نشود.
pub async fn reconcile_moved_inner(pool: &sqlx::SqlitePool) -> Result<Vec<String>, String> {
    let rows = sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
        "SELECT id, target_folder_path, primary_file_path FROM media_items
         WHERE organization_status = 'moved'",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;

    // پوشه فصل‌های منتقل‌شده هم مسیر معتبر محسوب می‌شوند؛ وگرنه سریال سالم
    // به‌اشتباه از «منتقل‌شده» به «آماده» برمی‌گشت.
    let season_rows = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT media_id, folder_path FROM seasons WHERE folder_path IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let mut with_valid_season: HashSet<String> = HashSet::new();
    for (media_id, folder) in season_rows {
        let ok = folder
            .as_deref()
            .map(|path| {
                let trimmed = path.trim();
                !trimmed.is_empty() && Path::new(trimmed).exists()
            })
            .unwrap_or(false);
        if ok {
            with_valid_season.insert(media_id);
        }
    }

    let mut corrected: Vec<String> = Vec::new();
    for (id, folder, primary) in rows {
        let folder_ok = folder
            .as_deref()
            .map(|path| {
                let trimmed = path.trim();
                !trimmed.is_empty() && Path::new(trimmed).exists()
            })
            .unwrap_or(false);
        let primary_ok = primary
            .as_deref()
            .map(|path| {
                let trimmed = path.trim();
                !trimmed.is_empty() && Path::new(trimmed).exists()
            })
            .unwrap_or(false);
        if folder_ok || primary_ok || with_valid_season.contains(&id) {
            continue;
        }
        sqlx::query(
            "UPDATE media_items SET organization_status = 'ready' WHERE id = ?",
        )
        .bind(&id)
        .execute(pool)
        .await
        .map_err(db_error)?;
        corrected.push(id);
    }

    Ok(corrected)
}

/// بررسی وضعیت همه آیتم‌های moved و برگرداندن موارد تقلبی (برای فراخوانی دستی).
#[tauri::command]
pub async fn reconcile_moved_status(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, String> {
    reconcile_moved_inner(&state.pool).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_path_clearly() {
        let status = inspect_one("Z:\\definitely\\missing\\cinematec-test-path");
        assert!(!status.exists);
        assert!(
            status.state == "missing" || status.state == "offline",
            "state={} message={}",
            status.state,
            status.message
        );
        assert!(
            status.message.contains("وجود ندارد")
                || status.message.contains("در دسترس نیست")
                || status.message.contains("پیدا نشد")
        );
    }

    #[test]
    fn detects_existing_temp_file() {
        let path = std::env::temp_dir().join(format!(
            "cinematec-path-test-{}.txt",
            std::process::id()
        ));
        std::fs::write(&path, b"x").unwrap();
        let status = inspect_one(&path.to_string_lossy());
        assert!(status.exists);
        assert!(status.is_file);
        assert_eq!(status.state, "available");
        let _ = std::fs::remove_file(path);
    }

    fn unused_drive_letter() -> Option<char> {
        for letter in ('D'..='Z').rev() {
            let root = format!("{letter}:\\");
            if !Path::new(&root).exists() {
                return Some(letter);
            }
        }
        None
    }

    #[test]
    fn missing_drive_is_reported_offline() {
        let Some(letter) = unused_drive_letter() else {
            return;
        };
        let path = format!("{letter}:\\Movies\\Cloud Girl\\Cloud Girl.mkv");
        let status = inspect_one(&path);
        assert_eq!(status.state, "offline", "message={}", status.message);
        assert!(!status.exists);
    }

    #[test]
    fn reveal_reports_offline_drive_before_explorer() {
        let Some(letter) = unused_drive_letter() else {
            return;
        };
        let path = format!("{letter}:\\Movies\\Cloud Girl\\Cloud Girl.mkv");
        let error = reveal_path(path).expect_err("offline path must be rejected");
        assert!(error.contains("آفلاین"), "message={error}");
    }

    #[test]
    fn reveal_reports_missing_path_without_spawning_explorer() {
        let path = std::env::temp_dir().join(format!(
            "cinematec-missing-{}-cloud-girl.mkv",
            std::process::id()
        ));
        let error = reveal_path(path.to_string_lossy().to_string())
            .expect_err("missing path must be rejected");
        assert!(error.contains("وجود ندارد"), "message={error}");
    }

    #[test]
    fn existing_file_reports_size_and_parent_missing_is_missing() {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-paths-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Cloud Girl.mkv");
        std::fs::write(&file, b"0123456789").unwrap();
        let status = inspect_one(&file.to_string_lossy());
        assert_eq!(status.state, "available");
        assert!(status.is_file);
        assert_eq!(status.size_bytes, Some(10));
        assert!(status.modified_ms.is_some());

        // Deleted file -> missing.
        std::fs::remove_file(&file).unwrap();
        let deleted = inspect_one(&file.to_string_lossy());
        assert_eq!(deleted.state, "missing", "message={}", deleted.message);

        // Parent folder gone -> missing.
        std::fs::remove_dir_all(&dir).unwrap();
        let no_parent = inspect_one(&file.to_string_lossy());
        assert_eq!(no_parent.state, "missing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recreated_path_becomes_available_again() {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-reconnect-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let file = dir.join("movie.mkv");
        assert_eq!(inspect_one(&file.to_string_lossy()).state, "missing");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, b"video").unwrap();
        assert_eq!(inspect_one(&file.to_string_lossy()).state, "available");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failure_kinds_map_to_stable_states() {
        let not_found = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
        let (state, message) = classify_failure("J:\\Movies\\X.mkv", &not_found, None);
        assert_eq!(state, "missing");
        assert!(message.contains("وجود ندارد"));

        let (state, message) =
            classify_failure("J:\\Movies\\X.mkv", &not_found, Some("J:\\"));
        assert_eq!(state, "offline");
        assert!(message.contains("آفلاین"));

        let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let (state, message) = classify_failure("J:\\Movies\\X.mkv", &denied, None);
        assert_eq!(state, "permission_denied");
        assert!(message.contains("دسترسی"));

        let other = std::io::Error::new(std::io::ErrorKind::Other, "broken");
        let (state, message) = classify_failure("J:\\Movies\\X.mkv", &other, None);
        assert_eq!(state, "unknown");
        assert!(message.contains("قابل تشخیص نیست"));
    }

    #[test]
    fn path_with_spaces_and_persian_names_validates_for_reveal() {
        let dir = std::env::temp_dir().join(format!(
            "cinematec space persian {} {}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("فیلم مورد علاقه من.mkv");
        std::fs::write(&file, b"data").unwrap();
        let text = file.to_string_lossy().to_string();
        let status = inspect_one(&text);
        assert_eq!(status.state, "available");
        assert!(validate_reveal_target(&text).is_ok());
        assert!(validate_reveal_target(&dir.to_string_lossy()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reveal_rejects_empty_and_missing_folder() {
        let error = reveal_path("   ".to_string()).expect_err("blank path must fail");
        assert!(error.contains("مشخص نیست"), "message={error}");
        let missing = std::env::temp_dir().join(format!(
            "cinematec-no-such-folder-{}",
            std::process::id()
        ));
        let error = reveal_path(missing.to_string_lossy().to_string())
            .expect_err("missing folder must fail");
        assert!(error.contains("وجود ندارد"), "message={error}");
    }
}
