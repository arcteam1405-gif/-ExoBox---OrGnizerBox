//! پل اسکرپر فیلم‌۲مدیا به برنامه دسکتاپ.
//!
//! * اسکرپر پایتون (`scraper/`) را در پس‌زمینه اجرا می‌کند و خروجی زنده را با
//!   رویداد `f2m-progress` به رابط کاربری می‌فرستد.
//! * پس از پایان، `library.json` در SQLite وارد می‌شود (جدول‌های `f2m_items`
//!   و `f2m_assets`) تا سیستم پیشنهاددهنده با کوئری ایندکس‌شده و سریع بخواند.
//! * تصویر کپچا و کد تایپ‌شده از راه دو فایل کوچک بین برنامه و اسکرپر رد و بدل
//!   می‌شود؛ هیچ ورودی ترمینالی لازم نیست.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sqlx::{Row, SqlitePool};
use tauri::{Emitter, Manager};
use base64::Engine as _;
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::state::AppState;

pub const RUN_EVENT: &str = "f2m-progress";
const OUT_DIR_NAME: &str = "f2m";
const MAX_LOG_LINES: usize = 400;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// locating python and the scraper
// ---------------------------------------------------------------------------
fn is_scraper_dir(path: &Path) -> bool {
    path.join("film2media").join("__main__.py").is_file()
}

pub fn find_scraper_dir(app_dir: &Path) -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("F2M_SCRAPER_DIR") {
        let path = PathBuf::from(raw.trim());
        if is_scraper_dir(&path) {
            return Some(path);
        }
    }

    let mut candidates: Vec<PathBuf> = vec![app_dir.join("scraper")];
    // مسیر سورس در حالت توسعه (cargo tauri dev).
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("scraper"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("scraper"));
        candidates.push(cwd.join("..").join("scraper"));
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe;
        for _ in 0..6 {
            if !dir.pop() {
                break;
            }
            candidates.push(dir.join("scraper"));
        }
    }

    candidates.into_iter().find(|path| is_scraper_dir(path))
}

fn command_works(program: &str) -> bool {
    let mut command = std::process::Command::new(program);
    command.arg("--version").stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command.status().map(|status| status.success()).unwrap_or(false)
}

/// پیدا کردن پایتون: متغیر محیطی، نسخه همراه برنامه، سپس PATH.
pub fn find_python(app_dir: &Path) -> Option<String> {
    if let Ok(raw) = std::env::var("F2M_PYTHON") {
        let value = raw.trim().to_string();
        if !value.is_empty() && command_works(&value) {
            return Some(value);
        }
    }
    let bundled = app_dir
        .join("bin")
        .join(if cfg!(windows) { "python.exe" } else { "python3" });
    if bundled.is_file() {
        return Some(bundled.to_string_lossy().to_string());
    }
    for name in ["python", "python3", "py"] {
        if command_works(name) {
            return Some(name.to_string());
        }
    }
    None
}

fn output_dir(state: &AppState) -> PathBuf {
    state.app_dir.join(OUT_DIR_NAME)
}

fn library_path(state: &AppState) -> PathBuf {
    output_dir(state).join("library.json")
}

// ---------------------------------------------------------------------------
// status
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct F2mStatus {
    pub available: bool,
    pub running: bool,
    pub scraper_dir: Option<String>,
    pub python: Option<String>,
    pub output_dir: String,
    pub library_path: String,
    pub items: i64,
    pub assets: i64,
    pub last_run: Option<F2mRunRow>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct F2mRunRow {
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub status: String,
    pub new_items: i64,
    pub found: i64,
    pub processed: i64,
    pub skipped: i64,
    pub failed: i64,
    pub message: String,
}

async fn read_last_run(pool: &SqlitePool) -> Option<F2mRunRow> {
    let row = sqlx::query(
        "SELECT started_at, finished_at, status, new_items, found, processed, skipped, failed, message
         FROM f2m_runs ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .ok()??;
    Some(F2mRunRow {
        started_at: row.try_get("started_at").unwrap_or(0),
        finished_at: row.try_get("finished_at").ok().flatten(),
        status: row.try_get("status").unwrap_or_default(),
        new_items: row.try_get("new_items").unwrap_or(0),
        found: row.try_get("found").unwrap_or(0),
        processed: row.try_get("processed").unwrap_or(0),
        skipped: row.try_get("skipped").unwrap_or(0),
        failed: row.try_get("failed").unwrap_or(0),
        message: row.try_get("message").unwrap_or_default(),
    })
}

async fn count(pool: &SqlitePool, table: &str) -> i64 {
    let sql = format!("SELECT COUNT(*) AS c FROM {table}");
    sqlx::query(&sql)
        .fetch_one(pool)
        .await
        .ok()
        .and_then(|row| row.try_get::<i64, _>("c").ok())
        .unwrap_or(0)
}

pub async fn status_of(state: &AppState) -> F2mStatus {
    let scraper_dir = find_scraper_dir(&state.app_dir);
    let python = find_python(&state.app_dir);
    let running = state
        .f2m_pid
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false);
    let items = count(&state.pool, "f2m_items").await;
    let assets = count(&state.pool, "f2m_assets").await;
    let available = scraper_dir.is_some() && python.is_some();

    let message = match (scraper_dir.is_some(), python.is_some()) {
        (false, _) => "پوشه اسکرپر پیدا نشد؛ متغیر F2M_SCRAPER_DIR را تنظیم کنید.".to_string(),
        (_, false) => "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید یا F2M_PYTHON را تنظیم کنید.".to_string(),
        _ => "اسکرپر آماده است.".to_string(),
    };

    // اجراهایی که با بسته‌شدن برنامه نیمه‌کاره مانده‌اند «متوقف» شوند تا وضعیت
    // «در حال اجرا»ی قدیمی در رابط کاربری نماند.
    if !running {
        let _ = sqlx::query(
            "UPDATE f2m_runs SET status = 'interrupted', finished_at = ?, message = CASE WHEN message = '' THEN 'اجرا نیمه‌کاره ماند' ELSE message END WHERE status = 'running'",
        )
        .bind(now_secs())
        .execute(&state.pool)
        .await;
    }

    F2mStatus {
        available,
        running,
        scraper_dir: scraper_dir.map(|path| path.to_string_lossy().to_string()),
        python,
        output_dir: output_dir(state).to_string_lossy().to_string(),
        library_path: library_path(state).to_string_lossy().to_string(),
        items,
        assets,
        last_run: read_last_run(&state.pool).await,
        message,
    }
}

#[tauri::command]
pub async fn f2m_status(state: tauri::State<'_, AppState>) -> Result<F2mStatus, String> {
    Ok(status_of(&state).await)
}

// ---------------------------------------------------------------------------
// import library.json -> SQLite
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct F2mImportResult {
    pub ok: bool,
    pub items: i64,
    pub assets: i64,
    pub new_items: i64,
    pub message: String,
}

fn as_str(value: &serde_json::Value, key: &str) -> Option<String> {
    // سال و امتیاز در library.json عدد هستند، نه رشته؛ هر دو را بپذیر.
    let raw = value.get(key)?;
    let text = match raw {
        serde_json::Value::String(text) => text.trim().to_string(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(flag) => flag.to_string(),
        _ => return None,
    };
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn as_str_vec(value: &serde_json::Value, key: &str) -> String {
    let list: Vec<String> = value
        .get(key)
        .and_then(|raw| raw.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string())
}

/// خواندن `library.json` و نوشتن آن در جدول‌های `f2m_*` به‌صورت اتمیک.
pub async fn import_library(pool: &SqlitePool, path: &Path) -> Result<F2mImportResult, String> {
    if !path.is_file() {
        return Ok(F2mImportResult {
            ok: false,
            message: format!("فایل کتابخانه پیدا نشد: {}", path.display()),
            ..Default::default()
        });
    }
    let raw = std::fs::read_to_string(path)
        .map_err(|error| format!("خواندن library.json ناموفق بود: {error}"))?;
    let root: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|error| format!("library.json معتبر نیست: {error}"))?;

    let movies = root
        .get("movies")
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    let asset_root = root.get("assets");
    let image_index = asset_root
        .and_then(|value| value.get("images"))
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    let trailer_index = asset_root
        .and_then(|value| value.get("trailers"))
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();

    let now = now_secs();
    let mut items: i64 = 0;
    let mut assets: i64 = 0;
    let mut new_items: i64 = 0;

    let mut transaction = pool
        .begin()
        .await
        .map_err(|error| format!("شروع تراکنش ناموفق بود: {error}"))?;

    for (id, record) in movies.iter() {
        let metadata = record.get("metadata").cloned().unwrap_or_default();
        let images = record
            .get("images")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        let trailers = record
            .get("trailers")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();

        let poster_path = images
            .iter()
            .find(|image| {
                image.get("kind").and_then(|kind| kind.as_str()) == Some("poster")
                    && image.get("status").and_then(|state| state.as_str()) != Some("failed")
            })
            .or_else(|| images.first())
            .and_then(|image| as_str(image, "abs_path"));
        let backdrop_path = images
            .iter()
            .find(|image| image.get("kind").and_then(|kind| kind.as_str()) == Some("gallery"))
            .and_then(|image| as_str(image, "abs_path"));
        let trailer_path = trailers
            .iter()
            .find(|trailer| trailer.get("status").and_then(|state| state.as_str()) == Some("ok"))
            .and_then(|trailer| as_str(trailer, "abs_path"));

        let existed: Option<i64> = sqlx::query("SELECT 1 AS one FROM f2m_items WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|error| format!("خواندن اثر ناموفق بود: {error}"))?
            .map(|row| row.try_get("one").unwrap_or(1));
        if existed.is_none() {
            new_items += 1;
        }

        sqlx::query(
            "INSERT INTO f2m_items (
                id, source_url, title, original_title, kind, year, imdb_rating, duration, quality,
                status, overview, genres_json, countries_json, directors_json, cast_json,
                languages_json, poster_id, poster_path, backdrop_path, trailer_path,
                images_count, trailers_count, payload_json, updated_at, scraped_at, imported_at
             ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
             ON CONFLICT(id) DO UPDATE SET
                source_url=excluded.source_url, title=excluded.title,
                original_title=excluded.original_title, kind=excluded.kind, year=excluded.year,
                imdb_rating=excluded.imdb_rating, duration=excluded.duration,
                quality=excluded.quality, status=excluded.status, overview=excluded.overview,
                genres_json=excluded.genres_json, countries_json=excluded.countries_json,
                directors_json=excluded.directors_json, cast_json=excluded.cast_json,
                languages_json=excluded.languages_json, poster_id=excluded.poster_id,
                poster_path=excluded.poster_path, backdrop_path=excluded.backdrop_path,
                trailer_path=excluded.trailer_path, images_count=excluded.images_count,
                trailers_count=excluded.trailers_count, payload_json=excluded.payload_json,
                updated_at=excluded.updated_at, scraped_at=excluded.scraped_at,
                imported_at=excluded.imported_at",
        )
        .bind(id)
        .bind(as_str(record, "source_url").unwrap_or_default())
        .bind(as_str(&metadata, "title").unwrap_or_default())
        .bind(as_str(&metadata, "original_title"))
        .bind(as_str(&metadata, "kind"))
        .bind(as_str(&metadata, "year").and_then(|year| year.parse::<i64>().ok()))
        .bind(
            as_str(&metadata, "imdb_rating")
                .and_then(|rating| rating.replace(',', ".").parse::<f64>().ok()),
        )
        .bind(as_str(&metadata, "duration"))
        .bind(as_str_vec(&metadata, "quality"))
        .bind(as_str(record, "status").unwrap_or_default())
        .bind(as_str(&metadata, "story").unwrap_or_default())
        .bind(as_str_vec(&metadata, "genres"))
        .bind(as_str_vec(&metadata, "countries"))
        .bind(as_str_vec(&metadata, "directors"))
        .bind(as_str_vec(&metadata, "cast"))
        .bind(as_str_vec(&metadata, "languages"))
        .bind(as_str(record, "poster_id"))
        .bind(poster_path)
        .bind(backdrop_path)
        .bind(trailer_path)
        .bind(images.len() as i64)
        .bind(trailers.len() as i64)
        .bind(serde_json::to_string(record).unwrap_or_else(|_| "{}".to_string()))
        .bind(as_str(record, "updated_at"))
        .bind(as_str(record, "scraped_at"))
        .bind(now)
        .execute(&mut *transaction)
        .await
        .map_err(|error| format!("ذخیره اثر ناموفق بود: {error}"))?;
        items += 1;
    }

    for (asset_id, asset) in image_index.iter().chain(trailer_index.iter()) {
        let kind = asset.get("kind").and_then(|value| value.as_str()).unwrap_or("");
        let role = if asset_type_is_trailer(asset) {
            "trailer"
        } else {
            kind
        };
        sqlx::query(
            "INSERT INTO f2m_assets (id, movie_id, kind, role, source_url, file_path, abs_path, bytes, status, updated_at)
             VALUES (?,?,?,?,?,?,?,?,?,?)
             ON CONFLICT(id) DO UPDATE SET
                movie_id=excluded.movie_id, kind=excluded.kind, role=excluded.role,
                source_url=excluded.source_url, file_path=excluded.file_path,
                abs_path=excluded.abs_path, bytes=excluded.bytes, status=excluded.status,
                updated_at=excluded.updated_at",
        )
        .bind(asset_id)
        .bind(as_str(asset, "movie_id").unwrap_or_default())
        .bind(asset_kind(asset))
        .bind(role)
        .bind(as_str(asset, "source_url").unwrap_or_default())
        .bind(as_str(asset, "file_path").unwrap_or_default())
        .bind(as_str(asset, "abs_path").unwrap_or_default())
        .bind(
            asset
                .get("bytes")
                .and_then(|value| value.as_i64())
                .or_else(|| asset.get("compressed_size_bytes").and_then(|value| value.as_i64()))
                .unwrap_or(0),
        )
        .bind(as_str(asset, "status").unwrap_or_default())
        .bind(as_str(asset, "updated_at"))
        .execute(&mut *transaction)
        .await
        .map_err(|error| format!("ذخیره دارایی ناموفق بود: {error}"))?;
        assets += 1;
    }

    // پایگاه‌داده دقیقاً آینه‌ی library.json باشد: ردیف‌های حذف‌شده هم پاک شوند.
    let kept_items: std::collections::HashSet<String> = movies.keys().cloned().collect();
    let db_item_ids: Vec<String> = sqlx::query_scalar("SELECT id FROM f2m_items")
        .fetch_all(&mut *transaction)
        .await
        .map_err(|error| format!("خواندن فهرست آثار قدیمی ناموفق بود: {error}"))?;
    for old_id in db_item_ids.iter().filter(|id| !kept_items.contains(*id)) {
        sqlx::query("DELETE FROM f2m_items WHERE id = ?")
            .bind(old_id)
            .execute(&mut *transaction)
            .await
            .map_err(|error| format!("حذف اثر قدیمی ناموفق بود: {error}"))?;
    }

    let mut kept_assets: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    kept_assets.extend(image_index.keys().cloned());
    kept_assets.extend(trailer_index.keys().cloned());
    let db_asset_ids: Vec<String> = sqlx::query_scalar("SELECT id FROM f2m_assets")
        .fetch_all(&mut *transaction)
        .await
        .map_err(|error| format!("خواندن فهرست رسانه‌های قدیمی ناموفق بود: {error}"))?;
    for old_id in db_asset_ids.iter().filter(|id| !kept_assets.contains(*id)) {
        sqlx::query("DELETE FROM f2m_assets WHERE id = ?")
            .bind(old_id)
            .execute(&mut *transaction)
            .await
            .map_err(|error| format!("حذف رسانه قدیمی ناموفق بود: {error}"))?;
    }

    transaction
        .commit()
        .await
        .map_err(|error| format!("ثبت نهایی تراکنش ناموفق بود: {error}"))?;

    Ok(F2mImportResult {
        ok: true,
        items,
        assets,
        new_items,
        message: if new_items > 0 {
            format!("{new_items} اثر جدید از فیلم‌۲مدیا در پایگاه‌داده ثبت شد.")
        } else {
            "کتابخانه به‌روز بود؛ اثر جدیدی ثبت نشد.".to_string()
        },
    })
}

fn asset_kind(asset: &serde_json::Value) -> &'static str {
    if asset_type_is_trailer(asset) {
        "trailer"
    } else {
        "image"
    }
}

fn asset_type_is_trailer(asset: &serde_json::Value) -> bool {
    asset.get("compressed_size_bytes").is_some()
        || asset
            .get("kind")
            .and_then(|value| value.as_str())
            .map(|kind| kind == "trailer")
            .unwrap_or(false)
        || asset.get("source_kind").is_some()
}

#[tauri::command]
pub async fn f2m_import(state: tauri::State<'_, AppState>) -> Result<F2mImportResult, String> {
    import_library(&state.pool, &library_path(&state)).await
}

// ---------------------------------------------------------------------------
// reading items (for the recommender and the UI list)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct F2mItemRow {
    pub id: String,
    pub title: String,
    pub original_title: Option<String>,
    pub kind: Option<String>,
    pub year: Option<i64>,
    pub imdb_rating: Option<f64>,
    pub status: String,
    pub overview: String,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub poster_path: Option<String>,
    pub poster_url: Option<String>,
    pub backdrop_path: Option<String>,
    pub trailer_path: Option<String>,
    pub source_url: String,
    pub site: String,
    pub links_count: i64,
    pub updated_at: Option<String>,
}

fn json_list(raw: Option<String>) -> Vec<String> {
    raw.and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default()
}

/// فهرست آخرین آثار ثبت‌شده با مرتب‌سازی و فیلتر سایت.
///
/// `sort`: newest (پیش‌فرض) | year | rating | title
/// `site`: f2m | zard | all
#[tauri::command]
pub async fn f2m_list_items(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
    query: Option<String>,
    sort: Option<String>,
    site: Option<String>,
    kind: Option<String>,
) -> Result<Vec<F2mItemRow>, String> {
    let limit = limit.unwrap_or(60).clamp(1, 2000);
    let search = query.unwrap_or_default().trim().to_string();
    let order = match sort.as_deref().unwrap_or("newest") {
        "year" => "year IS NULL, year DESC, title COLLATE NOCASE ASC",
        "rating" => "imdb_rating IS NULL, imdb_rating DESC, title COLLATE NOCASE ASC",
        "title" => "title COLLATE NOCASE ASC",
        _ => "updated_at DESC, title COLLATE NOCASE ASC",
    };
    let site_value = site.unwrap_or_else(|| "all".to_string());
    let safe_site: String = site_value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect();
    let site_filter = match site_value.as_str() {
        "all" | "" => String::new(),
        "f2m" => " AND (site = 'f2m' OR site = 'both' OR payload_json LIKE '%\"f2m\"%')".to_string(),
        "zard" => " AND (site = 'zard' OR site = 'both' OR payload_json LIKE '%\"zard\"%')".to_string(),
        _ if !safe_site.is_empty() => format!(
            " AND ((site = '{safe}') OR EXISTS (SELECT 1 FROM json_each(f2m_items.payload_json, '$.sites') WHERE json_each.value = '{safe}'))",
            safe = safe_site
        ),
        _ => String::new(),
    };
    let kind_filter = match kind.as_deref().unwrap_or("all") {
        "movie" => " AND kind = 'movie'",
        "series" => " AND kind = 'series'",
        _ => "",
    };
    // % و _ در ورودی کاربر باید متن ساده باشند، نه الگوی LIKE.
    let escaped = search
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let pattern = format!("%{escaped}%");
    // جستجو روی عنوان، خلاصه و همچنین ستون‌های کامل کاتالوگ (بازیگر، کارگردان، ژانر،
    // کشور و payload_json) تا جستجوی اصلی برنامه از داده‌های فیلم‌۲مدیا/زردفیلم هم استفاده کند.
    let search_sql = if search.is_empty() {
        ""
    } else {
        " AND (title LIKE ? ESCAPE '\\' OR original_title LIKE ? ESCAPE '\\' \
           OR overview LIKE ? ESCAPE '\\' OR COALESCE(cast_json, '') LIKE ? ESCAPE '\\' \
           OR COALESCE(directors_json, '') LIKE ? ESCAPE '\\' \
           OR COALESCE(genres_json, '') LIKE ? ESCAPE '\\' \
           OR COALESCE(countries_json, '') LIKE ? ESCAPE '\\' \
           OR COALESCE(payload_json, '') LIKE ? ESCAPE '\\')"
    };
    let sql = format!(
        "SELECT id, title, original_title, kind, year, imdb_rating, status, overview,\n                genres_json, countries_json, poster_path, poster_url, backdrop_path, trailer_path,\n                source_url, site, links_count, updated_at\n         FROM f2m_items\n         WHERE 1 = 1{site_filter}{kind_filter}{search_sql}\n         ORDER BY {order} LIMIT ?"
    );
    let mut query_builder = sqlx::query(&sql);
    if !search.is_empty() {
        for _ in 0..8 {
            query_builder = query_builder.bind(&pattern);
        }
    }
    let rows = query_builder
        .bind(limit)
        .fetch_all(&state.pool)
        .await
        .map_err(|error| format!("خواندن آثار فیلم‌۲مدیا ناموفق بود: {error}"))?;

    Ok(rows
        .into_iter()
        .map(|row| F2mItemRow {
            id: row.try_get("id").unwrap_or_default(),
            title: row.try_get("title").unwrap_or_default(),
            original_title: row.try_get("original_title").ok().flatten(),
            kind: row.try_get("kind").ok().flatten(),
            year: row.try_get("year").ok().flatten(),
            imdb_rating: row.try_get("imdb_rating").ok().flatten(),
            status: row.try_get("status").unwrap_or_default(),
            overview: row.try_get("overview").unwrap_or_default(),
            genres: json_list(row.try_get("genres_json").ok().flatten()),
            countries: json_list(row.try_get("countries_json").ok().flatten()),
            poster_path: row.try_get("poster_path").ok().flatten(),
            poster_url: row.try_get("poster_url").ok().flatten(),
            backdrop_path: row.try_get("backdrop_path").ok().flatten(),
            trailer_path: row.try_get("trailer_path").ok().flatten(),
            source_url: row.try_get("source_url").unwrap_or_default(),
            site: row.try_get("site").unwrap_or_default(),
            links_count: row.try_get("links_count").unwrap_or(0),
            updated_at: row.try_get("updated_at").ok().flatten(),
        })
        .collect())
}

// ---------------------------------------------------------------------------
// full detail of one catalog item (for the details modal)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct F2mItemDetail {
    pub id: String,
    pub title: String,
    pub original_title: Option<String>,
    pub kind: Option<String>,
    pub media_type: Option<String>,
    pub year: Option<i64>,
    pub imdb_rating: Option<f64>,
    pub status: String,
    pub overview: String,
    pub synopsis: String,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub directors: Vec<String>,
    pub writers: Vec<String>,
    pub cast: Vec<String>,
    pub languages: Vec<String>,
    pub audio_langs: Vec<String>,
    pub subtitle_langs: Vec<String>,
    pub has_dub: bool,
    pub has_sub: bool,
    pub has_hardsub: bool,
    pub is_iranian: bool,
    pub is_anime: bool,
    pub is_animation: bool,
    pub animation_type: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub trailer_path: Option<String>,
    pub poster_url: Option<String>,
    pub source_url: String,
    pub site: String,
    pub links_count: i64,
    pub updated_at: Option<String>,
}

fn payload_text_list(payload: &serde_json::Value, key: &str) -> Vec<String> {
    match payload.get(key) {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        Some(serde_json::Value::String(raw)) => {
            serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

fn payload_bool(payload: &serde_json::Value, key: &str) -> bool {
    match payload.get(key) {
        Some(serde_json::Value::Bool(value)) => *value,
        Some(serde_json::Value::Number(value)) => value.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

#[tauri::command]
pub async fn f2m_item_detail(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<F2mItemDetail, String> {
    let row = sqlx::query(
        "SELECT id, title, original_title, kind, year, imdb_rating, status, overview,\n                genres_json, countries_json, directors_json, cast_json, languages_json,\n                poster_path, poster_url, backdrop_path, trailer_path, source_url, site,\n                links_count, updated_at, payload_json, is_iranian, is_anime, animation_type, media_type\n         FROM f2m_items WHERE id = ?",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|error| format!("خواندن اطلاعات اثر ناموفق بود: {error}"))?
    .ok_or_else(|| "این اثر در کاتالوگ پیدا نشد.".to_string())?;
    let raw_payload: Option<String> = row.try_get("payload_json").ok().flatten();
    let payload: serde_json::Value = raw_payload
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or(serde_json::Value::Null);
    let genres = json_list(row.try_get("genres_json").ok().flatten());
    let mut countries = json_list(row.try_get("countries_json").ok().flatten());
    if countries.is_empty() {
        countries = payload_text_list(&payload, "countries");
    }
    let mut directors = json_list(row.try_get("directors_json").ok().flatten());
    if directors.is_empty() {
        directors = payload_text_list(&payload, "directors");
    }
    let writers = payload_text_list(&payload, "writers");
    let cast = json_list(row.try_get("cast_json").ok().flatten());
    let languages = json_list(row.try_get("languages_json").ok().flatten());
    let audio_langs = payload_text_list(&payload, "audioLangs");
    let subtitle_langs = payload_text_list(&payload, "subtitleLangs");
    let overview: String = row.try_get("overview").unwrap_or_default();
    let synopsis = payload
        .get("synopsisFull")
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            payload
                .get("plotFa")
                .and_then(|value| value.as_str())
                .map(str::to_string)
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| overview.clone());
    let animation_type = row
        .try_get::<Option<String>, _>("animation_type")
        .ok()
        .flatten()
        .or_else(|| {
            payload
                .get("animationType")
                .and_then(|value| value.as_str())
                .map(str::to_string)
        });
    let media_type = row
        .try_get::<Option<String>, _>("media_type")
        .ok()
        .flatten()
        .or_else(|| {
            payload
                .get("mediaType")
                .and_then(|value| value.as_str())
                .map(str::to_string)
        });
    Ok(F2mItemDetail {
        id: row.try_get("id").unwrap_or_default(),
        title: row.try_get("title").unwrap_or_default(),
        original_title: row.try_get("original_title").ok().flatten(),
        kind: row.try_get("kind").ok().flatten(),
        media_type,
        year: row.try_get("year").ok().flatten(),
        imdb_rating: row.try_get("imdb_rating").ok().flatten(),
        status: row.try_get("status").unwrap_or_default(),
        overview,
        synopsis,
        genres,
        countries,
        directors,
        writers,
        cast,
        languages,
        audio_langs,
        subtitle_langs,
        has_dub: payload_bool(&payload, "hasDub"),
        has_sub: payload_bool(&payload, "hasSub"),
        has_hardsub: payload_bool(&payload, "hasHardsub"),
        is_iranian: row.try_get::<Option<i64>, _>("is_iranian").ok().flatten().unwrap_or(0) != 0,
        is_anime: row.try_get::<Option<i64>, _>("is_anime").ok().flatten().unwrap_or(0) != 0,
        is_animation: payload_bool(&payload, "isAnimation"),
        animation_type,
        poster_path: row.try_get("poster_path").ok().flatten(),
        backdrop_path: row.try_get("backdrop_path").ok().flatten(),
        trailer_path: row.try_get("trailer_path").ok().flatten(),
        poster_url: row.try_get("poster_url").ok().flatten(),
        source_url: row.try_get("source_url").unwrap_or_default(),
        site: row.try_get("site").unwrap_or_default(),
        links_count: row.try_get("links_count").unwrap_or(0),
        updated_at: row.try_get("updated_at").ok().flatten(),
    })
}

// ---------------------------------------------------------------------------
// captcha handshake
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct F2mCaptcha {
    pub image_path: String,
    /// تصویر به‌صورت data URL؛ مستقل از asset protocol و قفل فایل ویندوز.
    pub image_data: String,
    pub attempt: i64,
    pub at: i64,
}

#[tauri::command]
pub fn f2m_latest_captcha(state: tauri::State<'_, AppState>) -> Result<Option<F2mCaptcha>, String> {
    // دو موتور کپچا دارند: اسکرپر قدیمی (f2m/captcha/last_captcha.json) و
    // موتور کاتالوگ (state/captcha/last.json). تازه‌ترین را نشان بده.
    let candidates = [
        output_dir(&state).join("captcha").join("last_captcha.json"),
        state.app_dir.join("state").join("captcha").join("last.json"),
    ];
    let path = candidates
        .into_iter()
        .filter(|candidate| candidate.is_file())
        .max_by_key(|candidate| {
            std::fs::metadata(candidate)
                .and_then(|meta| meta.modified())
                .ok()
        });
    let Some(path) = path else {
        return Ok(None);
    };
    let raw = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let image_path = value
        .get("image_path")
        .and_then(|item| item.as_str())
        .unwrap_or_default()
        .to_string();
    if image_path.is_empty() || !Path::new(&image_path).is_file() {
        return Ok(None);
    }
    let bytes = match std::fs::read(&image_path) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        _ => return Ok(None),
    };
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/png"
    };
    let image_data = format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    );
    let at = std::fs::metadata(&image_path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_else(now_secs);
    Ok(Some(F2mCaptcha {
        image_path,
        image_data,
        attempt: value.get("attempt").and_then(|item| item.as_i64()).unwrap_or(1),
        at,
    }))
}

/// کد کپچا را در فایل می‌نویسد؛ اسکرپر همان لحظه آن را می‌خواند.
#[tauri::command]
pub fn f2m_submit_captcha(state: tauri::State<'_, AppState>, code: String) -> Result<bool, String> {
    let digits: String = code.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if !(4..=6).contains(&digits.len()) {
        return Err("کد کپچا باید ۴ تا ۶ رقم باشد.".to_string());
    }
    let old_folder = output_dir(&state).join("captcha");
    let new_folder = state.app_dir.join("state").join("captcha");
    for folder in [&old_folder, &new_folder] {
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("ساخت پوشه کپچا ناموفق بود: {error}"))?;
        std::fs::write(folder.join("code.txt"), &digits)
            .map_err(|error| format!("نوشتن کد کپچا ناموفق بود: {error}"))?;
    }
    Ok(true)
}

// ---------------------------------------------------------------------------
// running the scraper
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct F2mRunStart {
    pub started: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct F2mProgress {
    line: String,
    state: String,
    running: bool,
}

fn emit(app: &tauri::AppHandle, line: &str, state: &str, running: bool) {
    let _ = app.emit(
        RUN_EVENT,
        F2mProgress {
            line: line.to_string(),
            state: state.to_string(),
            running,
        },
    );
}

#[tauri::command]
pub async fn f2m_run_update(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    max_pages: Option<u32>,
    force: Option<bool>,
) -> Result<F2mRunStart, String> {
    {
        let guard = state.f2m_pid.lock().map_err(|_| "قفل اجرا در دسترس نیست.".to_string())?;
        if guard.is_some() {
            return Err("یک به‌روزرسانی در حال اجراست.".to_string());
        }
    }

    let scraper_dir = find_scraper_dir(&state.app_dir)
        .ok_or_else(|| "پوشه اسکرپر پیدا نشد؛ F2M_SCRAPER_DIR را تنظیم کنید.".to_string())?;
    let python = find_python(&state.app_dir)
        .ok_or_else(|| "پایتون پیدا نشد؛ پایتون ۳ را نصب کنید.".to_string())?;

    let out_dir = output_dir(&state);
    let captcha_dir = out_dir.join("captcha");
    tokio::fs::create_dir_all(&captcha_dir)
        .await
        .map_err(|error| format!("ساخت پوشه خروجی ناموفق بود: {error}"))?;
    let code_file = captcha_dir.join("code.txt");
    let _ = tokio::fs::remove_file(&code_file).await;

    let mut command = tokio::process::Command::new(&python);
    command
        .current_dir(&scraper_dir)
        // خروجی UTF-8 و بدون بافر تا متن فارسی و لاگ‌ها زنده برسند.
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .arg("-m")
        .arg("film2media")
        .arg("--update")
        .arg("--output-dir")
        .arg(&out_dir)
        .arg("--captcha-file")
        .arg(&code_file)
        .arg("--no-open-captcha")
        .arg("--max-pages")
        .arg(max_pages.unwrap_or(5).clamp(1, 200).to_string());
    if force.unwrap_or(false) {
        command.arg("--force");
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        command.creation_flags(0x0800_0000);
    }

    let started_at = now_secs();
    sqlx::query(
        "INSERT INTO f2m_runs (started_at, status, message) VALUES (?, 'running', '')",
    )
    .bind(started_at)
    .execute(&state.pool)
    .await
    .map_err(|error| format!("ثبت اجرای جدید ناموفق بود: {error}"))?;
    let run_id: i64 = sqlx::query("SELECT last_insert_rowid() AS id")
        .fetch_one(&state.pool)
        .await
        .map_err(|error| format!("شناسه اجرا خوانده نشد: {error}"))?
        .try_get("id")
        .unwrap_or(0);

    let mut child = command
        .spawn()
        .map_err(|error| format!("اجرای اسکرپر ناموفق بود: {error}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Some(pid) = child.id() {
        let mut guard = state.f2m_pid.lock().map_err(|_| "قفل اجرا در دسترس نیست.".to_string())?;
        *guard = Some(pid);
    }

    emit(&app, "به‌روزرسانی آغاز شد...", "starting", true);

    let app_handle = app.clone();
    let pool = state.pool.clone();
    let library = library_path(&state);
    let log_path = out_dir.join("f2m_run.log");

    tokio::spawn(async move {
        let mut lines: Vec<String> = Vec::new();

        if let Some(out) = stdout {
            pump_lines(out, &app_handle, &mut lines).await;
        }
        if let Some(err) = stderr {
            pump_lines(err, &app_handle, &mut lines).await;
        }

        let status = child.wait().await.ok();
        if let Ok(mut guard) = app_handle.state::<AppState>().f2m_pid.lock() {
            *guard = None;
        }

        let exit_ok = status.map(|value| value.success()).unwrap_or(false);
        let (new_items, processed, found, skipped, failed) = read_stats(&library);
        let message = match import_library(&pool, &library).await {
            Ok(result) => result.message,
            Err(error) => error,
        };

        let _ = tokio::fs::write(&log_path, lines.join("\n")).await;
        let _ = sqlx::query(
            "UPDATE f2m_runs SET finished_at = ?, status = ?, new_items = ?, found = ?,
                 processed = ?, skipped = ?, failed = ?, message = ? WHERE id = ?",
        )
        .bind(now_secs())
        .bind(if exit_ok { "finished" } else { "failed" })
        .bind(new_items)
        .bind(found)
        .bind(processed)
        .bind(skipped)
        .bind(failed)
        .bind(&message)
        .bind(run_id)
        .execute(&pool)
        .await;

        emit(
            &app_handle,
            &format!(
                "پایان: {} | آثار جدید: {} | پردازش‌شده: {}",
                if exit_ok { "موفق" } else { "با خطا" },
                new_items,
                processed
            ),
            if exit_ok { "finished" } else { "failed" },
            false,
        );
    });

    Ok(F2mRunStart {
        started: true,
        message: "به‌روزرسانی در پس‌زمینه آغاز شد.".to_string(),
    })
}

/// خواندن خام خروجی و تبدیل آزادانه به UTF-8؛ یک بایت خراب کل گزارش را قطع نمی‌کند.
pub(crate) async fn pump_lines<R: tokio::io::AsyncRead + Unpin>(
    stream: R,
    app: &tauri::AppHandle,
    lines: &mut Vec<String>,
) {
    let mut reader = BufReader::new(stream);
    let mut buffer: Vec<u8> = Vec::new();
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buffer)
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                emit(app, &line, "running", true);
                lines.push(line);
                if lines.len() > MAX_LOG_LINES {
                    lines.remove(0);
                }
            }
        }
    }
}

/// خواندن آمار از `run_status.json` که اسکرپر می‌نویسد.
fn read_stats(library: &Path) -> (i64, i64, i64, i64, i64) {
    let status_path = library.with_file_name("run_status.json");
    let raw = match std::fs::read_to_string(status_path) {
        Ok(raw) => raw,
        Err(_) => return (0, 0, 0, 0, 0),
    };
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
    let stats = value.get("stats").cloned().unwrap_or_default();
    let get = |key: &str| stats.get(key).and_then(|item| item.as_i64()).unwrap_or(0);
    (get("new"), get("processed"), get("found"), get("skipped"), get("failed"))
}

#[tauri::command]
pub fn f2m_cancel(state: tauri::State<'_, AppState>) -> Result<bool, String> {
    let mut guard = state.f2m_pid.lock().map_err(|_| "قفل اجرا در دسترس نیست.".to_string())?;
    // اگر برنامه بسته و باز شده باشد، pid از فایل وضعیت موتور کاتالوگ خوانده می‌شود
    // (فقط اگر پروسه واقعاً زنده باشد).
    let tracked = guard.take();
    drop(guard);
    let state_dir = state.app_dir.join("state");
    // اول پرچم توقف را بنویس تا موتور خودش تمیز بایستد.
    let _ = std::fs::write(state_dir.join("stop.flag"), b"stop");
    // گاهی لانچر پایتون یک پروسه فرزند واقعی می‌سازد؛ هر دو شناسه را پیگیری کن.
    let from_status = super::catalog::status_pid(&state_dir);
    let pids: Vec<u32> = [tracked, from_status]
        .into_iter()
        .flatten()
        .collect();
    for _ in 0..20 {
        if !pids.iter().any(|pid| super::catalog::pid_alive(*pid)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let mut killed = false;
    for pid in &pids {
        if super::catalog::pid_alive(*pid) {
            super::catalog::kill_pid(*pid, &state_dir);
            killed = true;
        }
    }
    if tracked.is_some() || from_status.is_some() {
        super::catalog::mark_stopped(&state_dir);
    }
    Ok(killed || !pids.is_empty())
}
