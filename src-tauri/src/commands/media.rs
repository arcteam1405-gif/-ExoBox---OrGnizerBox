//! CRUD آرشیو و جستجوی فیلترشده در SQLite.
//!
//! پایگاه‌داده منبع حقیقت است: رابط کاربری کل آرشیو را می‌خواند و پس از هر تغییر
//! با `save_library` در یک تراکنش اتمیک ذخیره می‌کند.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use sqlx::sqlite::SqliteRow;
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};
use uuid::Uuid;

use crate::models::*;
use crate::state::{db_error, AppState};
use super::organizer::identity;
use super::organizer::series;

fn s(row: &SqliteRow, name: &str) -> String {
    row.try_get::<String, _>(name).unwrap_or_default()
}

fn os(row: &SqliteRow, name: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(name).ok().flatten()
}

fn i(row: &SqliteRow, name: &str) -> i64 {
    row.try_get::<i64, _>(name).unwrap_or(0)
}

fn oi(row: &SqliteRow, name: &str) -> Option<i64> {
    row.try_get::<Option<i64>, _>(name).ok().flatten()
}

fn f(row: &SqliteRow, name: &str) -> f64 {
    row.try_get::<f64, _>(name).unwrap_or(0.0)
}

fn json_vec<T: serde::de::DeserializeOwned>(raw: Option<String>) -> Vec<T> {
    raw.and_then(|value| serde_json::from_str::<Vec<T>>(&value).ok())
        .unwrap_or_default()
}

/// عنوان نرمال‌شده برای تطبیق قطعی: حروف کوچک، بدون علائم و فاصله اضافی.
pub fn normalize_title(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut last_space = true;
    for ch in value.chars() {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        let keep = lower.is_alphanumeric() || ('\u{0600}'..='\u{06FF}').contains(&lower);
        if keep {
            out.push(lower);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

const ANIMATION_GENRE_TERMS: [&str; 8] = [
    "انیمیشن", "پویانمایی", "کارتون", "انیمه", "animation", "animated", "cartoon", "anime",
];
const ANIME_GENRE_TERMS: [&str; 2] = ["انیمه", "anime"];

fn normalize_genre_term(genre: &str) -> String {
    genre
        .trim()
        .replace(['\u{064A}', '\u{0649}'], "ی")
        .replace('\u{0643}', "ک")
        .to_lowercase()
}

/// True when any structured genre marks the title as animation (Persian or
/// English spelling variants included). Never consults titles or plot text.
pub fn is_animation_genre(genres: &[String]) -> bool {
    genres.iter().any(|genre| {
        let value = normalize_genre_term(genre);
        ANIMATION_GENRE_TERMS
            .iter()
            .any(|term| value.contains(term))
    })
}

/// True when a structured genre explicitly marks the title as anime.
pub fn is_anime_genre(genres: &[String]) -> bool {
    genres.iter().any(|genre| {
        let value = normalize_genre_term(genre);
        ANIME_GENRE_TERMS.iter().any(|term| value.contains(term))
    })
}

/// همه شواهد ساختاریافته‌ای که در کلاس‌بندی شش‌گانه استفاده می‌شوند.
/// کشور مبدأ، نام فایل، عنوان و خلاصه داستان عمداً در این ساختار نیستند.
#[derive(Debug, Clone, Default)]
pub struct ClassificationInput<'a> {
    pub media_type: &'a str,
    pub animation_format: Option<&'a str>,
    pub is_anime: bool,
    pub genres: &'a [String],
    pub catalog_is_animation: bool,
    pub catalog_is_anime: bool,
    pub catalog_series: bool,
    pub override_kind: Option<MediaKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classification {
    pub media_type: MediaType,
    pub animation_format: Option<AnimationFormat>,
    pub is_anime: bool,
    pub overridden: bool,
}

/// کلاس‌بندی نهایی شش‌گانه: اصلاح دستی بر همه چیز اولویت دارد؛ انیمیشن (و
/// انیمه) قبلی هرگز با ژانر ناقص یا خالی به live-action تنزل نمی‌کند.
pub fn resolve_classification(input: &ClassificationInput<'_>) -> Classification {
    if let Some(kind) = input.override_kind {
        let (media_type, animation_format, is_anime) = kind.parts();
        return Classification {
            media_type,
            animation_format,
            is_anime,
            overridden: true,
        };
    }
    let stored_type = input.media_type.trim().to_ascii_lowercase();
    let explicit_format = input
        .animation_format
        .and_then(AnimationFormat::from_db);
    let stored_animation =
        stored_type == "animation" || explicit_format.is_some() || input.is_anime;
    let genre_animation = is_animation_genre(input.genres);
    let genre_anime = is_anime_genre(input.genres);
    let is_animation = stored_animation
        || genre_animation
        || input.catalog_is_animation
        || input.catalog_is_anime;
    if !is_animation {
        let media_type = if stored_type == "series" {
            MediaType::Series
        } else {
            MediaType::Movie
        };
        return Classification {
            media_type,
            animation_format: None,
            is_anime: false,
            overridden: false,
        };
    }
    let format = if let Some(format) = explicit_format {
        format
    } else if input.catalog_is_animation || input.catalog_is_anime {
        if input.catalog_series {
            AnimationFormat::Series
        } else {
            AnimationFormat::Movie
        }
    } else if stored_type == "series" {
        AnimationFormat::Series
    } else {
        AnimationFormat::Movie
    };
    let is_anime = input.is_anime || genre_anime || input.catalog_is_anime;
    Classification {
        media_type: MediaType::Animation,
        animation_format: Some(format),
        is_anime,
        overridden: false,
    }
}

/// Single shared animation classifier used by persistence and backfill.
/// Returns canonical `(media_type, animation_format)` strings when the row is
/// animation; explicit formats always win over inferred ones.
pub fn classify_animation(
    media_type: &str,
    animation_format: Option<&str>,
    genres: &[String],
) -> Option<(String, String)> {
    let resolved = resolve_classification(&ClassificationInput {
        media_type,
        animation_format,
        genres,
        ..Default::default()
    });
    if resolved.media_type != MediaType::Animation {
        return None;
    }
    Some((
        "animation".to_string(),
        resolved
            .animation_format
            .unwrap_or(AnimationFormat::Movie)
            .as_str()
            .to_string(),
    ))
}

pub fn normalize_media_kind(
    media_type: MediaType,
    animation_format: Option<AnimationFormat>,
    genres: &[String],
) -> (MediaType, Option<AnimationFormat>) {
    let resolved = resolve_classification(&ClassificationInput {
        media_type: media_type.as_str(),
        animation_format: animation_format.map(|format| format.as_str()),
        genres,
        ..Default::default()
    });
    (resolved.media_type, resolved.animation_format)
}

const COUNTRY_ALIASES: [(&str, &str); 20] = [
    ("بریتانیا", "انگلستان"),
    ("UK", "انگلستان"),
    ("uk", "انگلستان"),
    ("United Kingdom", "انگلستان"),
    ("Colombia", "کلمبیا"),
    ("Malaysia", "مالزی"),
    ("Kenya", "کنیا"),
    ("Estonia", "استونی"),
    ("Singapore", "سنگاپور"),
    ("Indonesia", "اندونزی"),
    ("South Africa", "آفریقای جنوبی"),
    ("Croatia", "کرواسی"),
    ("Morocco", "مراکش"),
    ("هندوستان", "هند"),
    ("هنگ‌کنگ", "هنگ کنگ"),
    ("Czech Republic", "چک"),
    ("Luxembourg", "لوکزامبورگ"),
    ("United Arab Emirates", "امارات"),
    ("Iceland", "ایسلند"),
    ("United States", "آمریکا"),
];

/// Canonical country folder label shared between persistence and backfill.
pub fn normalize_country_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    COUNTRY_ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(trimmed))
        .map(|(_, canonical)| (*canonical).to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

pub fn normalize_country_list(countries: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for country in countries {
        let normalized = normalize_country_name(country);
        if !normalized.is_empty() && !out.iter().any(|existing| existing == &normalized) {
            out.push(normalized);
        }
    }
    out
}

/// Explicit Iranian-production evidence in titles or synopsis. Persian text
/// alone, or a plot mentioning Iran as a setting, is intentionally not enough.
pub fn has_iran_country_evidence(
    title: &str,
    original_title: Option<&str>,
    overview: &str,
) -> bool {
    const PRODUCTION_WORDS: [&str; 9] = [
        "فیلم",
        "سریال",
        "اثر",
        "انیمیشن",
        "محصول",
        "تولید",
        "کارگردان",
        "ساخته",
        "سینمای",
    ];
    const DIRECT_PHRASES: [&str; 3] = ["محصول ایران", "تولید ایران", "ساخت ایران"];
    for text in [title, original_title.unwrap_or(""), overview] {
        if text.to_lowercase().contains("iranian") || text.trim_start().starts_with("ایرانی") {
            return true;
        }
        if DIRECT_PHRASES.iter().any(|phrase| text.contains(phrase)) {
            return true;
        }
        let mut search_start = 0;
        while let Some(pos) = text[search_start..].find("ایرانی") {
            let absolute = search_start + pos;
            let start = text[..absolute]
                .char_indices()
                .rev()
                .take(40)
                .last()
                .map(|(index, _)| index)
                .unwrap_or(0);
            let prefix = &text[start..absolute];
            if PRODUCTION_WORDS.iter().any(|word| prefix.contains(word)) {
                return true;
            }
            search_start = absolute + "ایرانی".len();
        }
    }
    false
}

pub fn country_list_or_inferred(
    countries: &[String],
    title: &str,
    original_title: Option<&str>,
    overview: &str,
) -> Vec<String> {
    let normalized = normalize_country_list(countries);
    if !normalized.is_empty() {
        return normalized;
    }
    if has_iran_country_evidence(title, original_title, overview) {
        vec!["ایران".to_string()]
    } else {
        Vec::new()
    }
}

fn is_series_like(item: &MediaItem) -> bool {
    item.media_type == MediaType::Series
        || (item.media_type == MediaType::Animation
            && item.animation_format == Some(AnimationFormat::Series))
}

/// تعداد قسمت‌های ثبت‌شده از پوشه‌های فصل.
pub fn recorded_episodes(item: &MediaItem) -> i64 {
    item.seasons.iter().map(|season| season.episode_count as i64).sum()
}

/// اگر تعداد قسمت‌های ثبت‌شده از تعداد اعلام‌شده در متادیتا کمتر باشد،
/// سریال ناقص است و باید در صف بازبینی بماند.
pub fn missing_episodes(item: &MediaItem) -> bool {
    let expected = item.episodes_count.unwrap_or(0);
    is_series_like(item) && expected > 0 && recorded_episodes(item) < expected
}

/// آیا این دو رکورد واقعاً یک اثر هستند؟ (شناسه TMDb، مسیر، یا عنوان+سال+نوع)
fn clean_path_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.trim_end_matches(['\\', '/']).replace('\\', "/").to_lowercase())
}

fn series_identity_of(item: &MediaItem) -> Option<String> {
    let fallback = item
        .original_title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(item.title.as_str());
    identity::series_identity_key(item.series_id.as_deref(), Some(fallback), item.year)
}

fn file_identity_of(item: &MediaItem) -> String {
    identity::file_identity_key(
        item.source_path.as_deref(),
        item.media_files
            .as_ref()
            .and_then(|meta| meta.primary_file_path.as_deref()),
        item.media_files
            .as_ref()
            .and_then(|meta| meta.primary_file_name.as_deref()),
        None,
        Some(item.id.as_str()),
    )
    .unwrap_or_default()
}

fn source_key(item: &MediaItem) -> Option<String> {
    clean_path_text(item.source_path.as_deref().or_else(||
        item.media_files.as_ref()?.source_path_hint.as_deref()))
}

fn identity_matches(left: &MediaItem, right: &MediaItem) -> bool {
    if is_series_like(left) != is_series_like(right) { return false; }
    if matches!((left.tmdb_id, right.tmdb_id), (Some(a), Some(b)) if a>0 && b>0 && a!=b) {
        return false;
    }
    if matches!((left.year,right.year),(Some(a),Some(b)) if a!=b) { return false; }
    let left_source = source_key(left);
    let right_source = source_key(right);
    // Two different physical source files are never the same library record,
    // even when they live in one series folder or share title/year/type.
    if let (Some(a), Some(b)) = (left_source.as_deref(), right_source.as_deref()) {
        if a != b {
            return false;
        }
    }
    let left_primary = left
        .media_files
        .as_ref()
        .and_then(|meta| meta.primary_file_path.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.replace('\\', "/").to_lowercase());
    let right_primary = right
        .media_files
        .as_ref()
        .and_then(|meta| meta.primary_file_path.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.replace('\\', "/").to_lowercase());
    if let (Some(a), Some(b)) = (left_primary.as_deref(), right_primary.as_deref()) {
        if a != b {
            return false;
        }
    }
    // Stage C: the physical file name is file evidence too. Two distinct
    // files with the same title/year keep their own records.
    let left_name = left
        .media_files
        .as_ref()
        .and_then(|meta| meta.primary_file_name.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_lowercase);
    let right_name = right
        .media_files
        .as_ref()
        .and_then(|meta| meta.primary_file_name.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_lowercase);
    if let (Some(a), Some(b)) = (left_name.as_deref(), right_name.as_deref()) {
        if a != b {
            return false;
        }
    }

    // Series → Season → Episode → File identity. A different series, season or
    // episode is never merged because of a shared title or year. Unnumbered
    // files and extras keep a per-file episode key.
    if is_series_like(left) && is_series_like(right) {
        if matches!((&left.episode_date,&right.episode_date),(Some(a),Some(b)) if a != b) {
            return false;
        }
        let coverage = |v:&MediaItem| v.episode_numbers.iter().flatten().copied()
            .chain(v.episode_number).collect::<HashSet<_>>();
        let (a,b) = (coverage(left),coverage(right));
        if !a.is_empty() && !b.is_empty() && a!=b { return false; }
        let left_series = series_identity_of(left);
        let right_series = series_identity_of(right);
        if let (Some(a), Some(b)) = (left_series.as_deref(), right_series.as_deref()) {
            if a != b {
                return false;
            }
        }
        let left_role = left.media_role.as_deref().map(str::trim).unwrap_or_default();
        let right_role = right
            .media_role
            .as_deref()
            .map(str::trim)
            .unwrap_or_default();
        let left_has_episode = left_role == "episode"
            || left.season_number.is_some()
            || left.episode_number.is_some();
        let right_has_episode = right_role == "episode"
            || right.season_number.is_some()
            || right.episode_number.is_some();
        if left_has_episode != right_has_episode { return false; }
        if left_has_episode && right_has_episode {
            let left_episode = identity::episode_identity_key(
                left_series.as_deref().unwrap_or("unknown"),
                left.season_number,
                left.episode_number,
                Some(left_role),
                &file_identity_of(left),
            );
            let right_episode = identity::episode_identity_key(
                right_series.as_deref().unwrap_or("unknown"),
                right.season_number,
                right.episode_number,
                Some(right_role),
                &file_identity_of(right),
            );
            if left_episode != right_episode {
                return false;
            }
        }
    }

    // Only after distinct files have been ruled out may a shared TMDb id make
    // two records the same title (legacy merged rows).
    if let (Some(a), Some(b)) = (left.tmdb_id, right.tmdb_id) {
        if a > 0 && a == b {
            return true;
        }
    }

    // A path hint can be stale or shared between two imports. Different
    // explicit titles require independent confirmation before merging.
    let left_title = normalize_title(&left.title);
    if left_title.is_empty() || left_title != normalize_title(&right.title) { return false; }
    if left_source.is_some() && left_source == right_source { return true; }
    if left_primary.is_some() && left_primary == right_primary {return true;}
    // A folder may contain multiple editions or unrelated films.
    if left.year.is_none() || right.year.is_none() {return false;}
    left.media_type == right.media_type
        && left.year.unwrap_or(0) == right.year.unwrap_or(0)
}

/// ادغام دو رکورد از یک اثر: فیلدهای خالی پر می‌شوند و مسیرهای واقعی روی دیسک
/// هرگز با مقدار خالی یا قدیمی بازنویسی نمی‌شوند.
fn merge_media(base: &MediaItem, incoming: &MediaItem) -> MediaItem {
    let mut merged = incoming.clone();
    merged.id = base.id.clone();
    merged.created_at = base.created_at;
    merged.custom_order = base.custom_order;
    merged.notes = base.notes.clone().or(merged.notes);
    merged.episode_numbers = base.episode_numbers.clone().or(merged.episode_numbers);
    merged.episode_date = base.episode_date.clone().or(merged.episode_date);
    merged.drive_id = base.drive_id.clone().or(merged.drive_id);
    merged.organization_status = base.organization_status.clone().or(merged.organization_status);
    merged.media_type = base.media_type;
    merged.animation_format = base.animation_format.or(merged.animation_format);
    merged.is_anime = base.is_anime || merged.is_anime;
    merged.classification_override = base
        .classification_override
        .or(merged.classification_override);
    if !base.title.trim().is_empty() { merged.title.clone_from(&base.title); }
    if base.original_title.is_some() { merged.original_title.clone_from(&base.original_title); }
    if base.rating > 0.0 { merged.rating = base.rating; }
    if !base.overview.trim().is_empty() { merged.overview.clone_from(&base.overview); }
    if !base.director.trim().is_empty() { merged.director.clone_from(&base.director); }
    if !base.cast.is_empty() { merged.cast.clone_from(&base.cast); }
    if !base.genres.is_empty() { merged.genres.clone_from(&base.genres); }
    if !base.countries.is_empty() { merged.countries.clone_from(&base.countries); }

    let blank = |value: Option<&str>| value.map(str::trim).filter(|item| item.is_empty()).is_some()
        || value.is_none();

    if merged.title.trim().is_empty() {
        merged.title = base.title.clone();
    }
    if blank(merged.original_title.as_deref()) {
        merged.original_title = base.original_title.clone();
    }
    if merged.year.is_none() {
        merged.year = base.year;
    }
    if merged.rating <= 0.0 {
        merged.rating = base.rating;
    }
    if merged.runtime.is_none() {
        merged.runtime = base.runtime;
    }
    if merged.seasons_count.is_none() {
        merged.seasons_count = base.seasons_count;
    }
    if merged.episodes_count.is_none() {
        merged.episodes_count = base.episodes_count;
    }
    if merged.director.trim().is_empty() {
        merged.director = base.director.clone();
    }
    if merged.cast.is_empty() {
        merged.cast = base.cast.clone();
    }
    if merged.genres.is_empty() {
        merged.genres = base.genres.clone();
    }
    if merged.countries.is_empty() {
        merged.countries = base.countries.clone();
    }
    if merged.overview.trim().is_empty() {
        merged.overview = base.overview.clone();
    }
    if merged.poster_url.trim().is_empty() {
        merged.poster_url = base.poster_url.clone();
    }
    if blank(merged.backdrop_url.as_deref()) {
        merged.backdrop_url = base.backdrop_url.clone();
    }
    if merged.trailer_url.trim().is_empty() {
        merged.trailer_url = base.trailer_url.clone();
    }
    if blank(merged.age_rating.as_deref()) {
        merged.age_rating = base.age_rating.clone();
    }
    merged.is_kids = super::local_assets::resolve_kids(
        merged.age_rating.as_deref(), merged.is_kids || base.is_kids,
    );
    if merged.tmdb_id.is_none() {
        merged.tmdb_id = base.tmdb_id;
    }
    // Stage C: an incomplete payload never erases stored series identity.
    if blank(merged.series_id.as_deref()) {
        merged.series_id = base.series_id.clone();
    }
    if merged.season_number.is_none() {
        merged.season_number = base.season_number;
    }
    if merged.episode_number.is_none() {
        merged.episode_number = base.episode_number;
    }
    if blank(merged.episode_title.as_deref()) {
        merged.episode_title = base.episode_title.clone();
    }
    if blank(merged.media_role.as_deref()) {
        merged.media_role = base.media_role.clone();
    }

    merged.target_folder_path = keep_path(
        merged.target_folder_path.as_deref(),
        base.target_folder_path.as_deref(),
    );
    merged.source_path = keep_path(merged.source_path.as_deref(), base.source_path.as_deref());

    let base_meta = base.media_files.clone().unwrap_or_default();
    let mut meta = merged.media_files.clone().unwrap_or_default();
    meta.primary_file_path = keep_path(
        meta.primary_file_path.as_deref(),
        base_meta.primary_file_path.as_deref(),
    );
    meta.poster_path = keep_path(
        meta.poster_path.as_deref(),
        base_meta.poster_path.as_deref(),
    );
    meta.trailer_path = keep_path(
        meta.trailer_path.as_deref(),
        base_meta.trailer_path.as_deref(),
    );
    meta.metadata_path = keep_path(
        meta.metadata_path.as_deref(),
        base_meta.metadata_path.as_deref(),
    );
    meta.source_path_hint = keep_path(
        meta.source_path_hint.as_deref(),
        base_meta.source_path_hint.as_deref(),
    );
    if meta.primary_file_name.is_none() {
        meta.primary_file_name = base_meta.primary_file_name.clone();
    }
    if meta.format.is_none() {
        meta.format = base_meta.format.clone();
    }
    if meta.total_size_bytes.unwrap_or(0) == 0 {
        meta.total_size_bytes = base_meta.total_size_bytes;
    }
    let has_meta = meta.primary_file_name.is_some()
        || meta.total_size_bytes.unwrap_or(0) > 0
        || meta.primary_file_path.is_some()
        || meta.source_path_hint.is_some()
        || meta.poster_path.is_some()
        || meta.trailer_path.is_some()
        || meta.metadata_path.is_some();
    merged.media_files = if has_meta { Some(meta) } else { None };

    let mut seasons = merged.seasons.clone();
    for base_season in base.seasons.iter() {
        if let Some(existing) = seasons
            .iter_mut()
            .find(|season| season.season_number == base_season.season_number)
        {
            existing.folder_path = keep_path(
                existing.folder_path.as_deref(),
                base_season.folder_path.as_deref(),
            );
            let merged_files = series::merge_episode_files(
                base_season.episode_files.as_deref().unwrap_or(&[]),
                existing.episode_files.as_deref().unwrap_or(&[]),
            );
            existing.episode_count = series::merge_episode_count(
                base_season.episode_count,
                existing.episode_count,
                merged_files.len(),
            );
            existing.episode_files = if merged_files.is_empty() {
                None
            } else {
                Some(merged_files)
            };
            if existing.folder_name.is_none() {
                existing.folder_name = base_season.folder_name.clone();
            }
        } else {
            seasons.push(base_season.clone());
        }
    }
    if !seasons.is_empty() {
        seasons.sort_by_key(|season| season.season_number);
        merged.seasons_count = Some(seasons.len() as i64);
        merged.seasons = seasons;
    }

    let base_moved = base.organization_status.as_deref() == Some("moved")
        && base
            .target_folder_path
            .as_deref()
            .map(|path| std::path::Path::new(path.trim()).is_dir())
            .unwrap_or(false);
    if base_moved {
        merged.organization_status = Some("moved".to_string());
        if merged.target_folder_path.is_none() {
            merged.target_folder_path = base.target_folder_path.clone();
        }
    }

    merged.needs_review = merged.needs_review || missing_episodes(&merged);
    merged
}

/// حذف تکراری‌ها: دو رکورد با یک هویت یکی می‌شوند و مسیرهای واقعی حفظ می‌شوند.
fn match_bucket(item:&MediaItem) -> String {
    if let Some(path)=source_key(item) { return format!("source:{path}"); }
    if let Some(id)=item.tmdb_id.filter(|n| *n>0) {
        return format!("provider:{}:{id}",is_series_like(item));
    }
    format!("title:{}:{:?}:{}",is_series_like(item),item.year,normalize_title(&item.title))
}

fn dedupe_items(items: &[MediaItem], existing: &[MediaItem]) -> Vec<MediaItem> {
    let ids:HashSet<&str> = existing.iter().map(|m|m.id.as_str()).collect();
    let mut stored:HashMap<String,Vec<&MediaItem>>=HashMap::new();
    for row in existing { stored.entry(match_bucket(row)).or_default().push(row); }
    let mut result:Vec<MediaItem>=Vec::new();
    let mut positions:HashMap<String,usize>=HashMap::new();
    let mut buckets:HashMap<String,Vec<usize>>=HashMap::new();
    let mut pathless=HashMap::<String,Vec<usize>>::new();
    for item in items {
        let key=match_bucket(item);
        let title_key = format!("{}:{:?}",normalize_title(&item.title),item.year);
        let already_stored = ids.contains(item.id.as_str());
        let mut next = item.clone();
        if !already_stored {
            let mut candidates=stored.get(&key).into_iter().flatten().filter(|base|identity_matches(base,item));
            if let Some(base)=candidates.next() {
                if candidates.next().is_none() {next=merge_media(base,item);}
            }
        }
        let index = positions.get(&next.id).copied().or_else(|| {
            if already_stored {return None;}
            buckets.get(&key).into_iter().flatten().chain(pathless.get(&title_key).into_iter().flatten()).copied().find(|&i|identity_matches(&result[i],&next))
        });
        if let Some(i)=index {
            // The latest explicit synopsis wins only inside a fresh import batch.
            // An existing stored manual synopsis always has priority.
            let fresh = !ids.contains(result[i].id.as_str());
            result[i]=merge_media(&result[i],&next);
            if fresh && !next.overview.trim().is_empty() {
                result[i].overview = next.overview.clone();
            }
        } else {
            if source_key(&next).is_none() {
                pathless.entry(title_key).or_default().push(result.len());
            }
            positions.insert(next.id.clone(), result.len());
            buckets.entry(key).or_default().push(result.len());
            result.push(next);
        }
    }
    result
}

pub fn row_to_media(row: &SqliteRow) -> MediaItem {
    let media_files = {
        let format = os(row, "media_format");
        let primary = os(row, "primary_file_name");
        let total = i(row, "total_size_bytes").max(0) as u64;
        let source = os(row, "source_path");
        let primary_file_path = os(row, "primary_file_path");
        let poster_path = os(row, "poster_path");
        let trailer_path = os(row, "trailer_path");
        let metadata_path = os(row, "metadata_path");
        if format.is_none()
            && primary.is_none()
            && total == 0
            && source.is_none()
            && primary_file_path.is_none()
            && poster_path.is_none()
            && trailer_path.is_none()
            && metadata_path.is_none()
        {
            None
        } else {
            Some(MediaFileMeta {
                primary_file_name: primary,
                total_size_bytes: Some(total),
                format,
                source_path_hint: source,
                season_folders_count: None,
                imported_at: Some(i(row, "created_at")),
                primary_file_path,
                poster_path,
                poster_state: None,
                trailer_path,
                trailer_state: None,
                metadata_path,
            })
        }
    };

    MediaItem {
        id: s(row, "id"),
        media_type: MediaType::from_db(&s(row, "media_type")),
        animation_format: os(row, "animation_format")
            .and_then(|raw| AnimationFormat::from_db(&raw)),
        title: s(row, "title"),
        original_title: os(row, "original_title"),
        year: oi(row, "year"),
        rating: f(row, "rating"),
        age_rating: os(row, "age_rating"),
        is_kids: super::local_assets::resolve_kids(
            os(row, "age_rating").as_deref(), i(row, "is_kids") != 0,
        ),
        needs_review: i(row, "needs_review") != 0,
        runtime: oi(row, "runtime"),
        seasons_count: oi(row, "seasons_count"),
        episodes_count: oi(row, "episodes_count"),
        seasons: Vec::new(),
        director: s(row, "director"),
        cast: Vec::new(),
        genres: json_vec(os(row, "genres_json")),
        countries: json_vec(os(row, "countries_json")),
        overview: s(row, "overview"),
        poster_url: s(row, "poster_url"),
        backdrop_url: os(row, "backdrop_url"),
        trailer_url: s(row, "trailer_url"),
        folder_name: os(row, "folder_name"),
        source_html_name: os(row, "source_html_name"),
        media_files,
        source_path: os(row, "source_path"),
        drive_id: os(row, "drive_id"),
        target_folder_path: os(row, "target_folder_path"),
        organization_status: Some(s(row, "organization_status")),
        tmdb_id: oi(row, "tmdb_id"),
        custom_order: i(row, "custom_order"),
        notes: os(row, "notes"),
        series_id: os(row, "series_id"),
        season_number: oi(row, "season_number"),
        episode_number: oi(row, "episode_number"),
        episode_numbers: os(row, "episode_numbers_json").and_then(|v|serde_json::from_str(&v).ok()),
        episode_date: os(row, "episode_date"),
        episode_title: os(row, "episode_title"),
        media_role: os(row, "media_role"),
        is_anime: i(row, "is_anime") != 0,
        classification_override: os(row, "classification_override")
            .and_then(|raw| MediaKind::from_db(&raw)),
        created_at: i(row, "created_at"),
    }
}

pub(crate) async fn attach_relations(pool: &SqlitePool, items: &mut [MediaItem]) -> Result<(), String> {
    let mut conn = pool.acquire().await.map_err(db_error)?;
    attach_relations_on(&mut conn,items).await
}

pub(super) async fn attach_relations_on(conn:&mut sqlx::SqliteConnection,items:&mut [MediaItem])-> Result<(),String>{
    if items.is_empty() {return Ok(());}
    let ids = serde_json::to_string(&items.iter().map(|m|&m.id).collect::<Vec<_>>()).map_err(|e|e.to_string())?;
    let mut seasons_by_media: HashMap<String, Vec<SeasonInfo>> = HashMap::new();
    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT media_id, season_number, episode_count, folder_name, episode_files_json, folder_path FROM seasons");
    query.push(" WHERE media_id IN (SELECT value FROM json_each(").push_bind(&ids).push("))");
    query.push(" ORDER BY media_id ASC, season_number ASC");
    let season_rows=query.build().fetch_all(&mut *conn).await.map_err(db_error)?;
    for row in season_rows.iter() {
        let media_id = s(row, "media_id");
        let files: Vec<String> = json_vec(os(row, "episode_files_json"));
        seasons_by_media
            .entry(media_id)
            .or_default()
            .push(SeasonInfo {
                season_number: i(row, "season_number").max(0) as u32,
                episode_count: i(row, "episode_count").max(0) as u32,
                folder_name: os(row, "folder_name"),
                episode_files: if files.is_empty() { None } else { Some(files) },
                folder_path: os(row, "folder_path"),
            });
    }

    let mut cast_by_media: HashMap<String, Vec<CastMember>> = HashMap::new();
    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT mc.media_id AS media_id, a.name AS name, mc.character_name AS character_name
         FROM media_cast mc JOIN actors a ON a.id = mc.actor_id");
    query.push(" WHERE mc.media_id IN (SELECT value FROM json_each(").push_bind(&ids).push("))");
    query.push(" ORDER BY mc.media_id ASC, mc.cast_order ASC");
    let cast_rows=query.build().fetch_all(&mut *conn).await.map_err(db_error)?;
    for row in cast_rows.iter() {
        cast_by_media
            .entry(s(row, "media_id"))
            .or_default()
            .push(CastMember {
                name: s(row, "name"),
                character: os(row, "character_name"),
            });
    }

    for item in items.iter_mut() {
        let seasons = seasons_by_media.remove(&item.id).unwrap_or_default();
        if !seasons.is_empty() {
            let total: i64 = seasons.iter().map(|season| season.episode_count as i64).sum();
            // تعداد اعلام‌شده متادیتا حفظ می‌شود تا کمبود قسمت قابل تشخیص بماند.
            if item.seasons_count.is_none() {
                item.seasons_count = Some(seasons.len() as i64);
            }
            if item.episodes_count.is_none() && total > 0 {
                item.episodes_count = Some(total);
            }
            item.seasons = seasons;
        }
        item.cast = cast_by_media.remove(&item.id).unwrap_or_default();
    }

    Ok(())
}

/// Full archive view: includes records hidden from the active library because
/// all their verified files are missing. Used for dedupe, upsert, and export.
pub async fn fetch_library_including_inactive(
    pool: &SqlitePool,
) -> Result<Vec<MediaItem>, String> {
    let rows = sqlx::query("SELECT * FROM media_items ORDER BY custom_order ASC, created_at ASC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;

    let mut items: Vec<MediaItem> = rows.iter().map(row_to_media).collect();
    attach_relations(pool, &mut items).await?;
    Ok(items)
}

/// Active library view. Records whose files are all confirmed missing have
/// `library_health_records.active_in_library = 0` and are excluded here. The
/// original `media_items` row stays intact and remains available through
/// Library Health / Recovery and `fetch_library_including_inactive`.
pub async fn fetch_library(pool: &SqlitePool) -> Result<Vec<MediaItem>, String> {
    let rows = sqlx::query(
        "SELECT m.* FROM media_items m
         WHERE NOT EXISTS (
             SELECT 1 FROM library_health_records r
             WHERE r.media_id = m.id AND r.active_in_library = 0
         )
         ORDER BY m.custom_order ASC, m.created_at ASC",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;

    let mut items: Vec<MediaItem> = rows.iter().map(row_to_media).collect();
    attach_relations(pool, &mut items).await?;
    Ok(items)
}

pub async fn load_item(pool: &SqlitePool, media_id: &str) -> Result<MediaItem, String> {
    let row = sqlx::query("SELECT * FROM media_items WHERE id = ?")
        .bind(media_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?
        .ok_or_else(|| format!("اثر با شناسه «{media_id}» پیدا نشد."))?;

    let mut items = vec![row_to_media(&row)];
    attach_relations(pool, &mut items).await?;
    Ok(items.remove(0))
}

/// مسیرهای ثبت‌شده توسط Rust (دیسک واقعی) برای یک اثر.
///
/// رابط کاربری ممکن است وضعیت قدیمی در حافظه داشته باشد؛ این ساختار جلوی
/// پاک‌شدن مسیرهای معتبر منتقل‌شده با `save_library` را می‌گیرد.
#[derive(Debug, Default, Clone)]
struct StoredPaths {
    organization_status: Option<String>,
    target_folder_path: Option<String>,
    primary_file_path: Option<String>,
    poster_path: Option<String>,
    trailer_path: Option<String>,
    metadata_path: Option<String>,
    age_rating: Option<String>,
    is_kids: bool,
    needs_review: bool,
    /// Stage C: stored series identity survives an incomplete payload.
    series_id: Option<String>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
    episode_title: Option<String>,
    media_role: Option<String>,
    /// Existing classification stays sticky unless a manual override replaces it.
    media_type: MediaType,
    animation_format: Option<AnimationFormat>,
    is_anime: bool,
    classification_override: Option<MediaKind>,
    seasons: HashMap<i64, Option<String>>,
}

/// یک مسیر را انتخاب می‌کند: مقدار تازه اگر روی دیسک باشد، وگرنه مقدار ذخیره‌شدهٔ
/// معتبر. این کار منبع حقیقت را Rust/SQLite نگه می‌دارد.
fn keep_path(incoming: Option<&str>, stored: Option<&str>) -> Option<String> {
    let clean = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let incoming = clean(incoming);
    let stored = clean(stored);

    match (incoming, stored) {
        (None, stored) => stored,
        (Some(incoming), None) => Some(incoming),
        (Some(incoming), Some(stored)) => {
            if incoming == stored {
                return Some(incoming);
            }
            let incoming_exists = std::path::Path::new(&incoming).exists();
            let stored_exists = std::path::Path::new(&stored).exists();
            if incoming_exists || !stored_exists {
                Some(incoming)
            } else {
                Some(stored)
            }
        }
    }
}

async fn load_stored_paths(
    conn: &mut sqlx::SqliteConnection, id: Option<&str>,
) -> Result<HashMap<String, StoredPaths>, String> {
    let mut map: HashMap<String, StoredPaths> = HashMap::new();
    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT id, organization_status, target_folder_path, primary_file_path, poster_path,
                trailer_path, metadata_path, age_rating, is_kids, needs_review,
                series_id, season_number, episode_number, episode_title, media_role,
                media_type, animation_format, is_anime, classification_override
         FROM media_items");
    if let Some(id)=id {query.push(" WHERE id = ").push_bind(id);}
    let rows=query.build().fetch_all(&mut *conn)
    .await
    .map_err(db_error)?;
    for row in rows.iter() {
        map.insert(
            s(row, "id"),
            StoredPaths {
                organization_status: os(row, "organization_status"),
                target_folder_path: os(row, "target_folder_path"),
                primary_file_path: os(row, "primary_file_path"),
                poster_path: os(row, "poster_path"),
                trailer_path: os(row, "trailer_path"),
                metadata_path: os(row, "metadata_path"),
                age_rating: os(row, "age_rating"),
                is_kids: i(row, "is_kids") != 0,
                needs_review: i(row, "needs_review") != 0,
                series_id: os(row, "series_id"),
                season_number: oi(row, "season_number"),
                episode_number: oi(row, "episode_number"),
                episode_title: os(row, "episode_title"),
                media_role: os(row, "media_role"),
                media_type: MediaType::from_db(&s(row, "media_type")),
                animation_format: os(row, "animation_format")
                    .and_then(|raw| AnimationFormat::from_db(&raw)),
                is_anime: i(row, "is_anime") != 0,
                classification_override: os(row, "classification_override")
                    .and_then(|raw| MediaKind::from_db(&raw)),
                seasons: HashMap::new(),
            },
        );
    }

    let mut query=QueryBuilder::<Sqlite>::new("SELECT media_id, season_number, folder_path FROM seasons");
    if let Some(id)=id {query.push(" WHERE media_id = ").push_bind(id);}
    let season_rows=query.build().fetch_all(&mut *conn)
        .await
        .map_err(db_error)?;
    for row in season_rows.iter() {
        if let Some(stored) = map.get_mut(&s(row, "media_id")) {
            stored
                .seasons
                .insert(i(row, "season_number"), os(row, "folder_path"));
        }
    }

    Ok(map)
}

/// ساخت/به‌روزرسانی بازیگران یک اثر (مشترک بین ذخیره آرشیو و داده افزونه).
pub(super) async fn sync_cast(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    media_id: &str,
    cast: &[CastMember],
    created_at: i64,
) -> Result<(), String> {
    sqlx::query("DELETE FROM media_cast WHERE media_id = ?")
        .bind(media_id)
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;

    let mut next_actor_order: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(custom_order), 0) FROM actors")
            .fetch_one(&mut **tx)
            .await
            .map_err(db_error)?;

    for (index, member) in cast.iter().enumerate() {
        let name = member.name.trim();
        if name.is_empty() {
            continue;
        }

        let existing: Option<String> =
            sqlx::query_scalar("SELECT id FROM actors WHERE name = ? COLLATE NOCASE LIMIT 1")
                .bind(name)
                .fetch_optional(&mut **tx)
                .await
                .map_err(db_error)?;

        let actor_id = match existing {
            Some(id) => id,
            None => {
                next_actor_order += 1;
                let id = format!("actor-{}", Uuid::new_v4());
                sqlx::query(
                    "INSERT INTO actors
                        (id, name, original_name, photo_path_or_url, bio, nationality,
                         tmdb_person_id, custom_order, created_at)
                     VALUES (?,?,?,?,?,?,?,?,?)",
                )
                .bind(&id)
                .bind(name)
                .bind(Option::<String>::None)
                .bind("")
                .bind("")
                .bind(Option::<String>::None)
                .bind(Option::<i64>::None)
                .bind(next_actor_order)
                .bind(created_at)
                .execute(&mut **tx)
                .await
                .map_err(db_error)?;
                id
            }
        };

        sqlx::query(
            "INSERT OR REPLACE INTO media_cast (media_id, actor_id, character_name, cast_order)
             VALUES (?,?,?,?)",
        )
        .bind(media_id)
        .bind(&actor_id)
        .bind(member.character.as_deref())
        .bind(index as i64)
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }

    Ok(())
}

async fn insert_item(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    item: &MediaItem,
    drive_ids: &HashSet<String>,
    stored: Option<&StoredPaths>,
) -> Result<(), String> {
    let genres_json = serde_json::to_string(&item.genres).unwrap_or_else(|_| "[]".to_string());
    let normalized_countries = country_list_or_inferred(
        &item.countries,
        &item.title,
        item.original_title.as_deref(),
        &item.overview,
    );
    let countries_json =
        serde_json::to_string(&normalized_countries).unwrap_or_else(|_| "[]".to_string());
    let stored_animation = stored.is_some_and(|state| {
        state.media_type == MediaType::Animation
            || state.animation_format.is_some()
            || state.is_anime
    });
    let incoming_type = if stored_animation {
        "animation"
    } else {
        item.media_type.as_str()
    };
    let effective_format = item
        .animation_format
        .or_else(|| stored.and_then(|state| state.animation_format));
    let override_kind = item
        .classification_override
        .or_else(|| stored.and_then(|state| state.classification_override));
    let classification = resolve_classification(&ClassificationInput {
        media_type: incoming_type,
        animation_format: effective_format.map(|format| format.as_str()),
        is_anime: item.is_anime || stored.is_some_and(|state| state.is_anime),
        genres: &item.genres,
        override_kind,
        ..Default::default()
    });
    let effective_media_type = classification.media_type;
    let effective_animation_format = classification.animation_format;
    let effective_is_anime = classification.is_anime;
    let media_files = item.media_files.clone().unwrap_or_default();
    // مسیر مبدأ می‌تواند در `source_path` یا در متادیتای فایل (`sourcePathHint`) باشد.
    let effective_source_path = item
        .source_path
        .clone()
        .or_else(|| media_files.source_path_hint.clone());
    let drive_id = item
        .drive_id
        .clone()
        .filter(|id| drive_ids.contains(id));

    // مسیرهای دیسک را Rust نگه می‌دارد؛ مقدار خالی یا قدیمی UI جایگزین معتبر نمی‌شود.
    let target_folder_path = keep_path(
        item.target_folder_path.as_deref(),
        stored.and_then(|value| value.target_folder_path.as_deref()),
    );
    let primary_file_path = keep_path(
        media_files.primary_file_path.as_deref(),
        stored.and_then(|value| value.primary_file_path.as_deref()),
    );
    let poster_path = keep_path(
        media_files.poster_path.as_deref(),
        stored.and_then(|value| value.poster_path.as_deref()),
    );
    let trailer_path = keep_path(
        media_files.trailer_path.as_deref(),
        stored.and_then(|value| value.trailer_path.as_deref()),
    );
    let metadata_path = keep_path(
        media_files.metadata_path.as_deref(),
        stored.and_then(|value| value.metadata_path.as_deref()),
    );
    // وضعیت «منتقل‌شده» فقط وقتی پایین آورده می‌شود که مسیر مقصد واقعاً روی
    // دیسک نباشد؛ وضعیت کهنهٔ UI آن را برنمی‌گرداند.
    let incoming_status = item.organization_status_or_default();
    let stored_is_moved_with_files = stored
        .map(|value| {
            value.organization_status.as_deref() == Some("moved")
                && value
                    .target_folder_path
                    .as_deref()
                    .map(|path| std::path::Path::new(path.trim()).is_dir())
                    .unwrap_or(false)
        })
        .unwrap_or(false);
    let organization_status = if incoming_status == "moved" || !stored_is_moved_with_files {
        incoming_status
    } else {
        "moved".to_string()
    };

    // رده سنی/کودکانه از متادیتا یا ژانرها استخراج می‌شود؛ مقدار ذخیره‌شده نیز حفظ
    // می‌شود تا UI قدیمی این پرچم را پاک نکند.
    let age_rating = item
        .age_rating
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| stored.and_then(|value| value.age_rating.clone()));
    let is_kids = super::local_assets::resolve_kids(
        age_rating.as_deref(), item.is_kids || stored.is_some_and(|value| value.is_kids),
    );
    // کمبود قسمت نسبت به تعداد اعلام‌شده، وضعیت بازبینی را فعال می‌کند.
    let stored_needs_review = stored
        .map(|value| value.needs_review)
        .unwrap_or(false)
        && item.episodes_count.is_none();
    // وقتی تعداد اعلام‌شده و فصل‌ها هر دو موجودند، پرچم دوباره حساب می‌شود تا با
    // تکمیل قسمت‌ها پاک شود. داده ناقص UI پرچم قبلی را حفظ می‌کند.
    let needs_review = if item.episodes_count.is_some() && !item.seasons.is_empty() {
        missing_episodes(item)
    } else {
        item.needs_review || stored_needs_review
    };
    // Stage C: a partial payload without series identity or media role keeps
    // the stored series identity. A payload with an explicit role is applied
    // as-is, so real edits and manual clears still work.
    let incoming_identity_missing = item
        .series_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
        && item
            .media_role
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none();
    let effective_series_id = match item
        .series_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => Some(value.to_string()),
        None if incoming_identity_missing => stored.and_then(|value| value.series_id.clone()),
        None => None,
    };
    let effective_season_number = if incoming_identity_missing {
        item.season_number
            .or_else(|| stored.and_then(|value| value.season_number))
    } else {
        item.season_number
    };
    let effective_episode_number = if incoming_identity_missing {
        item.episode_number
            .or_else(|| stored.and_then(|value| value.episode_number))
    } else {
        item.episode_number
    };
    let effective_episode_title = match item
        .episode_title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => Some(value.to_string()),
        None if incoming_identity_missing => stored.and_then(|value| value.episode_title.clone()),
        None => None,
    };
    let effective_media_role = match item
        .media_role
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => Some(value.to_string()),
        None if incoming_identity_missing => stored.and_then(|value| value.media_role.clone()),
        None => None,
    };

    sqlx::query(
        "INSERT INTO media_items (
            id, media_type, animation_format, title, original_title, year, rating, age_rating,
            is_kids, needs_review, runtime, seasons_count, episodes_count, director,
            genres_json, countries_json, overview, poster_url, backdrop_url, trailer_url,
            source_path, drive_id, target_folder_path, organization_status, total_size_bytes,
            custom_order, tmdb_id, folder_name, source_html_name, media_format,
            primary_file_name, primary_file_path, poster_path, trailer_path, metadata_path,
            series_id, season_number, episode_number, episode_title, media_role,
            notes, created_at, episode_numbers_json, episode_date,
            is_anime, classification_override
         ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET
            media_type = excluded.media_type,
            animation_format = excluded.animation_format,
            is_anime = excluded.is_anime,
            classification_override = excluded.classification_override,
            title = excluded.title,
            original_title = excluded.original_title,
            year = excluded.year,
            rating = excluded.rating,
            age_rating = excluded.age_rating,
            is_kids = excluded.is_kids,
            needs_review = excluded.needs_review,
            runtime = excluded.runtime,
            seasons_count = excluded.seasons_count,
            episodes_count = excluded.episodes_count,
            director = excluded.director,
            genres_json = excluded.genres_json,
            countries_json = excluded.countries_json,
            overview = excluded.overview,
            poster_url = COALESCE(NULLIF(excluded.poster_url,''),media_items.poster_url),
            backdrop_url = COALESCE(NULLIF(excluded.backdrop_url,''),media_items.backdrop_url),
            trailer_url = excluded.trailer_url,
            source_path = excluded.source_path,
            drive_id = excluded.drive_id,
            target_folder_path = excluded.target_folder_path,
            organization_status = excluded.organization_status,
            total_size_bytes = excluded.total_size_bytes,
            custom_order = excluded.custom_order,
            tmdb_id = excluded.tmdb_id,
            folder_name = excluded.folder_name,
            source_html_name = excluded.source_html_name,
            media_format = excluded.media_format,
            primary_file_name = excluded.primary_file_name,
            primary_file_path = excluded.primary_file_path,
            poster_path = excluded.poster_path,
            trailer_path = excluded.trailer_path,
            metadata_path = excluded.metadata_path,
            series_id = excluded.series_id,
            season_number = excluded.season_number,
            episode_number = excluded.episode_number,
            episode_numbers_json = CASE WHEN excluded.episode_number IS media_items.episode_number
                THEN COALESCE(excluded.episode_numbers_json,media_items.episode_numbers_json)
                ELSE excluded.episode_numbers_json END,
            episode_date = COALESCE(excluded.episode_date,media_items.episode_date),
            episode_title = excluded.episode_title,
            media_role = excluded.media_role,
            notes = COALESCE(excluded.notes, media_items.notes)",
    )
    .bind(&item.id)
    .bind(effective_media_type.as_str())
    .bind(effective_animation_format.map(|format| format.as_str()))
    .bind(&item.title)
    .bind(item.original_title.as_deref())
    .bind(item.year)
    .bind(item.rating)
    .bind(age_rating.as_deref())
    .bind(if is_kids { 1i64 } else { 0i64 })
    .bind(if needs_review { 1i64 } else { 0i64 })
    .bind(item.runtime)
    .bind(item.seasons_count)
    .bind(item.episodes_count)
    .bind(&item.director)
    .bind(&genres_json)
    .bind(&countries_json)
    .bind(&item.overview)
    .bind(&item.poster_url)
    .bind(item.backdrop_url.as_deref())
    .bind(&item.trailer_url)
    .bind(effective_source_path.as_deref())
    .bind(drive_id.as_deref())
    .bind(target_folder_path.as_deref())
    .bind(&organization_status)
    .bind(media_files.total_size_bytes.unwrap_or(0) as i64)
    .bind(item.custom_order)
    .bind(item.tmdb_id)
    .bind(item.folder_name.as_deref())
    .bind(item.source_html_name.as_deref())
    .bind(media_files.format.as_deref())
    .bind(media_files.primary_file_name.as_deref())
    .bind(primary_file_path.as_deref())
    .bind(poster_path.as_deref())
    .bind(trailer_path.as_deref())
    .bind(metadata_path.as_deref())
    .bind(effective_series_id.as_deref())
    .bind(effective_season_number)
    .bind(effective_episode_number)
    .bind(effective_episode_title.as_deref())
    .bind(effective_media_role.as_deref())
    .bind(item.notes.as_deref())
    .bind(item.created_at)
    .bind(item.episode_numbers.as_ref().map(|numbers|serde_json::to_string(numbers).expect("integer list")))
    .bind(item.episode_date.as_deref())
    .bind(if effective_is_anime { 1i64 } else { 0i64 })
    .bind(override_kind.map(|kind| kind.as_str()))
    .execute(&mut **tx)
    .await
    .map_err(db_error)?;

    // فصل‌ها به‌صورت رابطه‌ای و افزایشی ذخیره می‌شوند؛ ردیف media_items حذف نمی‌شود تا
    // روابط extension_queue و media_cast با CASCADE از بین نروند. هیچ ردیف فصل حذف
    // نمی‌شود: ردیف‌های قبلی حفظ و با داده جدید ادغام می‌شوند تا ثبت یک قسمت یا یک
    // بازنشانی ناقص، قسمت‌ها و فایل‌های معتبر قبلی را از بین نبرد.
    let existing_season_rows = sqlx::query(
        "SELECT season_number, episode_count, folder_name, episode_files_json, folder_path
         FROM seasons WHERE media_id = ? ORDER BY season_number ASC",
    )
    .bind(&item.id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db_error)?;
    let mut merged_seasons: Vec<SeasonInfo> = Vec::new();
    for row in existing_season_rows.iter() {
        let files: Vec<String> = json_vec(os(row, "episode_files_json"));
        merged_seasons.push(SeasonInfo {
            season_number: i(row, "season_number").max(0) as u32,
            episode_count: i(row, "episode_count").max(0) as u32,
            folder_name: os(row, "folder_name"),
            episode_files: if files.is_empty() { None } else { Some(files) },
            folder_path: os(row, "folder_path"),
        });
    }
    for incoming in item.seasons.iter() {
        if let Some(existing) = merged_seasons
            .iter_mut()
            .find(|season| season.season_number == incoming.season_number)
        {
            let files = series::merge_episode_files(
                existing.episode_files.as_deref().unwrap_or(&[]),
                incoming.episode_files.as_deref().unwrap_or(&[]),
            );
            existing.episode_count = series::merge_episode_count(
                existing.episode_count,
                incoming.episode_count,
                files.len(),
            );
            if existing
                .folder_name
                .as_deref()
                .map(|name| name.trim().is_empty())
                .unwrap_or(true)
            {
                existing.folder_name = incoming.folder_name.clone();
            }
            if let Some(path) = incoming
                .folder_path
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                existing.folder_path = Some(path.to_string());
            }
            existing.episode_files = if files.is_empty() { None } else { Some(files) };
        } else {
            let files = series::merge_episode_files(
                &[],
                incoming.episode_files.as_deref().unwrap_or(&[]),
            );
            let episode_count =
                series::merge_episode_count(0, incoming.episode_count, files.len());
            merged_seasons.push(SeasonInfo {
                season_number: incoming.season_number,
                episode_count,
                folder_name: incoming.folder_name.clone(),
                episode_files: if files.is_empty() { None } else { Some(files) },
                folder_path: incoming
                    .folder_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
            });
        }
    }
    merged_seasons.sort_by_key(|season| season.season_number);

    for season in merged_seasons.iter() {
        let episode_files = serde_json::to_string(&season.episode_files.clone().unwrap_or_default())
            .unwrap_or_else(|_| "[]".to_string());
        let season_folder_path = keep_path(
            season.folder_path.as_deref(),
            stored
                .and_then(|value| value.seasons.get(&(season.season_number as i64)))
                .and_then(|path| path.as_deref()),
        );
        sqlx::query(
            "INSERT INTO seasons
                (media_id, season_number, episode_count, folder_name, episode_files_json,
                 folder_path)
             VALUES (?,?,?,?,?,?)
             ON CONFLICT(media_id, season_number) DO UPDATE SET
                episode_count = excluded.episode_count,
                folder_name = excluded.folder_name,
                episode_files_json = excluded.episode_files_json,
                folder_path = excluded.folder_path",
        )
        .bind(&item.id)
        .bind(season.season_number as i64)
        .bind(season.episode_count as i64)
        .bind(season.folder_name.as_deref())
        .bind(episode_files)
        .bind(season_folder_path.as_deref())
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    }

    sync_cast(tx, &item.id, &item.cast, item.created_at).await?;

    Ok(())
}

/// جایگزینی کل بازیگران یک اثر (برای به‌روزرسانی داده افزونه).
pub async fn replace_cast(
    pool: &SqlitePool,
    media_id: &str,
    cast: &[CastMember],
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(db_error)?;
    sync_cast(&mut tx, media_id, cast, crate::commands::drives::now_millis()).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

/// حذف صریح چند اثر با شناسه‌های معلوم. تنها راه حذف دسته‌ای از آرشیو است؛
/// ناپدید شدن شناسه از ورودی `persist_library` هرگز مجوز حذف نیست.
pub async fn remove_media_items(pool: &SqlitePool, ids: &[String]) -> Result<usize, String> {
    let unique: HashSet<&str> = ids.iter().map(|id| id.as_str()).filter(|id| !id.is_empty()).collect();
    if unique.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await.map_err(db_error)?;
    let mut removed = 0usize;
    for id in unique {
        let result = sqlx::query("DELETE FROM media_items WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        removed += result.rows_affected() as usize;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(removed)
}

/// به‌روزرسانی بخشی/کل آرشیو در یک تراکنش؛ پروفایل بازیگران (عکس/بیو) حفظ می‌شود.
///
/// قرارداد: این تابع فقط درج/به‌روزرسانی (upsert) انجام می‌دهد و هیچ رکوردی را حذف
/// نمی‌کند. ورودی ناقص، پوشه قطع‌شده، صفحه فیلترشده یا لیست خالی آرشیو را کوچک
/// نمی‌کند. حذف فقط با `remove_media_items` یا `delete_media_item` و شناسه معلوم
/// انجام می‌شود.
pub async fn persist_library(pool: &SqlitePool, items: &[MediaItem]) -> Result<usize, String> {
    let drive_ids: HashSet<String> = sqlx::query_scalar::<_, String>("SELECT id FROM storage_drives")
        .fetch_all(pool)
        .await
        .map_err(db_error)?
        .into_iter()
        .collect();

    let stored = load_stored_paths(&mut *pool.acquire().await.map_err(db_error)?, None).await?;
    // رکوردهای قبلی (از جمله رکوردهای موقتاً خارج از کتابخانه فعال) پیش از
    // به‌روزرسانی خوانده می‌شوند تا تکرارها ادغام شوند و شناسه اصلی حفظ شود.
    let existing = fetch_library_including_inactive(pool).await?;
    let unique = dedupe_items(items, &existing);

    // به‌روزرسانی مبتنی بر شناسه: فقط رکوردهای ورودی درج/به‌روز می‌شوند تا روابط
    // فرزند (فصل‌ها، بازیگران، صف افزونه) حفظ شود. رکورد غایب از ورودی دست‌نخورده
    // می‌ماند؛ حذف باید صریح و با شناسه معلوم باشد.
    let mut tx = pool.begin().await.map_err(db_error)?;
    for item in unique.iter() {
        insert_item(&mut tx, item, &drive_ids, stored.get(&item.id)).await?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(unique.len())
}

/// یافتن شناسه اثر موجود برای داده یک صفحه سایت (اول TMDb، بعد عنوان+سال+نوع).
pub async fn find_matching_id(
    pool: &SqlitePool,
    title: &str,
    year: Option<i64>,
    media_type: &str,
    tmdb_id: Option<i64>,
) -> Result<Option<String>, String> {
    let series = matches!(media_type, "series" | "tv" | "animation_series");
    let provider = tmdb_id.filter(|n| *n > 0);
    // TMDb numbers overlap across namespaces. A title-level capture has
    // no evidence for choosing between two physical releases.
    if let Some(id) = provider {
        let ids = sqlx::query_scalar::<_, String>(
            "SELECT id FROM media_items WHERE tmdb_id = ?
             AND (media_type = 'series' OR (media_type = 'animation' AND COALESCE(animation_format,'') = 'series')) = ?
             LIMIT 2")
            .bind(id).bind(series).fetch_all(pool).await.map_err(db_error)?;
        if !ids.is_empty() {
            return Ok((ids.len() == 1).then(|| ids[0].clone()));
        }
    }

    let key = normalize_title(title);
    if key.is_empty() { return Ok(None); }
    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT id,title,original_title FROM media_items WHERE
         (media_type = 'series' OR (media_type = 'animation' AND COALESCE(animation_format,'') = 'series')) = ");
    query.push_bind(series);
    if let Some(y) = year {
        query.push(" AND year = ").push_bind(y);
    } else {
        query.push(" AND (title = ").push_bind(title.trim())
            .push(" COLLATE NOCASE OR original_title = ").push_bind(title.trim()).push(" COLLATE NOCASE)");
    }
    if provider.is_some() { query.push(" AND COALESCE(tmdb_id,0) <= 0"); }
    let rows = query.build().fetch_all(pool).await.map_err(db_error)?;
    let mut matches = rows.iter().filter(|row| {
        normalize_title(&s(row,"title")) == key || normalize_title(&s(row,"original_title")) == key
    });
    let first = matches.next().map(|row|s(row,"id"));
    Ok(if matches.next().is_none() {first} else {None})
}

pub async fn upsert_item(pool: &SqlitePool, item: &MediaItem) -> Result<String, String> {
    // Serialize the lookup and insert. A second importer must see the
    // committed identity even when both generated different incoming ids.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_error)?;
    let source = source_key(item);
    let mut query = QueryBuilder::<Sqlite>::new("SELECT * FROM media_items WHERE id = ");
    query.push_bind(&item.id);
    if let Some(path) = source {
        query.push(r" OR lower(replace(rtrim(source_path, '/\'), '\', '/')) = ").push_bind(path);
    } else {
        if let Some(provider) = item.tmdb_id.filter(|n| *n>0) {
            query.push(" OR tmdb_id = ").push_bind(provider);
        }
        if let Some(year) = item.year {
            query.push(" OR year = ").push_bind(year);
        }
        if let Some(path) = item.media_files.as_ref().and_then(|m|m.primary_file_path.as_deref()) {
            query.push(" OR primary_file_path = ").push_bind(path);
        }
    }
    let rows = query.build().fetch_all(&mut *tx).await.map_err(db_error)?;
    let exact = rows.iter().find(|row| s(row,"id")==item.id);
    if let Some(row)=exact {
        if item.id.starts_with("org-") && matches!((source_key(&row_to_media(row)),source_key(item)),
            (Some(old),Some(new)) if old!=new) {
            return Err("شناسهٔ این فایل به مسیر دیگری تعلق دارد. انتقال متوقف شد.".into());
        }
    }
    let mut target = item.clone();
    if let Some(row) = exact.filter(|_| item.id.starts_with("org-")) {
        let mut base = row_to_media(row);
        if is_series_like(&base) != is_series_like(item)
            || matches!((base.tmdb_id,item.tmdb_id),(Some(a),Some(b)) if a!=b)
        { return Err("هویت ثبت‌شده با فایل جدید ناسازگار است. بررسی دستی لازم است.".into()); }
        attach_relations_on(&mut tx, std::slice::from_mut(&mut base)).await?;
        target = merge_media(&base, item);
    } else if exact.is_none() {
        let mut candidates = rows.iter().map(row_to_media).filter(|base|identity_matches(base,item));
        if let Some(mut base) = candidates.next() {
            if candidates.next().is_some() {
                return Err("چند رکورد سازگار پیدا شد. انتخاب فایل به بررسی دستی نیاز دارد.".into());
            }
            attach_relations_on(&mut tx, std::slice::from_mut(&mut base)).await?;
            target = merge_media(&base,item);
        }
    }
    let stored = load_stored_paths(&mut tx,Some(&target.id)).await?;
    let drive_ids: HashSet<String> = sqlx::query_scalar::<_, String>("SELECT id FROM storage_drives WHERE id = ?")
        .bind(&target.drive_id).fetch_all(&mut *tx).await.map_err(db_error)?.into_iter().collect();
    insert_item(&mut tx, &target, &drive_ids, stored.get(&target.id)).await?;
    tx.commit().await.map_err(db_error)?;
    Ok(target.id)
}

/// جستجوی فیلترشده روی SQLite (نوع، ژانر، کشور، بازیگر، هارد، وضعیت و مرتب‌سازی).
pub async fn search(pool: &SqlitePool, filter: &MediaFilter) -> Result<Vec<MediaItem>, String> {
    let mut builder: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT * FROM media_items WHERE 1=1");
    // Search results respect the health state: all-missing records are hidden
    // from normal search but stay available through Library Health / Recovery.
    builder.push(
        " AND NOT EXISTS (SELECT 1 FROM library_health_records r WHERE r.media_id = media_items.id AND r.active_in_library = 0)",
    );

    if let Some(query) = filter
        .query
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let like = format!("%{query}%");
        builder
            .push(" AND (title LIKE ")
            .push_bind(like.clone())
            .push(" OR IFNULL(original_title, '') LIKE ")
            .push_bind(like.clone())
            .push(" OR director LIKE ")
            .push_bind(like.clone())
            .push(" OR IFNULL(folder_name, '') LIKE ")
            .push_bind(like)
            .push(")");
    }

    if let Some(media_type) = filter.media_type {
        builder
            .push(" AND media_type = ")
            .push_bind(media_type.as_str().to_string());
    }

    if let Some(genre) = filter.genre.as_deref().filter(|value| !value.is_empty()) {
        builder
            .push(" AND genres_json LIKE ")
            .push_bind(format!("%\"{genre}\"%"));
    }

    if let Some(country) = filter.country.as_deref().filter(|value| !value.is_empty()) {
        builder
            .push(" AND countries_json LIKE ")
            .push_bind(format!("%\"{country}\"%"));
    }

    if let Some(drive_id) = filter.drive_id.as_deref().filter(|value| !value.is_empty()) {
        builder.push(" AND drive_id = ").push_bind(drive_id.to_string());
    }

    if let Some(status) = filter
        .organization_status
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        builder
            .push(" AND organization_status = ")
            .push_bind(status.to_string());
    }

    if let Some(actor_name) = filter
        .actor_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        builder
            .push(
                " AND EXISTS (SELECT 1 FROM media_cast mc JOIN actors a ON a.id = mc.actor_id
                   WHERE mc.media_id = media_items.id AND a.name LIKE ",
            )
            .push_bind(format!("%{actor_name}%"))
            .push(")");
    }

    let sort_column = match filter.sort_field.as_deref().unwrap_or("custom") {
        "title" => "title",
        "year" => "year",
        "rating" => "rating",
        "director" => "director",
        "createdAt" | "created_at" => "created_at",
        _ => "custom_order",
    };
    let direction = if filter.sort_direction.as_deref() == Some("desc") {
        "DESC"
    } else {
        "ASC"
    };
    builder.push(format!(
        " ORDER BY {sort_column} {direction}, custom_order ASC"
    ));

    if let Some(limit) = filter.limit.filter(|value| *value > 0) {
        builder.push(" LIMIT ").push_bind(limit);
    }
    if let Some(offset) = filter.offset.filter(|value| *value > 0) {
        builder.push(" OFFSET ").push_bind(offset);
    }

    let rows = builder
        .build()
        .fetch_all(pool)
        .await
        .map_err(db_error)?;

    let mut items: Vec<MediaItem> = rows.iter().map(row_to_media).collect();
    attach_relations(pool, &mut items).await?;
    Ok(items)
}

// ---------------------------------------------------------------------------
// Local artwork scope (posters / banners / trailers via asset://)
// ---------------------------------------------------------------------------

/// A local artwork file may be granted to the webview only when it exists and
/// resolves (after junctions/symlinks) under the resolved catalog dir or a
/// registered library root (storage drive). Anything else is rejected.
pub(crate) fn artwork_path_allowed(path: &Path, roots: &[PathBuf]) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    let Ok(actual) = std::fs::canonicalize(path) else {
        return false;
    };
    roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|canonical| actual.starts_with(&canonical))
            .unwrap_or(false)
    })
}

fn item_artwork_paths(item: &MediaItem) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(meta) = item.media_files.as_ref() {
        for raw in [meta.poster_path.as_deref(), meta.trailer_path.as_deref()] {
            if let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) {
                paths.push(PathBuf::from(raw));
            }
        }
    }
    for raw in [item.poster_url.as_str(), item.backdrop_url.as_deref().unwrap_or("")] {
        let raw = raw.trim();
        let path = PathBuf::from(raw);
        // poster_url/backdrop_url may be local absolute paths; only those qualify.
        if !raw.is_empty() && path.is_absolute() {
            paths.push(path);
        }
    }
    paths
}

/// True when the drive letter of an absolute Windows path is currently absent.
pub(crate) fn drive_is_offline(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let root = format!("{}:\\", (bytes[0] as char).to_ascii_uppercase());
        return !Path::new(&root).exists();
    }
    false
}

/// One shared local-file state contract used by artwork, trailers and
/// completeness. A path string is never treated as proof of a healthy file.
pub(crate) fn local_asset_state(path: Option<&str>, roots: &[PathBuf]) -> &'static str {
    let Some(raw) = path.map(str::trim).filter(|value| !value.is_empty()) else {
        return "missing";
    };
    let path = Path::new(raw);
    if !path.is_absolute() {
        return "invalid_path";
    }
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => {
            if meta.len() == 0 {
                return "invalid_file";
            }
            if !artwork_path_allowed(path, roots) {
                return "invalid_path";
            }
            "local_available"
        }
        Ok(_) => "invalid_file",
        Err(error) => match error.kind() {
            std::io::ErrorKind::NotFound => {
                if drive_is_offline(path) { "offline_volume" } else { "missing" }
            }
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => {
                if drive_is_offline(path) { "offline_volume" } else { "unknown" }
            }
        },
    }
}

/// Grant the asset protocol access to each item's EXISTING local poster,
/// banner/backdrop and trailer file, after validating it stays inside the
/// resolved catalog dir or a registered library root. Best-effort: a rejected
/// path is skipped, never granted.
pub(crate) async fn allow_library_artwork(
    app: &tauri::AppHandle,
    state: &AppState,
    items: &mut [MediaItem],
) {
    use tauri::Manager;

    let settings = super::settings::load_settings(&state.app_dir);
    let catalog_dir = super::organizer::resolve_catalog_dir(&state.app_dir, &settings);
    let mut roots: Vec<PathBuf> = catalog_dir.into_iter().collect();
    // تریلرهای دانلودشده‌ی خود برنامه در app_dir/preview/store معتبرند.
    roots.push(state.app_dir.join("preview"));
    let drive_roots: Vec<String> = sqlx::query_scalar("SELECT root_path FROM storage_drives")
        .fetch_all(&state.pool)
        .await
        .unwrap_or_default();
    for root in drive_roots {
        let trimmed = root.trim();
        if !trimmed.is_empty() {
            roots.push(PathBuf::from(trimmed));
        }
    }
    let scope = app.asset_protocol_scope();
    for item in items.iter_mut() {
        for path in item_artwork_paths(item) {
            if artwork_path_allowed(&path, &roots) {
                let _ = scope.allow_file(&path);
            }
        }
        if let Some(meta) = item.media_files.as_mut() {
            meta.poster_state = Some(
                local_asset_state(meta.poster_path.as_deref(), &roots).to_string(),
            );
            meta.trailer_state = Some(
                local_asset_state(meta.trailer_path.as_deref(), &roots).to_string(),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn load_library(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<MediaItem>, String> {
    let mut items = fetch_library(&state.pool).await?;
    allow_library_artwork(&app, &state, &mut items).await;
    Ok(items)
}

/// Export/backup helper: returns every catalog record, including records
/// currently hidden from the active library because all files are missing.
#[tauri::command]
pub async fn load_library_archive(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<MediaItem>, String> {
    fetch_library_including_inactive(&state.pool).await
}

#[tauri::command]
pub async fn save_library(
    state: tauri::State<'_, AppState>,
    items: Vec<MediaItem>,
) -> Result<usize, String> {
    persist_library(&state.pool, &items).await
}

#[tauri::command]
pub async fn upsert_media_item(
    state: tauri::State<'_, AppState>,
    item: MediaItem,
) -> Result<String, String> {
    upsert_item(&state.pool, &item).await
}

#[tauri::command]
pub async fn delete_media_item(
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM media_items WHERE id = ?")
        .bind(&media_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn search_media(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    filter: MediaFilter,
) -> Result<Vec<MediaItem>, String> {
    let mut items = search(&state.pool, &filter).await?;
    allow_library_artwork(&app, &state, &mut items).await;
    Ok(items)
}

#[tauri::command]
pub async fn reorder_media(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    let mut tx = state.pool.begin().await.map_err(db_error)?;
    for (index, id) in ids.iter().enumerate() {
        sqlx::query("UPDATE media_items SET custom_order = ? WHERE id = ?")
            .bind((index + 1) as i64)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

#[cfg(test)]
mod artwork_scope_tests {
    use super::artwork_path_allowed;
    use std::path::{Path, PathBuf};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-artwork-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn artwork_under_catalog_or_registered_root_is_allowed() {
        let catalog = temp_dir("catalog");
        let drive = temp_dir("drive");
        let poster = catalog.join("media").join("posters").join("p.webp");
        std::fs::create_dir_all(poster.parent().unwrap()).unwrap();
        std::fs::write(&poster, b"img").unwrap();
        let banner = drive.join("Movies").join("banner.webp");
        std::fs::create_dir_all(banner.parent().unwrap()).unwrap();
        std::fs::write(&banner, b"img").unwrap();
        let roots = vec![catalog.clone(), drive.clone()];
        assert!(artwork_path_allowed(&poster, &roots));
        assert!(artwork_path_allowed(&banner, &roots));
        let _ = std::fs::remove_dir_all(&catalog);
        let _ = std::fs::remove_dir_all(&drive);
    }

    #[test]
    fn artwork_outside_allowed_roots_or_missing_is_rejected() {
        let catalog = temp_dir("catalog-out");
        let other = temp_dir("other");
        let outside = other.join("secret.webp");
        std::fs::write(&outside, b"img").unwrap();
        let missing = catalog.join("media").join("missing.webp");
        let roots = vec![catalog.clone()];
        assert!(!artwork_path_allowed(&outside, &roots), "outside root is rejected");
        assert!(!artwork_path_allowed(&missing, &roots), "missing file is rejected");
        // A sibling folder that only shares a name prefix must not pass.
        let prefix_sibling = PathBuf::from(format!("{}-evil", catalog.display())).join("x.webp");
        std::fs::create_dir_all(prefix_sibling.parent().unwrap()).unwrap();
        std::fs::write(&prefix_sibling, b"img").unwrap();
        assert!(!artwork_path_allowed(&prefix_sibling, &roots));
        let relative = Path::new("media/posters/p.webp");
        assert!(!artwork_path_allowed(relative, &roots), "relative path is rejected");
        let _ = std::fs::remove_dir_all(&catalog);
        let _ = std::fs::remove_dir_all(&other);
        let _ = std::fs::remove_dir_all(prefix_sibling.parent().unwrap());
    }
}
