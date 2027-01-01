//! اجرای واقعی FFprobe برای اسکن و کش پایدار نتایج در SQLite.
//!
//! * هر فایل با (مسیر، اندازه، زمان تغییر) کش می‌شود؛ اسکن مجدد فایل بدون تغییر
//!   دوباره FFprobe را اجرا نمی‌کند.
//! * هم‌زمانی Probe با Semaphore محدود می‌شود (حداکثر یک Probe برای هر دستگاه در
//!   آغاز کار؛ مقدار پیش‌فرض ۲).
//! * تعداد اجرای واقعی FFprobe با شمارنده اتمی ثبت می‌شود.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::commands::trailer_opt::resolve_tool;
use crate::commands::video_role::ProbeSummary;
use crate::state::db_error;

/// حداکثر Probe هم‌زمان در آغاز اسکن (یک Probe برای هر دستگاه).
pub const PROBE_CONCURRENCY: usize = 2;
const PROBE_TIMEOUT_SECS: u64 = 30;

static FFPROBE_RUNS: AtomicU64 = AtomicU64::new(0);

// Different scanner tests run concurrently on separate synthetic folders.
// Count actual process launches in each fixture, including cache misses.
#[cfg(test)]
static TEST_PROBES: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub fn executions_under(root: &Path) -> usize {
    TEST_PROBES.lock().unwrap().iter().filter(|p|p.starts_with(root)).count()
}

/// تعداد واقعی اجرای FFprobe از ابتدای اجرای برنامه (برای تست و بنچمارک).
pub fn ffprobe_execution_count() -> u64 {
    FFPROBE_RUNS.load(Ordering::SeqCst)
}

pub fn reset_ffprobe_execution_count() {
    FFPROBE_RUNS.store(0, Ordering::SeqCst);
}

fn limiter() -> &'static tokio::sync::Semaphore {
    static LIMITER: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
    LIMITER.get_or_init(|| tokio::sync::Semaphore::new(PROBE_CONCURRENCY))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoProbeInfo {
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub has_video_stream: bool,
    pub has_audio_stream: bool,
    pub container: Option<String>,
    pub rotation: Option<i32>,
    pub file_size: u64,
    pub failed: bool,
    #[serde(default)]
    pub audio_languages: Vec<String>,
    #[serde(default)]
    pub subtitle_languages: Vec<String>,
}

impl VideoProbeInfo {
    pub fn summary(&self) -> ProbeSummary {
        ProbeSummary {
            duration_secs: self.duration_secs,
            has_video_stream: self.has_video_stream,
            has_audio_stream: self.has_audio_stream,
            width: self.width,
            height: self.height,
            audio_languages: self.audio_languages.clone(),
            subtitle_languages: self.subtitle_languages.clone(),
            failed: self.failed,
        }
    }
}

/// Normalize an FFprobe stream language tag; unknown/undefined values are skipped.
pub fn normalize_stream_language(raw: &str) -> Option<String> {
    let lower = raw.trim().to_lowercase();
    match lower.as_str() {
        "" | "und" | "unknown" | "zxx" | "mis" => None,
        "fa" | "fas" | "per" | "persian" | "farsi" => Some("farsi".to_string()),
        "en" | "eng" | "english" => Some("english".to_string()),
        other if other.len() <= 12 && other.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_') => {
            Some(other.to_string())
        }
        _ => None,
    }
}

/// Read the language tag from an FFprobe stream object when present.
pub fn stream_language(stream: &serde_json::Value) -> Option<String> {
    let tags = stream.get("tags")?.as_object()?;
    for (key, value) in tags {
        if key.eq_ignore_ascii_case("language") {
            if let Some(text) = value.as_str() {
                return normalize_stream_language(text);
            }
        }
    }
    None
}

fn push_language(list: &mut Vec<String>, language: Option<String>) {
    if let Some(language) = language {
        if !list.contains(&language) {
            list.push(language);
        }
    }
}

fn parse_language_list(raw: Option<String>) -> Vec<String> {
    raw.and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default()
}

pub async fn ensure_cache_table(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS video_probe_cache (
            path TEXT PRIMARY KEY,
            size_bytes INTEGER NOT NULL,
            modified_ms INTEGER NOT NULL,
            duration_secs REAL,
            width INTEGER,
            height INTEGER,
            video_codec TEXT,
            audio_codec TEXT,
            has_video INTEGER NOT NULL DEFAULT 0,
            has_audio INTEGER NOT NULL DEFAULT 0,
            container TEXT,
            rotation INTEGER,
            failed INTEGER NOT NULL DEFAULT 0,
            audio_languages TEXT,
            subtitle_languages TEXT,
            probed_at INTEGER NOT NULL
        )",
    )
    .execute(pool)
    .await
    .map_err(db_error)?;
    // Additive migration for existing local probe cache databases.
    let _ = sqlx::raw_sql("ALTER TABLE video_probe_cache ADD COLUMN audio_languages TEXT")
        .execute(pool)
        .await;
    let _ = sqlx::raw_sql("ALTER TABLE video_probe_cache ADD COLUMN subtitle_languages TEXT")
        .execute(pool)
        .await;
    Ok(())
}

fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn parse_rotation(stream: &serde_json::Value) -> Option<i32> {
    if let Some(list) = stream.get("side_data_list").and_then(|v| v.as_array()) {
        for item in list {
            if let Some(rotation) = item.get("rotation").and_then(|v| v.as_f64()) {
                return Some(rotation.round() as i32);
            }
        }
    }
    stream
        .get("tags")
        .and_then(|tags| tags.get("rotate"))
        .and_then(|v| v.as_str())
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .map(|v| v.round() as i32)
}

/// اجرای واقعی FFprobe و استخراج متادیتای ویدئو. نبود ابزار یا خطای Probe با
/// `failed=true` برمی‌گردد تا اسکنر به مسیر نام‌محور برگردد.
pub async fn probe_file_full(path: &Path, file_size: u64) -> VideoProbeInfo {
    let Some(ffprobe) = resolve_tool("ffprobe") else {
        return VideoProbeInfo {
            file_size,
            failed: true,
            ..Default::default()
        };
    };
    let _permit = limiter().acquire().await.ok();
    FFPROBE_RUNS.fetch_add(1, Ordering::SeqCst);
    #[cfg(test)]
    TEST_PROBES.lock().unwrap().push(path.to_path_buf());
    let mut command = tokio::process::Command::new(ffprobe);
    command.kill_on_drop(true);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(path);
    let output = match tokio::time::timeout(
        Duration::from_secs(PROBE_TIMEOUT_SECS),
        command.output(),
    )
    .await
    {
        Ok(Ok(output)) => output,
        _ => {
            return VideoProbeInfo {
                file_size,
                failed: true,
                ..Default::default()
            }
        }
    };
    if !output.status.success() {
        return VideoProbeInfo {
            file_size,
            failed: true,
            ..Default::default()
        };
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
        return VideoProbeInfo {
            file_size,
            failed: true,
            ..Default::default()
        };
    };

    let mut has_video = false;
    let mut has_audio = false;
    let mut width = None;
    let mut height = None;
    let mut video_codec = None;
    let mut audio_codec = None;
    let mut rotation = None;
    let mut stream_duration: Option<f64> = None;
    let mut audio_languages: Vec<String> = Vec::new();
    let mut subtitle_languages: Vec<String> = Vec::new();

    if let Some(streams) = value.get("streams").and_then(|v| v.as_array()) {
        for stream in streams {
            let kind = stream
                .get("codec_type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if kind == "video" {
                let is_cover = stream
                    .get("disposition")
                    .and_then(|d| d.get("attached_pic"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    == 1;
                if is_cover {
                    continue;
                }
                has_video = true;
                width = stream
                    .get("width")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                height = stream
                    .get("height")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                video_codec = stream
                    .get("codec_name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if rotation.is_none() {
                    rotation = parse_rotation(stream);
                }
            } else if kind == "audio" {
                has_audio = true;
                push_language(&mut audio_languages, stream_language(stream));
                if audio_codec.is_none() {
                    audio_codec = stream
                        .get("codec_name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                }
            } else if kind == "subtitle" {
                push_language(&mut subtitle_languages, stream_language(stream));
            }
            if stream_duration.is_none() {
                if let Some(raw) = stream.get("duration").and_then(|v| v.as_str()) {
                    if let Ok(d) = raw.trim().parse::<f64>() {
                        if d.is_finite() && d > 0.0 {
                            stream_duration = Some(d);
                        }
                    }
                }
            }
        }
    }

    let format = value.get("format");
    let container_duration = format
        .and_then(|f| f.get("duration"))
        .and_then(|v| v.as_str())
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let container = format
        .and_then(|f| f.get("format_name"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let format_size = format
        .and_then(|f| f.get("size"))
        .and_then(|v| v.as_str())
        .and_then(|raw| raw.trim().parse::<u64>().ok());

    VideoProbeInfo {
        duration_secs: container_duration.or(stream_duration),
        width,
        height,
        video_codec,
        audio_codec,
        has_video_stream: has_video,
        has_audio_stream: has_audio,
        container,
        rotation,
        file_size: format_size.unwrap_or(file_size),
        failed: !has_video,
        audio_languages,
        subtitle_languages,
    }
}

fn row_to_info(row: &sqlx::sqlite::SqliteRow, file_size: u64) -> VideoProbeInfo {
    VideoProbeInfo {
        duration_secs: row.try_get::<Option<f64>, _>("duration_secs").ok().flatten(),
        width: row
            .try_get::<Option<i64>, _>("width")
            .ok()
            .flatten()
            .map(|v| v as u32),
        height: row
            .try_get::<Option<i64>, _>("height")
            .ok()
            .flatten()
            .map(|v| v as u32),
        video_codec: row.try_get::<Option<String>, _>("video_codec").ok().flatten(),
        audio_codec: row.try_get::<Option<String>, _>("audio_codec").ok().flatten(),
        has_video_stream: row.try_get::<i64, _>("has_video").unwrap_or(0) != 0,
        has_audio_stream: row.try_get::<i64, _>("has_audio").unwrap_or(0) != 0,
        container: row.try_get::<Option<String>, _>("container").ok().flatten(),
        rotation: row
            .try_get::<Option<i64>, _>("rotation")
            .ok()
            .flatten()
            .map(|v| v as i32),
        file_size,
        failed: row.try_get::<i64, _>("failed").unwrap_or(0) != 0,
        audio_languages: parse_language_list(
            row.try_get::<Option<String>, _>("audio_languages").ok().flatten(),
        ),
        subtitle_languages: parse_language_list(
            row.try_get::<Option<String>, _>("subtitle_languages")
                .ok()
                .flatten(),
        ),
    }
}

/// Probe با کش پایدار: اگر فایل از زمان Probe قبلی تغییر نکرده باشد، FFprobe اجرا
/// نمی‌شود و همان نتیجه کش برمی‌گردد.
pub async fn probe_cached(pool: &SqlitePool, path: &Path) -> Result<(VideoProbeInfo, bool), String> {
    ensure_cache_table(pool).await?;
    let meta = std::fs::metadata(path)
        .map_err(|error| format!("خواندن اطلاعات فایل برای Probe ناموفق بود: {error}"))?;
    let size = meta.len();
    let modified = modified_ms(&meta);
    let key = path.to_string_lossy().to_string();

    if let Some(row) = sqlx::query(
        "SELECT * FROM video_probe_cache WHERE path = ? AND size_bytes = ? AND modified_ms = ?",
    )
    .bind(&key)
    .bind(size as i64)
    .bind(modified)
    .fetch_optional(pool)
    .await
    .map_err(db_error)?
    {
        return Ok((row_to_info(&row, size), true));
    }

    let info = probe_file_full(path, size).await;
    sqlx::query(
        "INSERT INTO video_probe_cache
            (path, size_bytes, modified_ms, duration_secs, width, height, video_codec,
             audio_codec, has_video, has_audio, container, rotation, failed,
             audio_languages, subtitle_languages, probed_at)
         VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(path) DO UPDATE SET
            size_bytes = excluded.size_bytes, modified_ms = excluded.modified_ms,
            duration_secs = excluded.duration_secs, width = excluded.width,
            height = excluded.height, video_codec = excluded.video_codec,
            audio_codec = excluded.audio_codec, has_video = excluded.has_video,
            has_audio = excluded.has_audio, container = excluded.container,
            rotation = excluded.rotation, failed = excluded.failed,
            audio_languages = excluded.audio_languages,
            subtitle_languages = excluded.subtitle_languages,
            probed_at = excluded.probed_at",
    )
    .bind(&key)
    .bind(size as i64)
    .bind(modified)
    .bind(info.duration_secs)
    .bind(info.width.map(|v| v as i64))
    .bind(info.height.map(|v| v as i64))
    .bind(info.video_codec.as_deref())
    .bind(info.audio_codec.as_deref())
    .bind(if info.has_video_stream { 1i64 } else { 0i64 })
    .bind(if info.has_audio_stream { 1i64 } else { 0i64 })
    .bind(info.container.as_deref())
    .bind(info.rotation.map(|v| v as i64))
    .bind(if info.failed { 1i64 } else { 0i64 })
    .bind(serde_json::to_string(&info.audio_languages).unwrap_or_else(|_| "[]".to_string()))
    .bind(serde_json::to_string(&info.subtitle_languages).unwrap_or_else(|_| "[]".to_string()))
    .bind(now_ms())
    .execute(pool)
    .await
    .map_err(db_error)?;

    Ok((info, false))
}

/// تعداد ردیف‌های کش Probe.
pub async fn cache_row_count(pool: &SqlitePool) -> Result<i64, String> {
    ensure_cache_table(pool).await?;
    sqlx::query_scalar("SELECT COUNT(*) FROM video_probe_cache")
        .fetch_one(pool)
        .await
        .map_err(db_error)
}
