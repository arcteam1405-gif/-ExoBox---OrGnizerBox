//! پل ارتباطی افزونه مرورگر با برنامه دسکتاپ.
//!
//! یک سرور HTTP کوچک و محلی (فقط 127.0.0.1) با توکن دسترسی اجرا می‌شود تا
//! افزونه بتواند اسکریپت‌های استخراج را بخواند/ذخیره کند و نتیجه استخراج
//! (متادیتا + لینک دانلودها) را به برنامه بفرستد. نیازی به وابستگی جدید نیست.
//!
//! امنیت: گوش دادن فقط روی loopback، محدودیت حجم بدنه (۲ مگابایت) و الزام
//! هدر `X-Cinematec-Token` برای همهٔ مسیرها به‌جز `/health`.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{Emitter, Manager};

use crate::commands::drives::now_millis;
use crate::commands::settings::{load_settings, save_settings};
use crate::models::CastMember;
use crate::state::{db_error, AppState};

pub const DEFAULT_EXTENSION_PORT: u16 = 47823;
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone)]
pub struct ExtensionServerHandle {
    pub port: u16,
    pub token: String,
    shutdown: Arc<AtomicBool>,
}

impl ExtensionServerHandle {
    fn stop(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

impl Default for ExtensionServerHandle {
    fn default() -> Self {
        Self {
            port: 0,
            token: String::new(),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Result<Request, String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(6)))
        .ok();
    let mut buffer: Vec<u8> = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end;

    loop {
        let read = stream
            .read(&mut chunk)
            .map_err(|error| format!("خواندن درخواست ناموفق بود: {error}"))?;
        if read == 0 {
            return Err("درخواست ناقص بسته شد.".to_string());
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > 128 * 1024 {
            return Err("هدر درخواست بیش از حد بزرگ است.".to_string());
        }
        if let Some(position) = find_subsequence(&buffer, b"\r\n\r\n") {
            header_end = position;
            break;
        }
    }

    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().ok_or("خط درخواست پیدا نشد.")?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_lowercase(), value.trim().to_string());
        }
    }

    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return Err("بدنه درخواست بیش از حد بزرگ است.".to_string());
    }

    let mut body: Vec<u8> = buffer[header_end + 4..].to_vec();
    while body.len() < content_length {
        let read = stream
            .read(&mut chunk)
            .map_err(|error| format!("خواندن بدنه ناموفق بود: {error}"))?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);

    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    body: &Value,
) -> std::io::Result<()> {
    let payload = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Headers: content-type, x-cinematec-token\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n",
        payload.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(&payload)?;
    stream.flush()
}

fn authorized(request: &Request, token: &str) -> bool {
    if let Some(value) = request.headers.get("x-cinematec-token") {
        return value == token;
    }
    request
        .path
        .split_once("token=")
        .map(|(_, value)| value.split('&').next().unwrap_or("") == token)
        .unwrap_or(false)
}

fn query_param(path: &str, key: &str) -> Option<String> {
    let (_, query) = path.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        if name == key {
            Some(value.to_string())
        } else {
            None
        }
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractorScript {
    pub id: String,
    pub name: String,
    pub url_pattern: String,
    pub version: String,
    pub script: Value,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCapture {
    pub id: String,
    pub page_url: String,
    pub title: String,
    pub payload: Value,
    pub received_at: i64,
    pub consumed: bool,
    /// اثر موجودی که این داده به‌صورت خودکار روی آن اعمال شد.
    pub media_id: Option<String>,
}

/// اثر در صف تکمیل افزونه مرورگر.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionQueueItem {
    pub media_id: String,
    pub title: String,
    pub media_type: String,
    pub year: Option<i64>,
    pub season_number: Option<i64>,
    pub recorded_episodes: i64,
    pub expected_episodes: Option<i64>,
    pub status: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatus {
    pub running: bool,
    pub port: u16,
    pub endpoint: String,
    pub token: String,
    pub scripts_count: i64,
    pub captures_count: i64,
    pub message: String,
}

fn script_row(row: &sqlx::sqlite::SqliteRow) -> ExtractorScript {
    use sqlx::Row;
    let raw: String = row.try_get("script_json").unwrap_or_default();
    ExtractorScript {
        id: row.try_get("id").unwrap_or_default(),
        name: row.try_get("name").unwrap_or_default(),
        url_pattern: row.try_get("url_pattern").unwrap_or_default(),
        version: row.try_get("version").unwrap_or_default(),
        script: serde_json::from_str(&raw).unwrap_or(Value::Null),
        updated_at: row.try_get("updated_at").unwrap_or(0),
    }
}

fn capture_row(row: &sqlx::sqlite::SqliteRow) -> ExtensionCapture {
    use sqlx::Row;
    let raw: String = row.try_get("payload_json").unwrap_or_default();
    let payload: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let media_id = field_string(&payload, &["mediaId", "media_id"]);
    ExtensionCapture {
        id: row.try_get("id").unwrap_or_default(),
        page_url: row.try_get("page_url").unwrap_or_default(),
        title: row.try_get("title").unwrap_or_default(),
        payload,
        received_at: row.try_get("received_at").unwrap_or(0),
        consumed: row.try_get::<i64, _>("consumed").unwrap_or(0) != 0,
        media_id: if media_id.is_empty() {
            None
        } else {
            Some(media_id)
        },
    }
}

pub async fn list_scripts_inner(pool: &sqlx::SqlitePool) -> Result<Vec<ExtractorScript>, String> {
    let rows = sqlx::query("SELECT * FROM extractor_scripts ORDER BY updated_at DESC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(script_row).collect())
}

pub async fn list_captures_inner(
    pool: &sqlx::SqlitePool,
    limit: i64,
) -> Result<Vec<ExtensionCapture>, String> {
    let rows = sqlx::query("SELECT * FROM extension_captures ORDER BY received_at DESC LIMIT ?")
        .bind(limit.clamp(1, 200))
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(capture_row).collect())
}

/// صف اهداف تکمیل افزونه (اثرهای ناقص/انتخاب‌شده).
pub async fn list_queue_inner(
    pool: &sqlx::SqlitePool,
) -> Result<Vec<ExtensionQueueItem>, String> {
    use sqlx::Row;
    let rows = sqlx::query(
        "SELECT q.media_id, q.season_number, q.status, q.added_at,
                m.title, m.media_type, m.year, m.episodes_count,
                (SELECT COALESCE(SUM(s.episode_count), 0) FROM seasons s WHERE s.media_id = m.id)
                    AS recorded
         FROM extension_queue q
         JOIN media_items m ON m.id = q.media_id
         ORDER BY q.added_at DESC",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;

    Ok(rows
        .iter()
        .map(|row| ExtensionQueueItem {
            media_id: row.try_get("media_id").unwrap_or_default(),
            title: row.try_get("title").unwrap_or_default(),
            media_type: row.try_get("media_type").unwrap_or_default(),
            year: row.try_get::<Option<i64>, _>("year").ok().flatten(),
            season_number: row.try_get::<Option<i64>, _>("season_number").ok().flatten(),
            recorded_episodes: row.try_get("recorded").unwrap_or(0),
            expected_episodes: row
                .try_get::<Option<i64>, _>("episodes_count")
                .ok()
                .flatten(),
            status: row.try_get("status").unwrap_or_default(),
            added_at: row.try_get("added_at").unwrap_or(0),
        })
        .collect())
}

pub(crate) async fn queue_media_inner(
    pool: &sqlx::SqlitePool,
    media_id: &str,
    season_number: Option<i64>,
) -> Result<ExtensionQueueItem, String> {
    let exists: Option<String> = sqlx::query_scalar("SELECT id FROM media_items WHERE id = ?")
        .bind(media_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?;
    if exists.is_none() {
        return Err(format!("اثر با شناسه «{media_id}» پیدا نشد."));
    }

    sqlx::query(
        "INSERT INTO extension_queue (media_id, season_number, status, added_at)
         VALUES (?,?,'pending',?)
         ON CONFLICT(media_id) DO UPDATE SET
            season_number = COALESCE(excluded.season_number, season_number),
            status = 'pending',
            added_at = excluded.added_at",
    )
    .bind(media_id)
    .bind(season_number)
    .bind(now_millis())
    .execute(pool)
    .await
    .map_err(db_error)?;

    list_queue_inner(pool)
        .await?
        .into_iter()
        .find(|item| item.media_id == media_id)
        .ok_or_else(|| "ثبت در صف افزونه ناموفق بود.".to_string())
}

fn field_string(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .unwrap_or_default()
        .to_string()
}

async fn upsert_script(pool: &sqlx::SqlitePool, raw: Value) -> Result<ExtractorScript, String> {
    if !raw.is_object() {
        return Err("SCRIPT_INVALID: اسکریپت باید یک آبجکت JSON باشد.".to_string());
    }

    let id = {
        let provided = field_string(&raw, &["id"]);
        if provided.is_empty() {
            format!("script-{}", uuid::Uuid::new_v4())
        } else {
            provided
        }
    };
    let name = {
        let value = field_string(&raw, &["name", "title"]);
        if value.is_empty() {
            "اسکریپت بدون نام".to_string()
        } else {
            value
        }
    };
    let url_pattern = field_string(&raw, &["urlPattern", "url_pattern", "urlSignature"]);
    if url_pattern.is_empty() {
        return Err("SCRIPT_INVALID: فیلد urlPattern الزامی است.".to_string());
    }
    let version = field_string(&raw, &["version"]);
    let updated_at = now_millis();

    sqlx::query(
        "INSERT OR REPLACE INTO extractor_scripts
         (id, name, url_pattern, version, script_json, updated_at)
         VALUES (?,?,?,?,?,?)",
    )
    .bind(&id)
    .bind(&name)
    .bind(&url_pattern)
    .bind(&version)
    .bind(serde_json::to_string(&raw).map_err(|error| format!("SCRIPT_INVALID: {error}"))?)
    .bind(updated_at)
    .execute(pool)
    .await
    .map_err(db_error)?;

    Ok(ExtractorScript {
        id,
        name,
        url_pattern,
        version,
        script: raw,
        updated_at,
    })
}

fn payload_i64(payload: &Value, keys: &[&str]) -> Option<i64> {
    for key in keys {
        let Some(value) = payload.get(*key) else { continue };
        if let Some(number) = value.as_i64() {
            return Some(number);
        }
        if let Some(text) = value.as_str() {
            if let Ok(parsed) = text.trim().parse::<i64>() {
                return Some(parsed);
            }
        }
    }
    None
}

fn payload_list(payload: &Value, keys: &[&str]) -> Vec<String> {
    for key in keys {
        let Some(value) = payload.get(*key) else { continue };
        match value {
            Value::Array(items) => {
                return items
                    .iter()
                    .filter_map(|item| match item {
                        Value::String(text) if !text.trim().is_empty() => {
                            Some(text.trim().to_string())
                        }
                        Value::Object(_) => item
                            .get("name")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|text| !text.is_empty())
                            .map(str::to_string),
                        _ => None,
                    })
                    .collect()
            }
            Value::String(text) => {
                return text
                    .split(['|', ',', '،'])
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(str::to_string)
                    .collect()
            }
            _ => {}
        }
    }
    Vec::new()
}

fn payload_cast(payload: &Value) -> Vec<CastMember> {
    payload
        .get("cast")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let name = match item {
                        Value::String(text) => text.trim().to_string(),
                        Value::Object(_) => item
                            .get("name")
                            .or_else(|| item.get("actor"))
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim()
                            .to_string(),
                        _ => return None,
                    };
                    if name.is_empty() {
                        return None;
                    }
                    let character = item
                        .get("character")
                        .or_else(|| item.get("role"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                        .map(str::to_string);
                    Some(CastMember { name, character })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// فصل‌های اعلام‌شده در داده صفحه را روی جدول seasons اعمال می‌کند؛ مسیر پوشه
/// و نام پوشه موجود حفظ می‌شوند.
async fn apply_payload_seasons(
    pool: &sqlx::SqlitePool,
    media_id: &str,
    payload: &Value,
) -> Result<(), String> {
    let Some(list) = payload.get("seasons").and_then(Value::as_array) else {
        return Ok(());
    };
    for season in list.iter() {
        let number = season
            .get("seasonNumber")
            .or_else(|| season.get("season_number"))
            .and_then(Value::as_i64);
        let Some(number) = number.filter(|value| *value > 0) else {
            continue;
        };
        let episode_count = season
            .get("episodeCount")
            .or_else(|| season.get("episode_count"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        sqlx::query(
            "INSERT INTO seasons
                (media_id, season_number, episode_count, folder_name, episode_files_json)
             VALUES (?,?,?,NULL,'[]')
             ON CONFLICT(media_id, season_number) DO UPDATE SET
                episode_count = excluded.episode_count",
        )
        .bind(media_id)
        .bind(number)
        .bind(episode_count)
        .execute(pool)
        .await
        .map_err(db_error)?;
    }
    Ok(())
}

/// داده افزونه را روی رکورد موجود اعمال می‌کند: اول با `mediaId`، بعد با شناسه
/// TMDb و در نهایت با عنوان نرمال‌شده + سال + نوع. رکورد جدید ساخته نمی‌شود تا
/// تکراری به وجود نیاید.
pub(crate) async fn apply_capture_to_media(
    pool: &sqlx::SqlitePool,
    payload: &Value,
) -> Result<Option<String>, String> {
    let requested_id = field_string(payload, &["mediaId", "media_id"]);
    let title = field_string(payload, &["title", "name"]);
    let year = payload_i64(payload, &["year", "releaseYear"]);
    let kind = field_string(payload, &["mediaType", "media_type", "kind"]);
    let tmdb_id = payload_i64(payload, &["tmdbId", "tmdb_id"]);

    let requested_exists = if requested_id.is_empty() {
        None
    } else {
        sqlx::query_scalar::<_, String>("SELECT id FROM media_items WHERE id = ?")
            .bind(&requested_id)
            .fetch_optional(pool)
            .await
            .map_err(db_error)?
    };

    let media_id = match requested_exists {
        Some(id) => Some(id),
        None => {
            crate::commands::media::find_matching_id(
                pool,
                &title,
                year,
                if kind.is_empty() { "movie" } else { &kind },
                tmdb_id,
            )
            .await?
        }
    };
    let Some(media_id) = media_id else {
        return Ok(None);
    };

    let non_empty = |value: String| {
        if value.trim().is_empty() {
            None
        } else {
            Some(value)
        }
    };
    let original_title = non_empty(field_string(
        payload,
        &["originalTitle", "original_title", "englishTitle"],
    ));
    let overview = non_empty(field_string(payload, &["overview", "plot", "description"]));
    let director = non_empty(field_string(payload, &["director"]));
    let poster_url = non_empty(field_string(payload, &["posterUrl", "poster", "posterPath"]));
    let backdrop_url = non_empty(field_string(
        payload,
        &["backdropUrl", "backdrop", "backdropPath"],
    ));
    let trailer_url = non_empty(field_string(payload, &["trailerUrl", "trailer"]));
    let age_rating = non_empty(field_string(
        payload,
        &["ageRating", "age_rating", "certification"],
    ));

    let genres = payload_list(payload, &["genres", "genre"]);
    let countries = payload_list(payload, &["countries", "country"]);
    let genres_json = if genres.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&genres).map_err(|error| format!("CAPTURE_INVALID: {error}"))?)
    };
    let countries_json = if countries.is_empty() {
        None
    } else {
        Some(
            serde_json::to_string(&countries)
                .map_err(|error| format!("CAPTURE_INVALID: {error}"))?,
        )
    };

    let rating = payload
        .get("rating")
        .and_then(Value::as_f64)
        .or_else(|| field_string(payload, &["rating"]).parse::<f64>().ok())
        .filter(|value| *value > 0.0);
    let runtime = payload_i64(payload, &["runtime", "duration"]);
    let episodes_count = payload_i64(payload, &["episodesCount", "episodes_count", "totalEpisodes"]);
    let seasons_count = payload_i64(payload, &["seasonsCount", "seasons_count", "totalSeasons"]);
    let is_kids = payload
        .get("isKids")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    sqlx::query(
        "UPDATE media_items SET
            title = COALESCE(NULLIF(?, ''), title),
            original_title = COALESCE(?, original_title),
            overview = COALESCE(?, overview),
            director = COALESCE(?, director),
            poster_url = COALESCE(?, poster_url),
            backdrop_url = COALESCE(?, backdrop_url),
            trailer_url = COALESCE(?, trailer_url),
            year = COALESCE(?, year),
            rating = COALESCE(?, rating),
            runtime = COALESCE(?, runtime),
            tmdb_id = COALESCE(?, tmdb_id),
            age_rating = COALESCE(?, age_rating),
            is_kids = CASE WHEN ? IS NOT NULL THEN ?
                           WHEN COALESCE(TRIM(age_rating), '') = '' THEN MAX(is_kids, ?)
                           ELSE is_kids END,
            genres_json = COALESCE(?, genres_json),
            countries_json = COALESCE(?, countries_json),
            episodes_count = COALESCE(?, episodes_count),
            seasons_count = COALESCE(?, seasons_count)
         WHERE id = ?",
    )
    .bind(&title)
    .bind(original_title.as_deref())
    .bind(overview.as_deref())
    .bind(director.as_deref())
    .bind(poster_url.as_deref())
    .bind(backdrop_url.as_deref())
    .bind(trailer_url.as_deref())
    .bind(year)
    .bind(rating)
    .bind(runtime)
    .bind(tmdb_id)
    .bind(age_rating.as_deref())
    .bind(age_rating.as_deref())
    .bind(i64::from(super::local_assets::resolve_kids(age_rating.as_deref(), is_kids)))
    .bind(i64::from(is_kids))
    .bind(genres_json.as_deref())
    .bind(countries_json.as_deref())
    .bind(episodes_count)
    .bind(seasons_count)
    .bind(&media_id)
    .execute(pool)
    .await
    .map_err(db_error)?;

    let cast = payload_cast(payload);
    if !cast.is_empty() {
        crate::commands::media::replace_cast(pool, &media_id, &cast).await?;
    }
    apply_payload_seasons(pool, &media_id, payload).await?;

    // اگر تعداد قسمت‌های ثبت‌شده از تعداد اعلام‌شده کمتر باشد، اثر ناقص می‌ماند.
    if let Ok(item) = crate::commands::media::load_item(pool, &media_id).await {
        let needs_review = crate::commands::media::missing_episodes(&item);
        sqlx::query("UPDATE media_items SET needs_review = ? WHERE id = ?")
            .bind(if needs_review { 1i64 } else { 0i64 })
            .bind(&media_id)
            .execute(pool)
            .await
            .map_err(db_error)?;
    }

    let _ = sqlx::query("UPDATE extension_queue SET status = 'synced' WHERE media_id = ?")
        .bind(&media_id)
        .execute(pool)
        .await;

    Ok(Some(media_id))
}

async fn save_capture(pool: &sqlx::SqlitePool, payload: Value) -> Result<ExtensionCapture, String> {
    if !payload.is_object() {
        return Err("CAPTURE_INVALID: داده ارسالی باید آبجکت JSON باشد.".to_string());
    }
    let page_url = field_string(&payload, &["pageUrl", "page_url", "url"]);
    if !page_url.starts_with("http://") && !page_url.starts_with("https://") {
        return Err("CAPTURE_INVALID: آدرس صفحه معتبر نیست.".to_string());
    }
    let title = field_string(&payload, &["title", "name"]);
    let id = format!("capture-{}", uuid::Uuid::new_v4());
    let received_at = now_millis();

    sqlx::query(
        "INSERT INTO extension_captures
         (id, page_url, title, payload_json, received_at, consumed)
         VALUES (?,?,?,?,?,0)",
    )
    .bind(&id)
    .bind(&page_url)
    .bind(&title)
    .bind(serde_json::to_string(&payload).map_err(|error| format!("CAPTURE_INVALID: {error}"))?)
    .bind(received_at)
    .execute(pool)
    .await
    .map_err(db_error)?;

    let media_id = apply_capture_to_media(pool, &payload).await?;

    Ok(ExtensionCapture {
        id,
        page_url,
        title,
        payload,
        received_at,
        consumed: false,
        media_id,
    })
}

// ---------------------------------------------------------------------------
// EXOBOX Universal Scraper Studio: staged, validated, versioned site configs.
// Staging and proposals live under plugins_dir/_studio/ so the Python scraper
// (which only reads top-level plugin files) never consumes unapproved configs.
// ---------------------------------------------------------------------------

const STUDIO_KEY_MAX: usize = 31;
const STUDIO_MAX_CONFIG_BYTES: usize = 200 * 1024;

fn studio_valid_key(key: &str) -> bool {
    let len = key.len();
    if !(2..=STUDIO_KEY_MAX).contains(&len) {
        return false;
    }
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn studio_root(plugins_dir: &Path) -> PathBuf {
    plugins_dir.join("_studio")
}

fn studio_staging_dir(plugins_dir: &Path) -> PathBuf {
    studio_root(plugins_dir).join("staging")
}

fn studio_versions_dir(plugins_dir: &Path, key: &str) -> PathBuf {
    studio_root(plugins_dir).join("versions").join(key)
}

fn studio_proposals_dir(plugins_dir: &Path) -> PathBuf {
    studio_root(plugins_dir).join("proposals")
}

fn studio_write_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("STUDIO_IO: ساخت پوشه ناموفق بود: {error}"))?;
    }
    let name = target
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("studio");
    let temp = target.with_file_name(format!("_tmp-{}-{}.part", name, now_millis()));
    fs::write(&temp, bytes).map_err(|error| format!("STUDIO_IO: نوشتن فایل موقت ناموفق بود: {error}"))?;
    fs::rename(&temp, target).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("STUDIO_IO: جایگزینی اتمی فایل ناموفق بود: {error}")
    })
}

fn studio_rule_has_selector(rule: &Value) -> bool {
    for prop in ["selectors", "xpath"] {
        if let Some(list) = rule.get(prop).and_then(Value::as_array) {
            if list.iter().any(|item| {
                item.as_str().map(|text| !text.trim().is_empty()).unwrap_or(false)
            }) {
                return true;
            }
        }
    }
    false
}

fn studio_validate_config(config: &Value) -> Result<String, String> {
    let object = config
        .as_object()
        .ok_or_else(|| "STUDIO_INVALID: config must be a JSON object".to_string())?;
    let key = object
        .get("key")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    if !studio_valid_key(&key) {
        return Err("STUDIO_INVALID: key must be 2-31 lowercase latin letters, digits or _".to_string());
    }
    if key == "f2m" || key == "zard" {
        return Err("STUDIO_INVALID: key is reserved for a built-in site".to_string());
    }
    let base = object.get("base_url").and_then(Value::as_str).unwrap_or_default();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("STUDIO_INVALID: base_url must start with http:// or https://".to_string());
    }
    let detail = object
        .get("detail")
        .and_then(Value::as_object)
        .ok_or_else(|| "STUDIO_INVALID: detail must contain field rules".to_string())?;
    let has_title = ["title_fa", "title_en"]
        .iter()
        .any(|name| detail.get(*name).map(studio_rule_has_selector).unwrap_or(false));
    if !has_title {
        return Err("STUDIO_INVALID: a title selector is required".to_string());
    }
    if !detail.get("year").map(studio_rule_has_selector).unwrap_or(false) {
        return Err("STUDIO_INVALID: a release year selector is required".to_string());
    }
    let serialized = serde_json::to_string(config)
        .map_err(|error| format!("STUDIO_INVALID: {error}"))?;
    if serialized.len() > STUDIO_MAX_CONFIG_BYTES {
        return Err("STUDIO_INVALID: config is larger than 200 KB".to_string());
    }
    Ok(key)
}

fn studio_check_validation(validation: &Value) -> Result<(), String> {
    let object = validation
        .as_object()
        .ok_or_else(|| "STUDIO_INVALID: validation is required before staging".to_string())?;
    if object.get("passed").and_then(Value::as_bool) != Some(true) {
        return Err("STUDIO_INVALID: validation must pass before staging".to_string());
    }
    if object.get("samples").and_then(Value::as_i64).unwrap_or(0) < 1 {
        return Err("STUDIO_INVALID: at least one validated sample is required".to_string());
    }
    if object
        .get("missingRequired")
        .and_then(Value::as_array)
        .map(|items| !items.is_empty())
        .unwrap_or(false)
    {
        return Err("STUDIO_INVALID: required fields are missing".to_string());
    }
    if object
        .get("errors")
        .and_then(Value::as_array)
        .map(|items| !items.is_empty())
        .unwrap_or(false)
    {
        return Err("STUDIO_INVALID: validation reported errors".to_string());
    }
    Ok(())
}

fn studio_config_version(config: &Value) -> i64 {
    config
        .get("studio")
        .and_then(|studio| studio.get("configVersion"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
}

fn studio_version_files(dir: &Path) -> Vec<(i64, PathBuf)> {
    let mut out: Vec<(i64, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            if let Some(number) = stem.strip_prefix('v').and_then(|n| n.parse::<i64>().ok()) {
                out.push((number, path));
            }
        }
    }
    out.sort_by_key(|(number, _)| *number);
    out
}

fn studio_stage(plugins_dir: &Path, body: &Value) -> Result<Value, String> {
    let config = body
        .get("config")
        .ok_or_else(|| "STUDIO_INVALID: config is required".to_string())?;
    let key = studio_validate_config(config)?;
    let validation = body.get("validation").cloned().unwrap_or(Value::Null);
    studio_check_validation(&validation)?;
    let record = json!({
        "config": config,
        "validation": validation,
        "stagedAt": now_millis(),
    });
    let bytes = serde_json::to_vec_pretty(&record)
        .map_err(|error| format!("STUDIO_INVALID: {error}"))?;
    let target = studio_staging_dir(plugins_dir).join(format!("{key}.json"));
    studio_write_atomic(&target, &bytes)?;
    Ok(json!({ "ok": true, "key": key, "staged": true, "stagedAt": now_millis() }))
}

fn studio_approve(plugins_dir: &Path, body: &Value) -> Result<Value, String> {
    let key = body.get("key").and_then(Value::as_str).unwrap_or_default().trim();
    if !studio_valid_key(key) {
        return Err("STUDIO_INVALID: key is not valid".to_string());
    }
    let staged_path = studio_staging_dir(plugins_dir).join(format!("{key}.json"));
    let raw = fs::read_to_string(&staged_path)
        .map_err(|_| format!("STUDIO_NO_STAGE: no staged config for '{key}'"))?;
    let record: Value = serde_json::from_str(&raw)
        .map_err(|error| format!("STUDIO_INVALID: staged config is not valid JSON: {error}"))?;
    let mut config = record
        .get("config")
        .cloned()
        .ok_or_else(|| "STUDIO_INVALID: staged config is empty".to_string())?;
    let staged_key = studio_validate_config(&config)?;
    if staged_key != key {
        return Err("STUDIO_INVALID: staged config key does not match".to_string());
    }
    let validation = record.get("validation").cloned().unwrap_or(Value::Null);
    studio_check_validation(&validation)?;

    let active_path = plugins_dir.join(format!("{key}.json"));
    let versions_dir = studio_versions_dir(plugins_dir, key);
    let existing_versions = studio_version_files(&versions_dir);
    let max_version = existing_versions
        .iter()
        .map(|(number, _)| *number)
        .max()
        .unwrap_or(0);
    let active_version = fs::read_to_string(&active_path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|value| studio_config_version(&value))
        .unwrap_or(0);
    let next_version = max_version.max(active_version) + 1;
    let approved_at = now_millis();

    // Archive the current active config before replacing it. This also keeps a
    // manually installed plugin with the same key recoverable as v0000.
    if active_path.is_file() {
        let archived = versions_dir.join(format!("v{active_version:04}.json"));
        if !archived.is_file() {
            if let Ok(previous) = fs::read(&active_path) {
                studio_write_atomic(&archived, &previous)?;
            }
        }
    }

    let studio = config
        .as_object_mut()
        .ok_or_else(|| "STUDIO_INVALID: config must be an object".to_string())?
        .entry("studio".to_string())
        .or_insert_with(|| json!({}));
    if !studio.is_object() {
        *studio = json!({});
    }
    if let Some(map) = studio.as_object_mut() {
        map.insert("configVersion".to_string(), json!(next_version));
        map.insert("approvedAt".to_string(), json!(approved_at));
        if let Some(note) = body.get("note").and_then(Value::as_str) {
            if !note.trim().is_empty() {
                map.insert("approvalNote".to_string(), json!(note.chars().take(500).collect::<String>()));
            }
        }
    }

    let bytes = serde_json::to_vec_pretty(&config)
        .map_err(|error| format!("STUDIO_INVALID: {error}"))?;
    studio_write_atomic(&versions_dir.join(format!("v{next_version:04}.json")), &bytes)?;
    studio_write_atomic(&active_path, &bytes)?;
    let _ = fs::remove_file(&staged_path);
    Ok(json!({ "ok": true, "key": key, "version": next_version }))
}

fn studio_history(plugins_dir: &Path, key: &str) -> Result<Value, String> {
    if !studio_valid_key(key) {
        return Err("STUDIO_INVALID: key is not valid".to_string());
    }
    let versions_dir = studio_versions_dir(plugins_dir, key);
    let mut versions = Vec::new();
    for (number, path) in studio_version_files(&versions_dir) {
        let meta = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let approved_at = meta
            .as_ref()
            .and_then(|value| value.pointer("/studio/approvedAt"))
            .and_then(Value::as_i64);
        let rolled_back_at = meta
            .as_ref()
            .and_then(|value| value.pointer("/studio/rolledBackAt"))
            .and_then(Value::as_i64);
        let label = meta
            .as_ref()
            .and_then(|value| value.get("label"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let size = path.metadata().map(|m| m.len()).unwrap_or(0);
        versions.push(json!({
            "version": number,
            "approvedAt": approved_at,
            "rolledBackAt": rolled_back_at,
            "label": label,
            "size": size,
        }));
    }
    let active_version = fs::read_to_string(plugins_dir.join(format!("{key}.json")))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|value| studio_config_version(&value))
        .unwrap_or(0);
    Ok(json!({ "ok": true, "key": key, "activeVersion": active_version, "versions": versions }))
}

fn studio_rollback(plugins_dir: &Path, body: &Value) -> Result<Value, String> {
    let key = body.get("key").and_then(Value::as_str).unwrap_or_default().trim();
    if !studio_valid_key(key) {
        return Err("STUDIO_INVALID: key is not valid".to_string());
    }
    let active_path = plugins_dir.join(format!("{key}.json"));
    let active_raw = fs::read_to_string(&active_path)
        .map_err(|_| format!("STUDIO_NOT_FOUND: active config '{key}' not found"))?;
    let active: Value = serde_json::from_str(&active_raw)
        .map_err(|error| format!("STUDIO_INVALID: active config is not valid JSON: {error}"))?;
    let current_version = studio_config_version(&active);
    let versions_dir = studio_versions_dir(plugins_dir, key);
    let files = studio_version_files(&versions_dir);
    let requested = body.get("version").and_then(|value| {
        value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse::<i64>().ok()))
    });
    let target = match requested {
        Some(number) => files.iter().find(|(version, _)| *version == number).cloned(),
        None => files
            .iter()
            .rev()
            .find(|(number, _)| *number != current_version)
            .cloned(),
    }
    .ok_or_else(|| format!("STUDIO_NO_HISTORY: no previous version for '{key}'"))?;
    let (target_version, target_path) = target;
    let raw = fs::read_to_string(&target_path)
        .map_err(|error| format!("STUDIO_IO: خواندن نسخه قبلی ناموفق بود: {error}"))?;
    let mut restored: Value = serde_json::from_str(&raw)
        .map_err(|error| format!("STUDIO_INVALID: archived config is not valid JSON: {error}"))?;
    studio_validate_config(&restored)?;

    if current_version > 0 {
        let current_archive = versions_dir.join(format!("v{current_version:04}.json"));
        if !current_archive.is_file() {
            studio_write_atomic(&current_archive, active_raw.as_bytes())?;
        }
    }
    let rolled_back_at = now_millis();
    if let Some(map) = restored.as_object_mut() {
        let studio = map.entry("studio".to_string()).or_insert_with(|| json!({}));
        if !studio.is_object() {
            *studio = json!({});
        }
        if let Some(studio_map) = studio.as_object_mut() {
            studio_map.insert("rolledBackAt".to_string(), json!(rolled_back_at));
            studio_map.insert("rolledBackFrom".to_string(), json!(current_version));
        }
    }
    let bytes = serde_json::to_vec_pretty(&restored)
        .map_err(|error| format!("STUDIO_INVALID: {error}"))?;
    studio_write_atomic(&active_path, &bytes)?;
    Ok(json!({
        "ok": true,
        "key": key,
        "version": target_version,
        "from": current_version,
        "rolledBackAt": rolled_back_at,
    }))
}

fn studio_list(plugins_dir: &Path) -> Result<Value, String> {
    let mut configs = Vec::new();
    if let Ok(entries) = fs::read_dir(plugins_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
            if name.starts_with('_') || name.starts_with('.') {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else { continue };
            let Ok(config) = serde_json::from_str::<Value>(&raw) else { continue };
            let key = config
                .get("key")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string());
            let versions_dir = studio_versions_dir(plugins_dir, &key);
            let version_count = studio_version_files(&versions_dir).len();
            configs.push(json!({
                "key": key,
                "label": config.get("label").and_then(Value::as_str).unwrap_or_default(),
                "version": studio_config_version(&config),
                "updatedAt": config.pointer("/studio/approvedAt").and_then(Value::as_i64),
                "file": name,
                "versions": version_count,
                "config": config,
            }));
        }
    }
    configs.sort_by(|a, b| {
        let ka = a.get("key").and_then(Value::as_str).unwrap_or_default();
        let kb = b.get("key").and_then(Value::as_str).unwrap_or_default();
        ka.cmp(kb)
    });
    let mut staged = Vec::new();
    if let Ok(entries) = fs::read_dir(studio_staging_dir(plugins_dir)) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else { continue };
            let Ok(record) = serde_json::from_str::<Value>(&raw) else { continue };
            let config = record.get("config").cloned().unwrap_or(Value::Null);
            let key = config
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if key.is_empty() {
                continue;
            }
            staged.push(json!({
                "key": key,
                "label": config.get("label").and_then(Value::as_str).unwrap_or_default(),
                "version": studio_config_version(&config),
                "stagedAt": record.get("stagedAt").and_then(Value::as_i64),
            }));
        }
    }
    Ok(json!({ "ok": true, "configs": configs, "staged": staged }))
}

fn studio_save_proposal(plugins_dir: &Path, body: &Value) -> Result<Value, String> {
    let proposal = body.get("proposal").unwrap_or(body);
    let key = body
        .get("key")
        .or_else(|| proposal.get("siteKey"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if !studio_valid_key(key) {
        return Err("STUDIO_INVALID: key is not valid".to_string());
    }
    let serialized = serde_json::to_string(body)
        .map_err(|error| format!("STUDIO_INVALID: {error}"))?;
    if serialized.len() > STUDIO_MAX_CONFIG_BYTES {
        return Err("STUDIO_INVALID: proposal is larger than 200 KB".to_string());
    }
    let file = format!("{key}-{}.json", now_millis());
    let target = studio_proposals_dir(plugins_dir).join(&file);
    studio_write_atomic(&target, serialized.as_bytes())?;
    Ok(json!({ "ok": true, "key": key, "file": file }))
}

fn studio_list_proposals(plugins_dir: &Path, key: &str) -> Result<Value, String> {
    if !key.is_empty() && !studio_valid_key(key) {
        return Err("STUDIO_INVALID: key is not valid".to_string());
    }
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = fs::read_dir(studio_proposals_dir(plugins_dir)) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
            if key.is_empty() || name.starts_with(&format!("{key}-")) {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut proposals = Vec::new();
    for path in files.into_iter().rev().take(20) {
        let Ok(raw) = fs::read_to_string(&path) else { continue };
        if let Ok(value) = serde_json::from_str::<Value>(&raw) {
            proposals.push(json!({
                "file": path.file_name().and_then(|s| s.to_str()).unwrap_or_default(),
                "proposal": value,
            }));
        }
    }
    Ok(json!({ "ok": true, "proposals": proposals }))
}

fn studio_plugins_dir(app: &tauri::AppHandle) -> PathBuf {
    let state = app.state::<AppState>();
    super::catalog::scraper_plugins_dir(&state)
}

fn write_studio_result(stream: &mut TcpStream, result: Result<Value, String>) {
    match result {
        Ok(value) => {
            let _ = write_response(stream, 200, "OK", &value);
        }
        Err(error) => {
            let status = if error.starts_with("STUDIO_NOT_FOUND") {
                404
            } else if error.starts_with("STUDIO_NO_STAGE") || error.starts_with("STUDIO_NO_HISTORY") {
                409
            } else {
                400
            };
            let _ = write_response(stream, status, "Error", &json!({ "error": error }));
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    token: String,
    app: tauri::AppHandle,
    pool: sqlx::SqlitePool,
) {
    let request = match read_request(&mut stream) {
        Ok(request) => request,
        Err(error) => {
            let _ = write_response(&mut stream, 400, "Bad Request", &json!({ "error": error }));
            return;
        }
    };

    if request.method == "OPTIONS" {
        let _ = write_response(&mut stream, 204, "No Content", &json!({}));
        return;
    }

    let (route, _) = request.path.split_once('?').unwrap_or((&request.path, ""));

    if route == "/health" && request.method == "GET" {
        let _ = write_response(
            &mut stream,
            200,
            "OK",
            &json!({ "ok": true, "app": "Cinematec Mac", "version": env!("CARGO_PKG_VERSION") }),
        );
        return;
    }

    if !authorized(&request, &token) {
        let _ = write_response(
            &mut stream,
            401,
            "Unauthorized",
            &json!({ "error": "TOKEN_INVALID: توکن افزونه درست نیست." }),
        );
        return;
    }

    // Studio routes are only accepted from extension origins (when an Origin
    // header is present). Token auth still applies to every route.
    if route.starts_with("/studio/") {
        if let Some(origin) = request.headers.get("origin") {
            if !origin.starts_with("chrome-extension://") {
                let _ = write_response(
                    &mut stream,
                    403,
                    "Forbidden",
                    &json!({ "error": "ORIGIN_FORBIDDEN: فقط افزونه‌های کروم مجاز هستند." }),
                );
                return;
            }
        }
    }

    match (request.method.as_str(), route) {
        ("GET", "/scripts") => {
            let scripts = tauri::async_runtime::block_on(list_scripts_inner(&pool));
            match scripts {
                Ok(scripts) => {
                    let _ = write_response(&mut stream, 200, "OK", &json!({ "scripts": scripts }));
                }
                Err(error) => {
                    let _ = write_response(&mut stream, 500, "Error", &json!({ "error": error }));
                }
            }
        }
        ("POST", "/scripts") => {
            let payload = if request.body.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null)
            };
            let raw = payload.get("script").cloned().unwrap_or(payload);
            let saved = tauri::async_runtime::block_on(upsert_script(&pool, raw));
            match saved {
                Ok(script) => {
                    let _ = write_response(&mut stream, 200, "OK", &json!({ "ok": true, "script": script }));
                }
                Err(error) => {
                    let _ = write_response(&mut stream, 400, "Bad Request", &json!({ "error": error }));
                }
            }
        }
        ("POST", "/ingest") => {
            let payload = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            let saved = tauri::async_runtime::block_on(save_capture(&pool, payload));
            match saved {
                Ok(capture) => {
                    let _ = app.emit("extension-capture", capture.clone());
                    let _ = write_response(
                        &mut stream,
                        200,
                        "OK",
                        &json!({ "ok": true, "id": capture.id }),
                    );
                }
                Err(error) => {
                    let _ = write_response(&mut stream, 400, "Bad Request", &json!({ "error": error }));
                }
            }
        }
        ("GET", "/queue") => {
            let queue = tauri::async_runtime::block_on(list_queue_inner(&pool));
            match queue {
                Ok(items) => {
                    let _ = write_response(&mut stream, 200, "OK", &json!({ "items": items }));
                }
                Err(error) => {
                    let _ = write_response(&mut stream, 500, "Error", &json!({ "error": error }));
                }
            }
        }
        ("GET", "/captures") => {
            let limit = query_param(&request.path, "limit")
                .and_then(|value| value.parse::<i64>().ok())
                .unwrap_or(30);
            let captures = tauri::async_runtime::block_on(list_captures_inner(&pool, limit));
            match captures {
                Ok(captures) => {
                    let _ = write_response(&mut stream, 200, "OK", &json!({ "captures": captures }));
                }
                Err(error) => {
                    let _ = write_response(&mut stream, 500, "Error", &json!({ "error": error }));
                }
            }
        }
        ("GET", "/studio/configs") => {
            write_studio_result(&mut stream, studio_list(&studio_plugins_dir(&app)));
        }
        ("POST", "/studio/configs/stage") => {
            let payload = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            write_studio_result(&mut stream, studio_stage(&studio_plugins_dir(&app), &payload));
        }
        ("POST", "/studio/configs/approve") => {
            let payload = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            write_studio_result(&mut stream, studio_approve(&studio_plugins_dir(&app), &payload));
        }
        ("POST", "/studio/configs/rollback") => {
            let payload = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            write_studio_result(&mut stream, studio_rollback(&studio_plugins_dir(&app), &payload));
        }
        ("GET", "/studio/configs/history") => {
            let key = query_param(&request.path, "key").unwrap_or_default();
            write_studio_result(&mut stream, studio_history(&studio_plugins_dir(&app), &key));
        }
        ("POST", "/studio/proposals") => {
            let payload = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            write_studio_result(&mut stream, studio_save_proposal(&studio_plugins_dir(&app), &payload));
        }
        ("GET", "/studio/proposals") => {
            let key = query_param(&request.path, "key").unwrap_or_default();
            write_studio_result(&mut stream, studio_list_proposals(&studio_plugins_dir(&app), &key));
        }
        _ => {
            let _ = write_response(
                &mut stream,
                404,
                "Not Found",
                &json!({ "error": "مسیر پیدا نشد." }),
            );
        }
    }
}

fn ensure_token(state: &AppState) -> Result<String, String> {
    let mut settings = load_settings(&state.app_dir);
    if let Some(token) = settings
        .extension_token
        .as_deref()
        .map(str::trim)
        .filter(|value| value.len() >= 16)
    {
        return Ok(token.to_string());
    }
    let token = uuid::Uuid::new_v4().to_string();
    settings.extension_token = Some(token.clone());
    save_settings(&state.app_dir, &settings)?;
    Ok(token)
}

/// اجرای سرور پل افزونه؛ در صورت اجرا بودن قبلی، ابتدا متوقف می‌شود.
pub fn start_from_app(app: &tauri::AppHandle) -> Result<ExtensionServerHandle, String> {
    let state = app.state::<AppState>();
    let settings = load_settings(&state.app_dir);
    let port = settings.extension_port.unwrap_or(DEFAULT_EXTENSION_PORT);
    let token = ensure_token(&state)?;

    if let Ok(mut guard) = state.extension.lock() {
        if let Some(previous) = guard.take() {
            previous.stop();
        }
    }

    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|error| {
        format!("BRIDGE_PORT: پورت {port} برای پل افزونه آزاد نیست: {error}")
    })?;
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("BRIDGE_LISTENER: {error}"))?;

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_flag = shutdown.clone();
    let token_for_thread = token.clone();
    let app_for_thread = app.clone();
    let pool = state.pool.clone();
    let address: SocketAddr = listener.local_addr().map_err(|error| format!("BRIDGE_LISTENER: {error}"))?;

    std::thread::Builder::new()
        .name("cinematec-extension-bridge".to_string())
        .spawn(move || {
            loop {
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }
                match listener.accept() {
                    Ok((stream, _)) => {
                        let token = token_for_thread.clone();
                        let app = app_for_thread.clone();
                        let pool = pool.clone();
                        std::thread::spawn(move || handle_connection(stream, token, app, pool));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(120));
                    }
                    Err(_) => break,
                }
            }
        })
        .map_err(|error| format!("BRIDGE_THREAD: اجرای سرور افزونه ناموفق بود: {error}"))?;

    let handle = ExtensionServerHandle {
        port: address.port(),
        token,
        shutdown,
    };
    if let Ok(mut guard) = state.extension.lock() {
        *guard = Some(handle.clone());
    }
    Ok(handle)
}

fn running_handle(state: &AppState) -> Option<(u16, String)> {
    state
        .extension
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|handle| (handle.port, handle.token.clone())))
}

#[tauri::command]
pub async fn extension_bridge_status(
    state: tauri::State<'_, AppState>,
) -> Result<BridgeStatus, String> {
    let handle = running_handle(&state);
    let scripts_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM extractor_scripts")
        .fetch_one(&state.pool)
        .await
        .map_err(db_error)?;
    let captures_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM extension_captures")
        .fetch_one(&state.pool)
        .await
        .map_err(db_error)?;
    let settings = load_settings(&state.app_dir);

    Ok(match handle {
        Some((port, token)) => BridgeStatus {
            running: true,
            port,
            endpoint: format!("http://127.0.0.1:{port}"),
            token,
            scripts_count,
            captures_count,
            message: "پل افزونه آماده دریافت داده است.".to_string(),
        },
        None => BridgeStatus {
            running: false,
            port: settings.extension_port.unwrap_or(DEFAULT_EXTENSION_PORT),
            endpoint: format!(
                "http://127.0.0.1:{}",
                settings.extension_port.unwrap_or(DEFAULT_EXTENSION_PORT)
            ),
            token: settings.extension_token.unwrap_or_default(),
            scripts_count,
            captures_count,
            message: "پل افزونه اجرا نشده است؛ دوباره راه‌اندازی کنید.".to_string(),
        },
    })
}

#[tauri::command]
pub async fn extension_bridge_restart(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<BridgeStatus, String> {
    start_from_app(&app)?;
    extension_bridge_status(state).await
}

#[tauri::command]
pub async fn list_extractor_scripts(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ExtractorScript>, String> {
    list_scripts_inner(&state.pool).await
}

#[tauri::command]
pub async fn save_extractor_script(
    state: tauri::State<'_, AppState>,
    script: Value,
) -> Result<ExtractorScript, String> {
    upsert_script(&state.pool, script).await
}

#[tauri::command]
pub async fn delete_extractor_script(
    state: tauri::State<'_, AppState>,
    script_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM extractor_scripts WHERE id = ?")
        .bind(&script_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn list_extension_captures(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<ExtensionCapture>, String> {
    list_captures_inner(&state.pool, limit.unwrap_or(50)).await
}

#[tauri::command]
pub async fn delete_extension_capture(
    state: tauri::State<'_, AppState>,
    capture_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM extension_captures WHERE id = ?")
        .bind(&capture_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn mark_extension_capture_consumed(
    state: tauri::State<'_, AppState>,
    capture_id: String,
) -> Result<(), String> {
    sqlx::query("UPDATE extension_captures SET consumed = 1 WHERE id = ?")
        .bind(&capture_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn list_extension_queue(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ExtensionQueueItem>, String> {
    list_queue_inner(&state.pool).await
}

#[tauri::command]
pub async fn queue_media_for_extension(
    state: tauri::State<'_, AppState>,
    media_id: String,
    season_number: Option<i64>,
) -> Result<ExtensionQueueItem, String> {
    queue_media_inner(&state.pool, &media_id, season_number).await
}

#[tauri::command]
pub async fn remove_extension_queue(
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM extension_queue WHERE media_id = ?")
        .bind(&media_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn save_extension_port(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    port: u16,
) -> Result<BridgeStatus, String> {
    if port < 1024 {
        return Err("BRIDGE_PORT: پورت باید بزرگ‌تر از ۱۰۲۳ باشد.".to_string());
    }
    {
        let mut settings = load_settings(&state.app_dir);
        settings.extension_port = Some(port);
        save_settings(&state.app_dir, &settings)?;
    }
    start_from_app(&app)?;
    extension_bridge_status(state).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_query_parameter() {
        assert_eq!(
            query_param("/captures?limit=12&x=1", "limit"),
            Some("12".to_string())
        );
        assert_eq!(query_param("/captures", "limit"), None);
    }

    #[test]
    fn finds_header_terminator() {
        assert_eq!(find_subsequence(b"a\r\n\r\nb", b"\r\n\r\n"), Some(1));
        assert_eq!(find_subsequence(b"abc", b"\r\n\r\n"), None);
    }

    fn studio_temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("exobox-studio-{name}-{}", uuid::Uuid::new_v4()))
    }

    fn studio_sample_config(key: &str, title_selector: &str) -> Value {
        json!({
            "key": key,
            "label": "Sample Site",
            "base_url": "https://example.test",
            "detail": {
                "title_fa": {"selectors": [title_selector]},
                "year": {"selectors": [".year"], "regex": "((?:19|20)\\d{2})"}
            },
            "studio": {"configVersion": 0}
        })
    }

    fn studio_valid_validation() -> Value {
        json!({
            "passed": true,
            "samples": 2,
            "requiredFields": ["title_fa", "year"],
            "missingRequired": [],
            "errors": []
        })
    }

    #[test]
    fn studio_rejects_invalid_key_and_failed_validation() {
        let dir = studio_temp_dir("invalid");
        std::fs::create_dir_all(&dir).unwrap();
        let bad_key = json!({
            "config": studio_sample_config("../evil", ".title"),
            "validation": studio_valid_validation()
        });
        assert!(studio_stage(&dir, &bad_key).is_err());
        let bad_validation = json!({
            "config": studio_sample_config("site_ok", ".title"),
            "validation": {"passed": false, "samples": 1}
        });
        assert!(studio_stage(&dir, &bad_validation).is_err());
        let missing_year = json!({
            "config": {"key": "site_ok", "base_url": "https://example.test", "detail": {"title_fa": {"selectors": [".title"]}}},
            "validation": studio_valid_validation()
        });
        assert!(studio_stage(&dir, &missing_year).is_err());
        assert!(!dir.join("../evil.json").exists());
        let reserved = json!({
            "config": studio_sample_config("f2m", ".title"),
            "validation": studio_valid_validation()
        });
        assert!(studio_stage(&dir, &reserved).is_err());
        let reserved_zard = json!({
            "config": studio_sample_config("zard", ".title"),
            "validation": studio_valid_validation()
        });
        assert!(studio_stage(&dir, &reserved_zard).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio_approve_archives_manual_plugin_and_rollback_restores_it() {
        let dir = studio_temp_dir("manual");
        std::fs::create_dir_all(&dir).unwrap();
        let manual = studio_sample_config("site_manual", ".manual-title");
        std::fs::write(
            dir.join("site_manual.json"),
            serde_json::to_vec_pretty(&manual).unwrap(),
        )
        .unwrap();

        studio_stage(
            &dir,
            &json!({"config": studio_sample_config("site_manual", ".managed-title"), "validation": studio_valid_validation()}),
        )
        .unwrap();
        let approved = studio_approve(&dir, &json!({"key": "site_manual"})).unwrap();
        assert_eq!(approved["version"], json!(1));
        let active = std::fs::read_to_string(dir.join("site_manual.json")).unwrap();
        assert!(active.contains(".managed-title"));
        assert!(dir.join("_studio/versions/site_manual/v0000.json").is_file());

        let rolled = studio_rollback(&dir, &json!({"key": "site_manual"})).unwrap();
        assert_eq!(rolled["version"], json!(0));
        let restored = std::fs::read_to_string(dir.join("site_manual.json")).unwrap();
        assert!(restored.contains(".manual-title"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn studio_stage_approve_rollback_and_history() {
        let dir = studio_temp_dir("lifecycle");
        std::fs::create_dir_all(&dir).unwrap();

        // Staging is not visible as an active plugin.
        let staged = studio_stage(
            &dir,
            &json!({"config": studio_sample_config("site_test", ".title-v1"), "validation": studio_valid_validation()}),
        )
        .unwrap();
        assert_eq!(staged["staged"], json!(true));
        assert!(!dir.join("site_test.json").exists());
        let listed = studio_list(&dir).unwrap();
        assert_eq!(listed["configs"].as_array().unwrap().len(), 0);
        assert_eq!(listed["staged"].as_array().unwrap().len(), 1);

        let approved = studio_approve(&dir, &json!({"key": "site_test"})).unwrap();
        assert_eq!(approved["version"], json!(1));
        let active = std::fs::read_to_string(dir.join("site_test.json")).unwrap();
        assert!(active.contains(".title-v1"));
        assert!(dir.join("_studio/staging/site_test.json").exists() == false);

        // Approving again requires new staging; then v2 archives v1.
        assert!(studio_approve(&dir, &json!({"key": "site_test"})).is_err());
        studio_stage(
            &dir,
            &json!({"config": studio_sample_config("site_test", ".title-v2"), "validation": studio_valid_validation()}),
        )
        .unwrap();
        let approved2 = studio_approve(&dir, &json!({"key": "site_test"})).unwrap();
        assert_eq!(approved2["version"], json!(2));
        let active2 = std::fs::read_to_string(dir.join("site_test.json")).unwrap();
        assert!(active2.contains(".title-v2"));

        let history = studio_history(&dir, "site_test").unwrap();
        assert_eq!(history["activeVersion"], json!(2));
        assert_eq!(history["versions"].as_array().unwrap().len(), 2);

        let rolled = studio_rollback(&dir, &json!({"key": "site_test"})).unwrap();
        assert_eq!(rolled["version"], json!(1));
        let restored = std::fs::read_to_string(dir.join("site_test.json")).unwrap();
        assert!(restored.contains(".title-v1"));
        assert!(restored.contains("rolledBackFrom"));

        // Proposals stay separate from active configs.
        let proposal = studio_save_proposal(
            &dir,
            &json!({"key": "site_test", "proposal": {"field": "title_fa", "candidates": []}}),
        )
        .unwrap();
        assert_eq!(proposal["ok"], json!(true));
        let proposals = studio_list_proposals(&dir, "site_test").unwrap();
        assert_eq!(proposals["proposals"].as_array().unwrap().len(), 1);
        assert!(!std::fs::read_to_string(dir.join("site_test.json")).unwrap().contains("candidates"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
