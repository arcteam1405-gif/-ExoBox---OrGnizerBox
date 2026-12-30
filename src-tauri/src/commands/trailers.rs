//! دانلود خودکار تریلر یوتیوب با yt-dlp و عبور از پروکسی محلی.
//!
//! * yt-dlp از `app_data/bin/yt-dlp.exe`، PATH یا مسیر تنظیمات پیدا می‌شود و
//!   در صورت نبود با فرمان صریح کاربر از انتشار رسمی GitHub دانلود می‌شود.
//! * فرمان‌ها همیشه مخفی اجرا می‌شوند (بدون پنجره کنسول).
//! * خروجی نهایی `trailer.mp4` داخل پوشه فیلم است و پیشرفت با رویداد
//!   `trailer-progress` به رابط کاربری می‌رود.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use tauri::Emitter;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::commands::proxy;
use crate::commands::settings::{load_settings, save_settings};
use crate::state::AppState;

const YTDLP_DOWNLOAD_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const YTDLP_MAX_BYTES: u64 = 120 * 1024 * 1024;
const TRAILER_MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

fn tool_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

pub fn bin_dir(app_dir: &Path) -> PathBuf {
    app_dir.join("bin")
}

pub fn resolve_ytdlp(app_dir: &Path) -> Option<PathBuf> {
    let settings = load_settings(app_dir);
    if let Some(raw) = settings.ytdlp_path.as_deref() {
        let path = PathBuf::from(raw.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(raw) = std::env::var("YTDLP_PATH") {
        let path = PathBuf::from(raw.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    let bundled = bin_dir(app_dir).join(tool_name());
    if bundled.is_file() {
        return Some(bundled);
    }
    if let Ok(path) = std::env::var("PATH") {
        for folder in std::env::split_paths(&path) {
            for name in [tool_name(), "yt-dlp"] {
                let candidate = folder.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

pub fn is_youtube_url(url: &str) -> bool {
    let lower = url.to_lowercase();
    lower.contains("youtube.com/watch")
        || lower.contains("youtube.com/shorts")
        || lower.contains("youtu.be/")
        || lower.contains("youtube-nocookie.com")
        || lower.contains("aparat.com")
}

pub fn is_direct_video_url(url: &str) -> bool {
    let cleaned = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    [".mp4", ".webm", ".m4v", ".mov"]
        .iter()
        .any(|extension| cleaned.ends_with(extension))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDlpStatus {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub proxy_running: bool,
    pub http_proxy: Option<String>,
    pub message: String,
}

fn tool_version(path: &Path) -> Option<String> {
    let mut command = std::process::Command::new(path);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub fn status_of(state: &AppState) -> YtDlpStatus {
    let path = resolve_ytdlp(&state.app_dir);
    let port = proxy::active_http_port(state);
    YtDlpStatus {
        available: path.is_some(),
        version: path.as_deref().and_then(tool_version),
        path: path.map(|value| value.to_string_lossy().to_string()),
        proxy_running: port.is_some(),
        http_proxy: port.map(|port| format!("http://127.0.0.1:{port}")),
        message: if path_is_some(&state.app_dir) {
            "yt-dlp آماده است.".to_string()
        } else {
            "yt-dlp نصب نشده است؛ برای دانلود خودکار تریلر آن را نصب کنید.".to_string()
        },
    }
}

fn path_is_some(app_dir: &Path) -> bool {
    resolve_ytdlp(app_dir).is_some()
}

#[tauri::command]
pub fn ytdlp_status(state: tauri::State<'_, AppState>) -> Result<YtDlpStatus, String> {
    Ok(status_of(&state))
}

/// دانلود yt-dlp.exe رسمی از GitHub؛ فقط با فرمان صریح کاربر اجرا می‌شود.
#[tauri::command]
pub async fn ytdlp_download(state: tauri::State<'_, AppState>) -> Result<YtDlpStatus, String> {
    let folder = bin_dir(&state.app_dir);
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| format!("YTDLP_DIR: ساخت پوشه ابزار ناموفق بود: {error}"))?;

    let response = state
        .http
        .get(YTDLP_DOWNLOAD_URL)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|error| format!("YTDLP_DOWNLOAD: دانلود yt-dlp ناموفق بود: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "YTDLP_DOWNLOAD: دانلود yt-dlp با کد HTTP {} ناموفق بود.",
            response.status().as_u16()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("YTDLP_DOWNLOAD: خواندن فایل ناموفق بود: {error}"))?;
    if bytes.len() as u64 > YTDLP_MAX_BYTES {
        return Err("YTDLP_DOWNLOAD: حجم فایل غیرمنتظره است.".to_string());
    }

    let target = folder.join(tool_name());
    let temporary = folder.join(format!("{}.part", tool_name()));
    tokio::fs::write(&temporary, &bytes)
        .await
        .map_err(|error| format!("YTDLP_WRITE: ذخیره فایل ناموفق بود: {error}"))?;
    if target.exists() {
        let _ = tokio::fs::remove_file(&target).await;
    }
    tokio::fs::rename(&temporary, &target)
        .await
        .map_err(|error| format!("YTDLP_WRITE: جایگزینی فایل ناموفق بود: {error}"))?;

    let mut settings = load_settings(&state.app_dir);
    settings.ytdlp_path = Some(target.to_string_lossy().to_string());
    save_settings(&state.app_dir, &settings)?;

    Ok(status_of(&state))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrailerResult {
    pub ok: bool,
    pub folder_path: String,
    pub trailer_path: Option<String>,
    pub proxy_used: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TrailerProgress {
    folder_path: String,
    media_id: Option<String>,
    percent: f64,
    message: String,
}

fn emit_progress(
    app: &tauri::AppHandle,
    folder: &Path,
    media_id: Option<&str>,
    percent: f64,
    message: &str,
) {
    let _ = app.emit(
        "trailer-progress",
        TrailerProgress {
            folder_path: folder.to_string_lossy().to_string(),
            media_id: media_id.map(str::to_string),
            percent,
            message: message.to_string(),
        },
    );
}

fn parse_percent(line: &str) -> Option<f64> {
    let marker = line.find('%')?;
    let start = line[..marker]
        .rfind(|character: char| !(character.is_ascii_digit() || character == '.'))
        .map(|index| index + 1)
        .unwrap_or(0);
    line[start..marker].trim().parse::<f64>().ok()
}

fn tail(lines: &[String], count: usize) -> String {
    let start = lines.len().saturating_sub(count);
    lines[start..].join(" | ")
}

/// دانلود تریلر یک ویدیوی یوتیوب به `trailer.mp4` داخل پوشه مشخص.
pub async fn download_trailer_to_folder(
    app: tauri::AppHandle,
    state: &AppState,
    folder: &Path,
    trailer_url: &str,
    media_id: Option<&str>,
) -> Result<TrailerResult, String> {
    let folder_display = folder.to_string_lossy().to_string();
    let url = trailer_url.trim();
    if url.is_empty() {
        return Err("TRAILER_URL_MISSING: لینک تریلر خالی است.".to_string());
    }
    if !is_youtube_url(url) {
        return Err("TRAILER_URL_UNSUPPORTED: فقط لینک یوتیوب با yt-dlp دانلود می‌شود.".to_string());
    }
    if !folder.is_dir() {
        return Err(format!(
            "TRAILER_FOLDER_MISSING: پوشه فیلم در دسترس نیست: {}",
            folder.display()
        ));
    }

    let target = folder.join("trailer.mp4");
    if target.is_file() {
        let size = std::fs::metadata(&target).map(|meta| meta.len()).unwrap_or(0);
        if size > 0 {
            return Ok(TrailerResult {
                ok: true,
                folder_path: folder_display,
                trailer_path: Some(target.to_string_lossy().to_string()),
                proxy_used: proxy::active_http_port(state).is_some(),
                message: "تریلر از قبل داخل پوشه فیلم موجود است.".to_string(),
            });
        }
        let _ = std::fs::remove_file(&target);
    }

    let tool = resolve_ytdlp(&state.app_dir).ok_or_else(|| {
        "YTDLP_MISSING: yt-dlp نصب نشده است؛ از تنظیمات دکمه «دانلود yt-dlp» را بزنید."
            .to_string()
    })?;

    let proxy_port = proxy::active_http_port(state);
    emit_progress(&app, folder, media_id, 0.0, "جستجوی تریلر در یوتیوب...");

    let output_template = folder.join("trailer.%(ext)s");
    let mut command = tokio::process::Command::new(&tool);
    command
        .arg("--no-playlist")
        .arg("--no-warnings")
        .arg("--newline")
        .arg("--no-part")
        .arg("--retries")
        .arg("3")
        .arg("--socket-timeout")
        .arg("20")
        .arg("--merge-output-format")
        .arg("mp4")
        .arg("-f")
        .arg("best[ext=mp4][height<=1080]/best[ext=mp4]/bestvideo[ext=mp4][height<=1080]+bestaudio[ext=m4a]/best")
        .arg("-o")
        .arg(&output_template);
    // گزینه‌ها باید قبل از URL بیایند؛ yt-dlp گزینه‌های بعد از آدرس را
    // همیشه به‌عنوان پارامتر آدرس تفسیر می‌کند.
    if let Some(port) = proxy_port {
        command.arg("--proxy").arg(format!("http://127.0.0.1:{port}"));
    }
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("YTDLP_START: اجرای yt-dlp ناموفق بود: {error}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "YTDLP_START: خروجی yt-dlp قابل خواندن نیست.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "YTDLP_START: خطای yt-dlp قابل خواندن نیست.".to_string())?;

    let app_for_log = app.clone();
    let folder_for_log = folder.to_path_buf();
    let media_for_log = media_id.map(str::to_string);
    let stdout_task = tokio::spawn(async move {
        let mut lines: Vec<String> = Vec::new();
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            if let Some(percent) = parse_percent(&line) {
                emit_progress(
                    &app_for_log,
                    &folder_for_log,
                    media_for_log.as_deref(),
                    percent.clamp(0.0, 100.0),
                    "دانلود تریلر از یوتیوب...",
                );
            }
            lines.push(line);
            if lines.len() > 200 {
                lines.remove(0);
            }
        }
        lines
    });

    let stderr_task = tokio::spawn(async move {
        let mut lines: Vec<String> = Vec::new();
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            lines.push(line);
            if lines.len() > 120 {
                lines.remove(0);
            }
        }
        lines
    });

    let status = tokio::time::timeout(Duration::from_secs(900), child.wait())
        .await
        .map_err(|_| "YTDLP_TIMEOUT: دانلود تریلر بیش از ۱۵ دقیقه طول کشید و متوقف شد.".to_string())?
        .map_err(|error| format!("YTDLP_WAIT: انتظار برای yt-dlp ناموفق بود: {error}"))?;

    let stdout_lines = stdout_task.await.unwrap_or_default();
    let stderr_lines = stderr_task.await.unwrap_or_default();

    emit_progress(&app, folder, media_id, 100.0, "پایان دانلود تریلر");

    if !status.success() {
        let details = format!(
            "{} {}",
            tail(&stdout_lines, 4),
            tail(&stderr_lines, 6)
        );
        return Err(format!(
            "YTDLP_FAILED: دانلود تریلر ناموفق بود (کد {}). {}",
            status.code().unwrap_or(-1),
            details.trim()
        ));
    }

    if !target.is_file() {
        // ممکن است yt-dlp خروجی دیگری ساخته باشد؛ فقط mp4 پذیرفته می‌شود.
        let mut alternatives: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(folder) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("trailer.") {
                    alternatives.push(entry.path());
                }
            }
        }
        if let Some(other) = alternatives.first() {
            return Err(format!(
                "YTDLP_FORMAT: خروجی دانلود «{}» است و mp4 نیست؛ ffmpeg را نصب کنید یا فرمت دیگری انتخاب کنید.",
                other.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        return Err(format!(
            "YTDLP_OUTPUT_MISSING: فایل trailer.mp4 ساخته نشد. {}",
            tail(&stdout_lines, 4)
        ));
    }

    let size = std::fs::metadata(&target).map(|meta| meta.len()).unwrap_or(0);
    if size == 0 || size > TRAILER_MAX_BYTES {
        let _ = std::fs::remove_file(&target);
        return Err("YTDLP_OUTPUT_INVALID: حجم فایل تریلر نامعتبر است.".to_string());
    }
    // تریلر تازه تحت مدیریت برنامه: کوچک‌تر از 20,000,000 بایت حفظ، بزرگ‌تر بهینه.
    match crate::commands::trailer_opt::optimize_new_trailer(&target, folder) {
        Ok(Some(optimized)) => {
            let _ = std::fs::remove_file(&target);
            if let Err(error) = std::fs::rename(&optimized, &target) {
                let _ = std::fs::remove_file(&optimized);
                return Err(format!("TRAILER_OPTIMIZE: جایگزینی تریلر بهینه‌شده ناموفق بود: {error}"));
            }
        }
        Ok(None) => {}
        Err(error) => {
            let _ = std::fs::remove_file(&target);
            return Err(format!("TRAILER_OPTIMIZE: {error}"));
        }
    }
    let final_size = std::fs::metadata(&target).map(|meta| meta.len()).unwrap_or(0);
    if final_size >= crate::commands::trailer_opt::TRAILER_OUTPUT_LIMIT_BYTES {
        let _ = std::fs::remove_file(&target);
        return Err("TRAILER_OPTIMIZE: خروجی تریلر هنوز بزرگ‌تر از حد مجاز است.".to_string());
    }

    Ok(TrailerResult {
        ok: true,
        folder_path: folder_display,
        trailer_path: Some(target.to_string_lossy().to_string()),
        proxy_used: proxy_port.is_some(),
        message: if proxy_port.is_some() {
            "تریلر با yt-dlp از طریق پروکسی محلی دانلود شد.".to_string()
        } else {
            "تریلر با yt-dlp دانلود شد.".to_string()
        },
    })
}

/// دانلود تریلر به یک پوشه مشخص (برای کاندیدهای تازه‌منتقل‌شده از پوشه خام).
#[tauri::command]
pub async fn download_trailer_to_path(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    folder_path: String,
    trailer_url: String,
) -> Result<TrailerResult, String> {
    let folder = PathBuf::from(folder_path);
    download_trailer_to_folder(app, &state, &folder, &trailer_url, None).await
}

/// دانلود تریلر برای یک اثر موجود در کتابخانه (پوشه مقصد یا پوشه هارد).
#[tauri::command]
pub async fn download_trailer_for_media(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<TrailerResult, String> {
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let folder = if let Some(folder) = item
        .target_folder_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        PathBuf::from(folder)
    } else {
        let drives = crate::commands::drives::list_drives_inner(&state.pool).await?;
        let drive = drives
            .iter()
            .find(|drive| item.drive_id.as_deref() == Some(drive.id.as_str()))
            .ok_or_else(|| {
                "TRAILER_FOLDER_UNKNOWN: پوشه این اثر مشخص نیست؛ ابتدا آن را به هارد منتقل کنید."
                    .to_string()
            })?;
        let plan = crate::commands::drives::build_plan_for_drive(&item, drive);
        PathBuf::from(&drive.root_label).join(plan.relative_folder_path.replace(
            '/',
            std::path::MAIN_SEPARATOR_STR,
        ))
    };

    let url = item.trailer_url.trim().to_string();
    let result = download_trailer_to_folder(app, &state, &folder, &url, Some(&media_id)).await?;

    if let Some(path) = result.trailer_path.as_deref() {
        sqlx::query("UPDATE media_items SET trailer_path = ? WHERE id = ?")
            .bind(path)
            .bind(&media_id)
            .execute(&state.pool)
            .await
            .map_err(crate::state::db_error)?;
    }

    Ok(result)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalTrailer {
    pub path: String,
    pub url: String,
}

fn store_folder_name(media_id: &str) -> String {
    let cleaned: String = media_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        "media".to_string()
    } else {
        cleaned
    }
}

/// دانلود خودکار تریلر یوتیوب/آپارات به داده‌ی برنامه (`preview/store/<media_id>`)
/// وقتی تریلر محلی وجود ندارد. اگر yt-dlp نصب نباشد یا لینک پشتیبانی نشود،
/// بدون خطا `None` برمی‌گرداند تا پخش از مسیر قبلی ادامه پیدا کند.
#[tauri::command]
pub async fn ensure_local_trailer(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<Option<LocalTrailer>, String> {
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    // فقط تریلر معتبر (طبق همان اعتبارسنجی پخش) قابل استفاده مجدد است؛ ارجاع
    // اشتباهی به فایل قسمت/اصلی هرگز به‌عنوان تریلر محلی به پخش داده نمی‌شود.
    let settings = load_settings(&state.app_dir);
    let catalog_dir = crate::commands::organizer::resolve_catalog_dir(&state.app_dir, &settings).ok();
    let sources = crate::commands::playback::collect_sources(&item, catalog_dir.as_deref());
    if let Some(existing) = sources.trailer_path.as_deref() {
        let url = crate::commands::media_server::stream_url_for(Path::new(existing))
            .await
            .unwrap_or_else(|| existing.to_string());
        return Ok(Some(LocalTrailer {
            path: existing.to_string(),
            url,
        }));
    }
    let url = item.trailer_url.trim().to_string();
    if url.is_empty() || !is_youtube_url(&url) {
        return Ok(None);
    }
    if resolve_ytdlp(&state.app_dir).is_none() {
        return Ok(None);
    }
    let folder = state
        .app_dir
        .join("preview")
        .join("store")
        .join(store_folder_name(&media_id));
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("TRAILER_STORE: ساخت پوشه تریلر ناموفق بود: {error}"))?;
    let result = download_trailer_to_folder(app, &state, &folder, &url, Some(&media_id)).await?;
    let Some(path) = result.trailer_path.clone() else {
        return Ok(None);
    };
    sqlx::query("UPDATE media_items SET trailer_path = ? WHERE id = ?")
        .bind(&path)
        .bind(&media_id)
        .execute(&state.pool)
        .await
        .map_err(crate::state::db_error)?;
    let stream_url = crate::commands::media_server::stream_url_for(Path::new(&path))
        .await
        .unwrap_or_else(|| path.clone());
    Ok(Some(LocalTrailer {
        path,
        url: stream_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_youtube_urls() {
        assert!(is_youtube_url("https://www.youtube.com/watch?v=abc"));
        assert!(is_youtube_url("https://youtu.be/abc"));
        assert!(!is_youtube_url("https://example.com/trailer.mp4"));
    }

    #[test]
    fn parses_download_percentage() {
        assert_eq!(parse_percent("[download]  42.5% of 10MiB"), Some(42.5));
        assert_eq!(parse_percent("[download] 100% of 10MiB"), Some(100.0));
        assert_eq!(parse_percent("[info] Downloading"), None);
    }
}
