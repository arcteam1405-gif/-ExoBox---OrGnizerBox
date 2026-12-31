//! Stage 15-A — identification of archive files against the scraped catalog.
//!
//! The existing `catalog/catalog.sqlite3` (built by `catalog_scraper`) is the
//! primary source. This module only reads that file: it never writes to it,
//! never copies it, and never creates a second movie catalog.
//!
//! Lookup order:
//! 1. External ids (`titles.imdb_id`, `titles.tmdb_id` — indexed).
//! 2. Release file name (`links.filename_norm` — indexed).
//! 3. Normalized English title (`titles.title_en_norm` — indexed).
//! 4. FTS5 (`titles_fts`) for Persian titles and alternative titles, then exact
//!    normalized comparison in Rust.
//!
//! Weak or ambiguous evidence returns `needs_review`; nothing is saved here.

pub mod identity;
pub(crate) mod normalize;
mod ranking;
pub mod series;
mod sidecar;

use sidecar::SidecarEvidence;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::OnceLock;
use std::time::Instant;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tauri::Emitter;

use crate::state::AppState;

const CATALOG_STATE_NEEDS_REVIEW: &str = "needs_review";

/// پرچم توقف اسکن فقط‌خواندنی (از رابط کاربری).
pub static ORGANIZER_SCAN_CANCEL: AtomicBool = AtomicBool::new(false);

fn imdb_in_text_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\b(tt\d{5,10})\b").unwrap())
}

/// مسیر واقعی کاتالوگ از مدیر داده مرکزی: اگر مسیر داده تنظیم شده باشد همان
/// معتبر است و در حالت آفلاین یا تعویض درایو به کاتالوگ دیگری برنمی‌گردد.
pub fn resolve_catalog_dir(app_dir: &Path, settings: &super::settings::SettingsFile) -> Result<PathBuf,String> {
    let location = super::data_manager::resolve_catalog(app_dir, settings);
    if location.state == "ok" { Ok(location.dir) } else { Err(location.message) }
}

/// موقعیت کاتالوگ برای خواندن؛ اگر آفلاین/ناموجود/درایو اشتباه باشد خطای توضیحی برمی‌گردد.
fn catalog_read_location(state: &AppState) -> Result<super::data_manager::CatalogLocation, String> {
    let settings = super::settings::load_settings(&state.app_dir);
    let location = super::data_manager::resolve_catalog(&state.app_dir, &settings);
    if location.state != "ok" {
        return Err(location.message);
    }
    Ok(location)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IdentifyMediaRequest {
    /// Original file or folder name. Used for filename, release parsing and ids.
    #[serde(default)]
    pub raw_name: Option<String>,
    /// Optional title chosen or edited by the user.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub year: Option<i64>,
    #[serde(default)]
    pub season: Option<i64>,
    #[serde(default)]
    pub episode: Option<i64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<String>,
    /// `movie` or `series`, when already known.
    #[serde(default)]
    pub kind: Option<String>,
    /// Absolute path on disk (read-only context).
    #[serde(default)]
    pub path: Option<String>,
    /// Scan root selected by the user.
    #[serde(default)]
    pub root: Option<String>,
    /// Path relative to the scan root, including the filename.
    #[serde(default)]
    pub relative_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerCatalogInfo {
    pub db_path: String,
    pub exists: bool,
    pub schema_version: String,
    pub titles: i64,
    pub movies: i64,
    pub series: i64,
    pub links: i64,
    pub people: i64,
    pub sources: i64,
    pub fts_available: bool,
    pub posters: i64,
    pub banners: i64,
    pub versions: i64,
    pub titles_with_poster: i64,
    pub titles_with_fa: i64,
    pub titles_with_en: i64,
    pub titles_with_genres: i64,
    pub catalog_dir: String,
    pub fields: Vec<String>,
    pub missing_fields: Vec<String>,
    pub indexes: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSeasonInfo {
    pub season: i64,
    pub episodes: Vec<i64>,
    pub qualities: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IdentifiedTitle {
    pub id: String,
    pub kind: String,
    pub title_fa: String,
    pub title_en: String,
    pub aka: Vec<String>,
    pub year: Option<i64>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub imdb_rating: Option<f64>,
    pub synopsis_short: String,
    pub poster_path: Option<String>,
    pub has_dub: bool,
    pub has_hardsub: bool,
    pub has_sub: bool,
    /// Catalog animation flag (existing catalog column or genres; no schema change).
    #[serde(default)]
    pub is_animation: bool,
    #[serde(default)]
    pub animation_type: Option<String>,
    pub latest_season: Option<i64>,
    pub latest_episode: Option<i64>,
    pub seasons: Vec<CatalogSeasonInfo>,
    pub directors: Vec<String>,
    pub cast: Vec<String>,
    pub synopsis_full: String,
    pub banner_path: Option<String>,
    /// Validated catalog trailer asset linked to this title, when present.
    #[serde(default)]
    pub trailer_path: Option<String>,
    pub versions: Vec<CatalogVersionInfo>,
    pub qualities: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogVersionInfo {
    pub audio: String,
    pub label_fa: String,
    pub season: Option<i64>,
    pub episodes_count: Option<i64>,
    pub quality: String,
    pub encoder: String,
    pub avg_size: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ReleaseMetadata {
    pub tags: Vec<String>,
    pub episodes: Vec<i64>,
    pub episode_date: Option<String>,
    pub quality: Option<i64>,
    pub source: Option<String>,
    /// `dubbed` | `dual_audio` | `original`; release tags are evidence only.
    pub audio: Option<String>,
    /// `sub` | `hardsub` | `softsub`.
    pub subtitle: Option<String>,
    /// `farsi` | `english` | `multi`.
    pub language: Option<String>,
    pub release_group: Option<String>,
    pub container: Option<String>,
    /// Release-specific edition token such as `2Dooble` or `3Dubbed`.
    pub edition: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IdentifyCandidate {
    pub title_id: String,
    pub kind: String,
    pub title_fa: String,
    pub title_en: String,
    pub year: Option<i64>,
    pub score: f64,
    pub matched_by: String,
    pub year_delta: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IdentifyMediaResult {
    /// `matched` | `needs_review` | `unmatched` | `unavailable`
    pub state: String,
    pub confidence: f64,
    pub reason: String,
    pub matched_by: String,
    pub title: Option<IdentifiedTitle>,
    pub candidates: Vec<IdentifyCandidate>,
    pub parsed_title: String,
    pub parsed_year: Option<i64>,
    pub parsed_season: Option<i64>,
    pub parsed_episode: Option<i64>,
    /// For a series: is the requested season/episode present in `links`?
    pub episode_known: Option<bool>,
    pub source: String,
    /// Evidence source for title/season/episode (filename, parent_folder, manual).
    pub title_source: Option<String>,
    pub season_source: Option<String>,
    pub episode_source: Option<String>,
    /// Human-readable explanation of the decision.
    pub explanation: String,
    /// Non-fatal warnings and mandatory-review conflicts.
    pub warnings: Vec<String>,
    pub conflicts: Vec<String>,
    /// `episode` | `movie` | `extra` | `unknown`.
    pub media_role: String,
    /// Release tags parsed from the filename (evidence, not stream truth).
    #[serde(default)]
    pub release: ReleaseMetadata,
    /// Read-only metadata sidecar evidence from the file's folders.
    #[serde(default)]
    pub sidecar: SidecarEvidence,
    /// True when filename season and folder season agree.
    #[serde(default)]
    pub season_agreement: bool,
    /// Jalali (Persian) year preserved as evidence; never converted automatically.
    #[serde(default)]
    pub jalali_year: Option<i64>,
    /// Folder-level evidence for legacy/unnumbered sequences (no fake episodes).
    #[serde(default)]
    pub folder_group: Option<SeriesFolderGroup>,
}

/// Serializable folder-level group evidence attached to every file in a folder.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SeriesFolderGroup {
    pub folder: String,
    pub folder_title: Option<String>,
    pub video_count: usize,
    pub extensions: Vec<String>,
    pub mixed_extensions: bool,
    pub pattern: String,
    pub natural_order: Vec<String>,
    pub original_numbers: Vec<Option<i64>>,
    pub proposed_episodes: Vec<Option<i64>>,
    pub season: Option<i64>,
    pub jalali_year: Option<i64>,
    pub large_file_hint: bool,
    pub series_likely: bool,
    pub reason: String,
}

struct TitleRecord {
    id: String,
    kind: String,
    title_fa: String,
    title_en: String,
    title_en_norm: String,
    aka: Vec<String>,
    year: Option<i64>,
    imdb_id: Option<String>,
    tmdb_id: Option<String>,
    genres: Vec<String>,
    countries: Vec<String>,
    imdb_rating: Option<f64>,
    synopsis_short: String,
    poster_path: Option<String>,
    has_dub: bool,
    has_hardsub: bool,
    has_sub: bool,
    is_animation: bool,
    animation_type: Option<String>,
    trailer_path: Option<String>,
    latest_season: Option<i64>,
    latest_episode: Option<i64>,
    directors: Vec<String>,
    synopsis_full: String,
    banner_path: Option<String>,
}

#[derive(Debug, Clone)]
struct Seed {
    base: f64,
    matched_by: String,
}

impl Seed {
    fn new(base: f64, matched_by: &str) -> Self {
        Self {
            base,
            matched_by: matched_by.to_string(),
        }
    }
}

fn col_expr(columns: &HashSet<String>, name: &str) -> String {
    if columns.contains(name) {
        name.to_string()
    } else {
        "NULL".to_string()
    }
}

fn text_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> String {
    row.try_get::<Option<String>, _>(column)
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
}

fn opt_text_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<String> {
    let value = text_of(row, column);
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn int_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<i64> {
    row.try_get::<Option<i64>, _>(column).ok().flatten()
}

fn real_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<f64> {
    row.try_get::<Option<f64>, _>(column).ok().flatten()
}

fn flag_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> bool {
    int_of(row, column).unwrap_or(0) != 0
}

fn parse_text_list(raw: Option<String>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(items) = value.as_array() {
            for item in items {
                let text = match item {
                    serde_json::Value::String(text) => Some(text.clone()),
                    serde_json::Value::Object(map) => map
                        .get("fa")
                        .or_else(|| map.get("name_en"))
                        .or_else(|| map.get("iso"))
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    _ => None,
                };
                if let Some(text) = text {
                    let text = text.trim().to_string();
                    if !text.is_empty() && !out.contains(&text) {
                        out.push(text);
                    }
                }
            }
            return out;
        }
        if let Some(text) = value.as_str() {
            let text = text.trim().to_string();
            if !text.is_empty() {
                out.push(text);
            }
            return out;
        }
    }
    out.push(trimmed.to_string());
    out
}

pub(super) async fn load_title_columns(pool: &SqlitePool) -> Result<HashSet<String>, String> {
    let rows = sqlx::query("PRAGMA table_info(titles)")
        .fetch_all(pool)
        .await
        .map_err(|error| format!("خواندن ستون‌های جدول عنوان‌های کاتالوگ ناموفق بود: {error}"))?;
    let mut names: HashSet<String> = HashSet::new();
    for row in rows {
        if let Ok(name) = row.try_get::<String, _>("name") {
            names.insert(name);
        }
    }
    if !names.contains("id") || !names.contains("type") {
        return Err("جدول titles در پایگاه‌داده کاتالوگ ساختار معتبر ندارد.".to_string());
    }
    Ok(names)
}

async fn count_rows(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .unwrap_or(0)
}

async fn has_fts(pool: &SqlitePool) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'titles_fts'",
    )
    .fetch_one(pool)
    .await
    .unwrap_or(0)
        > 0
}

async fn load_title(
    pool: &SqlitePool,
    columns: &HashSet<String>,
    catalog_dir: &Path,
    id: &str,
) -> Result<Option<TitleRecord>, String> {
    let sql = format!(
        "SELECT id, type, {} AS title_fa, {} AS title_en, {} AS title_en_norm, {} AS aka, \
                {} AS year, {} AS imdb_id, {} AS tmdb_id, {} AS genres, {} AS countries, \
                {} AS imdb_rating, {} AS synopsis_short, {} AS has_dub, {} AS has_hardsub, \
                {} AS has_sub, {} AS is_animation, {} AS animation_type, \
                {} AS latest_season, {} AS latest_episode, \
                {} AS directors, {} AS synopsis_full \
         FROM titles WHERE id = ? LIMIT 1",
        col_expr(columns, "title_fa"),
        col_expr(columns, "title_en"),
        col_expr(columns, "title_en_norm"),
        col_expr(columns, "aka"),
        col_expr(columns, "year"),
        col_expr(columns, "imdb_id"),
        col_expr(columns, "tmdb_id"),
        col_expr(columns, "genres"),
        col_expr(columns, "countries"),
        col_expr(columns, "imdb_rating"),
        col_expr(columns, "synopsis_short"),
        col_expr(columns, "has_dub"),
        col_expr(columns, "has_hardsub"),
        col_expr(columns, "has_sub"),
        col_expr(columns, "is_animation"),
        col_expr(columns, "animation_type"),
        col_expr(columns, "latest_season"),
        col_expr(columns, "latest_episode"),
        col_expr(columns, "directors"),
        col_expr(columns, "synopsis_full"),
    );
    let row = sqlx::query(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|error| format!("خواندن عنوان کاتالوگ ناموفق بود: {error}"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let poster_path = load_poster_path(pool, catalog_dir, id).await;
    let banner_path = match load_asset_path(pool, catalog_dir, id, "banner").await {
        Some(path) => Some(path),
        None => load_asset_path(pool, catalog_dir, id, "backdrop").await,
    };
    let trailer_path = load_trailer_path(pool, catalog_dir, id).await;
    Ok(Some(TitleRecord {
        id: text_of(&row, "id"),
        kind: text_of(&row, "type"),
        title_fa: text_of(&row, "title_fa"),
        title_en: text_of(&row, "title_en"),
        title_en_norm: text_of(&row, "title_en_norm"),
        aka: parse_text_list(opt_text_of(&row, "aka")),
        year: int_of(&row, "year"),
        imdb_id: opt_text_of(&row, "imdb_id"),
        tmdb_id: opt_text_of(&row, "tmdb_id"),
        genres: parse_text_list(opt_text_of(&row, "genres")),
        countries: parse_text_list(opt_text_of(&row, "countries")),
        imdb_rating: real_of(&row, "imdb_rating"),
        synopsis_short: text_of(&row, "synopsis_short"),
        poster_path,
        has_dub: flag_of(&row, "has_dub"),
        has_hardsub: flag_of(&row, "has_hardsub"),
        has_sub: flag_of(&row, "has_sub"),
        is_animation: flag_of(&row, "is_animation"),
        animation_type: opt_text_of(&row, "animation_type"),
        trailer_path,
        latest_season: int_of(&row, "latest_season"),
        latest_episode: int_of(&row, "latest_episode"),
        directors: parse_text_list(opt_text_of(&row, "directors")),
        synopsis_full: text_of(&row, "synopsis_full"),
        banner_path,
    }))
}

pub(super) fn resolve_asset_path(catalog_dir: &Path, relative: &str) -> Option<String> {
    let relative = relative.trim();
    if relative.is_empty() {
        return None;
    }
    let path = Path::new(relative);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        catalog_dir.join(path)
    };
    // Stale DB entries can survive a catalog move. Only display files
    // under the selected catalog, including after resolving junctions.
    let actual = absolute.canonicalize().ok()?;
    if !actual.starts_with(catalog_dir.canonicalize().ok()?) || !actual.is_file() {
        return None;
    }
    Some(absolute.to_string_lossy().to_string())
}

async fn load_asset_path(
    pool: &SqlitePool,
    catalog_dir: &Path,
    title_id: &str,
    kind: &str,
) -> Option<String> {
    let rows = sqlx::query(
        "SELECT file_path FROM assets WHERE title_id = ? AND kind = ? AND status = 'ok' \
           AND COALESCE(file_path, '') <> '' ORDER BY file_path",
    )
    .bind(title_id)
    .bind(kind)
    .fetch_all(pool)
    .await
    .ok()?;
    rows.iter().find_map(|row| {
        let path=resolve_asset_path(catalog_dir,&opt_text_of(row, "file_path")?)?;
        super::backfill::completion::valid_image(Path::new(&path)).then_some(path)
    })
}

async fn load_poster_path(pool: &SqlitePool, catalog_dir: &Path, title_id: &str) -> Option<String> {
    load_asset_path(pool, catalog_dir, title_id, "poster").await
}

/// Catalog-downloaded trailer asset linked to the same title (read-only).
async fn load_trailer_path(pool: &SqlitePool, catalog_dir: &Path, title_id: &str) -> Option<String> {
    let rows = sqlx::query(
        "SELECT file_path FROM trailers WHERE title_id = ? AND status IN ('ok','oversize') \
           AND COALESCE(file_path, '') <> '' ORDER BY file_path",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await
    .ok()?;
    let video_ok = |path: &str| {
        crate::fsutil::is_video_file(path)
            && Path::new(path)
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
    };
    if let Some(found) = rows.iter().find_map(|row| {
        let path = resolve_asset_path(catalog_dir, &opt_text_of(row, "file_path")?)?;
        video_ok(&path).then_some(path)
    }) {
        return Some(found);
    }
    // Filename based on title_id (including non-English names and other sites).
    let trailers_dir = catalog_dir.join("media").join("trailers");
    let mut matches: Vec<PathBuf> = std::fs::read_dir(&trailers_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_string_lossy().to_string();
            let stem = path.file_stem()?.to_string_lossy().to_string();
            (stem == title_id || stem.starts_with(&format!("{title_id}.")))
                .then_some(path)
        })
        .filter(|path| path.is_file())
        .collect();
    matches.sort();
    matches
        .into_iter()
        .find_map(|path| resolve_asset_path(catalog_dir, &path.to_string_lossy()))
        .filter(|path| video_ok(path))
}

async fn load_cast(pool: &SqlitePool, title_id: &str) -> Vec<String> {
    let rows = match sqlx::query(
        "SELECT COALESCE(NULLIF(TRIM(p.name_fa), ''), TRIM(p.name_en)) AS name \
         FROM title_people tp JOIN people p ON p.id = tp.person_id \
         WHERE tp.title_id = ? AND tp.role_type = 'actor' \
         ORDER BY COALESCE(tp.billing_order, 999), p.name_en LIMIT 12",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    let mut names: Vec<String> = Vec::new();
    for row in rows {
        let name = text_of(&row, "name");
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

pub(super) async fn completion_title(pool:&SqlitePool, cols:&HashSet<String>, root:&Path, id:&str)->Result<Option<IdentifiedTitle>,String>{
    let Some(t)=load_title(pool,cols,root,id).await? else {return Ok(None)};
    Ok(Some(IdentifiedTitle{
        id:t.id, kind:t.kind,title_fa:t.title_fa,title_en:t.title_en,year:t.year,tmdb_id:t.tmdb_id,imdb_id:t.imdb_id,
        genres:t.genres,countries:t.countries,imdb_rating:t.imdb_rating,synopsis_short:t.synopsis_short,
        synopsis_full:t.synopsis_full,directors:t.directors,cast:load_cast(pool,id).await,
        poster_path:t.poster_path,banner_path:t.banner_path,trailer_path:t.trailer_path,
        ..Default::default()
    }))
}

async fn load_versions(pool: &SqlitePool, title_id: &str) -> Vec<CatalogVersionInfo> {
    let rows = match sqlx::query(
        "SELECT audio, COALESCE(label_fa, '') AS label_fa, season, episodes_count, \
                COALESCE(quality, '') AS quality, COALESCE(encoder, '') AS encoder, \
                COALESCE(avg_size, '') AS avg_size \
         FROM versions WHERE title_id = ? ORDER BY season, audio LIMIT 30",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    rows.into_iter()
        .map(|row| CatalogVersionInfo {
            audio: text_of(&row, "audio"),
            label_fa: text_of(&row, "label_fa"),
            season: int_of(&row, "season"),
            episodes_count: int_of(&row, "episodes_count"),
            quality: text_of(&row, "quality"),
            encoder: text_of(&row, "encoder"),
            avg_size: text_of(&row, "avg_size"),
        })
        .collect()
}

async fn load_qualities(pool: &SqlitePool, title_id: &str) -> Vec<i64> {
    let rows = match sqlx::query(
        "SELECT DISTINCT quality FROM links WHERE title_id = ? AND quality IS NOT NULL ORDER BY quality",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<i64> = Vec::new();
    for row in rows {
        if let Some(value) = int_of(&row, "quality") {
            if !out.contains(&value) {
                out.push(value);
            }
        }
    }
    out
}

async fn build_identified_title(pool: &SqlitePool, record: &TitleRecord) -> IdentifiedTitle {
    let seasons = load_seasons(pool, &record.id).await;
    let versions = load_versions(pool, &record.id).await;
    let qualities = load_qualities(pool, &record.id).await;
    let cast = load_cast(pool, &record.id).await;
    let genres = record.genres.clone();
    let is_animation = record.is_animation
        || record
            .animation_type
            .as_deref()
            .map(|value| value.to_lowercase().contains("animation"))
            .unwrap_or(false)
        || genres.iter().any(|genre| {
            let lower = genre.to_lowercase();
            lower.contains("انیمیشن")
                || lower.contains("انیمه")
                || lower.contains("animation")
                || lower.contains("anime")
        });
    IdentifiedTitle {
        id: record.id.clone(),
        kind: record.kind.clone(),
        title_fa: record.title_fa.clone(),
        title_en: record.title_en.clone(),
        aka: record.aka.clone(),
        year: record.year,
        imdb_id: record.imdb_id.clone(),
        tmdb_id: record.tmdb_id.clone(),
        genres,
        countries: record.countries.clone(),
        imdb_rating: record.imdb_rating,
        synopsis_short: record.synopsis_short.clone(),
        poster_path: record.poster_path.clone(),
        has_dub: record.has_dub,
        has_hardsub: record.has_hardsub,
        has_sub: record.has_sub,
        is_animation,
        animation_type: record.animation_type.clone(),
        latest_season: record.latest_season,
        latest_episode: record.latest_episode,
        seasons,
        directors: record.directors.clone(),
        cast,
        synopsis_full: record.synopsis_full.clone(),
        banner_path: record.banner_path.clone(),
        trailer_path: record.trailer_path.clone(),
        versions,
        qualities,
    }
}

async fn load_seasons(pool: &SqlitePool, title_id: &str) -> Vec<CatalogSeasonInfo> {
    let rows = match sqlx::query(
        "SELECT COALESCE(season, 0) AS season, episode, quality FROM links \
         WHERE title_id = ? AND episode IS NOT NULL \
         ORDER BY season, episode, quality",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await
    {
        Ok(rows) => rows,
        Err(_) => return Vec::new(),
    };
    let mut seasons: Vec<CatalogSeasonInfo> = Vec::new();
    for row in rows {
        let season = int_of(&row, "season").unwrap_or(0);
        let episode = int_of(&row, "episode");
        let quality = int_of(&row, "quality");
        let position = match seasons.iter().position(|item| item.season == season) {
            Some(index) => index,
            None => {
                seasons.push(CatalogSeasonInfo {
                    season,
                    ..Default::default()
                });
                seasons.len() - 1
            }
        };
        let entry = &mut seasons[position];
        if let Some(episode) = episode {
            if !entry.episodes.contains(&episode) {
                entry.episodes.push(episode);
            }
        }
        if let Some(quality) = quality {
            if !entry.qualities.contains(&quality) {
                entry.qualities.push(quality);
            }
        }
    }
    seasons
}

fn add_seed(seeds: &mut HashMap<String, Seed>, id: &str, base: f64, matched_by: &str) {
    let id = id.trim();
    if id.is_empty() {
        return;
    }
    let replace = seeds
        .get(id)
        .map(|existing| base > existing.base)
        .unwrap_or(true);
    if replace {
        seeds.insert(id.to_string(), Seed::new(base, matched_by));
    }
}

fn append_release_key(keys: &mut Vec<String>, raw: &str) {
    let key = normalize::title_norm(raw);
    if !key.is_empty() && !keys.iter().any(|item| item == &key) {
        keys.push(key);
    }
}

fn release_keys(parsed: &normalize::ParsedRelease, request: &IdentifyMediaRequest) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut push = |raw: &str| {
        let key = normalize::title_norm(raw);
        if !key.is_empty() && !keys.iter().any(|item| item == &key) {
            keys.push(key);
        }
    };
    if let Some(title) = request.title.as_deref() {
        push(title);
    }
    if !parsed.title.is_empty() {
        push(&parsed.title);
    }
    keys
}

/// Maximum number of parent folders inspected for title/season context.
const MAX_PARENT_FOLDERS: usize = 4;

#[derive(Debug, Default)]
struct FolderContext {
    title: Option<String>,
    season: Option<i64>,
    season_folder: Option<String>,
    extra_folder: Option<String>,
    year: Option<i64>,
    jalali_year: Option<i64>,
}

fn split_path_parts(raw: &str) -> Vec<String> {
    raw.split(['/', '\\'])
        .map(|part| part.trim().trim_matches('"').to_string())
        .filter(|part| !part.is_empty() && part != ".")
        .collect()
}

fn is_file_leaf(value: &str, raw_name: &str) -> bool {
    series::is_file_leaf(value, raw_name)
}

/// Build folder evidence from the relative path, or from the absolute path
/// relative to the selected scan root. A folder is evidence, not truth.
fn build_folder_context(request: &IdentifyMediaRequest, raw_name: &str) -> FolderContext {
    let raw_file_name = request
        .raw_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(raw_name);
    let mut parents: Vec<String> = Vec::new();
    let relative = request.relative_path.as_deref().unwrap_or_default().trim();
    if !relative.is_empty() {
        let mut parts = split_path_parts(relative);
        if parts
            .last()
            .map(|leaf| is_file_leaf(leaf, raw_file_name))
            .unwrap_or(false)
        {
            parts.pop();
        }
        parents = parts;
    } else if let Some(path) = request.path.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        let mut parts = split_path_parts(path);
        if parts
            .last()
            .map(|leaf| is_file_leaf(leaf, raw_file_name))
            .unwrap_or(false)
        {
            parts.pop();
        }
        if let Some(root) = request.root.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
            let root_parts = split_path_parts(root);
            let prefix_matches = root_parts.len() <= parts.len()
                && root_parts
                    .iter()
                    .zip(parts.iter())
                    .all(|(left, right)| left.eq_ignore_ascii_case(right));
            if prefix_matches {
                parts.drain(0..root_parts.len());
            }
        }
        parents = parts;
    }

    let mut context = FolderContext::default();
    // Bound parent traversal: nearest folder first, at most four parent
    // levels above the file leaf. The scan root itself is never traversed
    // above; absolute paths without a root keep the same four-level bound.
    for folder in parents.iter().rev().take(MAX_PARENT_FOLDERS) {
        let lower = folder.to_lowercase();
        if lower.is_empty() || lower.ends_with(':') {
            continue;
        }
        if super::video_role::is_extras_folder_name(folder) {
            if context.extra_folder.is_none() {
                context.extra_folder = Some(folder.clone());
            }
            continue;
        }
        if context.season.is_none() {
            if let Some(season) = super::video_role::parse_season_folder_number(folder) {
                context.season = Some(season);
                context.season_folder = Some(folder.clone());
                continue;
            }
        }
        if super::video_role::is_irrelevant_folder_name(folder) {
            continue;
        }
        let parsed_folder = normalize::parse_folder_name(folder);
        let (clean_folder_title, folder_jalali) = series::split_jalali_year(&parsed_folder.title);
        if context.jalali_year.is_none() {
            context.jalali_year = folder_jalali;
        }
        if context.year.is_none() {
            context.year = parsed_folder.year;
        }
        // A folder such as `Dark.S01` or `Dark Season 1` carries both the
        // series title and an explicit season number. Only use it when there
        // is no episode marker in the folder name; contradictory season
        // evidence must stay a conflict, not be invented here.
        if context.season.is_none()
            && parsed_folder.season.is_some()
            && parsed_folder.episode.is_none()
            && parsed_folder.season_source.as_deref() == Some("filename")
        {
            context.season = parsed_folder.season;
            context.season_folder = Some(folder.clone());
        }
        // A numeric-only folder such as `01` is episode evidence, never a
        // series title. Folder titles must carry at least one letter.
        if context.title.is_none() && parsed_folder.episode.is_none() {
            if let Some(title) = series::folder_title_candidate(&clean_folder_title) {
                context.title = Some(title.to_string());
            }
        }
    }
    context
}

fn source_label(source: &Option<String>) -> &str {
    match source.as_deref() {
        Some("manual") => "ورودی دستی",
        Some("parent_folder") => "پوشه والد",
        Some("filename_number") => "شماره در نام فایل",
        Some(value) if value.starts_with("parent_folder:") => "پوشه فصل",
        Some(value) if value.contains("metadata.json") || value.contains("tvshow.nfo") || value == "metadata" => {
            "متادیتای جانبی"
        }
        Some("filename") | None => "نام فایل",
        Some(_) => "شواهد فایل",
    }
}

async fn collect_seeds(
    pool: &SqlitePool,
    columns: &HashSet<String>,
    request: &IdentifyMediaRequest,
    parsed: &normalize::ParsedRelease,
    keys: &[String],
    metadata_keys: &[String],
    sidecar: &SidecarEvidence,
    fts_available: bool,
) -> Result<HashMap<String, Seed>, String> {
    let mut seeds: HashMap<String, Seed> = HashMap::new();

    // 1) External identifiers. Explicit request/filename ids are trusted at
    // 1.0; sidecar ids are strong evidence (0.90) but not blind truth.
    let raw_name = request.raw_name.as_deref().unwrap_or_default();
    let explicit_imdb = request
        .imdb_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_lowercase())
        .or_else(|| normalize::find_imdb_id(raw_name))
        .or_else(|| imdb_in_text_regex().captures(raw_name).map(|caps| caps[1].to_lowercase()));
    if let Some(imdb) = explicit_imdb.as_ref() {
        if columns.contains("imdb_id") {
            let rows = sqlx::query("SELECT id FROM titles WHERE imdb_id = ? LIMIT 10")
                .bind(imdb)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی شناسه IMDb ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 1.0, "imdb_id");
            }
        }
    } else if let Some(imdb) = sidecar.imdb_id.as_deref() {
        if columns.contains("imdb_id") {
            let rows = sqlx::query("SELECT id FROM titles WHERE imdb_id = ? LIMIT 10")
                .bind(imdb)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی شناسه IMDb ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 0.90, "metadata_imdb_id");
            }
        }
    }
    let explicit_tmdb = request
        .tmdb_id
        .as_deref()
        .and_then(normalize::normalize_tmdb_id);
    if let Some(tmdb) = explicit_tmdb.as_ref() {
        if columns.contains("tmdb_id") {
            let rows = sqlx::query("SELECT id FROM titles WHERE tmdb_id = ? LIMIT 10")
                .bind(tmdb)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی شناسه TMDb ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 1.0, "tmdb_id");
            }
        }
    } else if let Some(tmdb) = sidecar.tmdb_id.as_deref() {
        if columns.contains("tmdb_id") {
            let rows = sqlx::query("SELECT id FROM titles WHERE tmdb_id = ? LIMIT 10")
                .bind(tmdb)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی شناسه TMDb ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 0.90, "metadata_tmdb_id");
            }
        }
    }

    // 2) Release file name (indexed on links.filename_norm).
    let filename_norm = if parsed.filename_norm.is_empty() {
        normalize::filename_norm(raw_name)
    } else {
        parsed.filename_norm.clone()
    };
    if !filename_norm.is_empty() {
        let rows = sqlx::query(
            "SELECT DISTINCT title_id FROM links WHERE filename_norm = ? LIMIT 20",
        )
        .bind(&filename_norm)
        .fetch_all(pool)
        .await
        .map_err(|error| format!("جستجوی نام فایل در کاتالوگ ناموفق بود: {error}"))?;
        for row in rows {
            add_seed(&mut seeds, &text_of(&row, "title_id"), 0.98, "filename");
        }
    }

    // 3) Exact normalized English title (indexed on title_en_norm).
    if columns.contains("title_en_norm") {
        for key in keys {
            let is_metadata_key = metadata_keys.iter().any(|item| item == key);
            let (base, matched_by) = if is_metadata_key {
                (0.93, "metadata_title")
            } else {
                (0.95, "title_en_norm")
            };
            let rows = sqlx::query("SELECT id FROM titles WHERE title_en_norm = ? LIMIT 20")
                .bind(key)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی عنوان کاتالوگ ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), base, matched_by);
            }
        }
    }

    // 4) FTS5 for Persian titles and alternative titles. The exact normalized
    // comparison happens in Rust after loading the rows.
    if fts_available {
        for key in keys {
            let Some(phrase) = normalize::fts_phrase(key) else {
                continue;
            };
            let is_metadata_key = metadata_keys.iter().any(|item| item == key);
            let (base, matched_by) = if is_metadata_key {
                (0.80, "metadata_title")
            } else {
                (0.55, "fts_candidate")
            };
            let rows = sqlx::query(
                "SELECT t.id AS id FROM titles t \
                 WHERE t.rowid IN (SELECT rowid FROM titles_fts WHERE titles_fts MATCH ?) \
                 LIMIT 40",
            )
            .bind(&phrase)
            .fetch_all(pool)
            .await
            .unwrap_or_default();
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), base, matched_by);
            }
        }
    }

    Ok(seeds)
}

fn compact(value: &str) -> String {
    value.replace(' ', "")
}

fn field_match(record: &TitleRecord, keys: &[String]) -> Option<(f64, String)> {
    for key in keys {
        if record.title_en_norm == *key {
            return Some((0.95, "title_en_norm".to_string()));
        }
        let en = normalize::title_norm(&record.title_en);
        if !en.is_empty() && en == *key {
            return Some((0.95, "title_en".to_string()));
        }
        let fa = normalize::title_norm(&record.title_fa);
        if !fa.is_empty() && fa == *key {
            return Some((0.95, "title_fa".to_string()));
        }
        for alias in &record.aka {
            let alias_norm = normalize::title_norm(alias);
            if !alias_norm.is_empty() && alias_norm == *key {
                return Some((0.90, "aka".to_string()));
            }
        }
    }
    // Spacing-only differences (for example `SpiderMan` vs `Spider Man`).
    let compact_keys: Vec<String> = keys.iter().map(|key| compact(key)).collect();
    for (field, value) in [
        ("title_en_compact", &record.title_en),
        ("title_fa_compact", &record.title_fa),
    ] {
        let value_norm = normalize::title_norm(value);
        if value_norm.is_empty() {
            continue;
        }
        let value_compact = compact(&value_norm);
        if compact_keys.iter().any(|key| !key.is_empty() && key == &value_compact) {
            return Some((0.90, field.to_string()));
        }
    }
    for alias in &record.aka {
        let alias_norm = normalize::title_norm(alias);
        if alias_norm.is_empty() {
            continue;
        }
        let alias_compact = compact(&alias_norm);
        if compact_keys.iter().any(|key| !key.is_empty() && key == &alias_compact) {
            return Some((0.90, "aka_compact".to_string()));
        }
    }
    None
}

fn episode_is_known(
    seasons: &[CatalogSeasonInfo],
    season: Option<i64>,
    episode: Option<i64>,
) -> Option<bool> {
    let episode = episode?;
    if let Some(season) = season {
        if let Some(entry) = seasons.iter().find(|item| item.season == season) {
            return Some(entry.episodes.contains(&episode));
        }
        // Links without a season number belong to a single-season series.
        let unseasoned = seasons
            .iter()
            .find(|item| item.season == 0)
            .map(|item| item.episodes.contains(&episode))
            .unwrap_or(false);
        return Some(unseasoned);
    }
    Some(
        seasons
            .iter()
            .any(|item| item.episodes.contains(&episode)),
    )
}

fn folder_key_of_request(request: &IdentifyMediaRequest) -> String {
    let raw = request
        .relative_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| request.path.as_deref().map(str::trim).filter(|value| !value.is_empty()))
        .unwrap_or("");
    let parts: Vec<&str> = raw
        .split(['/', '\\'])
        .map(|part| part.trim().trim_matches('"'))
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let relative_key = if parts.len() <= 1 {
        String::new()
    } else {
        parts[..parts.len() - 1].join("/")
    };
    let root = request
        .root
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.replace('\\', "/").to_lowercase());
    match root {
        Some(root) if !relative_key.is_empty() => format!("{root}::{relative_key}"),
        Some(root) => root,
        None => relative_key,
    }
}

async fn identify_with_pool(
    catalog: Option<(&SqlitePool, &HashSet<String>, bool)>,
    catalog_dir: &Path,
    request: &IdentifyMediaRequest,
    folder_group: Option<&series::LegacyFolderGroup>,
) -> Result<IdentifyMediaResult, String> {
    let raw_name = request.raw_name.as_deref().unwrap_or_default();
    let mut parsed = normalize::parse_release_name(raw_name);
    let folder_ctx = build_folder_context(request, raw_name);
    let (_, raw_jalali) = series::split_jalali_year(raw_name);
    let jalali_year = folder_ctx
        .jalali_year
        .or(raw_jalali)
        .or_else(|| folder_group.and_then(|group| group.jalali_year));
    let sidecar = sidecar::read_for_request(
        request.path.as_deref(),
        request.root.as_deref(),
        request.relative_path.as_deref(),
    );
    let mut warnings: Vec<String> = parsed.warnings.clone();
    warnings.extend(sidecar.warnings.clone());
    let mut conflicts: Vec<String> = Vec::new();

    let request_title = request
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let mut effective_title = request_title.clone().unwrap_or_else(|| parsed.title.clone());
    let mut title_source: Option<String> = if request_title.is_some() {
        Some("manual".to_string())
    } else {
        parsed.title_source.clone()
    };
    let bare_stem = normalize::bare_episode_number(raw_name);
    let title_is_bare_number = bare_stem.is_some()
        && !effective_title.is_empty()
        && effective_title.chars().all(|ch| ch.is_ascii_digit());
    let numeric_title = !effective_title.is_empty()
        && effective_title.chars().all(|ch| ch.is_ascii_digit());
    let title_is_generic = !numeric_title && series::is_generic_title(&effective_title);
    if request_title.is_none() && (effective_title.is_empty() || title_is_bare_number || title_is_generic)
        && folder_ctx.title.is_some()
    {
        if let Some(folder_title) = folder_ctx.title.clone() {
            effective_title = folder_title.clone();
            parsed.title = folder_title;
            parsed.title_source = Some("parent_folder".to_string());
            title_source = Some("parent_folder".to_string());
        }
    }
    // A read-only metadata sidecar can supply the title when the filename has
    // no usable title. It replaces a numeric/bare title and can replace a
    // folder-derived title that differs, but never a manual title or explicit
    // filename title (those stay as evidence keys for catalog matching).
    let sidecar_source = sidecar.source_label();
    let sidecar_title = sidecar.title.clone().or_else(|| sidecar.original_title.clone());
    if request_title.is_none() {
        if let Some(title) = sidecar_title {
            let effective_norm = normalize::title_norm(&effective_title);
            let sidecar_norm = normalize::title_norm(&title);
            let folder_title_active = title_source
                .as_deref()
                .map(|source| source == "parent_folder" || source.starts_with("parent_folder:"))
                .unwrap_or(false);
            if effective_title.is_empty()
                || title_is_bare_number
                || (folder_title_active && sidecar_norm != effective_norm)
            {
                parsed.title = title.clone();
                effective_title = title;
                parsed.title_source = sidecar_source.clone().or_else(|| Some("metadata".to_string()));
                title_source = parsed.title_source.clone();
            }
        }
    }

    let mut effective_season = request.season.or(parsed.season);
    let mut effective_episode = request.episode.or(parsed.episode);
    let mut season_source = if request.season.is_some() {
        Some("manual".to_string())
    } else {
        parsed.season_source.clone()
    };
    let mut episode_source = if request.episode.is_some() {
        Some("manual".to_string())
    } else {
        parsed.episode_source.clone()
    };

    // A bare number such as `01.mkv` becomes an episode ONLY with an explicit
    // season folder. Without that context it stays ambiguous.
    if request.episode.is_none() && effective_episode.is_none() && folder_ctx.season.is_some() {
        if let Some(bare) = normalize::bare_episode_number(raw_name)
            .or_else(|| normalize::contextual_episode_number(raw_name))
        {
            effective_episode = Some(bare);
            episode_source = Some("filename_number".to_string());
        }
    }

    let mut season_agreement = false;
    if request.season.is_none() {
        if let Some(folder_season) = folder_ctx.season {
            let folder_source = folder_ctx
                .season_folder
                .as_deref()
                .map(|name| format!("parent_folder:{name}"))
                .unwrap_or_else(|| "parent_folder".to_string());
            match effective_season {
                Some(file_season) if file_season != folder_season => {
                    conflicts.push(format!(
                        "فصل نام فایل ({file_season}) با پوشه فصل ({folder_season}) یکسان نیست"
                    ));
                }
                Some(file_season) => {
                    if file_season == folder_season {
                        season_agreement = true;
                    }
                }
                None => {
                    // An explicit season folder is season evidence even when the
                    // file name has no episode number; the episode stays None.
                    effective_season = Some(folder_season);
                    season_source = Some(folder_source);
                }
            }
        }
    }

    let has_episode_evidence = effective_season.is_some() || effective_episode.is_some()
        || parsed.episode_date.is_some();
    let explicit_kind = request
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_lowercase());
    if explicit_kind.as_deref() == Some("movie") && has_episode_evidence {
        conflicts.push("فایل نشانه فصل/قسمت دارد اما نوع آن فیلم تعیین شده است".to_string());
    }
    if sidecar.media_type.as_deref() == Some("movie") && has_episode_evidence {
        conflicts.push("متادیتای جانبی نوع فیلم را اعلام کرده اما فایل نشانه فصل/قسمت دارد".to_string());
    }
    let effective_kind = explicit_kind.or_else(|| {
        if has_episode_evidence {
            Some("series".to_string())
        } else {
            sidecar.media_type.clone()
        }
    });
    let mut effective_year = request.year.or(parsed.year);
    // A Gregorian year in a parent folder is independent evidence: keep it when
    // the file name carries no year and the user did not force a title.
    if effective_year.is_none() && request_title.is_none() {
        effective_year = folder_ctx.year;
    }
    if let (Some(file_year), Some(meta_year)) = (effective_year, sidecar.year) {
        if file_year != meta_year {
            warnings.push(format!(
                "سال نام فایل ({file_year}) با سال متادیتای جانبی ({meta_year}) یکسان نیست."
            ));
        }
    }
    if effective_year.is_none() {
        effective_year = sidecar.year;
    }
    let mut media_role = if has_episode_evidence {
        "episode".to_string()
    } else {
        "unknown".to_string()
    };

    let mut keys = release_keys(&parsed, request);
    if let Some(folder_title) = folder_ctx.title.as_deref() {
        append_release_key(&mut keys, folder_title);
    }
    let base_key_count = keys.len();
    for key in sidecar.title_keys() {
        append_release_key(&mut keys, &key);
    }
    let metadata_keys: Vec<String> = keys.iter().skip(base_key_count).cloned().collect();
    if let Some(year) = jalali_year {
        let warning = format!("سال شمسی {year} حفظ شد و به سال میلادی تبدیل نشد.");
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    }
    let folder_group_json = folder_group.map(|group| SeriesFolderGroup {
        folder: folder_key_of_request(request),
        folder_title: group.folder_title.clone(),
        video_count: group.video_count,
        extensions: group.extensions.clone(),
        mixed_extensions: group.mixed_extensions,
        pattern: group.pattern.clone(),
        natural_order: group.natural_order.clone(),
        original_numbers: group.original_numbers.clone(),
        proposed_episodes: group.proposed_episodes.clone(),
        season: group.season,
        jalali_year: group.jalali_year.or(jalali_year),
        large_file_hint: group.large_file_hint,
        series_likely: group.series_likely,
        reason: group.reason.clone(),
    });

    let mut result = IdentifyMediaResult {
        state: "unmatched".to_string(),
        confidence: 0.0,
        reason: String::new(),
        matched_by: String::new(),
        title: None,
        candidates: Vec::new(),
        parsed_title: effective_title.clone(),
        parsed_year: effective_year,
        parsed_season: effective_season,
        parsed_episode: effective_episode,
        episode_known: None,
        source: "catalog.sqlite3".to_string(),
        title_source,
        season_source,
        episode_source,
        explanation: String::new(),
        warnings: warnings.clone(),
        conflicts: conflicts.clone(),
        media_role: media_role.clone(),
        release: ReleaseMetadata {
            tags: parsed.tags.clone(),
            episodes: parsed.episodes.clone(),
            episode_date: parsed.episode_date.clone(),
            quality: parsed.quality,
            source: parsed.source_tag.clone(),
            audio: parsed.audio.clone(),
            subtitle: parsed.subtitle.clone(),
            language: parsed.language.clone(),
            release_group: parsed.release_group.clone(),
            container: parsed.container.clone(),
            edition: parsed.edition.clone(),
        },
        sidecar: sidecar.clone(),
        season_agreement,
        jalali_year,
        folder_group: folder_group_json,
    };

    if let Some(extra_folder) = folder_ctx.extra_folder.clone().or_else(|| {
        if parsed.is_extra {
            Some("نام فایل".to_string())
        } else {
            None
        }
    }) {
        result.state = CATALOG_STATE_NEEDS_REVIEW.to_string();
        result.media_role = "extra".to_string();
        result.reason = format!(
            "محتوای اضافی/پشت‌صحنه/نمونه از پوشه یا نام «{extra_folder}» تشخیص داده شد؛ به‌عنوان قسمت عادی شناسایی نمی‌شود."
        );
        result.warnings = warnings.clone();
        result.conflicts = conflicts.clone();
        return Ok(result);
    }

    if bare_stem.is_some()
        && folder_ctx.season.is_none()
        && folder_ctx.extra_folder.is_none()
        && (folder_ctx.title.is_none() || folder_ctx.year.is_some())
    {
        result.state = CATALOG_STATE_NEEDS_REVIEW.to_string();
        result.reason = "شماره تنها بدون پوشه فصل صریح زمینه معتبر ندارد؛ برای شناسایی خودکار کافی نیست.".to_string();
        result.warnings = warnings.clone();
        result.conflicts = conflicts.clone();
        return Ok(result);
    }

    if keys.is_empty()
        && request.imdb_id.is_none()
        && request.tmdb_id.is_none()
        && sidecar.imdb_id.is_none()
        && sidecar.tmdb_id.is_none()
    {
        if has_episode_evidence {
            result.state = CATALOG_STATE_NEEDS_REVIEW.to_string();
            result.reason = "شماره فصل/قسمت بدون نام سریال یا زمینه معتبر کافی نیست؛ نیازمند بازبینی است.".to_string();
            result.warnings = warnings.clone();
            result.conflicts = conflicts.clone();
            return Ok(result);
        }
        result.reason = "نام یا عنوان برای شناسایی وجود ندارد.".to_string();
        return Ok(result);
    }

    let Some((pool,columns,fts_available))=catalog else {
        result.state = CATALOG_STATE_NEEDS_REVIEW.into();
        result.reason = "نام و پوشه به‌صورت محلی تحلیل شد. برای تأیید هویت، کاتالوگ در دسترس نیست.".into();
        result.source = "filename".into();
        return Ok(result);
    };
    let seeds = collect_seeds(
        pool,
        columns,
        request,
        &parsed,
        &keys,
        &metadata_keys,
        &sidecar,
        fts_available,
    )
    .await?;
    if seeds.is_empty() {
        if bare_stem.is_some()
            && folder_ctx.season.is_none()
            && folder_ctx.extra_folder.is_none()
        {
            result.state = CATALOG_STATE_NEEDS_REVIEW.to_string();
            result.reason = "شماره تنها بدون پوشه فصل صریح زمینه معتبر ندارد؛ برای شناسایی خودکار کافی نیست.".to_string();
        } else {
            result.reason = "در کاتالوگ آفلاین موردی پیدا نشد.".to_string();
        }
        return Ok(result);
    }

    let mut ordered: Vec<(String, Seed)> = seeds.into_iter().collect();
    ordered.sort_by(|left, right| {
        right
            .1
            .base
            .partial_cmp(&left.1.base)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.0.cmp(&right.0))
    });
    ordered.truncate(60);

    let mut records: HashMap<String, TitleRecord> = HashMap::new();
    let mut rank_candidates: Vec<ranking::Candidate> = Vec::new();
    for (id, seed) in ordered {
        let Some(record) = load_title(pool, columns, catalog_dir, &id).await? else {
            continue;
        };
        let mut base = seed.base;
        let mut matched_by = seed.matched_by.clone();
        if seed.matched_by.starts_with("metadata") {
            // Sidecar evidence keeps its source label even when the title text
            // also matches a catalog field; it is strong but not blindly trusted.
            if let Some((field_base, _)) = field_match(&record, &keys) {
                if field_base > base {
                    base = field_base;
                }
            }
        } else if seed.matched_by == "fts_candidate" {
            if let Some((field_base, field_by)) = field_match(&record, &keys) {
                base = field_base;
                matched_by = field_by;
            }
        } else if let Some((field_base, field_by)) = field_match(&record, &keys) {
            if field_base > base {
                base = field_base;
                matched_by = field_by;
            }
        }
        rank_candidates.push(ranking::Candidate {
            title_id: record.id.clone(),
            kind: record.kind.clone(),
            title_fa: record.title_fa.clone(),
            title_en: record.title_en.clone(),
            title_en_norm: record.title_en_norm.clone(),
            aka: record.aka.clone(),
            year: record.year,
            imdb_id: record.imdb_id.clone(),
            tmdb_id: record.tmdb_id.clone(),
            matched_by,
            base_score: base,
        });
        records.insert(record.id.clone(), record);
    }

    let rank_request = ranking::RankRequest {
        title_norm: keys.first().cloned().unwrap_or_default(),
        year: effective_year,
        kind: effective_kind.clone(),
        season: effective_season,
        episode: effective_episode,
        imdb_id: request.imdb_id.clone().or_else(||sidecar.imdb_id.clone()),
        tmdb_id: request.tmdb_id.as_deref().and_then(normalize::normalize_tmdb_id)
            .or_else(||sidecar.tmdb_id.clone()),
    };
    let ranked = ranking::evaluate(&rank_request, rank_candidates);

    result.state = ranked.state.clone();
    result.confidence = ranked.confidence;
    result.reason = ranked.reason.clone();
    result.candidates = ranked
        .candidates
        .iter()
        .map(|item| IdentifyCandidate {
            title_id: item.candidate.title_id.clone(),
            kind: item.candidate.kind.clone(),
            title_fa: item.candidate.title_fa.clone(),
            title_en: item.candidate.title_en.clone(),
            year: item.candidate.year,
            score: item.score,
            matched_by: item.candidate.matched_by.clone(),
            year_delta: item.year_delta,
        })
        .collect();

    if let Some(chosen) = ranked.chosen {
        result.matched_by = chosen.matched_by.clone();
        if result.matched_by.starts_with("metadata") {
            if let Some(label) = sidecar_source.clone() {
                result.title_source = Some(label);
            }
        }
        if season_agreement && result.state == "matched" {
            result.confidence = (result.confidence + 0.02).min(1.0);
        }
        if let Some(record) = records.get(&chosen.title_id) {
            let identified = build_identified_title(pool, record).await;
            result.episode_known =
                episode_is_known(&identified.seasons, effective_season, effective_episode);
            result.title = Some(identified);
        }
    } else if result.state == CATALOG_STATE_NEEDS_REVIEW && result.reason.is_empty() {
        result.reason = "شناسایی قطعی نیست و به بازبینی نیاز دارد.".to_string();
    }

    if result.state == "unmatched"
        && bare_stem.is_some()
        && folder_ctx.season.is_none()
        && folder_ctx.extra_folder.is_none()
        && result.title.is_none()
    {
        result.state = CATALOG_STATE_NEEDS_REVIEW.to_string();
        result.reason = "شماره تنها بدون پوشه فصل صریح زمینه معتبر ندارد؛ برای شناسایی خودکار کافی نیست.".to_string();
    }

    if !result.conflicts.is_empty() {
        result.state = CATALOG_STATE_NEEDS_REVIEW.to_string();
        result.title = None;
        result.matched_by.clear();
        result.episode_known = None;
        result.reason = format!("تضاد شواهد؛ بازبینی دستی لازم است: {}", result.conflicts.join("؛ "));
        result.explanation = result.reason.clone();
        result.media_role = media_role.clone();
        return Ok(result);
    }

    if let Some(title) = result.title.as_ref() {
        if title.kind == "series" && effective_episode.is_some() {
            media_role = "episode".to_string();
        } else if title.kind == "movie" {
            media_role = "movie".to_string();
        }
        let title_label = if !title.title_fa.trim().is_empty() {
            title.title_fa.clone()
        } else {
            title.title_en.clone()
        };
        let season_text = effective_season
            .map(|value| value.to_string())
            .unwrap_or_else(|| "نامشخص".to_string());
        let episode_text = effective_episode
            .map(|value| value.to_string())
            .unwrap_or_else(|| "نامشخص".to_string());
        result.explanation = format!(
            "عنوان «{}» از {}؛ فصل {} از {}؛ قسمت {} از {}.",
            title_label,
            source_label(&result.title_source),
            season_text,
            source_label(&result.season_source),
            episode_text,
            source_label(&result.episode_source)
        );
        if season_agreement {
            result.explanation.push_str(" فصل در نام فایل و پوشه یکسان است و تأیید شد.");
        }
        if result.matched_by.starts_with("metadata") {
            if let Some(label) = sidecar_source.clone() {
                result.explanation.push_str(&format!(" شاهد متادیتای جانبی: {label}."));
            }
        }
        if let Some(edition) = parsed.edition.as_deref() {
            result.explanation.push_str(&format!(" نسخه انتشار: {edition}."));
        }
        if result.episode_known == Some(false) {
            warnings.push("این قسمت در کاتالوگ ثبت نشده است؛ فایل محلی حذف نمی‌شود.".to_string());
        }
    } else if result.explanation.is_empty() {
        result.explanation = result.reason.clone();
    }
    result.media_role = media_role;
    result.warnings = warnings;

    Ok(result)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerScanRequest {
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerScannedFile {
    #[serde(default)]
    pub subtitles: Vec<String>,
    pub path: String,
    pub file_name: String,
    pub root: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub modified_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerScanResult {
    pub files: Vec<OrganizerScannedFile>,
    pub skipped_excluded: usize,
    pub skipped_other: usize,
    pub errors: Vec<String>,
    pub truncated: bool,
    pub cancelled: bool,
}

/// سقف تعداد فایل‌های اسکن برای جلوگیری از مصرف حافظه در دیسک‌های بسیار بزرگ.
pub const ORGANIZER_SCAN_LIMIT: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerBatchFile {
    pub path: String,
    pub file_name: String,
    #[serde(default)]
    pub root: String,
    #[serde(default)]
    pub relative_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerIdentifyBatchRequest {
    #[serde(default)]
    pub files: Vec<OrganizerBatchFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerBatchIdentifyItem {
    pub path: String,
    pub file_name: String,
    pub result: Option<IdentifyMediaResult>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerBatchIdentifyResult {
    pub catalog_available: bool,
    pub items: Vec<OrganizerBatchIdentifyItem>,
    pub message: String,
}

fn normalize_scan_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn is_excluded_path(path: &Path, excludes: &[String]) -> bool {
    let target = normalize_scan_path(path);
    excludes
        .iter()
        .any(|excluded| target == *excluded || target.starts_with(&format!("{excluded}/")))
}

fn unix_ms(modified: Option<std::time::SystemTime>) -> Option<u64> {
    modified
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
}

/// اسکن فقط‌خواندنی منابع: فقط مسیر، نام، حجم و زمان تغییر. هیچ فایلی تغییر نمی‌کند.
pub fn scan_sources_blocking(roots: &[String], excludes: &[String]) -> OrganizerScanResult {
    scan_sources_with(roots, excludes, None, |_, _| {})
}

/// مانند `scan_sources_blocking` با گزارش پیشرفت و امکان توقف.
pub fn scan_sources_with<F: FnMut(usize, &Path)>(
    roots: &[String],
    excludes: &[String],
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> OrganizerScanResult {
    let mut result = OrganizerScanResult::default();
    let is_cancelled = || cancel.map(|flag| flag.load(AtomicOrdering::Relaxed)).unwrap_or(false);
    let excludes_norm: Vec<String> = excludes
        .iter()
        .map(|value| normalize_scan_path(Path::new(value.trim())))
        .filter(|value| !value.is_empty())
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    let accepts_name = |file_name: &str| -> bool {
        let lower = file_name.to_lowercase();
        crate::fsutil::is_video_file(file_name)
            && !lower.ends_with(".part")
            && !super::video_role::has_sample_marker(file_name)
            && !super::video_role::has_trailer_marker(file_name)
    };

    for root_raw in roots {
        let root_text = root_raw.trim();
        if root_text.is_empty() {
            continue;
        }
        let root_path = PathBuf::from(root_text);
        let metadata = match std::fs::metadata(&root_path) {
            Ok(metadata) => metadata,
            Err(error) => {
                result.errors.push(format!("{root_text}: {error}"));
                continue;
            }
        };
        if is_excluded_path(&root_path, &excludes_norm) {
            result.skipped_excluded += 1;
            continue;
        }
        if metadata.is_file() {
            let file_name = root_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if !accepts_name(&file_name) {
                result.skipped_other += 1;
                continue;
            }
            if result.files.len() >= ORGANIZER_SCAN_LIMIT {
                result.truncated = true;
                break;
            }
            let key = normalize_scan_path(&root_path);
            if seen.insert(key) {
                result.files.push(OrganizerScannedFile {
                    subtitles: Vec::new(),
                    path: root_path.to_string_lossy().to_string(),
                    file_name,
                    root: root_text.to_string(),
                    relative_path: String::new(),
                    size_bytes: metadata.len(),
                    modified_ms: unix_ms(metadata.modified().ok()),
                });
            }
            continue;
        }

        let excludes_for_walk = excludes_norm.clone();
        let walker = jwalk::WalkDir::new(&root_path).process_read_dir(
            move |_depth, _path, _state, children| {
                children.retain(|child| match child {
                    Ok(entry) => !is_excluded_path(&entry.path(), &excludes_for_walk),
                    Err(_) => true,
                });
            },
        );
        for entry in walker.into_iter().flatten() {
            if is_cancelled() {
                result.cancelled = true;
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if is_excluded_path(&path, &excludes_norm) {
                result.skipped_excluded += 1;
                continue;
            }
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if !accepts_name(&file_name) {
                result.skipped_other += 1;
                continue;
            }
            if result.files.len() >= ORGANIZER_SCAN_LIMIT {
                result.truncated = true;
                break;
            }
            let key = normalize_scan_path(&path);
            if !seen.insert(key) {
                continue;
            }
            let size_bytes = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            let modified_ms = entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| unix_ms(Some(time)));
            let relative_path = path
                .strip_prefix(&root_path)
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            result.files.push(OrganizerScannedFile {
                subtitles: Vec::new(),
                path: path.to_string_lossy().to_string(),
                file_name,
                root: root_text.to_string(),
                relative_path,
                size_bytes,
                modified_ms,
            });
            on_progress(result.files.len(), &path);
        }
        if result.truncated || result.cancelled {
            break;
        }
    }

    let mut subtitles = HashMap::new();
    for file in &mut result.files {
        if result.cancelled { break; }
        let Some(dir) = Path::new(&file.path).parent() else {continue};
        let index = subtitles.entry(dir.to_owned()).or_insert_with(||
            transfer_engine::subtitle_index(dir).unwrap_or_default());
        file.subtitles = index.remove(&file.file_name).unwrap_or_default();
        file.subtitles.retain(|name| !is_excluded_path(&dir.join(name),&excludes_norm));
    }
    result.files.sort_by(|left, right| {
        crate::fsutil::natural_cmp(&left.path.to_lowercase(), &right.path.to_lowercase())
    });
    result
}

fn batch_file_name(file: &OrganizerBatchFile) -> String {
    if file.file_name.trim().is_empty() {
        Path::new(&file.path)
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        file.file_name.clone()
    }
}

/// Resolve the series/folder title from the nearest meaningful parent folder.
/// Season folders (`Season 01`, `Dark.S01`), extra folders, technical folders
/// and generic folders (`Series`, `Folder`, `New folder`) are skipped. The
/// Gregorian year in the folder name is kept with the title when present.
fn batch_folder_title(parents: &[&str]) -> Option<String> {
    for folder in parents.iter().rev().take(MAX_PARENT_FOLDERS) {
        let lower = folder.to_lowercase();
        if lower.is_empty() || lower.ends_with(':') {
            continue;
        }
        if super::video_role::is_extras_folder_name(folder) {
            continue;
        }
        if super::video_role::is_irrelevant_folder_name(folder) {
            continue;
        }
        if super::video_role::parse_season_folder_number(folder).is_some() {
            continue;
        }
        let parsed_folder = normalize::parse_folder_name(folder);
        let (clean_title, _) = series::split_jalali_year(&parsed_folder.title);
        if let Some(title) = series::folder_title_candidate(&clean_title) {
            return Some(match parsed_folder.year {
                Some(year) => format!("{title} ({year})"),
                None => title.to_string(),
            });
        }
        // A folder such as `Dark.S01` carries the title and a season number.
        // parse_folder_name already separates them; this branch is reached
        // only when the title above was rejected as generic/technical.
    }
    None
}

/// Returns (root-aware group key, original immediate folder name, resolved
/// group title). The group key keeps the full relative parent path so two
/// series with equal season folder names never merge and seasons never merge.
fn batch_file_parent(file: &OrganizerBatchFile, name: &str) -> Option<(String, String, Option<String>)> {
    let raw = if !file.relative_path.trim().is_empty() {
        file.relative_path.trim()
    } else {
        file.path.trim()
    };
    let parts: Vec<&str> = raw
        .split(['/', '\\'])
        .map(|part| part.trim().trim_matches('"'))
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.len() <= 1 {
        return None;
    }
    let last = parts[parts.len() - 1];
    let parents: Vec<&str> = if series::is_file_leaf(last, name) {
        parts[..parts.len() - 1].to_vec()
    } else {
        parts.to_vec()
    };
    if parents.is_empty() {
        return None;
    }
    let display = parents[parents.len() - 1].to_string();
    let title = batch_folder_title(&parents);
    let relative_key = parents.join("/").replace('\\', "/").to_lowercase();
    let root_key = file.root.trim().replace('\\', "/").to_lowercase();
    let key = if root_key.is_empty() {
        relative_key
    } else {
        format!("{root_key}::{relative_key}")
    };
    Some((key, display, title))
}

async fn identify_batch_with_pool(
    catalog: Option<(&SqlitePool, &HashSet<String>, bool)>,
    catalog_dir: &Path,
    files: &[OrganizerBatchFile],
) -> OrganizerBatchIdentifyResult {
    let mut result = OrganizerBatchIdentifyResult {
        catalog_available: catalog.is_some(),
        ..Default::default()
    };
    // Group files by folder so mixed formats (MKV/MP4/AVI) stay one group.
    // This is read-only evidence; no file is touched and nothing is saved.
    let mut folder_inputs: HashMap<String, Vec<series::LegacyFileInput>> = HashMap::new();
    let mut folder_titles: HashMap<String, Option<String>> = HashMap::new();
    for file in files {
        let name = batch_file_name(file);
        let Some((key, _display, title)) = batch_file_parent(file, &name) else {
            continue;
        };
        let size_bytes = std::fs::metadata(&file.path)
            .map(|meta| meta.len())
            .unwrap_or(0);
        folder_inputs
            .entry(key.clone())
            .or_default()
            .push(series::LegacyFileInput { name, size_bytes });
        folder_titles.entry(key).or_insert(title);
    }
    let mut folder_groups: HashMap<String, series::LegacyFolderGroup> = HashMap::new();
    for (key, inputs) in folder_inputs {
        let title = folder_titles.get(&key).and_then(|value| value.clone());
        let group = series::analyze_legacy_folder(title.as_deref(), &inputs);
        folder_groups.insert(key, group);
    }
    for file in files {
        let name = batch_file_name(file);
        let group = batch_file_parent(file, &name)
            .and_then(|(key, _display, _title)| folder_groups.get(&key));
        let request = IdentifyMediaRequest {
            raw_name: Some(name.clone()),
            path: Some(file.path.clone()),
            root: if file.root.is_empty() {
                None
            } else {
                Some(file.root.clone())
            },
            relative_path: if file.relative_path.is_empty() {
                None
            } else {
                Some(file.relative_path.clone())
            },
            ..Default::default()
        };
        match identify_with_pool(catalog, catalog_dir, &request, group).await {
            Ok(outcome) => result.items.push(OrganizerBatchIdentifyItem {
                path: file.path.clone(),
                file_name: name,
                result: Some(outcome),
                error: None,
            }),
            Err(error) => result.items.push(OrganizerBatchIdentifyItem {
                path: file.path.clone(),
                file_name: name,
                result: None,
                error: Some(error),
            }),
        }
    }
    result.message = format!("{} فایل شناسایی شد.", result.items.len());
    result
}

/// Identify a list of files against the catalog with one read-only connection.
async fn without_catalog(files:&[OrganizerBatchFile],message:String)->OrganizerBatchIdentifyResult {
    let mut batch=identify_batch_with_pool(None,Path::new(""),files).await;
    batch.message=message;
    batch
}

pub async fn identify_batch_at(
    db_path: &Path,
    catalog_dir: &Path,
    files: &[OrganizerBatchFile],
) -> OrganizerBatchIdentifyResult {
    if !db_path.is_file() {
        return without_catalog(files,"پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string()).await;
    }
    let pool = match super::catalog::open_catalog_ro(db_path).await {
        Ok(pool) => pool,
        Err(error) => {
            return without_catalog(files,error).await;
        }
    };
    let outcome = async {
        match load_title_columns(&pool).await {
            Ok(columns) => identify_batch_with_pool(Some((&pool, &columns,has_fts(&pool).await)), catalog_dir, files).await,
            Err(error) => without_catalog(files,error).await,
        }
    }
    .await;
    pool.close().await;
    outcome
}

#[tokio::test]
async fn intelligence_offline_batch_preserves_episode_context() {
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let mut files = Vec::new();
    for (folder, name) in [("Season 01","01.mkv"),("Season 02","E01.mkv"),("فصل اول","قسمت 01.mkv")] {
        let relative_path = format!("Breaking Bad/{folder}/{name}");
        files.push(OrganizerBatchFile { file_name:name.into(), path:root.join(&relative_path).to_string_lossy().into(), relative_path, ..Default::default() });
    }
    let batch = identify_batch_at(&root.join("missing.sqlite3"),&root,&files).await;
    assert!(!batch.catalog_available);
    assert_eq!(batch.items.len(),3);
    for (row,season) in batch.items.iter().zip([1,2,1]) {
        let r = row.result.as_ref().unwrap();
        assert_eq!(r.parsed_title,"Breaking Bad");
        assert_eq!((r.parsed_season,r.parsed_episode),(Some(season),Some(1)));
        assert!(r.title.is_none());
    }
}

/// Identify one file name/title against a catalog database. Read-only.
pub async fn identify_media_at(
    db_path: &Path,
    catalog_dir: &Path,
    request: &IdentifyMediaRequest,
) -> Result<IdentifyMediaResult, String> {
    if !db_path.is_file() {
        return Ok(IdentifyMediaResult {
            state: "unavailable".to_string(),
            reason: "پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string(),
            source: "catalog.sqlite3".to_string(),
            ..Default::default()
        });
    }
    let pool = super::catalog::open_catalog_ro(db_path).await?;
    let outcome = async {
        let columns = load_title_columns(&pool).await?;
        identify_with_pool(Some((&pool, &columns,has_fts(&pool).await)), catalog_dir, request, None).await
    }
    .await;
    pool.close().await;
    outcome
}

/// Report the catalog database location, schema and record coverage.
pub async fn catalog_info_at(db_path: &Path) -> OrganizerCatalogInfo {
    let mut info = OrganizerCatalogInfo {
        db_path: db_path.to_string_lossy().to_string(),
        ..Default::default()
    };
    if !db_path.is_file() {
        info.message = "پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string();
        return info;
    }
    info.exists = true;
    let pool = match super::catalog::open_catalog_ro(db_path).await {
        Ok(pool) => pool,
        Err(error) => {
            info.message = error;
            return info;
        }
    };
    info.titles = count_rows(&pool, "SELECT COUNT(*) FROM titles").await;
    info.movies = count_rows(&pool, "SELECT COUNT(*) FROM titles WHERE type = 'movie'").await;
    info.series = count_rows(&pool, "SELECT COUNT(*) FROM titles WHERE type = 'series'").await;
    info.links = count_rows(&pool, "SELECT COUNT(*) FROM links").await;
    info.people = count_rows(&pool, "SELECT COUNT(*) FROM people").await;
    info.sources = count_rows(&pool, "SELECT COUNT(*) FROM sources").await;
    info.fts_available = has_fts(&pool).await;
    info.posters = count_rows(&pool, "SELECT COUNT(*) FROM assets WHERE kind = 'poster' AND status = 'ok'").await;
    info.banners = count_rows(&pool, "SELECT COUNT(*) FROM assets WHERE kind = 'banner' AND status = 'ok'").await;
    info.versions = count_rows(&pool, "SELECT COUNT(*) FROM versions").await;
    info.titles_with_poster = count_rows(
        &pool,
        "SELECT COUNT(DISTINCT title_id) FROM assets WHERE kind = 'poster' AND status = 'ok' AND COALESCE(file_path, '') <> ''",
    )
    .await;
    info.titles_with_fa = count_rows(&pool, "SELECT COUNT(*) FROM titles WHERE TRIM(COALESCE(title_fa, '')) <> ''").await;
    info.titles_with_en = count_rows(&pool, "SELECT COUNT(*) FROM titles WHERE TRIM(COALESCE(title_en, '')) <> ''").await;
    info.titles_with_genres = count_rows(&pool, "SELECT COUNT(*) FROM titles WHERE COALESCE(TRIM(genres), '') NOT IN ('', '[]')").await;
    if let Some(dir) = db_path.parent() {
        info.catalog_dir = dir.to_string_lossy().to_string();
    }
    info.schema_version = sqlx::query_scalar::<_, Option<String>>(
        "SELECT value FROM meta WHERE key = 'schema_version' LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .ok()
    .flatten()
    .unwrap_or_default();

    if let Ok(columns) = load_title_columns(&pool).await {
        let expected = [
            "title_fa",
            "title_en",
            "title_en_norm",
            "aka",
            "year",
            "imdb_id",
            "tmdb_id",
            "genres",
            "countries",
            "imdb_rating",
            "synopsis_short",
            "synopsis_full",
            "latest_season",
            "latest_episode",
            "has_dub",
            "has_hardsub",
            "has_sub",
        ];
        for name in expected {
            if columns.contains(name) {
                info.fields.push(name.to_string());
            } else {
                info.missing_fields.push(name.to_string());
            }
        }
    }
    for sql in [
        "PRAGMA index_list(titles)",
        "PRAGMA index_list(links)",
    ] {
        if let Ok(rows) = sqlx::query(sql).fetch_all(&pool).await {
            for row in rows {
                if let Ok(name) = row.try_get::<String, _>("name") {
                    if !info.indexes.contains(&name) {
                        info.indexes.push(name);
                    }
                }
            }
        }
    }
    pool.close().await;
    if info.titles == 0 {
        info.message = "کاتالوگ ساخته شده اما هنوز عنوانی ندارد.".to_string();
    } else {
        info.message = format!(
            "کاتالوگ آفلاین آماده است: {} عنوان ({} فیلم، {} سریال)، {} لینک.",
            info.titles, info.movies, info.series, info.links
        );
    }
    info
}

#[tauri::command]
pub async fn organizer_catalog_info(
    state: tauri::State<'_, AppState>,
) -> Result<OrganizerCatalogInfo, String> {
    let location = catalog_read_location(&state);
    let dir = match &location {
        Ok(value) => value.dir.clone(),
        Err(_) => {
            let settings = super::settings::load_settings(&state.app_dir);
            super::data_manager::resolve_catalog(&state.app_dir, &settings).dir
        }
    };
    if let Err(message) = location {
        return Ok(OrganizerCatalogInfo {
            db_path: dir.join(super::catalog::CATALOG_DB).to_string_lossy().to_string(),
            catalog_dir: dir.to_string_lossy().to_string(),
            message,
            ..Default::default()
        });
    }
    Ok(catalog_info_at(&dir.join(super::catalog::CATALOG_DB)).await)
}

#[tauri::command]
pub async fn organizer_identify_media(
    state: tauri::State<'_, AppState>,
    request: IdentifyMediaRequest,
) -> Result<IdentifyMediaResult, String> {
    let catalog_dir = match catalog_read_location(&state) {
        Ok(location) => location.dir,
        Err(message) => {
            return Ok(IdentifyMediaResult {
                state: "unavailable".to_string(),
                reason: message.clone(),
                explanation: message,
                ..Default::default()
            });
        }
    };
    let db_path = catalog_dir.join(super::catalog::CATALOG_DB);
    identify_media_at(&db_path, &catalog_dir, &request).await
}

/// Scan source folders for video files. Read-only: no file is changed.
#[tauri::command]
pub async fn organizer_scan_sources(
    app: tauri::AppHandle,
    request: OrganizerScanRequest,
) -> Result<OrganizerScanResult, String> {
    ORGANIZER_SCAN_CANCEL.store(false, AtomicOrdering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = Instant::now();
        let result = scan_sources_with(
            &request.roots,
            &request.excludes,
            Some(&ORGANIZER_SCAN_CANCEL),
            |count, path| {
                if last_emit.elapsed() >= std::time::Duration::from_millis(150) {
                    last_emit = Instant::now();
                    let _ = app.emit(
                        "organizer-scan-progress",
                        serde_json::json!({
                            "scanned": count,
                            "path": path.to_string_lossy(),
                            "done": false
                        }),
                    );
                }
            },
        );
        let _ = app.emit(
            "organizer-scan-progress",
            serde_json::json!({"scanned": result.files.len(), "done": true}),
        );
        result
    })
    .await
    .map_err(|error| format!("اسکن پوشه‌ها ناموفق بود: {error}"))
}

/// Stop the read-only scan that is running now.
#[tauri::command]
pub fn organizer_scan_cancel() {
    ORGANIZER_SCAN_CANCEL.store(true, AtomicOrdering::SeqCst);
}

/// Identify a batch of file names against the offline catalog. Read-only.
#[tauri::command]
pub async fn organizer_identify_batch(
    state: tauri::State<'_, AppState>,
    request: OrganizerIdentifyBatchRequest,
) -> Result<OrganizerBatchIdentifyResult, String> {
    let catalog_dir = match catalog_read_location(&state) {
        Ok(location) => location.dir,
        Err(message) => {
            return Ok(without_catalog(&request.files,message).await);
        }
    };
    let db_path = catalog_dir.join(super::catalog::CATALOG_DB);
    Ok(identify_batch_at(&db_path, &catalog_dir, &request.files).await)
}

// ---------------------------------------------------------------------------
// Catalog search and detail (offline, read-only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerCatalogSearchRequest {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub year: Option<i64>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerCatalogSearchItem {
    pub id: String,
    pub kind: String,
    pub title_fa: String,
    pub title_en: String,
    pub aka: Vec<String>,
    pub year: Option<i64>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub imdb_rating: Option<f64>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
    pub synopsis_short: String,
    pub poster_path: Option<String>,
    pub has_dub: bool,
    pub has_hardsub: bool,
    pub has_sub: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerCatalogSearchResult {
    pub available: bool,
    pub items: Vec<OrganizerCatalogSearchItem>,
    pub total: u32,
    pub page: u32,
    pub page_size: u32,
    pub query: String,
    pub took_ms: u64,
    pub message: String,
}

fn split_year_query(raw: &str, explicit_year: Option<i64>) -> (String, Option<i64>, bool) {
    let normalized = normalize::latin_digits(&normalize::unify_persian(raw));
    let mut year = explicit_year;
    let mut year_only = false;
    let mut words: Vec<&str> = Vec::new();
    let raw_tokens: Vec<&str> = normalized
        .split(|ch: char| ch.is_whitespace() || ch == ',' || ch == '،')
        .filter(|token| !token.is_empty())
        .collect();
    for token in &raw_tokens {
        if token.len() == 4 && token.chars().all(|ch| ch.is_ascii_digit()) {
            if let Ok(parsed) = token.parse::<i64>() {
                if (1800..=2099).contains(&parsed) && year.is_none() {
                    year = Some(parsed);
                    if raw_tokens.len() == 1 {
                        year_only = true;
                    }
                    continue;
                }
            }
        }
        words.push(token);
    }
    (words.join(" "), year, year_only)
}

/// Search the local catalog offline: Persian title, English title, original
/// title/aka and release year. Read-only, with real pagination.
pub async fn catalog_search_at(
    db_path: &Path,
    catalog_dir: &Path,
    request: &OrganizerCatalogSearchRequest,
) -> OrganizerCatalogSearchResult {
    let started = Instant::now();
    let page = request.page.unwrap_or(1).max(1);
    let page_size = request.page_size.unwrap_or(24).clamp(1, 60);
    let mut outcome = OrganizerCatalogSearchResult {
        page,
        page_size,
        query: request.query.trim().to_string(),
        ..Default::default()
    };
    if !db_path.is_file() {
        outcome.message = "پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string();
        return outcome;
    }
    let pool = match super::catalog::open_catalog_ro(db_path).await {
        Ok(pool) => pool,
        Err(error) => {
            outcome.message = error;
            return outcome;
        }
    };
    let result = search_with_pool(&pool, catalog_dir, request, page, page_size).await;
    pool.close().await;
    match result {
        Ok(mut res) => {
            res.took_ms = started.elapsed().as_millis() as u64;
            res
        }
        Err(error) => {
            outcome.message = error;
            outcome.took_ms = started.elapsed().as_millis() as u64;
            outcome
        }
    }
}

async fn search_with_pool(
    pool: &SqlitePool,
    catalog_dir: &Path,
    request: &OrganizerCatalogSearchRequest,
    page: u32,
    page_size: u32,
) -> Result<OrganizerCatalogSearchResult, String> {
    let columns = load_title_columns(pool).await?;
    let fts_available = has_fts(pool).await;
    let (text, year, year_only) = split_year_query(&request.query, request.year);
    let kind = request
        .kind
        .as_deref()
        .map(str::trim)
        .map(str::to_lowercase)
        .filter(|value| value == "movie" || value == "series");
    let key = normalize::title_norm(&text);
    let poster_expr = "(SELECT a.file_path FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster' \
         AND a.status = 'ok' AND COALESCE(a.file_path, '') <> '' LIMIT 1)";
    let base_select = format!(
        "SELECT t.id AS id, t.type AS type, {} AS title_fa, {} AS title_en, {} AS aka, \
                {} AS year, {} AS genres, {} AS countries, {} AS imdb_rating, {} AS imdb_id, \
                {} AS tmdb_id, {} AS synopsis_short, {} AS has_dub, {} AS has_hardsub, \
                {} AS has_sub, {} AS poster_rel \
         FROM titles t",
        col_expr(&columns, "title_fa"),
        col_expr(&columns, "title_en"),
        col_expr(&columns, "aka"),
        col_expr(&columns, "year"),
        col_expr(&columns, "genres"),
        col_expr(&columns, "countries"),
        col_expr(&columns, "imdb_rating"),
        col_expr(&columns, "imdb_id"),
        col_expr(&columns, "tmdb_id"),
        col_expr(&columns, "synopsis_short"),
        col_expr(&columns, "has_dub"),
        col_expr(&columns, "has_hardsub"),
        col_expr(&columns, "has_sub"),
        poster_expr,
    );

    let mut items: Vec<OrganizerCatalogSearchItem> = Vec::new();
    let total: u32;

    if key.is_empty() {
        // Browse mode (empty query or only a year): real pagination directly in SQL.
        let mut where_parts: Vec<String> = Vec::new();
        if let Some(kind) = &kind {
            where_parts.push(format!("t.type = '{}'", kind));
        }
        if let Some(year) = year {
            if year_only {
                let mut year_clauses = vec![format!("t.year = {year}")];
                if columns.contains("title_en") {
                    year_clauses.push(format!("COALESCE(t.title_en, '') LIKE '%{year}%'"));
                }
                if columns.contains("title_fa") {
                    year_clauses.push(format!("COALESCE(t.title_fa, '') LIKE '%{year}%'"));
                }
                where_parts.push(format!("({})", year_clauses.join(" OR ")));
            } else {
                where_parts.push(format!("t.year = {year}"));
            }
        }
        if columns.contains("year") && columns.contains("imdb_rating") {
            // ORDER BY uses real columns.
        }
        let where_sql = if where_parts.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", where_parts.join(" AND "))
        };
        let count_sql = format!("SELECT COUNT(*) FROM titles t{where_sql}");
        let count: i64 = sqlx::query_scalar(&count_sql)
            .fetch_one(pool)
            .await
            .map_err(|error| format!("شمارش نتایج کاتالوگ ناموفق بود: {error}"))?;
        total = count.max(0) as u32;
        let order_sql = if columns.contains("year") && columns.contains("imdb_rating") {
            " ORDER BY COALESCE(t.year, 0) DESC, COALESCE(t.imdb_rating, 0) DESC, COALESCE(t.title_en, t.title_fa) COLLATE NOCASE ASC"
        } else {
            " ORDER BY t.id ASC"
        };
        let sql = format!("{base_select}{where_sql}{order_sql} LIMIT ? OFFSET ?");
        let rows = sqlx::query(&sql)
            .bind(page_size as i64)
            .bind(((page - 1) * page_size) as i64)
            .fetch_all(pool)
            .await
            .map_err(|error| format!("جستجوی کاتالوگ ناموفق بود: {error}"))?;
        for row in rows {
            items.push(search_item_from_row(&row, catalog_dir));
        }
    } else {
        // Text/year search: collect candidate ids from FTS and substring LIKE.
        let mut ids: Vec<String> = Vec::new();
        let mut push_id = |id: String, ids: &mut Vec<String>| {
            if !id.is_empty() && !ids.contains(&id) && ids.len() < 600 {
                ids.push(id);
            }
        };
        if !key.is_empty() {
            if fts_available {
                let fts_query = key
                    .split_whitespace()
                    .filter(|token| !token.is_empty())
                    .map(|token| format!("{token}*"))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                if !fts_query.is_empty() {
                    let rows = sqlx::query(
                        "SELECT t.id AS id FROM titles t WHERE t.rowid IN \
                         (SELECT rowid FROM titles_fts WHERE titles_fts MATCH ?) LIMIT 500",
                    )
                    .bind(&fts_query)
                    .fetch_all(pool)
                    .await
                    .unwrap_or_default();
                    for row in rows {
                        push_id(text_of(&row, "id"), &mut ids);
                    }
                }
            }
            if key.chars().count() >= 2 {
                let like_fields = ["title_fa", "title_en", "aka", "title_en_norm"];
                let mut clauses: Vec<String> = Vec::new();
                for field in like_fields {
                    if columns.contains(field) {
                        clauses.push(format!("LOWER(COALESCE(t.{field}, '')) LIKE ?"));
                    }
                }
                if !clauses.is_empty() {
                    let sql = format!(
                        "SELECT t.id AS id FROM titles t WHERE {} LIMIT 500",
                        clauses.join(" OR ")
                    );
                    let mut query = sqlx::query(&sql);
                    for _ in &clauses {
                        query = query.bind(format!("%{}%", key.to_lowercase()));
                    }
                    let rows = query.fetch_all(pool).await.unwrap_or_default();
                    for row in rows {
                        push_id(text_of(&row, "id"), &mut ids);
                    }
                }
            }
        }
        let mut scored: Vec<(i64, OrganizerCatalogSearchItem)> = Vec::new();
        for chunk in ids.chunks(200) {
            let placeholders = vec!["?"; chunk.len()].join(", ");
            let sql = format!("{base_select} WHERE t.id IN ({placeholders}) LIMIT {}", chunk.len());
            let mut query = sqlx::query(&sql);
            for id in chunk {
                query = query.bind(id);
            }
            let rows = query.fetch_all(pool).await.unwrap_or_default();
            for row in rows {
                let item = search_item_from_row(&row, catalog_dir);
                if let Some(kind) = &kind {
                    if !item.kind.eq_ignore_ascii_case(kind) {
                        continue;
                    }
                }
                if let Some(wanted) = year {
                    if year_only {
                        let contains_year = item
                            .title_en
                            .to_lowercase()
                            .contains(&wanted.to_string());
                        if item.year != Some(wanted) && !contains_year {
                            continue;
                        }
                    } else if item.year != Some(wanted) {
                        continue;
                    }
                }
                let mut score = 0i64;
                let fa = normalize::title_norm(&item.title_fa);
                let en = normalize::title_norm(&item.title_en);
                let en_norm = normalize::title_norm(&item.title_en);
                if !key.is_empty() {
                    for value in [fa.as_str(), en.as_str(), en_norm.as_str()] {
                        if value == key {
                            score = score.max(3);
                        } else if value.starts_with(&key) {
                            score = score.max(2);
                        } else if value.contains(&key) {
                            score = score.max(1);
                        }
                    }
                    if item.aka.iter().any(|alias| {
                        let alias_norm = normalize::title_norm(alias);
                        alias_norm == key || alias_norm.starts_with(&key)
                    }) {
                        score = score.max(2);
                    }
                }
                if year.is_some() && item.year == year {
                    score += 1;
                }
                scored.push((score, item));
            }
        }
        scored.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| right.1.year.unwrap_or(0).cmp(&left.1.year.unwrap_or(0)))
                .then_with(|| left.1.title_en.cmp(&right.1.title_en))
        });
        total = scored.len() as u32;
        let start = ((page - 1) * page_size) as usize;
        items = scored
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .map(|(_, item)| item)
            .collect();
    }

    let message = if items.is_empty() {
        if request.query.trim().is_empty() {
            "در کاتالوگ آفلاین عنوانی نیست.".to_string()
        } else {
            "موردی در کاتالوگ آفلاین پیدا نشد.".to_string()
        }
    } else {
        format!("{} نتیجه از کاتالوگ آفلاین.", total)
    };
    Ok(OrganizerCatalogSearchResult {
        available: true,
        items,
        total,
        page,
        page_size,
        query: request.query.trim().to_string(),
        took_ms: 0,
        message,
    })
}

fn search_item_from_row(
    row: &sqlx::sqlite::SqliteRow,
    catalog_dir: &Path,
) -> OrganizerCatalogSearchItem {
    let poster_rel = opt_text_of(row, "poster_rel");
    OrganizerCatalogSearchItem {
        id: text_of(row, "id"),
        kind: text_of(row, "type"),
        title_fa: text_of(row, "title_fa"),
        title_en: text_of(row, "title_en"),
        aka: parse_text_list(opt_text_of(row, "aka")),
        year: int_of(row, "year"),
        genres: parse_text_list(opt_text_of(row, "genres")),
        countries: parse_text_list(opt_text_of(row, "countries")),
        imdb_rating: real_of(row, "imdb_rating"),
        imdb_id: opt_text_of(row, "imdb_id"),
        tmdb_id: opt_text_of(row, "tmdb_id"),
        synopsis_short: text_of(row, "synopsis_short"),
        poster_path: poster_rel.and_then(|rel| resolve_asset_path(catalog_dir, &rel)),
        has_dub: flag_of(row, "has_dub"),
        has_hardsub: flag_of(row, "has_hardsub"),
        has_sub: flag_of(row, "has_sub"),
    }
}

/// Load one full catalog title by id. Read-only.
pub async fn catalog_title_at(
    db_path: &Path,
    catalog_dir: &Path,
    title_id: &str,
) -> Result<Option<IdentifiedTitle>, String> {
    if !db_path.is_file() {
        return Ok(None);
    }
    let pool = super::catalog::open_catalog_ro(db_path).await?;
    let outcome = async {
        let columns = load_title_columns(&pool).await?;
        match load_title(&pool, &columns, catalog_dir, title_id).await? {
            Some(record) => Ok(Some(build_identified_title(&pool, &record).await)),
            None => Ok(None),
        }
    }
    .await;
    pool.close().await;
    outcome
}

#[tauri::command]
pub async fn organizer_catalog_search(
    state: tauri::State<'_, AppState>,
    request: OrganizerCatalogSearchRequest,
) -> Result<OrganizerCatalogSearchResult, String> {
    let catalog_dir = match catalog_read_location(&state) {
        Ok(location) => location.dir,
        Err(message) => {
            return Ok(OrganizerCatalogSearchResult {
                available: false,
                query: request.query.clone(),
                page: request.page.unwrap_or(1).max(1),
                page_size: request.page_size.unwrap_or(24).clamp(1, 60),
                message,
                ..Default::default()
            });
        }
    };
    let db_path = catalog_dir.join(super::catalog::CATALOG_DB);
    Ok(catalog_search_at(&db_path, &catalog_dir, &request).await)
}

#[tauri::command]
pub async fn organizer_catalog_title(
    state: tauri::State<'_, AppState>,
    title_id: String,
) -> Result<Option<IdentifiedTitle>, String> {
    let catalog_dir = match catalog_read_location(&state) {
        Ok(location) => location.dir,
        Err(_) => return Ok(None),
    };
    let db_path = catalog_dir.join(super::catalog::CATALOG_DB);
    catalog_title_at(&db_path, &catalog_dir, title_id.trim()).await
}

// ---------------------------------------------------------------------------
// Organizer state (decisions, manual overrides, last scan) — separate file
// ---------------------------------------------------------------------------

const ORGANIZER_STATE_FILE: &str = "organizer_state.json";
const ORGANIZER_STATE_LIMIT: usize = 32 * 1024 * 1024;

fn organizer_state_path(app_dir: &Path) -> PathBuf {
    app_dir.join(ORGANIZER_STATE_FILE)
}

fn load_organizer_state_at(app_dir: &Path) -> String {
    std::fs::read_to_string(organizer_state_path(app_dir)).unwrap_or_else(|_| "{}".to_string())
}

fn save_organizer_state_at(app_dir: &Path, data: &str) -> Result<(), String> {
    if data.len() > ORGANIZER_STATE_LIMIT {
        return Err("حجم داده Organizer بیش از حد مجاز است.".to_string());
    }
    let parsed: serde_json::Value = serde_json::from_str(data)
        .map_err(|error| format!("داده Organizer معتبر نیست: {error}"))?;
    std::fs::create_dir_all(app_dir)
        .map_err(|error| format!("ساخت پوشه داده برنامه ناموفق بود: {error}"))?;
    let temporary = app_dir.join(format!("{ORGANIZER_STATE_FILE}.{}.tmp", uuid::Uuid::new_v4()));
    std::fs::write(&temporary, parsed.to_string())
        .map_err(|error| format!("نوشتن وضعیت Organizer ناموفق بود: {error}"))?;
    let target = organizer_state_path(app_dir);
    std::fs::rename(&temporary, &target).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        format!("ذخیره وضعیت Organizer ناموفق بود: {error}")
    })
}

#[tauri::command]
pub fn organizer_load_state(state: tauri::State<'_, AppState>) -> Result<String, String> {
    Ok(load_organizer_state_at(&state.app_dir))
}

#[tauri::command]
pub fn organizer_save_state(
    state: tauri::State<'_, AppState>,
    data: String,
) -> Result<(), String> {
    save_organizer_state_at(&state.app_dir, &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};

    async fn test_pool() -> (PathBuf, SqlitePool) {
        let dir = std::env::temp_dir().join(format!("exo-organizer-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.sqlite3");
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
            r#"
            CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
            CREATE TABLE titles (
                id TEXT PRIMARY KEY, type TEXT NOT NULL, title_fa TEXT, title_en TEXT,
                title_en_norm TEXT NOT NULL, aka TEXT, year INTEGER, imdb_id TEXT, tmdb_id TEXT,
                genres TEXT, countries TEXT, imdb_rating REAL, synopsis_short TEXT,
                has_dub INTEGER DEFAULT 0, has_hardsub INTEGER DEFAULT 0, has_sub INTEGER DEFAULT 0,
                latest_season INTEGER, latest_episode INTEGER
            );
            CREATE TABLE links (
                id TEXT PRIMARY KEY, title_id TEXT NOT NULL, season INTEGER, episode INTEGER,
                quality INTEGER, filename_norm TEXT
            );
            CREATE TABLE assets (
                id TEXT PRIMARY KEY, kind TEXT, title_id TEXT, file_path TEXT, status TEXT
            );
            CREATE TABLE people (id TEXT PRIMARY KEY, name_en TEXT);
            CREATE TABLE sources (id TEXT PRIMARY KEY, site TEXT, title_id TEXT);
            CREATE VIRTUAL TABLE titles_fts USING fts5(
                title_fa, title_en, aka, content='titles', content_rowid='rowid'
            );
            CREATE TRIGGER titles_ai AFTER INSERT ON titles BEGIN
                INSERT INTO titles_fts(rowid, title_fa, title_en, aka)
                VALUES (new.rowid, new.title_fa, new.title_en, new.aka);
            END;
            CREATE INDEX idx_titles_norm_year ON titles(title_en_norm, year);
            CREATE INDEX idx_titles_imdb ON titles(imdb_id);
            CREATE INDEX idx_titles_tmdb ON titles(tmdb_id);
            CREATE INDEX idx_links_filename ON links(filename_norm);
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO meta(key, value) VALUES ('schema_version', '5')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, imdb_id, tmdb_id, genres, countries) \
             VALUES ('t-verity', 'movie', 'وریته', 'Verity', 'verity', '[]', 2026, 'tt1234567', '99', '[\"Drama\"]', '[\"US\"]')",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, latest_season, latest_episode) \
             VALUES ('t-skies', 'series', 'آسمان‌های سقوط', 'Falling Skies', 'falling skies', '[\"Fall Skies\"]', 2011, 5, 52)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO links (id, title_id, season, episode, quality, filename_norm) \
             VALUES ('l1', 't-skies', 1, 1, 720, 'falling.skies.s01e01'), \
                    ('l2', 't-verity', NULL, NULL, 720, 'verity.2026')",
        )
        .execute(&pool)
        .await
        .unwrap();
        (dir, pool)
    }

    #[tokio::test]
    async fn identifies_movie_from_release_filename() {
        let (dir, pool) = test_pool().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let request = IdentifyMediaRequest {
            raw_name: Some("Verity.2026.1080p.WEB-DL.Film2Media.mkv".to_string()),
            ..Default::default()
        };
        let result = identify_media_at(&db_path, &dir, &request).await.unwrap();
        assert_eq!(result.state, "matched");
        let title = result.title.unwrap();
        assert_eq!(title.id, "t-verity");
        assert_eq!(title.year, Some(2026));
        assert_eq!(title.genres, vec!["Drama".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn identifies_series_episode_and_knows_it_exists() {
        let (dir, pool) = test_pool().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let request = IdentifyMediaRequest {
            raw_name: Some("Falling.Skies.S01E01.720p.WEB-DL.Farsi.Sub.Film2Media.mkv".to_string()),
            ..Default::default()
        };
        let result = identify_media_at(&db_path, &dir, &request).await.unwrap();
        assert_eq!(result.state, "matched");
        assert_eq!(result.episode_known, Some(true));
        let title = result.title.unwrap();
        assert_eq!(title.id, "t-skies");
        assert_eq!(title.kind, "series");
        assert_eq!(title.aka, vec!["Fall Skies".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn identifies_by_external_id_and_unknown_returns_unmatched() {
        let (dir, pool) = test_pool().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let request = IdentifyMediaRequest {
            imdb_id: Some("tt1234567".to_string()),
            ..Default::default()
        };
        let result = identify_media_at(&db_path, &dir, &request).await.unwrap();
        assert_eq!(result.state, "matched");
        assert_eq!(result.matched_by, "imdb_id");
        let unknown = IdentifyMediaRequest {
            raw_name: Some("No.Such.Movie.1998.mkv".to_string()),
            ..Default::default()
        };
        let result = identify_media_at(&db_path, &dir, &unknown).await.unwrap();
        assert_eq!(result.state, "unmatched");
        assert!(result.title.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn identifies_batch_against_catalog() {
        let (dir, pool) = test_pool().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let files = vec![
            OrganizerBatchFile {
                path: "C:/tmp/Verity.2026.1080p.mkv".to_string(),
                file_name: "Verity.2026.1080p.mkv".to_string(),
                root: "C:/tmp".to_string(),
                relative_path: "Verity.2026.1080p.mkv".to_string(),
            },
            OrganizerBatchFile {
                path: "C:/tmp/No.Such.Movie.1998.mkv".to_string(),
                file_name: "No.Such.Movie.1998.mkv".to_string(),
                root: "C:/tmp".to_string(),
                relative_path: "No.Such.Movie.1998.mkv".to_string(),
            },
        ];
        let outcome = identify_batch_at(&db_path, &dir, &files).await;
        assert!(outcome.catalog_available);
        assert_eq!(outcome.items.len(), 2);
        let first = outcome.items[0].result.as_ref().unwrap();
        assert_eq!(first.state, "matched");
        let second = outcome.items[1].result.as_ref().unwrap();
        assert_eq!(second.state, "unmatched");
        assert!(second.title.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_sources_read_only_and_skips_excluded_and_noise() {
        let dir = std::env::temp_dir().join(format!("exo-organizer-scan-{}", uuid::Uuid::new_v4()));
        let keep = dir.join("keep");
        let excluded = dir.join("skip-me");
        let nested = keep.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&excluded).unwrap();
        let movie = keep.join("Verity.2026.1080p.mkv");
        let episode = nested.join("Falling.Skies.S01E01.720p.mkv");
        let sample = keep.join("Verity.2026.sample.mkv");
        let part = keep.join("Verity.2026.part");
        let excluded_movie = excluded.join("Hidden.2020.mkv");
        for path in [&movie, &episode, &sample, &part, &excluded_movie] {
            std::fs::write(path, b"x").unwrap();
        }
        let roots = vec![dir.to_string_lossy().to_string()];
        let excludes = vec![excluded.to_string_lossy().to_string()];
        let outcome = scan_sources_blocking(&roots, &excludes);
        let paths: Vec<String> = outcome.files.iter().map(|file| file.path.clone()).collect();
        assert!(outcome.errors.is_empty());
        assert_eq!(paths.len(), 2, "paths: {paths:?}");
        assert!(paths.iter().any(|path| path.ends_with("Verity.2026.1080p.mkv")));
        assert!(paths.iter().any(|path| path.ends_with("Falling.Skies.S01E01.720p.mkv")));
        assert!(!paths.iter().any(|path| path.contains("sample")));
        assert!(!paths.iter().any(|path| path.contains("Hidden")));
        assert!(!paths.iter().any(|path| path.ends_with(".part")));
        assert!(movie.is_file() && episode.is_file() && excluded_movie.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn real_catalog_copy() -> Option<(PathBuf, PathBuf)> {
        let source_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("catalog");
        let source_db = source_dir.join("catalog.sqlite3");
        if !source_db.is_file() {
            return None;
        }
        let dir = std::env::temp_dir().join(format!("exo-organizer-real-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("catalog.sqlite3");
        std::fs::copy(&source_db, &db_path).unwrap();
        Some((dir, source_dir))
    }

    async fn real_search(
        db_path: &Path,
        catalog_dir: &Path,
        query: &str,
        page: u32,
        page_size: u32,
    ) -> OrganizerCatalogSearchResult {
        catalog_search_at(
            db_path,
            catalog_dir,
            &OrganizerCatalogSearchRequest {
                query: query.to_string(),
                page: Some(page),
                page_size: Some(page_size),
                ..Default::default()
            },
        )
        .await
    }

    #[tokio::test]
    async fn real_catalog_search_persian_english_original_and_year() {
        let Some((dir, catalog_dir)) = real_catalog_copy() else {
            return;
        };
        let db_path = dir.join("catalog.sqlite3");
        let before = std::fs::read(&db_path).unwrap();

        // 1) Persian title.
        let fa = real_search(&db_path, &catalog_dir, "وریتی", 1, 10).await;
        assert!(fa.available);
        assert!(fa.items.iter().any(|item| item.title_fa == "وریتی"));
        let movie = fa.items.iter().find(|item| item.title_fa == "وریتی").unwrap();
        assert_eq!(movie.kind, "movie");
        assert_eq!(movie.year, Some(2026));
        assert!(!movie.genres.is_empty());
        assert!(!movie.countries.is_empty());
        assert!(movie.poster_path.as_deref().map(Path::new).unwrap_or_else(|| Path::new("")).is_file());

        // 2) English title.
        let en = real_search(&db_path, &catalog_dir, "Verity", 1, 10).await;
        assert!(en.items.iter().any(|item| item.id == movie.id));

        // 3) Original title (stored as title_en).
        let original = real_search(&db_path, &catalog_dir, "Primeval", 1, 10).await;
        assert!(original.items.iter().any(|item| item.title_fa == "دوران کهن"));

        // 4) Release year.
        let year = real_search(&db_path, &catalog_dir, "2026", 1, 10).await;
        assert!(year.items.iter().any(|item| item.id == movie.id));

        // Pagination: page 1 and page 2 do not overlap.
        let page1 = real_search(&db_path, &catalog_dir, "", 1, 2).await;
        let page2 = real_search(&db_path, &catalog_dir, "", 2, 2).await;
        assert_eq!(page1.total, 5);
        assert_eq!(page1.items.len(), 2);
        assert_eq!(page2.items.len(), 2);
        let ids1: Vec<&String> = page1.items.iter().map(|item| &item.id).collect();
        assert!(page2.items.iter().all(|item| !ids1.contains(&&item.id)));

        // Catalog is read-only: the copied database file is byte-identical.
        let after = std::fs::read(&db_path).unwrap();
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn real_catalog_identify_matches_movie_series_and_details() {
        let Some((dir, catalog_dir)) = real_catalog_copy() else {
            return;
        };
        let db_path = dir.join("catalog.sqlite3");

        // Movie matched with genres, countries and real poster.
        let movie = identify_media_at(
            &db_path,
            &catalog_dir,
            &IdentifyMediaRequest {
                raw_name: Some("Verity.2026.1080p.WEB-DL.Farsi.Dubbed.mkv".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(movie.state, "matched");
        let title = movie.title.unwrap();
        assert_eq!(title.title_fa, "وریتی");
        assert_eq!(title.genres, vec!["جنایی", "درام", "معمایی"]);
        assert_eq!(title.countries, vec!["United States"]);
        assert!(!title.synopsis_short.is_empty());
        assert_eq!(title.qualities, vec![480, 720]);
        assert!(title.poster_path.as_deref().map(Path::new).unwrap_or_else(|| Path::new("")).is_file());

        // A series episode against a catalog that has duplicate rows.
        let episode = identify_media_at(
            &db_path,
            &catalog_dir,
            &IdentifyMediaRequest {
                raw_name: Some("Falling.Skies.S01E02.720p.WEB-DL.Farsi.Sub.Film2Media.mkv".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        // The real catalog has two rows for Falling Skies (one duplicate from the
        // scraper). The Organizer must not guess between them: it asks the user.
        assert_eq!(episode.state, "needs_review");
        assert!(episode.title.is_none());
        let linked = episode
            .candidates
            .iter()
            .find(|candidate| candidate.title_id == "347c3c81-7797-58fc-ae85-c0082dc08832")
            .expect("candidate with real episode links");
        assert_eq!(linked.kind, "series");
        assert_eq!(linked.matched_by, "filename");
        let series = catalog_title_at(&db_path, &catalog_dir, &linked.title_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(series.kind, "series");
        assert!(series.seasons.iter().any(|season| season.season == 1 && season.episodes.contains(&2)));

        // Same title with a very different release year must not auto-match.
        let wrong_year = identify_media_at(
            &db_path,
            &catalog_dir,
            &IdentifyMediaRequest {
                raw_name: Some("Verity.2020.mkv".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(wrong_year.state, "needs_review");
        assert!(wrong_year.title.is_none());

        // A movie name with a season/episode marker must not match as series.
        let wrong_kind = identify_media_at(
            &db_path,
            &catalog_dir,
            &IdentifyMediaRequest {
                raw_name: Some("Verity.S01E01.mkv".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_ne!(wrong_kind.state, "matched");

        // Unknown file stays unmatched (no false match).
        let unknown = identify_media_at(
            &db_path,
            &catalog_dir,
            &IdentifyMediaRequest {
                raw_name: Some("Some.Unknown.Film.1999.mkv".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(unknown.state, "unmatched");

        // Full details by id.
        let detail = catalog_title_at(&db_path, &catalog_dir, &title.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(detail.id, title.id);
        assert!(detail.synopsis_full.len() >= detail.synopsis_short.len());
        assert!(detail.banner_path.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn real_catalog_info_reports_posters_and_coverage() {
        let Some((dir, catalog_dir)) = real_catalog_copy() else {
            return;
        };
        let db_path = dir.join("catalog.sqlite3");
        let info = catalog_info_at(&db_path).await;
        assert!(info.exists);
        assert_eq!(info.titles, 5);
        assert_eq!(info.posters, 5);
        assert_eq!(info.titles_with_poster, 5);
        assert!(info.titles_with_fa >= 4);
        assert!(info.titles_with_en >= 5);
        assert!(info.fts_available);
        assert!(Path::new(&info.catalog_dir).is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn organizer_state_file_keeps_manual_decisions() {
        let dir = std::env::temp_dir().join(format!("exo-organizer-state-{}", uuid::Uuid::new_v4()));
        assert_eq!(load_organizer_state_at(&dir), "{}");
        let data = r#"{"decisions":{"c:/movies/verity.mkv":{"action":"confirm","manual":true,"title":{"id":"t-verity"}}}}"#;
        save_organizer_state_at(&dir, data).unwrap();
        let loaded = load_organizer_state_at(&dir);
        let parsed: serde_json::Value = serde_json::from_str(&loaded).unwrap();
        assert_eq!(
            parsed["decisions"]["c:/movies/verity.mkv"]["title"]["id"],
            "t-verity"
        );
        assert!(save_organizer_state_at(&dir, "not json").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn catalog_info_reports_schema_and_indexes() {
        let (dir, pool) = test_pool().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let info = catalog_info_at(&db_path).await;
        assert!(info.exists);
        assert_eq!(info.schema_version, "5");
        assert_eq!(info.titles, 2);
        assert_eq!(info.movies, 1);
        assert_eq!(info.series, 1);
        assert!(info.fts_available);
        assert!(info.indexes.iter().any(|name| name == "idx_links_filename"));
        assert!(info.missing_fields.iter().any(|name| name == "synopsis_full"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    async fn handoff_series_catalog() -> (PathBuf, SqlitePool) {
        let (dir, pool) = test_pool().await;
        sqlx::raw_sql(
            r#"
            INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, countries, latest_season, latest_episode) VALUES
                ('t-bb', 'series', 'بریکینگ بد', 'Breaking Bad', 'breaking bad', '[]', 2008, '["US"]', 2, 2);
            INSERT INTO links (id, title_id, season, episode, quality, filename_norm) VALUES
                ('lb1', 't-bb', 1, 1, 720, 'breaking.bad.s01e01'),
                ('lb2', 't-bb', 1, 2, 1080, 'breaking.bad.s01e02'),
                ('lb3', 't-bb', 2, 1, 1080, 'breaking.bad.s02e01');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        (dir, pool)
    }

    fn handoff_item_id(path: &str) -> String {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        path.to_lowercase().hash(&mut hasher);
        format!("org-handoff-{:016x}", hasher.finish())
    }

    fn handoff_batch(roots: &[String]) -> (OrganizerScanResult, Vec<OrganizerBatchFile>) {
        let scan = scan_sources_blocking(roots, &[]);
        let files = scan
            .files
            .iter()
            .map(|file| OrganizerBatchFile {
                path: file.path.clone(),
                file_name: file.file_name.clone(),
                root: file.root.clone(),
                relative_path: file.relative_path.clone(),
            })
            .collect();
        (scan, files)
    }

    async fn handoff_identify_and_store(
        pool: &SqlitePool,
        db_path: &Path,
        catalog_dir: &Path,
        files: &[OrganizerBatchFile],
    ) -> Vec<String> {
        use crate::models::{MediaFileMeta, MediaItem, MediaType, SeasonInfo};
        let batch = identify_batch_at(db_path, catalog_dir, files).await;
        assert!(batch.catalog_available, "{}", batch.message);
        assert_eq!(batch.items.len(), files.len());
        let mut ids = Vec::new();
        for row in batch.items {
            let result = row.result.expect("identify result");
            assert_eq!(result.state, "matched", "{} -> {}", row.path, result.reason);
            let title = result.title.clone().expect("identified title");
            assert_eq!(title.id, "t-bb", "{}", row.path);
            assert_eq!(result.media_role, "episode", "{}", row.path);
            let id = handoff_item_id(&row.path);
            let season = result.parsed_season.expect("season from folder or file");
            let episode = result.parsed_episode.expect("episode number");
            let item = MediaItem {
                id: id.clone(),
                media_type: MediaType::Series,
                title: if title.title_fa.trim().is_empty() {
                    title.title_en.clone()
                } else {
                    title.title_fa.clone()
                },
                original_title: Some(title.title_en.clone()),
                year: title.year,
                countries: title.countries.clone(),
                source_path: Some(row.path.clone()),
                media_files: Some(MediaFileMeta {
                    primary_file_name: Some(row.file_name.clone()),
                    total_size_bytes: Some(1),
                    source_path_hint: Some(row.path.clone()),
                    ..Default::default()
                }),
                organization_status: Some("ready".to_string()),
                series_id: Some(title.id.clone()),
                season_number: Some(season),
                episode_number: Some(episode),
                media_role: Some(result.media_role.clone()),
                seasons: vec![SeasonInfo {
                    season_number: season as u32,
                    episode_count: 1,
                    folder_name: None,
                    episode_files: Some(vec![row.file_name.clone()]),
                    folder_path: None,
                }],
                created_at: 1,
                ..Default::default()
            };
            let stored = crate::commands::media::upsert_item(pool, &item).await.unwrap();
            assert_eq!(stored, id, "record must keep its own identity");
            ids.push(stored);
        }
        ids
    }

    #[tokio::test]
    async fn handoff_two_drive_series_grouping_is_stable_across_rescans() {
        let (catalog_dir, catalog) = handoff_series_catalog().await;
        let db_path = catalog_dir.join("catalog.sqlite3");
        catalog.close().await;

        let base = std::env::temp_dir().join(format!("exo-handoff-{}", uuid::Uuid::new_v4()));
        let drive_a = base.join("DriveA");
        let drive_b = base.join("DriveB");
        let app_dir = base.join("app");
        let files: &[(&Path, &str)] = &[
            (&drive_a, "Breaking Bad/Season 01/Breaking.Bad.S01E01.720p.mkv"),
            (&drive_a, "Breaking Bad/Season 01/Breaking.Bad.S01E02.1080p.mkv"),
            (&drive_b, "Breaking_Bad/S01/Breaking.Bad.1x02.720p.mkv"),
            (&drive_b, "Breaking_Bad/S02/E01.mkv"),
            (&drive_b, "Breaking_Bad/S02/E01.fa.srt"),
        ];
        for (root, relative) in files {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"x").unwrap();
        }
        let roots = vec![
            drive_a.to_string_lossy().to_string(),
            drive_b.to_string_lossy().to_string(),
        ];

        // First scan: four videos, one subtitle associated with E01 only.
        let (scan, batch) = handoff_batch(&roots);
        assert!(scan.errors.is_empty(), "{:?}", scan.errors);
        assert_eq!(batch.len(), 4);
        assert!(batch.iter().all(|file| file.file_name != "E01.fa.srt"));
        let subtitle_owner = scan
            .files
            .iter()
            .find(|file| file.file_name == "E01.mkv")
            .expect("E01 video");
        assert_eq!(subtitle_owner.subtitles, vec!["E01.fa.srt".to_string()]);

        let pool = crate::db::init(&app_dir).await.unwrap();
        let first_ids = handoff_identify_and_store(&pool, &db_path, &catalog_dir, &batch).await;
        assert_eq!(first_ids.len(), 4);

        // Ten rescans, alternating input order, must keep the same identities.
        for pass in 0..10 {
            let (scan, mut files) = handoff_batch(&roots);
            assert!(scan.errors.is_empty());
            if pass % 2 == 1 {
                files.reverse();
            }
            let ids = handoff_identify_and_store(&pool, &db_path, &catalog_dir, &files).await;
            let mut before = first_ids.clone();
            let mut after = ids;
            before.sort();
            after.sort();
            assert_eq!(before, after, "pass {pass}");
        }

        let library = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert_eq!(library.len(), 4, "four physical variants, no duplicate rows");
        assert!(library.iter().all(|item| item.series_id.as_deref() == Some("t-bb")));
        let mut logical: Vec<(i64, i64)> = library
            .iter()
            .map(|item| (item.season_number.unwrap(), item.episode_number.unwrap()))
            .collect();
        logical.sort();
        assert_eq!(logical, vec![(1, 1), (1, 2), (1, 2), (2, 1)], "one series, two seasons, three logical episodes");
        let mut variants: Vec<&str> = library
            .iter()
            .filter(|item| item.season_number == Some(1) && item.episode_number == Some(2))
            .filter_map(|item| item.source_path.as_deref())
            .collect();
        variants.sort();
        variants.dedup();
        assert_eq!(variants.len(), 2, "two distinct S01E02 files");
        pool.close().await;

        // Reopen the database: stored identities and episode data survive.
        let reopened = crate::db::init(&app_dir).await.unwrap();
        let reloaded = crate::commands::media::fetch_library(&reopened).await.unwrap();
        let mut reloaded_ids: Vec<String> = reloaded.iter().map(|item| item.id.clone()).collect();
        let mut expected_ids = first_ids.clone();
        reloaded_ids.sort();
        expected_ids.sort();
        assert_eq!(reloaded_ids, expected_ids);
        let s2 = reloaded
            .iter()
            .find(|item| item.season_number == Some(2))
            .unwrap();
        assert_eq!(s2.episode_number, Some(1));
        assert_eq!(s2.media_role.as_deref(), Some("episode"));
        assert_eq!(s2.series_id.as_deref(), Some("t-bb"));

        // DriveB becomes unavailable: only DriveA is scanned, stored rows stay.
        let offline = base.join("DriveB_offline");
        std::fs::rename(&drive_b, &offline).unwrap();
        let (partial, partial_files) = handoff_batch(&roots);
        assert_eq!(partial_files.len(), 2);
        assert_eq!(partial.files.len(), 2);
        assert!(!partial.errors.is_empty(), "missing root must be reported");
        let after_unplug = crate::commands::media::fetch_library(&reopened).await.unwrap();
        assert_eq!(after_unplug.len(), 4, "a missing drive is never a false deletion");

        // DriveB reconnects: the same four identities come back.
        std::fs::rename(&offline, &drive_b).unwrap();
        let (reconnected, batch) = handoff_batch(&roots);
        assert!(reconnected.errors.is_empty());
        assert_eq!(batch.len(), 4);
        let ids_again = handoff_identify_and_store(&reopened, &db_path, &catalog_dir, &batch).await;
        let mut sorted_again = ids_again;
        sorted_again.sort();
        expected_ids.sort();
        assert_eq!(sorted_again, expected_ids);
        let library = crate::commands::media::fetch_library(&reopened).await.unwrap();
        assert_eq!(library.len(), 4);
        reopened.close().await;
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&catalog_dir);
    }

    async fn series_catalog() -> (PathBuf, SqlitePool) {
        let (dir, pool) = test_pool().await;
        sqlx::raw_sql(
            r#"
            INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, latest_season, latest_episode) VALUES
                ('t-dark', 'series', 'تاریک', 'Dark', 'dark', '[]', 2017, 3, 30),
                ('t-dm1', 'series', 'ماده تاریک', 'Dark Matter', 'dark matter', '[]', 2015, 3, 39),
                ('t-dm2', 'series', 'ماده تاریک', 'Dark Matter', 'dark matter', '[]', 2015, 3, 39),
                ('t-empty', 'series', 'سریال بدون قسمت', 'Empty Show', 'empty show', '[]', 2020, 0, 0);
            INSERT INTO links (id, title_id, season, episode, quality, filename_norm) VALUES
                ('ld1', 't-dark', 1, 1, 1080, 'dark.s01e01'),
                ('ld2', 't-dark', 1, 2, 1080, 'dark.s01e02'),
                ('ld3', 't-dark', 2, 1, 1080, 'dark.s02e01'),
                ('ldm1', 't-dm1', 1, 1, 1080, 'dark.matter.s01e01'),
                ('ldm2', 't-dm2', 1, 1, 1080, 'dark.matter.s01e01');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        (dir, pool)
    }

    async fn archive_catalog() -> (PathBuf, SqlitePool) {
        let (dir, pool) = series_catalog().await;
        sqlx::raw_sql(
            r#"
            INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, countries, imdb_id, tmdb_id, latest_season, latest_episode) VALUES
                ('t-got', 'series', 'بازی تاج‌وتخت', 'Game of Thrones', 'game of thrones', '["GoT"]', 2011, '["US"]', 'tt0944947', '1399', 2, 3),
                ('t-bm', 'series', 'آینه سیاه', 'Black Mirror', 'black mirror', '[]', 2011, '["GB"]', 'tt2085059', '42009', 4, 4),
                ('t-hash', 'series', 'حشاشین', 'Al Hashasheen', 'al hashasheen', '["Al-Hashasheen","حشاشین"]', 2024, '["IR"]', 'tt31075751', '249011', 1, 2),
                ('t-wed', 'series', 'ونزدی', 'Wednesday', 'wednesday', '["ونزدی"]', 2022, '["US"]', 'tt13443470', '119051', 2, 1),
                ('t-bk', 'series', 'بامداد خمار', 'Bamdad Khamar', 'bamdad khamar', '["Bamdad-e Khamar","بامداد خمار"]', 2023, '["IR"]', 'tt28288822', '225571', 2, 14),
                ('t-ks', 'series', 'شربت زغال‌اخته', 'Kizilcik Serbeti', 'kizilcik serbeti', '["Kizilcik-Serbeti"]', 2023, '["TR"]', 'tt27502288', '221978', 5, 139),
                ('t-you', 'series', 'تو تنها عشق منی', 'You Are The One I Love', 'you are the one i love', '["You-Are-The-One-I-Love"]', 2023, '["TR"]', 'tt27957506', '228153', 1, 11);
            INSERT INTO links (id, title_id, season, episode, quality, filename_norm) VALUES
                ('lg1', 't-got', 1, 1, 1080, 'game.of.thrones.s01e01'),
                ('lg2', 't-got', 1, 2, 1080, 'game.of.thrones.s01e02'),
                ('lg3', 't-got', 2, 1, 1080, 'game.of.thrones.s02e01'),
                ('lbm1', 't-bm', 1, 1, 720, 'black.mirror.s01e01'),
                ('lbm2', 't-bm', 2, 1, 720, 'black.mirror.s02e01'),
                ('lbm3', 't-bm', 3, 4, 1080, 'black.mirror.s03e04'),
                ('lbm4', 't-bm', 4, 1, 720, 'black.mirror.s04e01'),
                ('lh1', 't-hash', 1, 1, 720, 'al.hashasheen.s01e01'),
                ('lh2', 't-hash', 1, 2, 720, 'al.hashasheen.s01e02'),
                ('lw1', 't-wed', 2, 1, 480, 'wednesday.s02e01'),
                ('lbk1', 't-bk', 1, 1, 480, 'bamdad.khamar.s01e01'),
                ('lbk2', 't-bk', 2, 14, 480, 'bamdad.khamar.s02e14'),
                ('lks1', 't-ks', 5, 139, 540, 'kizilcik.serbeti.s05e139'),
                ('ly1', 't-you', 1, 11, 480, 'you.are.the.one.i.love.s01e11'),
                ('ldfa1', 't-dark', 2, 5, 1080, 'dark.s02e05'),
                ('ldfa2', 't-dark', 2, 13, 1080, 'dark.s02e13');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        (dir, pool)
    }

    fn proposed_destination(result: &IdentifyMediaResult) -> String {
        let title = result.title.as_ref().expect("identified title for destination");
        let is_series = title.kind == "series";
        let item = crate::models::MediaItem {
            media_type: if is_series {
                crate::models::MediaType::Series
            } else {
                crate::models::MediaType::Movie
            },
            title: if title.title_fa.trim().is_empty() {
                title.title_en.clone()
            } else {
                title.title_fa.clone()
            },
            original_title: Some(title.title_en.clone()).filter(|value| !value.trim().is_empty()),
            year: title.year,
            countries: title.countries.clone(),
            series_id: Some(title.id.clone()),
            season_number: if is_series { result.parsed_season } else { None },
            episode_number: if is_series { result.parsed_episode } else { None },
            media_role: Some(result.media_role.clone()),
            ..Default::default()
        };
        crate::commands::drives::build_relative_path(&item, "{type}/{subtype}/{country}/{title}")
    }

    async fn identify_relative(db_path: &Path, dir: &Path, relative: &str) -> IdentifyMediaResult {
        let file_name = relative.rsplit('/').next().unwrap_or(relative).to_string();
        identify_media_at(
            db_path,
            dir,
            &IdentifyMediaRequest {
                raw_name: Some(file_name),
                path: Some(format!("C:/archive/{relative}")),
                root: Some("C:/archive".to_string()),
                relative_path: Some(relative.to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn numbered_episode_in_season_folders_keeps_two_seasons_apart() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let first = identify_relative(&db_path, &dir, "Dark/Season 01/01.mkv").await;
        assert_eq!(first.state, "matched", "reason: {}", first.reason);
        assert_eq!(first.title.as_ref().unwrap().id, "t-dark");
        assert_eq!(first.parsed_season, Some(1));
        assert_eq!(first.parsed_episode, Some(1));
        assert_eq!(first.season_source.as_deref(), Some("parent_folder:Season 01"));
        assert_eq!(first.media_role, "episode");
        let second = identify_relative(&db_path, &dir, "Dark/Season 02/01.mkv").await;
        assert_eq!(second.state, "matched", "reason: {}", second.reason);
        assert_eq!(second.parsed_season, Some(2));
        assert_eq!(second.parsed_episode, Some(1));
        assert_eq!(second.episode_known, Some(true));
        let third = identify_relative(&db_path, &dir, "Dark/Season 01/02.mkv").await;
        assert_eq!(third.parsed_season, Some(1));
        assert_eq!(third.parsed_episode, Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn explicit_sxxexx_and_similar_series_are_safe() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let explicit = identify_relative(&db_path, &dir, "Dark/S01E01.mkv").await;
        assert_eq!(explicit.state, "matched", "reason: {}", explicit.reason);
        assert_eq!(explicit.parsed_title, "Dark");
        assert_eq!(explicit.title.as_ref().unwrap().id, "t-dark");
        assert_eq!(explicit.parsed_season, Some(1));
        assert_eq!(explicit.parsed_episode, Some(1));
        let similar = identify_relative(&db_path, &dir, "Dark/Season 01/01.mkv").await;
        assert_eq!(similar.title.as_ref().unwrap().id, "t-dark", "Dark must not merge with Dark Matter");
        let ambiguous = identify_relative(&db_path, &dir, "Dark Matter/S01E01.mkv").await;
        assert_eq!(ambiguous.state, "needs_review");
        assert!(ambiguous.title.is_none());
        assert!(ambiguous.candidates.len() >= 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn persian_folder_and_episode_names_are_parsed() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let first = identify_relative(&db_path, &dir, "Dark/فصل اول/قسمت ۰۱.mkv").await;
        assert_eq!(first.state, "matched", "reason: {}", first.reason);
        assert_eq!(first.title.as_ref().unwrap().id, "t-dark");
        assert_eq!(first.parsed_season, Some(1));
        assert_eq!(first.parsed_episode, Some(1));
        let second = identify_relative(&db_path, &dir, "Dark/فصل دوم/قسمت ۰۱.mkv").await;
        assert_eq!(second.state, "matched", "reason: {}", second.reason);
        assert_eq!(second.parsed_season, Some(2));
        assert_eq!(second.parsed_episode, Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ambiguous_number_and_extras_are_not_auto_identified() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let ambiguous = identify_relative(&db_path, &dir, "01.mkv").await;
        assert_eq!(ambiguous.state, "needs_review");
        assert!(ambiguous.title.is_none());
        let extras = identify_relative(&db_path, &dir, "Dark/Extras/Behind the Scenes.mkv").await;
        assert_eq!(extras.state, "needs_review");
        assert_eq!(extras.media_role, "extra");
        assert!(extras.title.is_none());
        let extras_number = identify_relative(&db_path, &dir, "Dark/Extras/01.mkv").await;
        assert_eq!(extras_number.state, "needs_review");
        assert_eq!(extras_number.media_role, "extra");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn season_conflict_requires_review_and_missing_catalog_episode_is_kept() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let conflict = identify_relative(&db_path, &dir, "Dark/Season 02/S01E01.mkv").await;
        assert_eq!(conflict.state, "needs_review");
        assert!(conflict.title.is_none());
        assert!(!conflict.conflicts.is_empty());
        let missing = identify_relative(&db_path, &dir, "Dark/S03E09.mkv").await;
        assert_eq!(missing.state, "matched", "reason: {}", missing.reason);
        assert_eq!(missing.episode_known, Some(false));
        assert!(missing.title.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn batch_identification_preserves_folder_context() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let files = vec![
            OrganizerBatchFile {
                path: "C:/archive/Dark/Season 01/01.mkv".to_string(),
                file_name: "01.mkv".to_string(),
                root: "C:/archive".to_string(),
                relative_path: "Dark/Season 01/01.mkv".to_string(),
            },
            OrganizerBatchFile {
                path: "C:/archive/Dark/Season 02/01.mkv".to_string(),
                file_name: "01.mkv".to_string(),
                root: "C:/archive".to_string(),
                relative_path: "Dark/Season 02/01.mkv".to_string(),
            },
        ];
        let outcome = identify_batch_at(&db_path, &dir, &files).await;
        assert_eq!(outcome.items.len(), 2);
        let first = outcome.items[0].result.as_ref().unwrap();
        let second = outcome.items[1].result.as_ref().unwrap();
        assert_eq!(first.state, "matched");
        assert_eq!(second.state, "matched");
        assert_eq!(first.parsed_season, Some(1));
        assert_eq!(second.parsed_season, Some(2));
        assert_eq!(first.parsed_episode, Some(1));
        assert_eq!(second.parsed_episode, Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn batch_context_survives_root_episode_persian_folder_and_titleseason_folder() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let files = vec![
            OrganizerBatchFile {
                path: "C:/archive/Dark/S01E01.mkv".to_string(),
                file_name: "S01E01.mkv".to_string(),
                root: "C:/archive".to_string(),
                relative_path: "Dark/S01E01.mkv".to_string(),
            },
            OrganizerBatchFile {
                path: "C:/archive/حشاشین/s1/01.mkv".to_string(),
                file_name: "01.mkv".to_string(),
                root: "C:/archive".to_string(),
                relative_path: "حشاشین/s1/01.mkv".to_string(),
            },
            OrganizerBatchFile {
                path: "C:/archive/Dark.S01/01.mkv".to_string(),
                file_name: "01.mkv".to_string(),
                root: "C:/archive".to_string(),
                relative_path: "Dark.S01/01.mkv".to_string(),
            },
            // Older persisted entries may carry path + root without relativePath.
            OrganizerBatchFile {
                path: "C:/archive/Dark/S01E01.mkv".to_string(),
                file_name: "S01E01.mkv".to_string(),
                root: "C:/archive".to_string(),
                relative_path: String::new(),
            },
        ];
        let outcome = identify_batch_at(&db_path, &dir, &files).await;
        assert_eq!(outcome.items.len(), 4);
        let expected = [
            ("t-dark", 1_i64, 1_i64),
            ("t-hash", 1, 1),
            ("t-dark", 1, 1),
            ("t-dark", 1, 1),
        ];
        for (item, (title_id, season, episode)) in outcome.items.iter().zip(expected) {
            let result = item
                .result
                .as_ref()
                .unwrap_or_else(|| panic!("missing result for {}: {:?}", item.path, item.error));
            assert_eq!(result.state, "matched", "{} -> {}", item.path, result.reason);
            assert_eq!(result.title.as_ref().unwrap().id, title_id, "{}", item.path);
            assert_eq!(result.parsed_season, Some(season), "{}", item.path);
            assert_eq!(result.parsed_episode, Some(episode), "{}", item.path);
            assert_eq!(result.media_role, "episode", "{}", item.path);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn real_archive_fixtures_identify_and_plan_destinations() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let cases: [(&str, &str, i64, i64, &str, &str); 17] = [
            ("Game of Thrones/s1/01.mkv", "t-got", 1, 1, "parent_folder", "Game of Thrones (2011)/Season 01"),
            ("Game of Thrones/s2/01.mkv", "t-got", 2, 1, "parent_folder", "Game of Thrones (2011)/Season 02"),
            ("Black Mirror/s1/01.mkv", "t-bm", 1, 1, "parent_folder", "Black Mirror (2011)/Season 01"),
            ("Black Mirror/s2/01.mkv", "t-bm", 2, 1, "parent_folder", "Black Mirror (2011)/Season 02"),
            ("Black Mirror/s3/04.mkv", "t-bm", 3, 4, "parent_folder", "Black Mirror (2011)/Season 03"),
            ("Black Mirror/s4/01.mkv", "t-bm", 4, 1, "parent_folder", "Black Mirror (2011)/Season 04"),
            ("Al.Hashasheen.S01E02.720p.WEBRip.Farsi.Sub.Film2Media.mkv", "t-hash", 1, 2, "filename", "Al Hashasheen (2024)/Season 01"),
            ("Kizilcik-Serbeti.S05E139.HardSub.540p.WEB-DL.Farsi.Dubbed.Film2Media.mkv", "t-ks", 5, 139, "filename", "Kizilcik Serbeti (2023)/Season 05"),
            ("You-Are-The-One-I-Love-S01E11-DUB_480.mp4", "t-you", 1, 11, "filename", "You Are The One I Love (2023)/Season 01"),
            ("حشاشین/Al.Hashasheen.S01E01.720p.WEBRip.Farsi.Sub.Film2Media.mkv", "t-hash", 1, 1, "filename", "Al Hashasheen (2024)/Season 01"),
            ("ونزدی/s2/Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv", "t-wed", 2, 1, "filename", "Wednesday (2022)/Season 02"),
            ("بامداد خمار/s1/01.mp4", "t-bk", 1, 1, "parent_folder", "Bamdad Khamar (2023)/Season 01"),
            ("بامداد خمار/s2/14.mp4", "t-bk", 2, 14, "parent_folder", "Bamdad Khamar (2023)/Season 02"),
            ("GOT/s1/01.mkv", "t-got", 1, 1, "parent_folder", "Game of Thrones (2011)/Season 01"),
            ("Dark/فصل دوم/قسمت ۰۵.mkv", "t-dark", 2, 5, "parent_folder", "Dark (2017)/Season 02"),
            ("Dark/فصل ۲/قسمت ۱۳.mp4", "t-dark", 2, 13, "parent_folder", "Dark (2017)/Season 02"),
            ("Dark/فصل اول/قسمت اول.mkv", "t-dark", 1, 1, "parent_folder", "Dark (2017)/Season 01"),
        ];
        for (relative, title_id, season, episode, source, destination) in cases {
            let result = identify_relative(&db_path, &dir, relative).await;
            assert_eq!(result.state, "matched", "{relative} -> {}", result.reason);
            let title = result.title.as_ref().unwrap_or_else(|| panic!("title for {relative}"));
            assert_eq!(title.id, title_id, "title for {relative}");
            assert_eq!(title.kind, "series", "kind for {relative}");
            assert_eq!(result.parsed_season, Some(season), "season for {relative}");
            assert_eq!(result.parsed_episode, Some(episode), "episode for {relative}");
            assert_eq!(result.episode_known, Some(true), "episode_known for {relative}");
            assert_eq!(result.media_role, "episode", "role for {relative}");
            assert!(result.confidence >= 0.90, "confidence for {relative}: {}", result.confidence);
            assert!(result.warnings.is_empty(), "warnings for {relative}: {:?}", result.warnings);
            assert!(
                result.title_source.as_deref().unwrap_or("").contains(source),
                "title source for {relative}: {:?}",
                result.title_source
            );
            let planned = proposed_destination(&result);
            assert!(
                planned.ends_with(destination),
                "destination for {relative}: {planned}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn movie_with_bolum_and_numbers_stays_movie() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let result = identify_relative(
            &db_path,
            &dir,
            "Verity.2026.Bolum.2.1080p.WEB-DL.Film2Media.mkv",
        )
        .await;
        assert_eq!(result.state, "matched", "reason: {}", result.reason);
        assert_eq!(result.title.as_ref().unwrap().id, "t-verity");
        assert_eq!(result.title.as_ref().unwrap().kind, "movie");
        assert_eq!(result.media_role, "movie");
        assert_eq!(result.parsed_season, None);
        assert_eq!(result.parsed_episode, None);
        assert!(result.conflicts.is_empty());
        let planned = proposed_destination(&result);
        assert!(planned.contains("Verity (2026)"));
        assert!(!planned.contains("Season "), "movie must not get a season folder: {planned}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ambiguous_number_without_season_context_stays_review() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        for relative in ["01.mkv", "Unsorted/01.mkv"] {
            let result = identify_relative(&db_path, &dir, relative).await;
            assert_eq!(result.state, "needs_review", "{relative} -> {}", result.reason);
            assert!(result.title.is_none(), "{relative}");
            assert_eq!(result.media_role, "unknown", "{relative}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn conflicting_and_agreeing_seasons_are_handled_explicitly() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let conflict = identify_relative(
            &db_path,
            &dir,
            "ونزدی/s1/Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv",
        )
        .await;
        assert_eq!(conflict.state, "needs_review");
        assert!(conflict.title.is_none());
        assert!(!conflict.conflicts.is_empty());
        let agree = identify_relative(
            &db_path,
            &dir,
            "ونزدی/s2/Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv",
        )
        .await;
        assert_eq!(agree.state, "matched", "reason: {}", agree.reason);
        assert!(agree.conflicts.is_empty());
        assert!(agree.season_agreement);
        assert!(agree.explanation.contains("یکسان"), "{}", agree.explanation);
        assert_eq!(agree.parsed_season, Some(2));
        assert_eq!(agree.parsed_episode, Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn mixed_persian_and_english_title_variants_share_one_catalog_id() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let persian_folder = identify_relative(
            &db_path,
            &dir,
            "حشاشین/Al.Hashasheen.S01E01.720p.WEBRip.Farsi.Sub.Film2Media.mkv",
        )
        .await;
        let persian_numeric = identify_relative(&db_path, &dir, "حشاشین/s1/01.mkv").await;
        let english_numeric = identify_relative(&db_path, &dir, "Al Hashasheen/s1/01.mkv").await;
        for result in [&persian_folder, &persian_numeric, &english_numeric] {
            assert_eq!(result.state, "matched", "reason: {}", result.reason);
            assert_eq!(result.title.as_ref().unwrap().id, "t-hash");
            assert_eq!(result.parsed_season, Some(1));
            assert_eq!(result.parsed_episode, Some(1));
            assert!(proposed_destination(result).ends_with("Al Hashasheen (2024)/Season 01"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn release_tags_are_separated_for_real_filenames() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let al = identify_relative(
            &db_path,
            &dir,
            "Al.Hashasheen.S01E02.720p.WEBRip.Farsi.Sub.Film2Media.mkv",
        )
        .await;
        assert_eq!(al.release.quality, Some(720));
        assert_eq!(al.release.source.as_deref(), Some("WEBRip"));
        assert_eq!(al.release.audio, None);
        assert_eq!(al.release.subtitle.as_deref(), Some("sub"));
        assert_eq!(al.release.language.as_deref(), Some("farsi"));
        assert_eq!(al.release.release_group.as_deref(), Some("Film2Media"));
        assert_eq!(al.release.container.as_deref(), Some("MKV"));
        assert_eq!(al.release.edition, None);

        let kizilcik = identify_relative(
            &db_path,
            &dir,
            "Kizilcik-Serbeti.S05E139.HardSub.540p.WEB-DL.Farsi.Dubbed.Film2Media.mkv",
        )
        .await;
        assert_eq!(kizilcik.release.quality, Some(540));
        assert_eq!(kizilcik.release.source.as_deref(), Some("WEB-DL"));
        assert_eq!(kizilcik.release.audio.as_deref(), Some("dubbed"));
        assert_eq!(kizilcik.release.subtitle.as_deref(), Some("hardsub"));
        assert_eq!(kizilcik.release.language.as_deref(), Some("farsi"));
        assert_eq!(kizilcik.release.release_group.as_deref(), Some("Film2Media"));

        let wednesday = identify_relative(
            &db_path,
            &dir,
            "Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv",
        )
        .await;
        assert_eq!(wednesday.release.quality, Some(480));
        assert_eq!(wednesday.release.audio.as_deref(), Some("dubbed"));
        assert_eq!(wednesday.release.edition.as_deref(), Some("2Dooble"));

        let you = identify_relative(
            &db_path,
            &dir,
            "You-Are-The-One-I-Love-S01E11-DUB_480.mp4",
        )
        .await;
        assert_eq!(you.release.quality, Some(480));
        assert_eq!(you.release.audio.as_deref(), Some("dubbed"));
        assert_eq!(you.release.language, None);
        assert_eq!(you.release.container.as_deref(), Some("MP4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn sidecar_folder_metadata_is_used_and_trailer_is_not_an_episode() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let archive = dir.join("archive");
        let series_dir = archive.join("GT-Series");
        for relative in ["s1/01.mkv", "s2/01.mkv"] {
            let path = series_dir.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"x").unwrap();
        }
        std::fs::write(
            series_dir.join("metadata.json"),
            r#"{"title":"Game of Thrones","originalTitle":"Game of Thrones","year":2011,"imdbId":"tt0944947","tmdbId":1399,"mediaType":"series"}"#,
        )
        .unwrap();
        std::fs::write(
            series_dir.join("tvshow.nfo"),
            r#"<?xml version="1.0"?><tvshow><title>بازی تاج‌وتخت</title><originaltitle>Game of Thrones</originaltitle><year>2011</year><uniqueid type="imdb" default="true">tt0944947</uniqueid><uniqueid type="tmdb">1399</uniqueid></tvshow>"#,
        )
        .unwrap();
        std::fs::write(series_dir.join("poster.jpg"), b"jpg").unwrap();
        std::fs::write(series_dir.join("poster.webp"), b"webp").unwrap();
        std::fs::write(series_dir.join("trailer.mp4"), b"trailer").unwrap();
        std::fs::write(series_dir.join("MM_PLAY_TIME.ini"), b"time=0").unwrap();
        let before_meta = std::fs::read(series_dir.join("metadata.json")).unwrap();
        let before_nfo = std::fs::read(series_dir.join("tvshow.nfo")).unwrap();

        let roots = vec![archive.to_string_lossy().to_string()];
        let scan = scan_sources_blocking(&roots, &[]);
        let relatives: Vec<String> = scan.files.iter().map(|file| file.relative_path.clone()).collect();
        assert_eq!(relatives.len(), 2, "scan files: {relatives:?}");
        assert!(relatives.iter().any(|path| path == "GT-Series/s1/01.mkv"));
        assert!(relatives.iter().any(|path| path == "GT-Series/s2/01.mkv"));
        assert!(!relatives.iter().any(|path| path.contains("trailer")));
        assert!(!relatives.iter().any(|path| path.contains("poster")));
        assert!(!relatives.iter().any(|path| path.contains("metadata.json")));

        let file = series_dir.join("s1").join("01.mkv");
        let request = IdentifyMediaRequest {
            raw_name: Some("01.mkv".to_string()),
            path: Some(file.to_string_lossy().to_string()),
            root: Some(archive.to_string_lossy().to_string()),
            relative_path: Some("GT-Series/s1/01.mkv".to_string()),
            ..Default::default()
        };
        let result = identify_media_at(&db_path, &dir, &request).await.unwrap();
        assert_eq!(result.state, "matched", "reason: {}", result.reason);
        assert_eq!(result.title.as_ref().unwrap().id, "t-got");
        assert_eq!(result.parsed_season, Some(1));
        assert_eq!(result.parsed_episode, Some(1));
        assert_eq!(result.episode_known, Some(true));
        assert_eq!(result.media_role, "episode");
        assert_eq!(result.sidecar.title.as_deref(), Some("Game of Thrones"));
        assert_eq!(result.sidecar.original_title.as_deref(), Some("Game of Thrones"));
        assert_eq!(result.sidecar.year, Some(2011));
        assert_eq!(result.sidecar.imdb_id.as_deref(), Some("tt0944947"));
        assert_eq!(result.sidecar.tmdb_id.as_deref(), Some("1399"));
        assert_eq!(result.sidecar.media_type.as_deref(), Some("series"));
        assert!(result.sidecar.sources.iter().any(|source| source == "metadata.json"));
        assert!(result.sidecar.sources.iter().any(|source| source == "tvshow.nfo"));
        for expected in ["metadata.json", "tvshow.nfo", "poster.jpg", "poster.webp", "trailer.mp4", "MM_PLAY_TIME.ini"] {
            assert!(
                result.sidecar.found_files.iter().any(|name| name == expected),
                "missing sidecar {expected}: {:?}",
                result.sidecar.found_files
            );
        }
        assert!(
            result.title_source.as_deref().unwrap_or("").contains("metadata.json"),
            "title source: {:?}",
            result.title_source
        );
        assert!(result.explanation.contains("متادیتای جانبی"), "{}", result.explanation);
        assert!(proposed_destination(&result).ends_with("Game of Thrones (2011)/Season 01"));
        assert_eq!(std::fs::read(series_dir.join("metadata.json")).unwrap(), before_meta);
        assert_eq!(std::fs::read(series_dir.join("tvshow.nfo")).unwrap(), before_nfo);

        let trailer_request = IdentifyMediaRequest {
            raw_name: Some("trailer.mp4".to_string()),
            path: Some(series_dir.join("trailer.mp4").to_string_lossy().to_string()),
            root: Some(archive.to_string_lossy().to_string()),
            relative_path: Some("GT-Series/trailer.mp4".to_string()),
            ..Default::default()
        };
        let trailer = identify_media_at(&db_path, &dir, &trailer_request).await.unwrap();
        assert_eq!(trailer.state, "needs_review");
        assert_eq!(trailer.media_role, "extra");
        assert!(trailer.title.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn request_for(relative: &str) -> IdentifyMediaRequest {
        let file_name = relative.rsplit('/').next().unwrap_or(relative).to_string();
        IdentifyMediaRequest {
            raw_name: Some(file_name),
            path: Some(format!("C:/archive/{relative}")),
            root: Some("C:/archive".to_string()),
            relative_path: Some(relative.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn file_leaf_and_dotted_folder_context_are_correct() {
        use super::series;
        assert!(!series::is_file_leaf("Dark.S01", "01.mkv"));
        assert!(!series::is_file_leaf("Dark.2024", "episode.mkv"));
        assert!(!series::is_file_leaf("Movie.2024", ""));
        assert!(!series::is_file_leaf("My.Series.Release", "episode.mkv"));
        assert!(series::is_file_leaf("01.mkv", "01.mkv"));
        assert!(series::is_file_leaf("Breaking.Bad.S01E01.mkv", "Breaking.Bad.S01E01.mkv"));
        assert!(series::is_file_leaf("01", "01.mkv"));

        let dark_s01 = build_folder_context(&request_for("Dark.S01/01.mkv"), "01.mkv");
        assert_eq!(dark_s01.title.as_deref(), Some("Dark"));
        assert_eq!(dark_s01.season, Some(1));
        let dark_s02 = build_folder_context(&request_for("Dark.S02/01.mkv"), "01.mkv");
        assert_eq!(dark_s02.title.as_deref(), Some("Dark"));
        assert_eq!(dark_s02.season, Some(2));
        let year_folder = build_folder_context(&request_for("Dark.2024/episode.mkv"), "episode.mkv");
        assert_eq!(year_folder.title.as_deref(), Some("Dark"));
        assert_eq!(year_folder.season, None);
        let movie_folder = build_folder_context(&request_for("Movie.2024/film.mkv"), "film.mkv");
        assert_eq!(movie_folder.title.as_deref(), Some("Movie"));
        assert_eq!(movie_folder.season, None);
        let release_folder =
            build_folder_context(&request_for("My.Series.Release/episode.mkv"), "episode.mkv");
        assert_eq!(release_folder.title.as_deref(), Some("My Series Release"));
        assert_eq!(release_folder.season, None);
        let flat = build_folder_context(
            &request_for("Breaking.Bad.S01E01.mkv"),
            "Breaking.Bad.S01E01.mkv",
        );
        assert_eq!(flat.title, None);
        assert_eq!(flat.season, None);
        let season_folder =
            build_folder_context(&request_for("Series.Name/Season 01/01.mkv"), "01.mkv");
        assert_eq!(season_folder.title.as_deref(), Some("Series Name"));
        assert_eq!(season_folder.season, Some(1));
        // A numeric-only folder such as `01` is never a title candidate.
        let numeric_only = build_folder_context(&request_for("Dark/Season 01/01"), "01.mkv");
        assert_eq!(numeric_only.title.as_deref(), Some("Dark"));
        assert_eq!(numeric_only.season, Some(1));
        // Folder-only relative path (dotted folder leaf) keeps its title.
        let folder_leaf = IdentifyMediaRequest {
            raw_name: Some("episode.mkv".to_string()),
            path: Some("C:/archive/Dark.2024/episode.mkv".to_string()),
            root: Some("C:/archive".to_string()),
            relative_path: Some("Dark.2024".to_string()),
            ..Default::default()
        };
        let folder_ctx = build_folder_context(&folder_leaf, "episode.mkv");
        assert_eq!(folder_ctx.title.as_deref(), Some("Dark"));
        assert_eq!(folder_ctx.season, None);
        // Absolute path without relative path, with root prefix.
        let absolute = IdentifyMediaRequest {
            raw_name: Some("01.mkv".to_string()),
            path: Some("C:/archive/Dark.S01/01.mkv".to_string()),
            root: Some("C:/archive".to_string()),
            relative_path: None,
            ..Default::default()
        };
        let abs_ctx = build_folder_context(&absolute, "01.mkv");
        assert_eq!(abs_ctx.title.as_deref(), Some("Dark"));
        assert_eq!(abs_ctx.season, Some(1));
    }

    #[tokio::test]
    async fn dotted_year_folder_does_not_invent_season_or_lose_title() {
        let (dir, pool) = archive_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let folder_ctx = build_folder_context(&request_for("Dark.2024/01.mkv"), "01.mkv");
        assert_eq!(folder_ctx.title.as_deref(), Some("Dark"));
        assert_eq!(folder_ctx.season, None, "year folder must not become a season");
        let result = identify_relative(&db_path, &dir, "Dark.2024/01.mkv").await;
        assert_eq!(result.state, "needs_review", "reason: {}", result.reason);
        assert_eq!(result.parsed_season, None, "year folder must not become a season");
        assert_eq!(result.parsed_episode, None, "bare episode number needs a season folder");
        assert!(result.title.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn series_db_item(
        id: &str,
        file_name: &str,
        season: i64,
        episode: i64,
        seasons: Vec<crate::models::SeasonInfo>,
    ) -> crate::models::MediaItem {
        use crate::models::{MediaFileMeta, MediaItem, MediaType};
        let source = format!("J:/Archive/Dark/Season {season:02}/{file_name}");
        MediaItem {
            id: id.to_string(),
            media_type: MediaType::Series,
            title: "تاریک".to_string(),
            original_title: Some("Dark".to_string()),
            year: Some(2017),
            countries: vec!["Germany".to_string()],
            source_path: Some(source.clone()),
            media_files: Some(MediaFileMeta {
                primary_file_name: Some(file_name.to_string()),
                total_size_bytes: Some(1000),
                format: Some("mkv".to_string()),
                source_path_hint: Some(source),
                ..Default::default()
            }),
            organization_status: Some("ready".to_string()),
            series_id: Some("t-dark".to_string()),
            season_number: Some(season),
            episode_number: Some(episode),
            media_role: Some("episode".to_string()),
            seasons,
            created_at: 1,
            ..Default::default()
        }
    }

    fn season_row(number: u32, file_name: &str) -> crate::models::SeasonInfo {
        crate::models::SeasonInfo {
            season_number: number,
            episode_count: 1,
            folder_name: Some(format!("Season {number:02}")),
            episode_files: Some(vec![file_name.to_string()]),
            folder_path: None,
        }
    }

    #[tokio::test]
    async fn series_episodes_keep_identity_and_seasons_survive_reupsert() {
        let dir = std::env::temp_dir()
            .join(format!("exo-organizer-series-db-{}", uuid::Uuid::new_v4()));
        let pool = crate::db::init(&dir).await.unwrap();
        let mut ids = Vec::new();
        for (season, episode, file_name) in [
            (1_i64, 1_i64, "01.mkv"),
            (1, 2, "02.mkv"),
            (1, 3, "03.mkv"),
            (2, 1, "01.mkv"),
            (2, 2, "02.mkv"),
        ] {
            let id = format!("org-test-s{season}e{episode}");
            let item = series_db_item(
                &id,
                file_name,
                season,
                episode,
                vec![season_row(season as u32, file_name)],
            );
            let stored = crate::commands::media::upsert_item(&pool, &item).await.unwrap();
            assert_eq!(stored, id, "each episode keeps its own id");
            ids.push(id);
        }
        let library = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert_eq!(library.len(), 5, "five episodes, not one collapsed series row");
        for item in library.iter() {
            assert_eq!(item.series_id.as_deref(), Some("t-dark"));
            assert_eq!(item.media_role.as_deref(), Some("episode"));
            assert_eq!(item.seasons.len(), 1);
            assert_eq!(
                item.seasons[0].episode_files.as_deref().map(|files| files.len()),
                Some(1)
            );
        }

        // Re-upsert episode 1 with an incomplete payload (no seasons): stored
        // season row and its episode files must survive.
        let mut ep1 = crate::commands::media::load_item(&pool, &ids[0]).await.unwrap();
        ep1.seasons = Vec::new();
        crate::commands::media::upsert_item(&pool, &ep1).await.unwrap();
        let reloaded = crate::commands::media::load_item(&pool, &ids[0]).await.unwrap();
        assert_eq!(reloaded.seasons.len(), 1);
        assert_eq!(reloaded.seasons[0].season_number, 1);
        assert_eq!(
            reloaded.seasons[0].episode_files,
            Some(vec!["01.mkv".to_string()])
        );
        assert_eq!(reloaded.seasons[0].episode_count, 1);

        // Same id with another file for the same season: file list merges and
        // the episode count never shrinks.
        let mut merged = reloaded.clone();
        merged.seasons = vec![season_row(1, "01-1080p.mkv")];
        crate::commands::media::upsert_item(&pool, &merged).await.unwrap();
        let reloaded = crate::commands::media::load_item(&pool, &ids[0]).await.unwrap();
        assert_eq!(
            reloaded.seasons[0].episode_files,
            Some(vec!["01.mkv".to_string(), "01-1080p.mkv".to_string()])
        );
        assert_eq!(reloaded.seasons[0].episode_count, 2);

        // Repeating the same save is idempotent; other episodes are untouched.
        crate::commands::media::upsert_item(&pool, &reloaded).await.unwrap();
        let again = crate::commands::media::load_item(&pool, &ids[0]).await.unwrap();
        assert_eq!(again.seasons.len(), reloaded.seasons.len());
        assert_eq!(again.seasons[0].season_number, reloaded.seasons[0].season_number);
        assert_eq!(again.seasons[0].episode_count, reloaded.seasons[0].episode_count);
        assert_eq!(again.seasons[0].episode_files, reloaded.seasons[0].episode_files);
        assert_eq!(again.seasons[0].folder_name, reloaded.seasons[0].folder_name);
        assert_eq!(again.seasons[0].folder_path, reloaded.seasons[0].folder_path);
        let ep2 = crate::commands::media::load_item(&pool, &ids[1]).await.unwrap();
        assert_eq!(ep2.season_number, Some(1));
        assert_eq!(ep2.episode_number, Some(2));
        assert_eq!(
            ep2.seasons[0].episode_files,
            Some(vec!["02.mkv".to_string()])
        );
        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn different_source_files_with_same_title_year_are_not_merged() {
        use crate::models::{MediaFileMeta, MediaItem, MediaType};
        let dir = std::env::temp_dir()
            .join(format!("exo-organizer-identity-db-{}", uuid::Uuid::new_v4()));
        let pool = crate::db::init(&dir).await.unwrap();
        let mut first = MediaItem {
            id: "org-movie-a".to_string(),
            media_type: MediaType::Movie,
            title: "Verity".to_string(),
            original_title: Some("Verity".to_string()),
            year: Some(2026),
            source_path: Some("J:/Inbox/A/Verity.2026.1080p.mkv".to_string()),
            media_files: Some(MediaFileMeta {
                primary_file_name: Some("Verity.2026.1080p.mkv".to_string()),
                total_size_bytes: Some(1000),
                ..Default::default()
            }),
            created_at: 1,
            ..Default::default()
        };
        let stored_first = crate::commands::media::upsert_item(&pool, &first).await.unwrap();
        assert_eq!(stored_first, "org-movie-a");
        let mut second = first.clone();
        second.id = "org-movie-b".to_string();
        second.source_path = Some("J:/Inbox/B/Verity.2026.720p.mkv".to_string());
        if let Some(meta) = second.media_files.as_mut() {
            meta.primary_file_name = Some("Verity.2026.720p.mkv".to_string());
            meta.source_path_hint = Some("J:/Inbox/B/Verity.2026.720p.mkv".to_string());
        }
        let stored_second = crate::commands::media::upsert_item(&pool, &second).await.unwrap();
        assert_eq!(stored_second, "org-movie-b");
        let library = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert_eq!(library.len(), 2, "two different files must stay two records");
        first.id = "org-movie-a".to_string();
        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn stage_c_media_item(
        id: &str,
        media_type: crate::models::MediaType,
        title: &str,
    ) -> crate::models::MediaItem {
        use crate::models::MediaItem;
        MediaItem {
            id: id.to_string(),
            media_type,
            title: title.to_string(),
            original_title: Some(title.to_string()),
            year: Some(2026),
            created_at: 1,
            ..Default::default()
        }
    }

    async fn stage_c_pool() -> (std::path::PathBuf, sqlx::SqlitePool) {
        let dir = std::env::temp_dir()
            .join(format!("exo-stage-c-identity-{}", uuid::Uuid::new_v4()));
        let pool = crate::db::init(&dir).await.unwrap();
        (dir, pool)
    }

    #[tokio::test]
    async fn stage_c_incomplete_upsert_preserves_series_identity() {
        use crate::models::MediaType;
        let (dir, pool) = stage_c_pool().await;
        let mut item = series_db_item(
            "org-stage-c-ep1",
            "01.mkv",
            1,
            4,
            vec![season_row(1, "01.mkv")],
        );
        item.episode_title = Some("قسمت چهارم".to_string());
        let stored = crate::commands::media::upsert_item(&pool, &item)
            .await
            .unwrap();
        assert_eq!(stored, "org-stage-c-ep1");

        // Partial payload without series identity or media role: stored
        // episode/series identity and season files must survive.
        let mut partial = stage_c_media_item("org-stage-c-ep1", MediaType::Series, "تاریک");
        partial.seasons = Vec::new();
        crate::commands::media::upsert_item(&pool, &partial)
            .await
            .unwrap();
        let reloaded = crate::commands::media::load_item(&pool, "org-stage-c-ep1")
            .await
            .unwrap();
        assert_eq!(reloaded.series_id.as_deref(), Some("t-dark"));
        assert_eq!(reloaded.season_number, Some(1));
        assert_eq!(reloaded.episode_number, Some(4));
        assert_eq!(reloaded.media_role.as_deref(), Some("episode"));
        assert_eq!(reloaded.episode_title.as_deref(), Some("قسمت چهارم"));
        assert_eq!(reloaded.seasons.len(), 1);
        assert_eq!(
            reloaded.seasons[0].episode_files,
            Some(vec!["01.mkv".to_string()])
        );

        // A payload with an explicit role is applied as-is, so manual edits
        // still work and are not frozen by the preserved value.
        let mut edited = reloaded.clone();
        edited.media_role = Some("episode".to_string());
        edited.episode_number = Some(9);
        crate::commands::media::upsert_item(&pool, &edited)
            .await
            .unwrap();
        let after_edit = crate::commands::media::load_item(&pool, "org-stage-c-ep1")
            .await
            .unwrap();
        assert_eq!(after_edit.episode_number, Some(9));
        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn stage_c_same_title_files_and_unknown_episodes_stay_separate() {
        use crate::models::{MediaFileMeta, MediaType};
        let (dir, pool) = stage_c_pool().await;

        let mut first_movie = stage_c_media_item("org-stage-c-movie-a", MediaType::Movie, "Verity");
        first_movie.media_files = Some(MediaFileMeta {
            primary_file_name: Some("Verity.1080p.mkv".to_string()),
            total_size_bytes: Some(1000),
            ..Default::default()
        });
        let mut second_movie = stage_c_media_item("org-stage-c-movie-b", MediaType::Movie, "Verity");
        second_movie.media_files = Some(MediaFileMeta {
            primary_file_name: Some("Verity.720p.mkv".to_string()),
            total_size_bytes: Some(1000),
            ..Default::default()
        });
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &first_movie)
                .await
                .unwrap(),
            "org-stage-c-movie-a"
        );
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &second_movie)
                .await
                .unwrap(),
            "org-stage-c-movie-b",
            "different file names must not merge by title/year"
        );

        let mut first_unknown = stage_c_media_item("org-stage-c-unk-a", MediaType::Series, "تاریک");
        first_unknown.series_id = Some("t-dark".to_string());
        first_unknown.season_number = Some(1);
        first_unknown.episode_number = None;
        first_unknown.media_role = Some("episode".to_string());
        first_unknown.target_folder_path = Some("D:/Archive/Dark/Season 01".to_string());
        let mut second_unknown = first_unknown.clone();
        second_unknown.id = "org-stage-c-unk-b".to_string();
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &first_unknown)
                .await
                .unwrap(),
            "org-stage-c-unk-a"
        );
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &second_unknown)
                .await
                .unwrap(),
            "org-stage-c-unk-b",
            "unnumbered files in one season folder stay separate records"
        );

        let library = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert_eq!(library.len(), 4);
        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn stage_c_two_versions_keep_file_identity_and_distinct_episodes_never_merge() {
        use crate::models::{MediaFileMeta, MediaType};
        let (dir, pool) = stage_c_pool().await;
        let source_a = "J:/Archive/Dark/Season 01/Dark.S01E01.1080p.mkv".to_string();
        let mut version_a = series_db_item(
            "org-stage-c-ver-a",
            "Dark.S01E01.1080p.mkv",
            1,
            1,
            vec![season_row(1, "Dark.S01E01.1080p.mkv")],
        );
        version_a.source_path = Some(source_a.clone());
        if let Some(meta) = version_a.media_files.as_mut() {
            meta.primary_file_name = Some("Dark.S01E01.1080p.mkv".to_string());
            meta.source_path_hint = Some(source_a);
        }
        let source_b = "J:/Archive/Dark/Season 01/Dark.S01E01.720p.mkv".to_string();
        let mut version_b = version_a.clone();
        version_b.id = "org-stage-c-ver-b".to_string();
        version_b.source_path = Some(source_b.clone());
        if let Some(meta) = version_b.media_files.as_mut() {
            meta.primary_file_name = Some("Dark.S01E01.720p.mkv".to_string());
            meta.source_path_hint = Some(source_b);
        }
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &version_a)
                .await
                .unwrap(),
            "org-stage-c-ver-a"
        );
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &version_b)
                .await
                .unwrap(),
            "org-stage-c-ver-b"
        );

        let source_ep2 = "J:/Archive/Dark/Season 01/Dark.S01E02.1080p.mkv".to_string();
        let mut other_episode = series_db_item(
            "org-stage-c-ep2",
            "Dark.S01E02.1080p.mkv",
            1,
            2,
            vec![season_row(1, "Dark.S01E02.1080p.mkv")],
        );
        other_episode.source_path = Some(source_ep2.clone());
        if let Some(meta) = other_episode.media_files.as_mut() {
            meta.primary_file_name = Some("Dark.S01E02.1080p.mkv".to_string());
            meta.source_path_hint = Some(source_ep2);
        }
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &other_episode)
                .await
                .unwrap(),
            "org-stage-c-ep2"
        );

        // Two different catalog series with the same title/year are separate.
        let source_other = "J:/Archive/Dark Remake/Season 01/Dark.S01E01.mkv".to_string();
        let mut other_series = stage_c_media_item("org-stage-c-other-series", MediaType::Series, "تاریک");
        other_series.series_id = Some("t-dark-remake".to_string());
        other_series.media_role = Some("episode".to_string());
        other_series.source_path = Some(source_other.clone());
        other_series.media_files = Some(MediaFileMeta {
            primary_file_name: Some("Dark.S01E01.mkv".to_string()),
            source_path_hint: Some(source_other),
            ..Default::default()
        });
        assert_eq!(
            crate::commands::media::upsert_item(&pool, &other_series)
                .await
                .unwrap(),
            "org-stage-c-other-series"
        );

        let library = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert_eq!(library.len(), 4, "two versions, one other episode, one other series");
        let a = library
            .iter()
            .find(|item| item.id == "org-stage-c-ver-a")
            .unwrap();
        let b = library
            .iter()
            .find(|item| item.id == "org-stage-c-ver-b")
            .unwrap();
        assert_eq!(a.series_id.as_deref(), Some("t-dark"));
        assert_eq!(b.series_id.as_deref(), Some("t-dark"));
        assert_eq!(a.season_number, Some(1));
        assert_eq!(b.season_number, Some(1));
        assert_eq!(a.episode_number, Some(1));
        assert_eq!(b.episode_number, Some(1));
        assert_ne!(a.source_path, b.source_path);
        pool.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destination_plan_keeps_series_together_and_avoids_fake_season() {
        use crate::models::{MediaItem, MediaType};
        let template = "{type}/{subtype}/{country}/{title}";
        let make = |media_type: MediaType,
                    title: &str,
                    original: Option<&str>,
                    year: Option<i64>,
                    countries: &[&str],
                    season: Option<i64>| MediaItem {
            media_type,
            title: title.to_string(),
            original_title: original.map(str::to_string),
            year,
            countries: countries.iter().map(|value| value.to_string()).collect(),
            season_number: season,
            media_role: Some("episode".to_string()),
            ..Default::default()
        };
        let season_one = make(MediaType::Series, "تاریک", Some("Dark"), Some(2017), &["Germany"], Some(1));
        let season_two = make(MediaType::Series, "تاریک", Some("Dark"), Some(2017), &["Germany"], Some(2));
        assert_eq!(
            crate::commands::drives::build_relative_path(&season_one, template),
            "سریال/Germany/Dark (2017)/Season 01"
        );
        assert_eq!(
            crate::commands::drives::build_relative_path(&season_two, template),
            "سریال/Germany/Dark (2017)/Season 02"
        );
        let specials = make(MediaType::Series, "تاریک", Some("Dark"), Some(2017), &["Germany"], Some(0));
        assert_eq!(
            crate::commands::drives::build_relative_path(&specials, template),
            "سریال/Germany/Dark (2017)/Season 00"
        );
        let negative_season = make(MediaType::Series, "تاریک", Some("Dark"), Some(2017), &["Germany"], Some(-1));
        assert_eq!(
            crate::commands::drives::build_relative_path(&negative_season, template),
            "سریال/Germany/Dark (2017)"
        );
        let unknown_season = make(MediaType::Series, "تاریک", Some("Dark"), Some(2017), &["Germany"], None);
        let unknown_path = crate::commands::drives::build_relative_path(&unknown_season, template);
        assert_eq!(unknown_path, "سریال/Germany/Dark (2017)");
        assert!(!unknown_path.contains("Season"));
        let turkish = make(MediaType::Series, "شربت زغال‌اخته", Some("Kizilcik Serbeti"), Some(2023), &["Turkey"], Some(5));
        assert_eq!(
            crate::commands::drives::build_relative_path(&turkish, template),
            "سریال/Turkey/Kizilcik Serbeti (2023)/Season 05"
        );
        let movie = make(MediaType::Movie, "Verity", Some("Verity"), Some(2026), &["United States"], None);
        assert_eq!(
            crate::commands::drives::build_relative_path(&movie, template),
            "فیلم سینمایی/United States/Verity (2026)"
        );
        let no_year = make(MediaType::Movie, "Verity", Some("Verity"), None, &[], None);
        assert_eq!(
            crate::commands::drives::build_relative_path(&no_year, template),
            "فیلم سینمایی/سایر کشورها/Verity"
        );
        let unsafe_title = make(MediaType::Movie, "Part/Two: Test...", None, None, &[], None);
        assert_eq!(
            crate::commands::drives::build_relative_path(&unsafe_title, template),
            "فیلم سینمایی/سایر کشورها/Part Two Test"
        );
    }

    #[test]
    fn b1_b2_folder_context_handles_season_variants_and_technical_folders() {
        for (relative, expected_season) in [
            ("Series Name/S1/01.mkv", 1),
            ("Series Name/S01/01.mkv", 1),
            ("Series Name/S001/01.mkv", 1),
            ("Series Name/Season 1/01.mkv", 1),
            ("Series Name/Season 01/01.mkv", 1),
            ("Series Name/Season One/01.mkv", 1),
            ("Series Name/sEaSoN oNe/01.mkv", 1),
            ("Series Name/فصل ۱/01.mkv", 1),
            ("Series Name/فصل اول/01.mkv", 1),
            ("Series Name/فصل ۰۱/01.mkv", 1),
            ("Series Name/فصل ٠٢/01.mkv", 2),
        ] {
            let ctx = build_folder_context(&request_for(relative), "01.mkv");
            assert_eq!(ctx.title.as_deref(), Some("Series Name"), "title for {relative}");
            assert_eq!(ctx.season, Some(expected_season), "season for {relative}");
        }
        let bare = build_folder_context(&request_for("Series Name/01.mkv"), "01.mkv");
        assert_eq!(bare.title.as_deref(), Some("Series Name"));
        assert_eq!(bare.season, None);

        let technical = build_folder_context(&request_for("1080p/Series Name/01.mkv"), "01.mkv");
        assert_eq!(technical.title.as_deref(), Some("Series Name"));
        let only_technical = build_folder_context(&request_for("1080p/01.mkv"), "01.mkv");
        assert_eq!(only_technical.title, None);
        let webdl = build_folder_context(&request_for("WEB-DL/01.mkv"), "01.mkv");
        assert_eq!(webdl.title, None);
        let bluray = build_folder_context(&request_for("BluRay/Movie.mkv"), "Movie.mkv");
        assert_eq!(bluray.title, None);

        let jalali = build_folder_context(&request_for("سریال قدیمی ۱۳۷۵/01.mkv"), "01.mkv");
        assert_eq!(jalali.title.as_deref(), Some("سریال قدیمی"));
        assert_eq!(jalali.jalali_year, Some(1375));

        // Parent traversal is bounded to four levels; technical folders at
        // every inspected level must not leak an outer folder as title.
        let bounded = build_folder_context(
            &request_for("Outer/1080p/720p/WEB-DL/x265/BluRay/Season 1/01.mkv"),
            "01.mkv",
        );
        assert_eq!(bounded.title, None);
        assert_eq!(bounded.season, Some(1));
    }

    #[tokio::test]
    async fn b1_folder_title_identifies_bare_number_without_fake_season() {
        let (dir, pool) = series_catalog().await;
        sqlx::raw_sql(
            r#"
            INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, latest_season, latest_episode) VALUES
                ('t-series', 'series', 'سریال نمونه', 'Series Name', 'series name', '[]', 2020, 1, 1);
            INSERT INTO links (id, title_id, season, episode, quality, filename_norm) VALUES
                ('lseries1', 't-series', 1, 1, 1080, 'series.name.s01e01');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let result = identify_relative(&db_path, &dir, "Series Name/01.mkv").await;
        assert_eq!(result.state, "matched", "reason: {}", result.reason);
        assert_eq!(result.title.as_ref().unwrap().id, "t-series");
        assert_eq!(result.parsed_title, "Series Name");
        assert_eq!(result.title_source.as_deref(), Some("parent_folder"));
        assert_eq!(result.parsed_season, None);
        assert_eq!(result.parsed_episode, None, "no fake episode without a season folder");

        // A generic file name inside an explicit season folder takes the
        // series title from the parent and the season from the folder, while
        // the episode number stays unknown.
        let generic = identify_relative(&db_path, &dir, "Series Name/Season 1/episode.mkv").await;
        assert_eq!(generic.state, "matched", "reason: {}", generic.reason);
        assert_eq!(generic.title.as_ref().unwrap().id, "t-series");
        assert_eq!(generic.parsed_title, "Series Name");
        assert_eq!(generic.title_source.as_deref(), Some("parent_folder"));
        assert_eq!(generic.parsed_season, Some(1));
        assert_eq!(generic.parsed_episode, None, "episode stays unknown");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn b2_season_folder_variants_match_the_same_season() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        for relative in [
            "Dark/S001/01.mkv",
            "Dark/Season One/01.mkv",
            "Dark/sEaSoN oNe/01.mkv",
            "Dark/فصل ۰۱/01.mkv",
            "Dark/فصل اول/01.mkv",
            "Dark/s1/01.mkv",
        ] {
            let result = identify_relative(&db_path, &dir, relative).await;
            assert_eq!(result.state, "matched", "{relative} -> {}", result.reason);
            assert_eq!(result.title.as_ref().unwrap().id, "t-dark", "{relative}");
            assert_eq!(result.parsed_season, Some(1), "{relative}");
            assert_eq!(result.parsed_episode, Some(1), "{relative}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn batch_file(relative: &str) -> OrganizerBatchFile {
        OrganizerBatchFile {
            path: format!("C:/archive/{relative}"),
            file_name: relative.rsplit('/').next().unwrap_or(relative).to_string(),
            root: "C:/archive".to_string(),
            relative_path: relative.to_string(),
        }
    }

    #[tokio::test]
    async fn b3_b5_legacy_iranian_folder_groups_files_and_preserves_jalali_year() {
        let (dir, pool) = series_catalog().await;
        sqlx::raw_sql(
            r#"
            INSERT INTO titles (id, type, title_fa, title_en, title_en_norm, aka, year, latest_season, latest_episode) VALUES
                ('t-legacy', 'series', 'سریال قدیمی', 'Old Iranian Series', 'old iranian series', '[]', 1996, 1, 1);
            INSERT INTO links (id, title_id, season, episode, quality, filename_norm) VALUES
                ('llegacy1', 't-legacy', 1, 1, 480, 'old.iranian.series.s01e01');
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let files = [
            "سریال قدیمی ۱۳۷۵/1.mkv",
            "سریال قدیمی ۱۳۷۵/2.mp4",
            "سریال قدیمی ۱۳۷۵/4.avi",
            "سریال قدیمی ۱۳۷۵/5.mkv",
        ]
        .map(batch_file);
        let batch = identify_batch_at(&db_path, &dir, &files).await;
        assert!(batch.catalog_available);
        assert_eq!(batch.items.len(), 4);
        for item in &batch.items {
            let result = item.result.as_ref().expect("result");
            assert_eq!(result.state, "matched", "{} -> {}", item.file_name, result.reason);
            assert_eq!(result.title.as_ref().unwrap().id, "t-legacy");
            assert_eq!(result.parsed_title, "سریال قدیمی");
            assert_eq!(result.parsed_year, None, "Jalali year must not become Gregorian");
            assert_eq!(result.jalali_year, Some(1375));
            assert_eq!(result.parsed_season, None);
            assert_eq!(result.parsed_episode, None);
            let group = result.folder_group.as_ref().expect("legacy folder group");
            assert_eq!(group.folder_title.as_deref(), Some("سریال قدیمی"));
            assert_eq!(group.video_count, 4);
            assert_eq!(group.extensions, vec!["avi", "mkv", "mp4"]);
            assert!(group.mixed_extensions);
            assert_eq!(group.pattern, "numbered");
            assert!(group.series_likely);
            assert_eq!(group.season, None);
            assert_eq!(group.jalali_year, Some(1375));
            assert_eq!(
                group.natural_order,
                vec!["1.mkv", "2.mp4", "4.avi", "5.mkv"]
            );
            assert_eq!(
                group.original_numbers,
                vec![Some(1), Some(2), Some(4), Some(5)]
            );
            assert!(group
                .proposed_episodes
                .iter()
                .all(|episode| episode.is_none()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn b4_b5_unnumbered_legacy_folder_stays_grouped_and_movie_folder_is_not_forced_as_series() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let files = [
            "Old Series/video-b.mp4",
            "Old Series/video-a.mkv",
            "Old Series/video-c.avi",
        ]
        .map(batch_file);
        let batch = identify_batch_at(&db_path, &dir, &files).await;
        assert_eq!(batch.items.len(), 3);
        for item in &batch.items {
            let result = item.result.as_ref().expect("result");
            assert_eq!(result.parsed_season, None);
            assert_eq!(result.parsed_episode, None);
            let group = result.folder_group.as_ref().expect("folder group");
            assert_eq!(group.pattern, "unnumbered");
            assert_eq!(group.season, None);
            assert!(group.series_likely);
            assert_eq!(
                group.natural_order,
                vec!["video-a.mkv", "video-b.mp4", "video-c.avi"]
            );
            assert!(group.original_numbers.iter().all(|value| value.is_none()));
            assert!(group
                .proposed_episodes
                .iter()
                .all(|episode| episode.is_none()));
        }
        let movie_files = [
            "My Movies/Movie.A.2020.mkv",
            "My Movies/Movie.B.2021.mp4",
        ]
        .map(batch_file);
        let movies = identify_batch_at(&db_path, &dir, &movie_files).await;
        for item in &movies.items {
            let result = item.result.as_ref().expect("result");
            let group = result.folder_group.as_ref().expect("folder group");
            assert!(!group.series_likely, "movie collection must not become a series");
        }

        // Two folders with the same name under different roots must stay two
        // separate groups (one file each, never merged by folder name).
        let duplicate_folders = [
            OrganizerBatchFile {
                path: "C:/archive1/Old Series/1.mkv".to_string(),
                file_name: "1.mkv".to_string(),
                root: "C:/archive1".to_string(),
                relative_path: "Old Series/1.mkv".to_string(),
            },
            OrganizerBatchFile {
                path: "D:/archive2/Old Series/1.mkv".to_string(),
                file_name: "1.mkv".to_string(),
                root: "D:/archive2".to_string(),
                relative_path: "Old Series/1.mkv".to_string(),
            },
        ];
        let split = identify_batch_at(&db_path, &dir, &duplicate_folders).await;
        for item in &split.items {
            let result = item.result.as_ref().expect("result");
            let group = result.folder_group.as_ref().expect("folder group");
            assert_eq!(group.video_count, 1, "same-name folders must not merge");
            assert_eq!(group.folder_title.as_deref(), Some("Old Series"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_parent_folder_title_season_and_year_are_separated() {
        // Series title and year live in the grandparent folder, the season in
        // the immediate parent folder; the episode comes from the file name.
        let ctx = build_folder_context(
            &request_for("Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E04.mkv"),
            "Sevdigim.Sensin.S01E04.mkv",
        );
        assert_eq!(ctx.title.as_deref(), Some("Sevdigim Sensin"));
        assert_eq!(ctx.year, Some(2026));
        assert_eq!(ctx.season, Some(1));

        let cases = [
            ("Dark/Season 01/Dark.S01E01.mkv", Some("Dark"), Some(1)),
            ("Dark.S01/Dark.S01E01.mkv", Some("Dark"), Some(1)),
            ("Breaking Bad/Season 02/Breaking.Bad.S02E01.mkv", Some("Breaking Bad"), Some(2)),
            ("Turkish/Sevdigim Sensin/Season 01/episode1.mkv", Some("Sevdigim Sensin"), Some(1)),
            ("Series/Dark/Season 01/01.mkv", Some("Dark"), Some(1)),
            ("Series/Season 01/01.mkv", None, Some(1)),
            ("Folder/Season 01/01.mp4", None, Some(1)),
        ];
        for (relative, expected_title, expected_season) in cases {
            let file_name = relative.rsplit('/').next().unwrap_or(relative);
            let ctx = build_folder_context(&request_for(relative), file_name);
            assert_eq!(ctx.title.as_deref(), expected_title, "title for {relative}");
            assert_eq!(ctx.season, expected_season, "season for {relative}");
        }
        // Files directly inside the series folder still work without a season.
        let flat = build_folder_context(&request_for("Dark/episode1.mkv"), "episode1.mkv");
        assert_eq!(flat.title.as_deref(), Some("Dark"));
        assert_eq!(flat.season, None);
    }

    #[tokio::test]
    async fn nested_series_batch_uses_parent_title_and_keeps_seasons_apart() {
        let (dir, pool) = series_catalog().await;
        let db_path = dir.join("catalog.sqlite3");
        pool.close().await;
        let files = [
            "Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E04.mkv",
            "Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E05.mkv",
            "Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E06.mkv",
        ]
        .map(batch_file);
        let batch = identify_batch_at(&db_path, &dir, &files).await;
        assert_eq!(batch.items.len(), 3);
        for item in &batch.items {
            let result = item.result.as_ref().expect("result");
            let group = result.folder_group.as_ref().expect("legacy folder group");
            assert_eq!(group.folder_title.as_deref(), Some("Sevdigim Sensin (2026)"));
            assert_eq!(group.video_count, 3);
            assert_eq!(group.pattern, "explicit");
            assert!(group.series_likely);
            assert_eq!(result.parsed_title, "Sevdigim Sensin");
            assert_eq!(result.parsed_season, Some(1));
            assert_eq!(result.parsed_year, Some(2026), "folder year kept as evidence");
        }

        // Two different series with equal season folder names stay separate.
        let separate = [
            "A/Show/Season 01/Show.S01E01.mkv",
            "B/Show/Season 01/Show.S01E01.mkv",
        ]
        .map(batch_file);
        let split = identify_batch_at(&db_path, &dir, &separate).await;
        assert_eq!(split.items.len(), 2);
        for item in &split.items {
            let result = item.result.as_ref().expect("result");
            let group = result.folder_group.as_ref().expect("legacy folder group");
            assert_eq!(group.video_count, 1, "same season names in two series must not merge");
            assert_eq!(group.folder_title.as_deref(), Some("Show"));
        }

        // Generic folders never become the group title; numbered files in a
        // generic folder are kept for review, not confirmed as a series.
        let generic = [
            "Folder/01.mp4",
            "Folder/02.mp4",
            "Folder/03.mp4",
        ]
        .map(batch_file);
        let review = identify_batch_at(&db_path, &dir, &generic).await;
        for item in &review.items {
            let result = item.result.as_ref().expect("result");
            let group = result.folder_group.as_ref().expect("legacy folder group");
            assert_eq!(group.folder_title, None);
            assert_eq!(group.pattern, "numbered");
            assert!(!group.series_likely, "bare numbers without identity need review");
            assert!(group.proposed_episodes.iter().all(|value| value.is_none()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
