//! پرکردن تنها فیلدهای خالی رکوردهای قدیمی کتابخانه از کاتالوگ (اسکریپت/دستی).
//!
//! قواعد:
//! * تطبیق اول با شناسه صریح (series_id/tmdb/imdb) و در غیر این صورت با عنوان
//!   نرمال‌شده + سال + نوع. تطبیق یکتا (شناسه یا عنوان+سال) نوع/انیمیشن را
//!   هماهنگ می‌کند؛ هویت فیلم/سریال هرگز عوض نمی‌شود.
//! * فقط فیلدهای خالی یا نامعتبر پر می‌شوند: poster_path، backdrop_url (بنر/بک‌دراپ)،
//!   trailer_path؛ و media_type/animation_format با تطبیق یکتا.
//! * هیچ ادغام یا حذفی انجام نمی‌شود. نوشتن در یک تراکنش است و پیش از نوشتن،
//!   فایل پایگاه‌داده با VACUUM INTO پشتیبان‌گیری می‌شود.
//! * dry_run فقط برنامه (JSON) را برمی‌گرداند و هیچ چیز نمی‌نویسد.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};

use crate::models::{AnimationFormat, MediaItem, MediaKind, MediaType};
use crate::state::{db_error, AppState};

pub mod completion;

const CATALOG_DB: &str = "catalog.sqlite3";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackfillField {
    pub field: &'static str,
    pub from: Option<String>,
    pub to: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackfillChange {
    pub media_id: String,
    pub title: String,
    pub catalog_id: String,
    pub matched_by: String,
    pub fields: Vec<BackfillField>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BackfillPlan {
    pub dry_run: bool,
    pub scanned: usize,
    pub matched_by_id: usize,
    pub matched_by_title: usize,
    pub changed_rows: usize,
    pub backup_path: Option<String>,
    pub changes: Vec<BackfillChange>,
}

struct CatalogTitle {
    id: String,
    is_series: bool,
    runtime: Option<i64>,
    is_animation: bool,
    animation_series: bool,
    is_anime: bool,
    year: Option<i64>,
    tmdb_id: Option<i64>,
    imdb_id: Option<String>,
    norm_keys: Vec<String>,
    countries: Vec<String>,
    poster_path: Option<String>,
    banner_path: Option<String>,
    trailer_path: Option<String>,
    trailer_paths: Vec<String>,
}

struct LibraryRow {
    id: String,
    media_type: String,
    animation_format: Option<String>,
    is_anime: bool,
    has_is_anime_column: bool,
    classification_override: Option<crate::models::MediaKind>,
    title: String,
    original_title: Option<String>,
    year: Option<i64>,
    tmdb_id: Option<i64>,
    imdb_id: String,
    poster_path: String,
    backdrop_url: String,
    trailer_path: String,
    series_id: String,
    genres: Vec<String>,
    countries: Vec<String>,
    overview: String,
}

fn parse_string_list(raw: Option<String>) -> Vec<String> {
    raw.and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .map(|values| {
            values
                .into_iter()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn parse_country_names(raw: Option<String>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let names: Vec<String> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| match entry {
            serde_json::Value::String(name) => Some(name.clone()),
            other => other
                .get("fa")
                .and_then(serde_json::Value::as_str)
                .or_else(|| other.get("name").and_then(serde_json::Value::as_str))
                .map(str::to_string),
        })
        .collect();
    super::media::normalize_country_list(&names)
}

fn opt_text(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(column)
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn col_or(columns: &HashSet<String>, name: &str, fallback: &str) -> String {
    if columns.contains(name) {
        format!("CAST({name} AS TEXT)")
    } else {
        fallback.to_string()
    }
}

fn series_like(media_type: &str, animation_format: Option<&str>) -> bool {
    media_type == "series" || (media_type == "animation" && animation_format == Some("series"))
}

fn flag(value: Option<&str>) -> bool {
    matches!(value, Some("1") | Some("true") | Some("True"))
}

async fn load_catalog(catalog_dir: &Path, with_assets: bool) -> Result<Vec<CatalogTitle>, String> {
    let db_path = catalog_dir.join(CATALOG_DB);
    if !db_path.is_file() {
        return Err("پایگاه‌داده کاتالوگ هنوز ساخته نشده است.".to_string());
    }
    let catalog = super::catalog::open_catalog_ro(&db_path).await?;
    let columns: HashSet<String> = sqlx::query("PRAGMA table_info(titles)")
        .fetch_all(&catalog)
        .await
        .map_err(|error| format!("خواندن ساختار جدول عناوین کاتالوگ ناموفق بود: {error}"))?
        .iter()
        .filter_map(|row| row.try_get::<String, _>("name").ok())
        .collect();

    let sql = format!(
        "SELECT CAST(id AS TEXT) AS id, CAST(type AS TEXT) AS type, {} AS is_animation, \
                {} AS animation_type, {} AS is_anime, {} AS anime_type, {} AS title_fa, \
                {} AS title_en, {} AS title_en_norm, \
                {} AS year, {} AS imdb_id, {} AS tmdb_id, {} AS aka, {} AS runtime_min, \
                {} AS countries \
         FROM titles",
        col_or(&columns, "is_animation", "0"),
        col_or(&columns, "animation_type", "NULL"),
        col_or(&columns, "is_anime", "0"),
        col_or(&columns, "anime_type", "NULL"),
        col_or(&columns, "title_fa", "NULL"),
        col_or(&columns, "title_en", "NULL"),
        col_or(&columns, "title_en_norm", "NULL"),
        if columns.contains("year") {
            "CAST(year AS INTEGER)".to_string()
        } else {
            "NULL".to_string()
        },
        col_or(&columns, "imdb_id", "NULL"),
        if columns.contains("tmdb_id") {
            "CAST(tmdb_id AS TEXT)".to_string()
        } else {
            "NULL".to_string()
        },
        col_or(&columns, "aka", "NULL"),
        col_or(&columns, "runtime_min", "NULL"),
        col_or(&columns, "countries", "NULL"),
    );
    let rows = sqlx::query(&sql)
        .fetch_all(&catalog)
        .await
        .map_err(|error| format!("خواندن عناوین کاتالوگ ناموفق بود: {error}"))?;

    let mut poster_by_title: HashMap<String, String> = HashMap::new();
    let mut banner_by_title: HashMap<String, String> = HashMap::new();
    let mut backdrop_by_title: HashMap<String, String> = HashMap::new();
    let mut trailer_by_title: HashMap<String, Vec<String>> = HashMap::new();
    if with_assets {
        if let Ok(assets) = sqlx::query(
            "SELECT CAST(title_id AS TEXT) AS title_id, CAST(kind AS TEXT) AS kind, file_path \
         FROM assets WHERE status = 'ok' AND COALESCE(file_path, '') <> '' ORDER BY file_path",
        )
        .fetch_all(&catalog)
        .await
        {
            for row in assets.iter() {
                let Some(title_id) = opt_text(row, "title_id") else {
                    continue;
                };
                let Some(rel) = opt_text(row, "file_path") else {
                    continue;
                };
                let Some(absolute) = super::organizer::resolve_asset_path(catalog_dir, &rel) else {
                    continue;
                };
                match row
                    .try_get::<String, _>("kind")
                    .unwrap_or_default()
                    .as_str()
                {
                    "poster" => {
                        poster_by_title.entry(title_id).or_insert(absolute);
                    }
                    "banner" => {
                        banner_by_title.entry(title_id).or_insert(absolute);
                    }
                    "backdrop" => {
                        backdrop_by_title.entry(title_id).or_insert(absolute);
                    }
                    _ => {}
                }
            }
        }

        if let Ok(trailers) = sqlx::query(
            "SELECT CAST(title_id AS TEXT) AS title_id, file_path FROM trailers \
         WHERE status IN ('ok', 'oversize') AND COALESCE(file_path, '') <> '' ORDER BY file_path",
        )
        .fetch_all(&catalog)
        .await
        {
            for row in trailers.iter() {
                let Some(title_id) = opt_text(row, "title_id") else {
                    continue;
                };
                let Some(rel) = opt_text(row, "file_path") else {
                    continue;
                };
                let Some(absolute) = super::organizer::resolve_asset_path(catalog_dir, &rel) else {
                    continue;
                };
                let list = trailer_by_title.entry(title_id).or_default();
                if !list.contains(&absolute) {
                    list.push(absolute);
                }
            }
        }
    }
    let mut titles: Vec<CatalogTitle> = Vec::new();
    for row in rows.iter() {
        let id = opt_text(row, "id").unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let kind = opt_text(row, "type").unwrap_or_default();
        let animation_type = opt_text(row, "animation_type").unwrap_or_default();
        let anime_type = opt_text(row, "anime_type").unwrap_or_default();
        let is_anime = flag(opt_text(row, "is_anime").as_deref())
            || anime_type.starts_with("anime_")
            || animation_type == "anime_series"
            || animation_type == "anime_movie";
        let is_animation = flag(opt_text(row, "is_animation").as_deref())
            || is_anime
            || animation_type.starts_with("animation_");
        let mut norm_keys: Vec<String> = Vec::new();
        for column in ["title_fa", "title_en", "title_en_norm"] {
            let Some(raw) = opt_text(row, column) else {
                continue;
            };
            let normalized = super::media::normalize_title(&raw);
            if !normalized.is_empty() && !norm_keys.contains(&normalized) {
                norm_keys.push(normalized);
            }
        }
        if let Some(aliases) =
            opt_text(row, "aka").and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
        {
            for alias in aliases {
                let key = super::media::normalize_title(&alias);
                if !key.is_empty() && !norm_keys.contains(&key) {
                    norm_keys.push(key);
                }
            }
        }
        let tmdb_id = opt_text(row, "tmdb_id").and_then(|value| value.parse::<i64>().ok());
        let poster_path = poster_by_title.get(&id).cloned();
        let banner_path = banner_by_title
            .get(&id)
            .cloned()
            .or_else(|| backdrop_by_title.get(&id).cloned());
        let mut trailer_paths = trailer_by_title.remove(&id).unwrap_or_default();
        trailer_paths.sort();
        let trailer_path = trailer_paths.first().cloned();
        titles.push(CatalogTitle {
            id,
            runtime: opt_text(row, "runtime_min")
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0),
            is_series: matches!(kind.as_str(), "series" | "tv")
                || animation_type == "animation_series"
                || anime_type == "anime_series",
            is_animation,
            animation_series: is_animation
                && (kind == "series"
                    || animation_type == "animation_series"
                    || anime_type == "anime_series"),
            is_anime,
            year: row.try_get::<Option<i64>, _>("year").ok().flatten(),
            tmdb_id: tmdb_id.filter(|value| *value > 0),
            imdb_id: opt_text(row, "imdb_id").map(|value| value.to_lowercase()),
            norm_keys,
            countries: parse_country_names(opt_text(row, "countries")),
            poster_path,
            banner_path,
            trailer_path,
            trailer_paths,
        });
    }
    Ok(titles)
}

async fn load_library_rows(pool: &SqlitePool) -> Result<Vec<LibraryRow>, String> {
    let columns: HashSet<String> = sqlx::query("PRAGMA table_info(media_items)")
        .fetch_all(pool)
        .await
        .unwrap_or_default()
        .iter()
        .filter_map(|row| row.try_get::<String, _>("name").ok())
        .collect();
    let imdb_expr = if columns.contains("imdb_id") {
        "COALESCE(CAST(imdb_id AS TEXT), '') AS imdb_id"
    } else {
        "'' AS imdb_id"
    };
    let series_expr = if columns.contains("series_id") {
        "COALESCE(CAST(series_id AS TEXT), '') AS series_id"
    } else {
        "'' AS series_id"
    };
    let genres_expr = if columns.contains("genres_json") {
        "COALESCE(CAST(genres_json AS TEXT), '[]') AS genres_json"
    } else {
        "'[]' AS genres_json"
    };
    let countries_expr = if columns.contains("countries_json") {
        "COALESCE(CAST(countries_json AS TEXT), '[]') AS countries_json"
    } else {
        "'[]' AS countries_json"
    };
    let overview_expr = if columns.contains("overview") {
        "COALESCE(CAST(overview AS TEXT), '') AS overview"
    } else {
        "'' AS overview"
    };
    let is_anime_expr = if columns.contains("is_anime") {
        "COALESCE(CAST(is_anime AS INTEGER), 0) AS is_anime"
    } else {
        "0 AS is_anime"
    };
    let override_expr = if columns.contains("classification_override") {
        "CAST(classification_override AS TEXT) AS classification_override"
    } else {
        "NULL AS classification_override"
    };
    let sql = format!(
        "SELECT CAST(id AS TEXT) AS id, CAST(media_type AS TEXT) AS media_type, \
                CAST(animation_format AS TEXT) AS animation_format, CAST(title AS TEXT) AS title, \
                CAST(original_title AS TEXT) AS original_title, CAST(year AS INTEGER) AS year, \
                CAST(tmdb_id AS INTEGER) AS tmdb_id, \
                COALESCE(CAST(poster_path AS TEXT), '') AS poster_path, \
                COALESCE(CAST(backdrop_url AS TEXT), '') AS backdrop_url, \
                COALESCE(CAST(trailer_path AS TEXT), '') AS trailer_path, \
                {series_expr}, {imdb_expr}, {genres_expr}, {countries_expr}, {overview_expr}, \
                {is_anime_expr}, {override_expr} \
         FROM media_items ORDER BY created_at ASC, id ASC"
    );
    let rows = sqlx::query(&sql).fetch_all(pool).await.map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|row| LibraryRow {
            id: opt_text(row, "id").unwrap_or_default(),
            media_type: opt_text(row, "media_type").unwrap_or_default(),
            animation_format: opt_text(row, "animation_format"),
            is_anime: row
                .try_get::<Option<i64>, _>("is_anime")
                .ok()
                .flatten()
                .unwrap_or(0) != 0,
            has_is_anime_column: columns.contains("is_anime"),
            classification_override: opt_text(row, "classification_override")
                .and_then(|value| crate::models::MediaKind::from_db(&value)),
            title: opt_text(row, "title").unwrap_or_default(),
            original_title: opt_text(row, "original_title"),
            year: row.try_get::<Option<i64>, _>("year").ok().flatten(),
            tmdb_id: row
                .try_get::<Option<i64>, _>("tmdb_id")
                .ok()
                .flatten()
                .filter(|value| *value > 0),
            imdb_id: opt_text(row, "imdb_id").unwrap_or_default().to_lowercase(),
            poster_path: opt_text(row, "poster_path").unwrap_or_default(),
            backdrop_url: opt_text(row, "backdrop_url").unwrap_or_default(),
            trailer_path: opt_text(row, "trailer_path").unwrap_or_default(),
            series_id: opt_text(row, "series_id").unwrap_or_default(),
            genres: parse_string_list(opt_text(row, "genres_json")),
            countries: parse_country_names(opt_text(row, "countries_json")),
            overview: opt_text(row, "overview").unwrap_or_default(),
        })
        .collect())
}

fn library_row_from_item(item: &MediaItem) -> LibraryRow {
    let meta = item.media_files.as_ref();
    LibraryRow {
        id: item.id.clone(),
        media_type: item.media_type.as_str().to_string(),
        animation_format: item.animation_format.map(|value| value.as_str().to_string()),
        is_anime: item.is_anime,
        has_is_anime_column: true,
        classification_override: item.classification_override,
        title: item.title.clone(),
        original_title: item.original_title.clone(),
        year: item.year,
        tmdb_id: item.tmdb_id.filter(|value| *value > 0),
        imdb_id: String::new(),
        poster_path: meta.and_then(|m| m.poster_path.clone()).unwrap_or_default(),
        backdrop_url: item.backdrop_url.clone().unwrap_or_default(),
        trailer_path: meta.and_then(|m| m.trailer_path.clone()).unwrap_or_default(),
        series_id: item.series_id.clone().unwrap_or_default(),
        genres: item.genres.clone(),
        countries: super::media::normalize_country_list(&item.countries),
        overview: item.overview.clone(),
    }
}

fn trailer_file_ok(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    crate::fsutil::is_video_file(&name)
        && path
            .metadata()
            .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// Read-only, in-memory enrichment for the library view. It fills empty or
/// proven-invalid artwork/trailer paths from the selected catalog and applies
/// catalog animation classification. Nothing is written to the database.
pub async fn enrich_library_view(catalog_dir: &Path, items: &mut [MediaItem]) -> Result<(), String> {
    if items.is_empty() {
        return Ok(());
    }
    let titles = load_catalog(catalog_dir, true).await?;
    let rows: Vec<LibraryRow> = items.iter().map(library_row_from_item).collect();
    let resolved = resolve_rows(&titles, &rows);
    for (item, row) in items.iter_mut().zip(rows.iter()) {
        let catalog_title = resolved
            .get(&row.id)
            .map(|&(index, _)| &titles[index]);
        let genres = if item.genres.is_empty() {
            row.genres.clone()
        } else {
            item.genres.clone()
        };
        let classification = super::media::resolve_classification(
            &super::media::ClassificationInput {
                media_type: item.media_type.as_str(),
                animation_format: item.animation_format.map(|format| format.as_str()),
                is_anime: item.is_anime,
                genres: &genres,
                catalog_is_animation: catalog_title.is_some_and(|title| title.is_animation),
                catalog_is_anime: catalog_title.is_some_and(|title| title.is_anime),
                catalog_series: catalog_title.map(|title| title.animation_series).unwrap_or(false),
                override_kind: item.classification_override,
            },
        );
        item.media_type = classification.media_type;
        item.animation_format = classification.animation_format;
        item.is_anime = classification.is_anime;
        let Some(title) = catalog_title else {
            continue;
        };
        if item.countries.is_empty() && !title.countries.is_empty() {
            item.countries = title.countries.clone();
        }
        if item.countries.is_empty()
            && super::media::has_iran_country_evidence(
                &item.title,
                item.original_title.as_deref(),
                &item.overview,
            )
        {
            item.countries = vec!["ایران".to_string()];
        }
        let meta = item.media_files.get_or_insert_with(Default::default);
        let poster_ok = meta
            .poster_path
            .as_deref()
            .is_some_and(|path| completion::valid_image(Path::new(path)));
        if !poster_ok {
            if let Some(poster) = title.poster_path.as_ref() {
                meta.poster_path = Some(poster.clone());
                meta.poster_state = Some("local_available".to_string());
            }
        }
        let backdrop_raw = item.backdrop_url.clone().unwrap_or_default();
        let backdrop_ok = if backdrop_raw.starts_with("http://") || backdrop_raw.starts_with("https://") {
            true
        } else {
            !backdrop_raw.is_empty() && completion::valid_image(Path::new(&backdrop_raw))
        };
        if !backdrop_ok {
            if let Some(banner) = title.banner_path.as_ref() {
                item.backdrop_url = Some(banner.clone());
            }
        }
        let meta = item.media_files.get_or_insert_with(Default::default);
        let trailer_ok = meta
            .trailer_path
            .as_deref()
            .is_some_and(|path| trailer_file_ok(Path::new(path)));
        if !trailer_ok {
            if let Some(trailer) = title.trailer_path.as_ref() {
                meta.trailer_path = Some(trailer.clone());
                meta.trailer_state = Some("local_available".to_string());
            }
        }
    }
    Ok(())
}

/// All valid catalog trailer files for one library item (same unique match).
pub async fn catalog_trailer_candidates(catalog_dir: &Path, item: &MediaItem) -> Vec<PathBuf> {
    let Ok(titles) = load_catalog(catalog_dir, true).await else {
        return Vec::new();
    };
    let row = library_row_from_item(item);
    let resolved = resolve_rows(&titles, std::slice::from_ref(&row));
    let Some(&(index, _)) = resolved.get(&row.id) else {
        return Vec::new();
    };
    titles[index]
        .trailer_paths
        .iter()
        .map(PathBuf::from)
        .filter(|path| trailer_file_ok(path))
        .collect()
}

fn resolve_rows(
    titles: &[CatalogTitle],
    rows: &[LibraryRow],
) -> HashMap<String, (usize, &'static str)> {
    let mut by_title = HashMap::<(bool, i64, &str), Vec<usize>>::new();
    let mut by_tmdb: HashMap<(bool, i64), Vec<usize>> = HashMap::new();
    let mut by_imdb: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, title) in titles.iter().enumerate() {
        if let Some(tmdb_id) = title.tmdb_id {
            by_tmdb
                .entry((title.is_series, tmdb_id))
                .or_default()
                .push(index);
        }
        if let Some(year) = title.year {
            for name in &title.norm_keys {
                by_title
                    .entry((title.is_series, year, name))
                    .or_default()
                    .push(index);
            }
        }
        if let Some(imdb_id) = title.imdb_id.as_deref().filter(|value| !value.is_empty()) {
            by_imdb.entry(imdb_id.to_string()).or_default().push(index);
        }
    }

    let by_id: HashMap<&str, usize> = titles
        .iter()
        .enumerate()
        .map(|(index, title)| (title.id.as_str(), index))
        .collect();
    let mut resolved = HashMap::new();
    for row in rows {
        let series = series_like(&row.media_type, row.animation_format.as_deref());
        let mut matched: Option<(usize, &'static str)> = None;
        if !row.series_id.is_empty() {
            if let Some(&index) = by_id.get(row.series_id.as_str()) {
                matched = Some((index, "series_id"));
            }
        }
        if let Some(tmdb_id) = row.tmdb_id {
            match by_tmdb.get(&(series, tmdb_id)).map(Vec::as_slice) {
                Some([index]) => matched = Some((*index, "tmdb_id")),
                Some(_) => continue,
                None => {}
            }
        }
        if matched.is_none() && !row.imdb_id.is_empty() {
            match by_imdb.get(&row.imdb_id).map(Vec::as_slice) {
                Some([index]) => matched = Some((*index, "imdb_id")),
                Some(_) => continue,
                None => {}
            }
        }
        if matched.is_none() && row.tmdb_id.is_none() && row.imdb_id.is_empty() {
            if let Some(year) = row.year {
                let row_series = series_like(&row.media_type, row.animation_format.as_deref());
                let mut row_keys: Vec<String> = Vec::new();
                for raw in [Some(row.title.as_str()), row.original_title.as_deref()] {
                    let Some(raw) = raw else { continue };
                    let normalized = super::media::normalize_title(raw);
                    if !normalized.is_empty() && !row_keys.contains(&normalized) {
                        row_keys.push(normalized);
                    }
                }
                if !row_keys.is_empty() {
                    let candidates: HashSet<usize> = row_keys
                        .iter()
                        .filter_map(|k| by_title.get(&(row_series, year, k.as_str())))
                        .flatten()
                        .copied()
                        .collect();
                    if candidates.len() == 1 {
                        matched = Some((*candidates.iter().next().unwrap(), "title_year_kind"));
                    }
                }
            }
        }
        let Some((index, matched_by)) = matched else {
            continue;
        };
        let title = &titles[index];
        if series != title.is_series
            || matches!((row.tmdb_id,title.tmdb_id),(Some(a),Some(b)) if a!=b)
            || (!row.imdb_id.is_empty()
                && title.imdb_id.as_ref().is_some_and(|id| id != &row.imdb_id))
            || (!series && matches!((row.year,title.year),(Some(a),Some(b)) if a!=b))
        {
            continue;
        }
        resolved.insert(row.id.clone(), (index, matched_by));
    }
    resolved
}

fn build_plan(titles: &[CatalogTitle], rows: &[LibraryRow], dry_run: bool) -> BackfillPlan {
    let mut plan = BackfillPlan {
        dry_run,
        scanned: rows.len(),
        ..Default::default()
    };

    let resolved = resolve_rows(titles, rows);
    for row in rows {
        let matched = resolved
            .get(&row.id)
            .map(|&(index, matched_by)| (&titles[index], matched_by));
        let title = matched.map(|(title, _)| title);
        let explicit_id = matches!(
            matched.map(|(_, matched_by)| matched_by),
            Some("series_id" | "tmdb_id" | "imdb_id")
        );
        let mut fields: Vec<BackfillField> = Vec::new();
        if let Some(title) = title {
            let poster_bad = row.poster_path.is_empty()
                || !completion::valid_image(Path::new(&row.poster_path));
            if poster_bad {
                if let Some(poster) = title.poster_path.as_ref() {
                    fields.push(BackfillField {
                        field: "poster_path",
                        from: if row.poster_path.is_empty() { None } else { Some(row.poster_path.clone()) },
                        to: poster.clone(),
                    });
                }
            }
            let backdrop_is_local =
                row.backdrop_url.len() > 1 && row.backdrop_url.as_bytes()[1] == b':';
            let backdrop_bad = row.backdrop_url.is_empty()
                || (backdrop_is_local && !completion::valid_image(Path::new(&row.backdrop_url)));
            if backdrop_bad {
                if let Some(banner) = title.banner_path.as_ref() {
                    fields.push(BackfillField {
                        field: "backdrop_url",
                        from: if row.backdrop_url.is_empty() { None } else { Some(row.backdrop_url.clone()) },
                        to: banner.clone(),
                    });
                }
            }
            let trailer_bad = row.trailer_path.is_empty()
                || !Path::new(&row.trailer_path)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() > 0);
            if trailer_bad {
                if let Some(trailer) = title.trailer_path.as_ref() {
                    fields.push(BackfillField {
                        field: "trailer_path",
                        from: if row.trailer_path.is_empty() { None } else { Some(row.trailer_path.clone()) },
                        to: trailer.clone(),
                    });
                }
            }
        }
        // Animation classification uses the shared rule (genre, explicit
        // animation_format, sticky stored state, or a unique catalog match).
        // Manual overrides win and are never rewritten. Stored animation/anime
        // is sticky and never downgraded when metadata genres are incomplete.
        if row.classification_override.is_none() {
            let classification = super::media::resolve_classification(
                &super::media::ClassificationInput {
                    media_type: &row.media_type,
                    animation_format: row.animation_format.as_deref(),
                    is_anime: row.is_anime,
                    genres: &row.genres,
                    catalog_is_animation: title.is_some_and(|title| title.is_animation),
                    catalog_is_anime: title.is_some_and(|title| title.is_anime),
                    catalog_series: title.is_some_and(|title| title.animation_series),
                    override_kind: None,
                },
            );
            if classification.media_type == MediaType::Animation {
                let desired_format = classification
                    .animation_format
                    .unwrap_or(AnimationFormat::Movie);
                if row.media_type != "animation" {
                    fields.push(BackfillField {
                        field: "media_type",
                        from: Some(row.media_type.clone()),
                        to: "animation".to_string(),
                    });
                }
                if AnimationFormat::from_db(row.animation_format.as_deref().unwrap_or(""))
                    != Some(desired_format)
                {
                    fields.push(BackfillField {
                        field: "animation_format",
                        from: row.animation_format.clone(),
                        to: desired_format.as_str().to_string(),
                    });
                }
                if classification.is_anime && !row.is_anime && row.has_is_anime_column {
                    fields.push(BackfillField {
                        field: "is_anime",
                        from: Some("0".to_string()),
                        to: "1".to_string(),
                    });
                }
            }
        }
        if row.countries.is_empty() {
            let countries = title
                .map(|title| title.countries.clone())
                .filter(|list| !list.is_empty())
                .unwrap_or_else(|| {
                    if super::media::has_iran_country_evidence(
                        &row.title,
                        row.original_title.as_deref(),
                        &row.overview,
                    ) {
                        vec!["ایران".to_string()]
                    } else {
                        Vec::new()
                    }
                });
            if !countries.is_empty() {
                fields.push(BackfillField {
                    field: "countries",
                    from: None,
                    to: serde_json::to_string(&countries)
                        .unwrap_or_else(|_| "[]".to_string()),
                });
            }
        }
        if fields.is_empty() {
            continue;
        }
        if let Some((_, matched_by)) = matched {
            if explicit_id {
                plan.matched_by_id += 1;
            } else {
                plan.matched_by_title += 1;
            }
            plan.changes.push(BackfillChange {
                media_id: row.id.clone(),
                title: row.title.clone(),
                catalog_id: title.map(|title| title.id.clone()).unwrap_or_default(),
                matched_by: matched_by.to_string(),
                fields,
            });
        } else {
            plan.matched_by_title += 1;
            plan.changes.push(BackfillChange {
                media_id: row.id.clone(),
                title: row.title.clone(),
                catalog_id: String::new(),
                matched_by: "library_rule".to_string(),
                fields,
            });
        }
    }
    plan.changed_rows = plan.changes.len();
    plan
}

fn backup_path(app_dir: &Path) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let dir = app_dir.join(crate::db::backup::BACKUP_DIR_NAME);
    dir.join(format!(
        "pre-backfill-{stamp}-{}.db",
        &uuid::Uuid::new_v4().to_string()[..8]
    ))
}

async fn backup_database(pool: &SqlitePool, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("ساخت پوشه پشتیبان ناموفق بود: {error}"))?;
    }
    if target.exists() {
        return Err("فایل پشتیبان از قبل وجود دارد؛ نوشتن انجام نشد.".to_string());
    }
    let escaped = target.to_string_lossy().replace('\'', "''");
    sqlx::query(&format!("VACUUM INTO '{escaped}'"))
        .execute(pool)
        .await
        .map_err(|error| format!("پشتیبان‌گیری از پایگاه‌داده ناموفق بود: {error}"))?;
    let copy = super::catalog::open_catalog_ro(target).await?;
    let result: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&copy)
        .await
        .map_err(db_error)?;
    let bad = sqlx::query("PRAGMA foreign_key_check")
        .fetch_optional(&copy)
        .await
        .map_err(db_error)?;
    copy.close().await;
    if result != "ok" || bad.is_some() {
        return Err("پشتیبان معتبر نیست".into());
    }
    Ok(())
}

fn field_to(change: &BackfillChange, name: &str) -> Option<String> {
    change
        .fields
        .iter()
        .find(|field| field.field == name)
        .map(|field| field.to.clone())
}

async fn apply_plan(pool: &SqlitePool, plan: &BackfillPlan) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    for change in plan.changes.iter() {
        if let Some(value) = field_to(change, "poster_path") {
            sqlx::query(
                "UPDATE media_items SET poster_path = ? WHERE id = ? AND COALESCE(TRIM(poster_path), '') = ''",
            )
            .bind(value)
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if let Some(value) = field_to(change, "backdrop_url") {
            sqlx::query(
                "UPDATE media_items SET backdrop_url = ? WHERE id = ? AND COALESCE(TRIM(backdrop_url), '') = ''",
            )
            .bind(value)
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if let Some(value) = field_to(change, "trailer_path") {
            sqlx::query(
                "UPDATE media_items SET trailer_path = ? WHERE id = ? AND COALESCE(TRIM(trailer_path), '') = ''",
            )
            .bind(value)
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if field_to(change, "media_type").is_some() {
            sqlx::query(
                "UPDATE media_items SET media_type = 'animation' WHERE id = ? AND media_type <> 'animation'",
            )
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if let Some(value) = field_to(change, "animation_format") {
            sqlx::query(
                "UPDATE media_items SET animation_format = ? WHERE id = ? AND COALESCE(animation_format, '') = ''",
            )
            .bind(value)
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if field_to(change, "is_anime").is_some() {
            sqlx::query(
                "UPDATE media_items SET is_anime = 1 WHERE id = ? AND COALESCE(is_anime, 0) = 0",
            )
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        if let Some(value) = field_to(change, "countries") {
            sqlx::query(
                "UPDATE media_items SET countries_json = ? WHERE id = ? \
                 AND (countries_json IS NULL OR TRIM(countries_json) IN ('', '[]'))",
            )
            .bind(value)
            .bind(&change.media_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
    }
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

pub async fn backfill_impl(
    pool: &SqlitePool,
    catalog_dir: &Path,
    app_dir: &Path,
    dry_run: bool,
) -> Result<BackfillPlan, String> {
    let titles = load_catalog(catalog_dir, true).await?;
    let rows = load_library_rows(pool).await?;
    let mut plan = build_plan(&titles, &rows, dry_run);
    // Validate only matched assets. Probing every trailer in the catalog
    // would turn a limited repair into a full media scan.
    let mut checked = HashMap::<String, bool>::new();
    for change in &mut plan.changes {
        let mut valid = Vec::new();
        for field in change.fields.drain(..) {
            let path = Path::new(&field.to);
            let accepted = match field.field {
                "poster_path" | "backdrop_url" => completion::valid_image(path),
                "trailer_path" => {
                    if let Some(value) = checked.get(&field.to) {
                        *value
                    } else {
                        let ok = completion::trailer_ok(path, catalog_dir).await;
                        checked.insert(field.to.clone(), ok);
                        ok
                    }
                }
                _ => true,
            };
            if accepted {
                valid.push(field)
            }
        }
        change.fields = valid;
    }
    plan.changes.retain(|c| !c.fields.is_empty());
    plan.changed_rows = plan.changes.len();
    if dry_run || plan.changes.is_empty() {
        return Ok(plan);
    }
    let backup = backup_path(app_dir);
    backup_database(pool, &backup).await?;
    apply_plan(pool, &plan).await?;
    plan.backup_path = Some(backup.to_string_lossy().to_string());
    Ok(plan)
}

/// Owner-run backfill. Call with `dryRun: true` first, review the plan, then
/// call with `dryRun: false` (backs up the DB file, single transaction). Never
/// runs automatically at startup.
#[tauri::command]
pub async fn backfill_library_from_catalog(
    state: tauri::State<'_, AppState>,
    dry_run: bool,
) -> Result<BackfillPlan, String> {
    let settings = super::settings::load_settings(&state.app_dir);
    let catalog_dir = super::organizer::resolve_catalog_dir(&state.app_dir, &settings)?;
    backfill_impl(&state.pool, &catalog_dir, &state.app_dir, dry_run).await
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cinematec-backfill-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn library_pool(root: &Path) -> SqlitePool {
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(root.join("lib-owner.db"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE media_items (
                id TEXT PRIMARY KEY,
                media_type TEXT NOT NULL,
                animation_format TEXT,
                title TEXT NOT NULL,
                original_title TEXT,
                year INTEGER,
                tmdb_id INTEGER,
                poster_path TEXT,
                backdrop_url TEXT,
                trailer_path TEXT,
                genres_json TEXT,
                countries_json TEXT,
                created_at INTEGER NOT NULL DEFAULT 0
            );
             CREATE TABLE storage_drives (id TEXT PRIMARY KEY, root_path TEXT NOT NULL);",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool
    }

    async fn catalog_fixture(root: &Path) -> PathBuf {
        let catalog = root.join("catalog");
        for sub in ["media/posters", "media/banners", "media/trailers"] {
            std::fs::create_dir_all(catalog.join(sub)).unwrap();
        }
        use base64::Engine;
        let image=base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        std::fs::write(catalog.join("media/posters/poster-toy.png"), &image).unwrap();
        std::fs::write(catalog.join("media/banners/banner-toy.png"), &image).unwrap();
        crate::storage_transfer_tests::make_video(&catalog.join("media/trailers/f2m-toy.mp4"), 10);
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(catalog.join(CATALOG_DB))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE titles (
                id TEXT PRIMARY KEY, type TEXT NOT NULL, is_animation INTEGER DEFAULT 0,
                animation_type TEXT, is_anime INTEGER DEFAULT 0, anime_type TEXT,
                title_fa TEXT, title_en TEXT, title_en_norm TEXT NOT NULL,
                year INTEGER, imdb_id TEXT, tmdb_id TEXT
            );
             CREATE TABLE assets (id TEXT PRIMARY KEY, title_id TEXT, kind TEXT, file_path TEXT, status TEXT);
             CREATE TABLE trailers (id TEXT PRIMARY KEY, title_id TEXT, file_path TEXT, status TEXT);",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::raw_sql(
            "INSERT INTO titles (id, type, is_animation, animation_type, is_anime, anime_type, title_fa, title_en, title_en_norm, year, imdb_id, tmdb_id)
             VALUES ('f2m-toy', 'movie', 1, 'animation_movie', 0, NULL, 'توی', 'Toy Story', 'toy story', 2025, 'tt0114709', '862'),
                    ('f2m-sample', 'movie', 1, 'animation_movie', 0, NULL, 'نمونه', 'Sample Film', 'sample film', 2024, 'tt0000001', NULL),
                    ('f2m-anime', 'series', 1, 'animation_series', 1, 'anime_series', 'ناروتو', 'Naruto', 'naruto', 2002, 'tt0409591', '46260');
             INSERT INTO assets (id, title_id, kind, file_path, status)
             VALUES ('a1', 'f2m-toy', 'poster', 'media/posters/poster-toy.png', 'ok'),
                    ('a2', 'f2m-toy', 'banner', 'media/banners/banner-toy.png', 'ok'),
                    ('a3', 'f2m-sample', 'poster', 'media/posters/poster-toy.png', 'ok');
             INSERT INTO trailers (id, title_id, file_path, status)
             VALUES ('tr1', 'f2m-toy', 'media/trailers/f2m-toy.mp4', 'ok');",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;
        catalog
    }

    #[tokio::test]
    async fn typed_provider_rejects_cross_kind_collision() {
        let root = temp_root("wrong-kind").await;
        let pool = library_pool(&root).await;
        let catalog = catalog_fixture(&root).await;
        sqlx::query("INSERT INTO media_items(id,media_type,title,tmdb_id,created_at) VALUES ('tv','series','Toy Story',862,1)")
            .execute(&pool).await.unwrap();
        assert_eq!(
            backfill_impl(&pool, &catalog, &root, true)
                .await
                .unwrap()
                .changed_rows,
            0
        );
    }

    #[tokio::test]
    async fn explicit_id_match_fills_empty_fields_and_animation_only_when_real_run() {
        let root = temp_root("id-match").await;
        let pool = library_pool(&root).await;
        let catalog = catalog_fixture(&root).await;
        sqlx::raw_sql(
            "INSERT INTO media_items (id, media_type, animation_format, title, original_title, year, tmdb_id, poster_path, backdrop_url, trailer_path, created_at)
             VALUES ('legacy-toy', 'movie', NULL, 'توی', 'Toy Story', 2025, 862, '', NULL, '', 1);",
        )
        .execute(&pool)
        .await
        .unwrap();

        let dry = backfill_impl(&pool, &catalog, &root, true).await.unwrap();
        assert!(dry.dry_run);
        assert_eq!(dry.changed_rows, 1);
        assert_eq!(dry.matched_by_id, 1);
        assert_eq!(dry.backup_path, None);
        let change = &dry.changes[0];
        assert_eq!(change.matched_by, "tmdb_id");
        let fields: Vec<&str> = change.fields.iter().map(|f| f.field).collect();
        assert!(fields.contains(&"poster_path"));
        assert!(fields.contains(&"backdrop_url"));
        assert!(fields.contains(&"trailer_path"));
        assert!(fields.contains(&"media_type"));
        assert!(fields.contains(&"animation_format"));
        assert!(dry.changes[0]
            .fields
            .iter()
            .any(|f| f.field == "media_type" && f.to == "animation"));
        assert!(dry.changes[0]
            .fields
            .iter()
            .any(|f| f.field == "animation_format" && f.to == "movie"));

        // dry run wrote nothing
        let (media_type, format): (String, Option<String>) = sqlx::query_as(
            "SELECT media_type, animation_format FROM media_items WHERE id = 'legacy-toy'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(media_type, "movie");
        assert_eq!(format, None);

        let real = backfill_impl(&pool, &catalog, &root, false).await.unwrap();
        assert_eq!(real.changed_rows, 1);
        let backup = real.backup_path.expect("backup path must be reported");
        assert!(
            Path::new(&backup).is_file(),
            "DB backup file must exist before write"
        );

        let row = sqlx::query(
            "SELECT media_type, animation_format, poster_path, backdrop_url, trailer_path FROM media_items WHERE id = 'legacy-toy'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(opt_text(&row, "media_type").as_deref(), Some("animation"));
        assert_eq!(opt_text(&row, "animation_format").as_deref(), Some("movie"));
        assert_eq!(
            opt_text(&row, "poster_path").as_deref(),
            Some(
                catalog
                    .join("media/posters/poster-toy.png")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            opt_text(&row, "backdrop_url").as_deref(),
            Some(
                catalog
                    .join("media/banners/banner-toy.png")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert_eq!(
            opt_text(&row, "trailer_path").as_deref(),
            Some(
                catalog
                    .join("media/trailers/f2m-toy.mp4")
                    .to_string_lossy()
                    .as_ref()
            )
        );

        // Backup holds the pre-write row.
        let backup_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(&backup)
                    .read_only(true),
            )
            .await
            .unwrap();
        let backup_row = sqlx::query("SELECT media_type FROM media_items WHERE id = 'legacy-toy'")
            .fetch_one(&backup_pool)
            .await
            .unwrap();
        assert_eq!(
            opt_text(&backup_row, "media_type").as_deref(),
            Some("movie")
        );
        backup_pool.close().await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn title_year_match_fills_artwork_and_reclassifies_animation() {
        let root = temp_root("title-match").await;
        let pool = library_pool(&root).await;
        let catalog = catalog_fixture(&root).await;
        sqlx::raw_sql(
            "INSERT INTO media_items (id, media_type, animation_format, title, original_title, year, tmdb_id, poster_path, created_at)
             VALUES ('legacy-sample', 'movie', NULL, 'Sample Film', 'Sample Film', 2024, NULL, '', 2);",
        )
        .execute(&pool)
        .await
        .unwrap();

        let plan = backfill_impl(&pool, &catalog, &root, true).await.unwrap();
        let plan = if plan.changed_rows == 0 {
            backfill_impl(&pool, &catalog, &root, false).await.unwrap()
        } else {
            let dry = plan;
            assert_eq!(dry.matched_by_title, 1);
            assert_eq!(dry.matched_by_id, 0);
            assert_eq!(dry.changes[0].matched_by, "title_year_kind");
            let field_names: Vec<&str> = dry.changes[0].fields.iter().map(|f| f.field).collect();
            assert_eq!(
                field_names,
                vec!["poster_path", "media_type", "animation_format"],
                "unique title match fills artwork and aligns animation kind"
            );
            backfill_impl(&pool, &catalog, &root, false).await.unwrap()
        };
        assert_eq!(plan.changed_rows, 1);
        assert_eq!(plan.matched_by_title, 1);
        assert_eq!(plan.matched_by_id, 0);
        let change = &plan.changes[0];
        assert_eq!(change.matched_by, "title_year_kind");
        assert!(change.fields.iter().any(|f| f.field == "poster_path"));
        assert!(change
            .fields
            .iter()
            .any(|f| f.field == "media_type" && f.to == "animation"));
        assert!(change
            .fields
            .iter()
            .any(|f| f.field == "animation_format" && f.to == "movie"));

        let row = sqlx::query("SELECT media_type, animation_format, poster_path FROM media_items WHERE id = 'legacy-sample'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            opt_text(&row, "media_type").as_deref(),
            Some("animation"),
            "unique title match aligns animation movie classification"
        );
        assert_eq!(opt_text(&row, "animation_format").as_deref(), Some("movie"));
        assert!(opt_text(&row, "poster_path").is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn row_without_match_or_with_existing_values_is_untouched() {
        let root = temp_root("untouched").await;
        let pool = library_pool(&root).await;
        let catalog = catalog_fixture(&root).await;
        let keep = root.join("keep");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::copy(catalog.join("media/posters/poster-toy.png"), keep.join("poster.png")).unwrap();
        std::fs::copy(catalog.join("media/banners/banner-toy.png"), keep.join("banner.png")).unwrap();
        crate::storage_transfer_tests::make_video(&keep.join("trailer.mp4"), 10);
        let keep_poster = keep.join("poster.png").to_string_lossy().replace('\'', "''");
        let keep_banner = keep.join("banner.png").to_string_lossy().replace('\'', "''");
        let keep_trailer = keep.join("trailer.mp4").to_string_lossy().replace('\'', "''");
        sqlx::raw_sql(&format!(
            "INSERT INTO media_items (id, media_type, animation_format, title, original_title, year, tmdb_id, poster_path, backdrop_url, trailer_path, created_at)
             VALUES ('no-match', 'movie', NULL, 'Completely Different', 'Completely Different', 1999, NULL, '', NULL, '', 3),
                    ('already-full', 'animation', 'movie', 'توی', 'Toy Story', 2025, 862, '{keep_poster}', '{keep_banner}', '{keep_trailer}', 4);"
        ))
        .execute(&pool)
        .await
        .unwrap();

        let plan = backfill_impl(&pool, &catalog, &root, false).await.unwrap();
        assert_eq!(plan.changed_rows, 0, "no row should be planned");
        assert!(plan.changes.is_empty());
        assert_eq!(plan.backup_path, None, "no backup when nothing is written");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM media_items WHERE id IN ('no-match', 'already-full') AND title IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 2, "rows must never be deleted or merged");
        let row = sqlx::query("SELECT media_type, poster_path, backdrop_url, trailer_path FROM media_items WHERE id = 'already-full'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            opt_text(&row, "poster_path").as_deref(),
            Some(keep.join("poster.png").to_string_lossy().as_ref())
        );
        assert_eq!(
            opt_text(&row, "backdrop_url").as_deref(),
            Some(keep.join("banner.png").to_string_lossy().as_ref())
        );
        assert_eq!(
            opt_text(&row, "trailer_path").as_deref(),
            Some(keep.join("trailer.mp4").to_string_lossy().as_ref())
        );
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(total, 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn genre_animation_and_broken_invariant_fix_without_catalog_match() {
        let root = temp_root("genre-animation").await;
        let pool = library_pool(&root).await;
        let catalog = catalog_fixture(&root).await;
        sqlx::raw_sql(
            "INSERT INTO media_items (id, media_type, animation_format, title, original_title, year, genres_json, countries_json, created_at)
             VALUES ('genre-movie', 'movie', NULL, 'Genre Movie', 'Genre Movie', 2010, '[\"انیمیشن\"]', '[]', 1),
                    ('genre-series', 'series', NULL, 'Genre Series', 'Genre Series', 2011, '[\"Anime\"]', '[]', 2),
                    ('broken-format', 'movie', 'movie', 'Broken Format', 'Broken Format', 2012, '[]', '[]', 3),
                    ('plain-movie', 'movie', NULL, 'Plain Movie', 'Plain Movie', 2013, '[\"درام\"]', '[]', 4);",
        )
        .execute(&pool)
        .await
        .unwrap();

        let plan = backfill_impl(&pool, &catalog, &root, true).await.unwrap();
        let by_id: HashMap<&str, &BackfillChange> = plan
            .changes
            .iter()
            .map(|change| (change.media_id.as_str(), change))
            .collect();
        assert!(by_id.contains_key("genre-movie"));
        assert!(by_id.contains_key("genre-series"));
        assert!(by_id.contains_key("broken-format"));
        assert!(!by_id.contains_key("plain-movie"));
        let movie_fields: Vec<(&str, &str)> = by_id["genre-movie"]
            .fields
            .iter()
            .map(|field| (field.field, field.to.as_str()))
            .collect();
        assert!(movie_fields.contains(&("media_type", "animation")));
        assert!(movie_fields.contains(&("animation_format", "movie")));
        let series_fields: Vec<(&str, &str)> = by_id["genre-series"]
            .fields
            .iter()
            .map(|field| (field.field, field.to.as_str()))
            .collect();
        assert!(series_fields.contains(&("animation_format", "series")));
        let broken_fields: Vec<&str> = by_id["broken-format"]
            .fields
            .iter()
            .map(|field| field.field)
            .collect();
        assert_eq!(broken_fields, vec!["media_type"]);

        let applied = backfill_impl(&pool, &catalog, &root, false).await.unwrap();
        assert_eq!(applied.changed_rows, 3);
        let row = sqlx::query(
            "SELECT media_type, animation_format FROM media_items WHERE id = 'genre-series'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(opt_text(&row, "media_type").as_deref(), Some("animation"));
        assert_eq!(opt_text(&row, "animation_format").as_deref(), Some("series"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn anime_subtype_is_sticky_and_manual_override_is_respected() {
        let root = temp_root("anime-override").await;
        let pool = library_pool(&root).await;
        sqlx::raw_sql(
            "ALTER TABLE media_items ADD COLUMN is_anime INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE media_items ADD COLUMN classification_override TEXT;",
        )
        .execute(&pool)
        .await
        .unwrap();
        let catalog = catalog_fixture(&root).await;
        sqlx::raw_sql(
            "INSERT INTO media_items (id, media_type, animation_format, is_anime, classification_override, title, original_title, year, tmdb_id, genres_json, created_at)
             VALUES ('anime-row', 'series', NULL, 0, NULL, 'ناروتو', 'Naruto', 2002, 46260, '[]', 1),
                    ('override-row', 'movie', NULL, 0, 'movie', 'Override Anime', 'Override Anime', 2002, NULL, '[\"انیمه\"]', 2),
                    ('sticky-row', 'animation', 'movie', 1, NULL, 'Sticky Anime', 'Sticky Anime', 1999, NULL, '[]', 3);",
        )
        .execute(&pool)
        .await
        .unwrap();

        let dry = backfill_impl(&pool, &catalog, &root, true).await.unwrap();
        let by_id: HashMap<_, _> = dry
            .changes
            .iter()
            .map(|change| (change.media_id.as_str(), change))
            .collect();
        let anime_change = by_id.get("anime-row").expect("catalog anime match must align");
        let fields: Vec<&str> = anime_change.fields.iter().map(|f| f.field).collect();
        assert!(fields.contains(&"media_type"));
        assert!(fields.contains(&"animation_format"));
        assert!(fields.contains(&"is_anime"));
        assert!(
            !by_id.contains_key("override-row"),
            "manual override must block backfill classification"
        );
        assert!(
            !by_id.contains_key("sticky-row"),
            "stored anime must not be downgraded by missing genres"
        );

        backfill_impl(&pool, &catalog, &root, false).await.unwrap();
        let row = sqlx::query(
            "SELECT media_type, animation_format, is_anime FROM media_items WHERE id = 'anime-row'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(opt_text(&row, "media_type").as_deref(), Some("animation"));
        assert_eq!(opt_text(&row, "animation_format").as_deref(), Some("series"));
        assert_eq!(
            row.try_get::<Option<i64>, _>("is_anime").ok().flatten(),
            Some(1)
        );
        let override_row = sqlx::query(
            "SELECT media_type, animation_format, is_anime FROM media_items WHERE id = 'override-row'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(opt_text(&override_row, "media_type").as_deref(), Some("movie"));
        assert_eq!(opt_text(&override_row, "animation_format").as_deref(), None);
        assert_eq!(
            override_row
                .try_get::<Option<i64>, _>("is_anime")
                .ok()
                .flatten(),
            Some(0)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn enrich_library_view_applies_anime_and_respects_override() {
        let root = temp_root("enrich-anime").await;
        let catalog = catalog_fixture(&root).await;
        let mut catalog_title = MediaItem {
            id: "enrich-anime".into(),
            media_type: MediaType::Series,
            title: "Naruto".into(),
            original_title: Some("Naruto".into()),
            year: Some(2002),
            tmdb_id: Some(46260),
            ..Default::default()
        };
        let mut overridden = catalog_title.clone();
        overridden.id = "enrich-override".into();
        overridden.media_type = MediaType::Movie;
        overridden.genres = vec!["انیمه".into()];
        overridden.classification_override = Some(MediaKind::LiveActionMovie);
        catalog_title.genres = Vec::new();
        let mut items = vec![catalog_title, overridden];
        enrich_library_view(&catalog, &mut items).await.unwrap();
        assert_eq!(items[0].media_type, MediaType::Animation);
        assert_eq!(items[0].animation_format, Some(AnimationFormat::Series));
        assert!(items[0].is_anime);
        assert_eq!(items[1].media_type, MediaType::Movie);
        assert_eq!(items[1].animation_format, None);
        assert!(!items[1].is_anime);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Lab-only report: reads a snapshot copy and prints how the view
    /// enrichment and the backfill plan change it. Never runs in CI; paths are
    /// supplied through environment variables so no private path is committed.
    #[tokio::test]
    #[ignore = "lab dataset only: set EXOBOX_LAB_CATALOG_DIR and EXOBOX_LAB_LIBRARY_DB"]
    async fn lab_dataset_backfill_report() {
        let catalog_dir = PathBuf::from(std::env::var("EXOBOX_LAB_CATALOG_DIR").expect("catalog dir"));
        let library_db = PathBuf::from(std::env::var("EXOBOX_LAB_LIBRARY_DB").expect("library db"));
        let app_dir = PathBuf::from(std::env::var("EXOBOX_LAB_APP_DIR").unwrap_or_else(|_| library_db.parent().unwrap().to_string_lossy().to_string()));
        let apply = std::env::var("EXOBOX_LAB_APPLY").is_ok_and(|value| value == "1");
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&library_db)
            .create_if_missing(false);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();

        let mut active = crate::commands::media::fetch_library(&pool).await.unwrap();
        let before_active = active.len();
        let before_posters = active
            .iter()
            .filter(|item| {
                item.media_files
                    .as_ref()
                    .and_then(|meta| meta.poster_path.as_deref())
                    .is_some_and(|path| completion::valid_image(Path::new(path)))
            })
            .count();
        let before_trailers = active
            .iter()
            .filter(|item| {
                item.media_files
                    .as_ref()
                    .and_then(|meta| meta.trailer_path.as_deref())
                    .is_some_and(|path| trailer_file_ok(Path::new(path)))
            })
            .count();
        let before_animation = active.iter().filter(|item| item.animation_format.is_some()).count();

        enrich_library_view(&catalog_dir, &mut active).await.unwrap();
        let after_posters = active
            .iter()
            .filter(|item| {
                item.media_files
                    .as_ref()
                    .and_then(|meta| meta.poster_path.as_deref())
                    .is_some_and(|path| completion::valid_image(Path::new(path)))
            })
            .count();
        let after_trailers = active
            .iter()
            .filter(|item| {
                item.media_files
                    .as_ref()
                    .and_then(|meta| meta.trailer_path.as_deref())
                    .is_some_and(|path| trailer_file_ok(Path::new(path)))
            })
            .count();
        let after_animation = active.iter().filter(|item| item.animation_format.is_some()).count();
        let animation_movies = active
            .iter()
            .filter(|item| item.animation_format == Some(AnimationFormat::Movie))
            .count();

        let plan = backfill_impl(&pool, &catalog_dir, &app_dir, !apply).await.unwrap();
        let sample: Vec<_> = plan
            .changes
            .iter()
            .take(8)
            .map(|change| {
                serde_json::json!({
                    "mediaId": change.media_id,
                    "title": change.title,
                    "catalogId": change.catalog_id,
                    "matchedBy": change.matched_by,
                    "fields": change.fields.iter().map(|field| field.field).collect::<Vec<_>>(),
                })
            })
            .collect();
        let report = serde_json::json!({
            "catalogDir": catalog_dir,
            "libraryDb": library_db,
            "applied": apply,
            "viewEnrichment": {
                "activeItems": before_active,
                "posterAvailableBefore": before_posters,
                "posterAvailableAfter": after_posters,
                "trailerAvailableBefore": before_trailers,
                "trailerAvailableAfter": after_trailers,
                "animationClassifiedBefore": before_animation,
                "animationClassifiedAfter": after_animation,
                "animationMoviesAfter": animation_movies,
            },
            "backfill": {
                "dryRun": plan.dry_run,
                "scanned": plan.scanned,
                "changedRows": plan.changed_rows,
                "matchedById": plan.matched_by_id,
                "matchedByTitle": plan.matched_by_title,
                "backupPath": plan.backup_path,
                "sample": sample,
            },
        });
        let text = serde_json::to_string_pretty(&report).unwrap();
        if let Ok(path) = std::env::var("EXOBOX_LAB_REPORT") {
            std::fs::write(path, &text).unwrap();
        }
        println!("LAB_REPORT={text}");
        pool.close().await;
    }
}
