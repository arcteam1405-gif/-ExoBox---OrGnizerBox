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

mod normalize;
mod ranking;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::state::AppState;

const CATALOG_STATE_NEEDS_REVIEW: &str = "needs_review";

fn imdb_in_text_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\b(tt\d{5,10})\b").unwrap())
}

fn catalog_db_path(state: &AppState) -> PathBuf {
    let settings = super::settings::load_settings(&state.app_dir);
    super::settings::catalog_storage_dir(&state.app_dir, &settings).join(super::catalog::CATALOG_DB)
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
    pub latest_season: Option<i64>,
    pub latest_episode: Option<i64>,
    pub seasons: Vec<CatalogSeasonInfo>,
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
    latest_season: Option<i64>,
    latest_episode: Option<i64>,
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

async fn load_title_columns(pool: &SqlitePool) -> Result<HashSet<String>, String> {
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
                {} AS has_sub, {} AS latest_season, {} AS latest_episode \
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
        col_expr(columns, "latest_season"),
        col_expr(columns, "latest_episode"),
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
        latest_season: int_of(&row, "latest_season"),
        latest_episode: int_of(&row, "latest_episode"),
    }))
}

async fn load_poster_path(pool: &SqlitePool, catalog_dir: &Path, title_id: &str) -> Option<String> {
    let row = sqlx::query(
        "SELECT a.file_path AS file_path FROM assets a \
         WHERE a.title_id = ? AND a.kind = 'poster' AND a.status = 'ok' \
           AND COALESCE(a.file_path, '') <> '' LIMIT 1",
    )
    .bind(title_id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()?;
    let relative = opt_text_of(&row, "file_path")?;
    let path = Path::new(&relative);
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        catalog_dir.join(path)
    };
    Some(absolute.to_string_lossy().to_string())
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
    if let Some(raw) = request.raw_name.as_deref() {
        if request.title.is_none() && parsed.title.is_empty() {
            push(raw);
        }
    }
    keys
}

async fn collect_seeds(
    pool: &SqlitePool,
    columns: &HashSet<String>,
    request: &IdentifyMediaRequest,
    parsed: &normalize::ParsedRelease,
    keys: &[String],
    fts_available: bool,
) -> Result<HashMap<String, Seed>, String> {
    let mut seeds: HashMap<String, Seed> = HashMap::new();

    // 1) External identifiers.
    let raw_name = request.raw_name.as_deref().unwrap_or_default();
    let imdb = request
        .imdb_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_lowercase())
        .or_else(|| normalize::find_imdb_id(raw_name))
        .or_else(|| imdb_in_text_regex().captures(raw_name).map(|caps| caps[1].to_lowercase()));
    if let Some(imdb) = imdb {
        if columns.contains("imdb_id") {
            let rows = sqlx::query("SELECT id FROM titles WHERE imdb_id = ? LIMIT 10")
                .bind(&imdb)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی شناسه IMDb ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 1.0, "imdb_id");
            }
        }
    }
    let tmdb = request
        .tmdb_id
        .as_deref()
        .and_then(normalize::normalize_tmdb_id);
    if let Some(tmdb) = tmdb {
        if columns.contains("tmdb_id") {
            let rows = sqlx::query("SELECT id FROM titles WHERE tmdb_id = ? LIMIT 10")
                .bind(&tmdb)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی شناسه TMDb ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 1.0, "tmdb_id");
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
            let rows = sqlx::query("SELECT id FROM titles WHERE title_en_norm = ? LIMIT 20")
                .bind(key)
                .fetch_all(pool)
                .await
                .map_err(|error| format!("جستجوی عنوان کاتالوگ ناموفق بود: {error}"))?;
            for row in rows {
                add_seed(&mut seeds, &text_of(&row, "id"), 0.95, "title_en_norm");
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
                add_seed(&mut seeds, &text_of(&row, "id"), 0.55, "fts_candidate");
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

async fn identify_with_pool(
    pool: &SqlitePool,
    columns: &HashSet<String>,
    catalog_dir: &Path,
    request: &IdentifyMediaRequest,
) -> Result<IdentifyMediaResult, String> {
    let raw_name = request.raw_name.as_deref().unwrap_or_default();
    let parsed = normalize::parse_release_name(raw_name);
    let keys = release_keys(&parsed, request);
    let fts_available = has_fts(pool).await;

    let effective_title = request
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| parsed.title.clone());
    let effective_year = request.year.or(parsed.year);
    let effective_season = request.season.or(parsed.season);
    let effective_episode = request.episode.or(parsed.episode);
    let effective_kind = request
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_lowercase())
        .or_else(|| {
            if effective_season.is_some() || effective_episode.is_some() {
                Some("series".to_string())
            } else {
                None
            }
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
    };

    if keys.is_empty() && request.imdb_id.is_none() && request.tmdb_id.is_none() {
        result.reason = "نام یا عنوان برای شناسایی وجود ندارد.".to_string();
        return Ok(result);
    }

    let seeds = collect_seeds(pool, columns, request, &parsed, &keys, fts_available).await?;
    if seeds.is_empty() {
        result.reason = "در کاتالوگ آفلاین موردی پیدا نشد.".to_string();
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
        if seed.matched_by == "fts_candidate" {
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
        imdb_id: request.imdb_id.clone(),
        tmdb_id: request.tmdb_id.clone(),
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
        if let Some(record) = records.get(&chosen.title_id) {
            let seasons = load_seasons(pool, &record.id).await;
            result.episode_known =
                episode_is_known(&seasons, effective_season, effective_episode);
            result.title = Some(IdentifiedTitle {
                id: record.id.clone(),
                kind: record.kind.clone(),
                title_fa: record.title_fa.clone(),
                title_en: record.title_en.clone(),
                aka: record.aka.clone(),
                year: record.year,
                imdb_id: record.imdb_id.clone(),
                tmdb_id: record.tmdb_id.clone(),
                genres: record.genres.clone(),
                countries: record.countries.clone(),
                imdb_rating: record.imdb_rating,
                synopsis_short: record.synopsis_short.clone(),
                poster_path: record.poster_path.clone(),
                has_dub: record.has_dub,
                has_hardsub: record.has_hardsub,
                has_sub: record.has_sub,
                latest_season: record.latest_season,
                latest_episode: record.latest_episode,
                seasons,
            });
        }
    } else if result.state == CATALOG_STATE_NEEDS_REVIEW && result.reason.is_empty() {
        result.reason = "شناسایی قطعی نیست و به بازبینی نیاز دارد.".to_string();
    }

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
}

/// سقف تعداد فایل‌های اسکن برای جلوگیری از مصرف حافظه در دیسک‌های بسیار بزرگ.
pub const ORGANIZER_SCAN_LIMIT: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OrganizerBatchFile {
    pub path: String,
    pub file_name: String,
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
    let mut result = OrganizerScanResult::default();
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
                path: path.to_string_lossy().to_string(),
                file_name,
                root: root_text.to_string(),
                relative_path,
                size_bytes,
                modified_ms,
            });
        }
        if result.truncated {
            break;
        }
    }

    result.files.sort_by(|left, right| {
        crate::fsutil::natural_cmp(&left.path.to_lowercase(), &right.path.to_lowercase())
    });
    result
}

async fn identify_batch_with_pool(
    pool: &SqlitePool,
    columns: &HashSet<String>,
    catalog_dir: &Path,
    files: &[OrganizerBatchFile],
) -> OrganizerBatchIdentifyResult {
    let mut result = OrganizerBatchIdentifyResult {
        catalog_available: true,
        ..Default::default()
    };
    for file in files {
        let name = if file.file_name.trim().is_empty() {
            Path::new(&file.path)
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            file.file_name.clone()
        };
        let request = IdentifyMediaRequest {
            raw_name: Some(name.clone()),
            ..Default::default()
        };
        match identify_with_pool(pool, columns, catalog_dir, &request).await {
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
pub async fn identify_batch_at(
    db_path: &Path,
    catalog_dir: &Path,
    files: &[OrganizerBatchFile],
) -> OrganizerBatchIdentifyResult {
    if !db_path.is_file() {
        return OrganizerBatchIdentifyResult {
            catalog_available: false,
            items: Vec::new(),
            message: "پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string(),
        };
    }
    let pool = match super::catalog::open_catalog_ro(db_path).await {
        Ok(pool) => pool,
        Err(error) => {
            return OrganizerBatchIdentifyResult {
                catalog_available: false,
                items: Vec::new(),
                message: error,
            };
        }
    };
    let outcome = async {
        match load_title_columns(&pool).await {
            Ok(columns) => identify_batch_with_pool(&pool, &columns, catalog_dir, files).await,
            Err(error) => OrganizerBatchIdentifyResult {
                catalog_available: false,
                items: Vec::new(),
                message: error,
            },
        }
    }
    .await;
    pool.close().await;
    outcome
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
        identify_with_pool(&pool, &columns, catalog_dir, request).await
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
    Ok(catalog_info_at(&catalog_db_path(&state)).await)
}

#[tauri::command]
pub async fn organizer_identify_media(
    state: tauri::State<'_, AppState>,
    request: IdentifyMediaRequest,
) -> Result<IdentifyMediaResult, String> {
    let settings = super::settings::load_settings(&state.app_dir);
    let catalog_dir = super::settings::catalog_storage_dir(&state.app_dir, &settings);
    let db_path = catalog_dir.join(super::catalog::CATALOG_DB);
    identify_media_at(&db_path, &catalog_dir, &request).await
}

/// Scan source folders for video files. Read-only: no file is changed.
#[tauri::command]
pub async fn organizer_scan_sources(
    request: OrganizerScanRequest,
) -> Result<OrganizerScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_sources_blocking(&request.roots, &request.excludes)
    })
    .await
    .map_err(|error| format!("اسکن پوشه‌ها ناموفق بود: {error}"))
}

/// Identify a batch of file names against the offline catalog. Read-only.
#[tauri::command]
pub async fn organizer_identify_batch(
    state: tauri::State<'_, AppState>,
    request: OrganizerIdentifyBatchRequest,
) -> Result<OrganizerBatchIdentifyResult, String> {
    let settings = super::settings::load_settings(&state.app_dir);
    let catalog_dir = super::settings::catalog_storage_dir(&state.app_dir, &settings);
    let db_path = catalog_dir.join(super::catalog::CATALOG_DB);
    Ok(identify_batch_at(&db_path, &catalog_dir, &request.files).await)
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
            },
            OrganizerBatchFile {
                path: "C:/tmp/No.Such.Movie.1998.mkv".to_string(),
                file_name: "No.Such.Movie.1998.mkv".to_string(),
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
}
