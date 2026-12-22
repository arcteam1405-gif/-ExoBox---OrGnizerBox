//! ابزارهای مسیر ویندوز: بررسی واقعی وجود مسیر مبدأ و باز کردن پوشه در Explorer.
//!
//! این فرمان‌ها جایگزین فرض‌های وب‌مانند (File API) هستند و وضعیت واقعی دیسک را
//! برمی‌گردانند تا «مسیر مبدأ در دسترس نیست» با تشخیص دقیق نمایش داده شود.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::state::{db_error, AppState};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathStatus {
    pub path: String,
    pub exists: bool,
    pub is_directory: bool,
    pub is_file: bool,
    /// ok | missing | not_a_media_path
    pub state: String,
    pub message: String,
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
        };
    }

    let path = PathBuf::from(trimmed);
    match std::fs::metadata(&path) {
        Ok(metadata) => {
            let is_directory = metadata.is_dir();
            let is_file = metadata.is_file();
            PathStatus {
                path: trimmed.to_string(),
                exists: true,
                is_directory,
                is_file,
                state: "ok".to_string(),
                message: if is_directory {
                    "پوشه مبدأ در دسترس است.".to_string()
                } else {
                    "فایل مبدأ در دسترس است.".to_string()
                },
            }
        }
        Err(error) => {
            let kind = error.kind();
            let message = match kind {
                std::io::ErrorKind::NotFound => {
                    "مسیر مبدأ روی دیسک پیدا نشد (هارد جدا شده یا مسیر قدیمی است)."
                        .to_string()
                }
                std::io::ErrorKind::PermissionDenied => {
                    "دسترسی به مسیر مبدأ مجاز نیست.".to_string()
                }
                _ => format!("مسیر مبدأ در دسترس نیست: {error}"),
            };
            PathStatus {
                path: trimmed.to_string(),
                exists: false,
                is_directory: false,
                is_file: false,
                state: "missing".to_string(),
                message,
            }
        }
    }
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
#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let cleaned = path.trim();
    if cleaned.is_empty() {
        return Err("مسیری برای باز کردن مشخص نیست.".to_string());
    }
    let target = Path::new(cleaned);
    if !target.exists() {
        return Err(format!(
            "مسیر در دسترس نیست؛ ابتدا هارد یا پوشه را بررسی کنید: {cleaned}"
        ));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = Command::new("explorer.exe");
        if target.is_file() {
            command.arg(format!("/select,{}", target.display()));
        } else {
            command.arg(target);
        }
        command.creation_flags(CREATE_NO_WINDOW);
        command
            .spawn()
            .map_err(|error| format!("باز کردن Explorer ناموفق بود: {error}"))?;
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
        assert_eq!(status.state, "missing");
        assert!(status.message.contains("پیدا نشد") || status.message.contains("در دسترس نیست"));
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
        assert_eq!(status.state, "ok");
        let _ = std::fs::remove_file(path);
    }
}
