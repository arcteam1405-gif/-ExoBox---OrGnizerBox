//! بازاستفاده از متادیتا و دارایی‌های موجود داخل پوشه فیلم/سریال.
//!
//! پیش از هر دانلود تازه، پوشه بررسی می‌شود: `metadata.json`، `catalog.json`،
//! `related.json`، پوستر، بنر و `trailer.mp4`. هر فایل معتبری که پیدا شود
//! مستقیم استفاده می‌شود و دوباره دانلود/بازنویسی نمی‌شود.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::Value;

const METADATA_NAMES: [&str; 3] = ["metadata.json", "catalog.json", "related.json"];
const POSTER_NAMES: [&str; 8] = [
    "poster.jpg",
    "poster.jpeg",
    "poster.png",
    "poster.webp",
    "poster.avif",
    "cover.jpg",
    "folder.jpg",
    "fanart-poster.jpg",
];
const BACKDROP_NAMES: [&str; 6] = [
    "backdrop.jpg",
    "backdrop.jpeg",
    "backdrop.png",
    "backdrop.webp",
    "fanart.jpg",
    "background.jpg",
];
const BANNER_NAMES: [&str; 4] = ["banner-wide.jpg", "banner-wide.png", "banner.jpg", "banner.png"];
const TRAILER_NAME: &str = "trailer.mp4";
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

/// وضعیت دارایی‌های محلی یک پوشه.
#[derive(Debug, Clone, Default)]
pub struct LocalAssets {
    pub metadata: Option<PathBuf>,
    pub catalog: Option<PathBuf>,
    pub related: Option<PathBuf>,
    pub poster: Option<PathBuf>,
    pub backdrop: Option<PathBuf>,
    pub banner: Option<PathBuf>,
    pub trailer: Option<PathBuf>,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub year: Option<i64>,
    pub overview: Option<String>,
    pub rating: Option<f64>,
    pub runtime: Option<i64>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub director: Option<String>,
    pub age_rating: Option<String>,
    pub is_kids: bool,
}

impl LocalAssets {
    pub fn has_metadata(&self) -> bool {
        self.metadata.is_some() || self.catalog.is_some()
    }

    pub fn has_any(&self) -> bool {
        self.has_metadata()
            || self.poster.is_some()
            || self.backdrop.is_some()
            || self.banner.is_some()
            || self.trailer.is_some()
    }

    /// تصویر پوستر محلی به‌صورت data URL (بی‌نیاز از دسترسی وب‌ویو به دیسک).
    pub fn poster_data_url(&self) -> Option<(String, String)> {
        let path = self.poster.as_ref()?;
        let bytes = std::fs::read(path).ok()?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_IMAGE_BYTES {
            return None;
        }
        let mime = match path
            .extension()
            .map(|value| value.to_string_lossy().to_lowercase())
            .unwrap_or_default()
            .as_str()
        {
            "png" => "image/png",
            "webp" => "image/webp",
            "avif" => "image/avif",
            _ => "image/jpeg",
        };
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Some((
            format!("data:{mime};base64,{encoded}"),
            path.to_string_lossy().to_string(),
        ))
    }
}

fn find_named(folder: &Path, names: &[&str]) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if names.iter().any(|candidate| name == *candidate) {
            return Some(path);
        }
    }
    None
}

/// پوشه‌های فصل/زیرپوشه‌ها را هم یک سطح بررسی می‌کند (حداکثر ۲۴ پوشه).
fn find_nested(folder: &Path, names: &[&str]) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?;
    for entry in entries.flatten().take(24) {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_named(&path, names) {
                return Some(found);
            }
        }
    }
    None
}

/// تریلر فقط در پوشه فصلِ همین اثر جستجو می‌شود، نه هر زیرپوشه.
fn find_nested_season_trailer(folder: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?;
    for entry in entries.flatten().take(24) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !crate::commands::video_role::is_series_folder_name(&name) {
            continue;
        }
        if let Some(found) = find_named(&path, &[TRAILER_NAME]) {
            return Some(found);
        }
    }
    None
}

fn lookup<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    let object = value.as_object()?;
    for (key, child) in object.iter() {
        if keys.iter().any(|wanted| key.eq_ignore_ascii_case(wanted)) {
            return Some(child);
        }
    }
    None
}

fn text_of(value: &Value, keys: &[&str]) -> Option<String> {
    let raw = lookup(value, keys)?;
    match raw {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn number_of(value: &Value, keys: &[&str]) -> Option<f64> {
    let raw = lookup(value, keys)?;
    match raw {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().replace(',', ".").parse::<f64>().ok(),
        _ => None,
    }
}

fn year_of(value: &Value) -> Option<i64> {
    let raw = lookup(value, &["year", "releaseYear", "productionYear", "release_date", "releaseDate", "first_air_date"])?;
    match raw {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => {
            let digits: String = text.chars().take(4).collect();
            digits.parse::<i64>().ok()
        }
        _ => None,
    }
}

fn string_list_of(value: &Value, keys: &[&str]) -> Vec<String> {
    let Some(raw) = lookup(value, keys) else {
        return Vec::new();
    };
    match raw {
        Value::String(text) => text
            .split(['|', ',', '،'])
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_string()),
                Value::Object(_) => text_of(item, &["name", "title"]),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn apply_json(assets: &mut LocalAssets, value: &Value) {
    // بعضی فایل‌ها داده را داخل یک کلید می‌گذارند؛ یک سطح پایین می‌رویم.
    let mut candidates: Vec<&Value> = vec![value];
    for key in ["data", "metadata", "tmdb", "details", "movie", "tv", "show", "info"] {
        if let Some(child) = value.get(key) {
            if child.is_object() {
                candidates.push(child);
            }
        }
    }

    for candidate in candidates {
        if assets.title.is_none() {
            assets.title = text_of(candidate, &["title", "name", "filmName", "movieName"]);
        }
        if assets.original_title.is_none() {
            assets.original_title = text_of(
                candidate,
                &[
                    "originalTitle",
                    "original_title",
                    "originalName",
                    "original_name",
                    "englishTitle",
                ],
            );
        }
        if assets.year.is_none() {
            assets.year = year_of(candidate);
        }
        if assets.overview.is_none() {
            assets.overview = text_of(
                candidate,
                &["overview", "plot", "description", "summary", "synopsis"],
            );
        }
        if assets.rating.is_none() {
            assets.rating = number_of(candidate, &["rating", "vote_average", "voteAverage", "imdbRating"]);
        }
        if assets.runtime.is_none() {
            assets.runtime = number_of(candidate, &["runtime", "duration", "runtimeMinutes"])
                .map(|value| value.round() as i64);
        }
        if assets.genres.is_empty() {
            assets.genres = string_list_of(candidate, &["genres", "genre"]);
        }
        if assets.countries.is_empty() {
            assets.countries = string_list_of(candidate, &["countries", "country", "productionCountries"]);
        }
        if assets.director.is_none() {
            if let Some(director) = text_of(candidate, &["director", "directors"]) {
                assets.director = Some(director);
            }
        }
        if assets.age_rating.is_none() {
            assets.age_rating = text_of(
                candidate,
                &[
                    "ageRating",
                    "age_rating",
                    "certification",
                    "contentRating",
                    "maturityRating",
                    "rated",
                ],
            );
        }
    }
}

fn read_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// آیا این محتوا مناسب کودکان است؟ (از رده سنی و ژانرها)
pub fn looks_kids(age_rating: Option<&str>, genres: &[String]) -> bool {
    let kid_ratings = [
        "g", "u", "tv-g", "tv-y", "tv-y7", "y7", "y", "pg", "همه سنین", "کودکان", "کودک",
        "خردسال", "بدون محدودیت", "6+", "7+",
    ];
    let _ = genres;
    let Some(rating) = age_rating else {
        // Unknown/missing age data is never verified family-safe.
        return false;
    };
    let normalized = rating.trim().to_lowercase();
    if normalized.is_empty() || normalized == "unknown" || normalized == "unrated"
        || normalized == "not rated"
    {
        return false;
    }
    kid_ratings
        .iter()
        .any(|candidate| normalized == *candidate)
}

/// A current rating overrides cached flags. Keep the legacy flag only without a rating.
pub fn resolve_kids(age_rating: Option<&str>, fallback: bool) -> bool {
    match age_rating.map(str::trim).filter(|s| !s.is_empty()) {
        Some(rating) => looks_kids(Some(rating), &[]),
        None => fallback,
    }
}

/// بررسی یک پوشه و برگرداندن دارایی‌های موجود آن.
pub fn discover(folder: &Path) -> LocalAssets {
    let mut assets = LocalAssets::default();
    if !folder.is_dir() {
        return assets;
    }

    assets.metadata = find_named(folder, &METADATA_NAMES[..1]);
    assets.catalog = find_named(folder, &METADATA_NAMES[1..2]);
    assets.related = find_named(folder, &METADATA_NAMES[2..3]);
    assets.poster = find_named(folder, &POSTER_NAMES);
    assets.backdrop = find_named(folder, &BACKDROP_NAMES);
    assets.banner = find_named(folder, &BANNER_NAMES);
    assets.trailer = find_named(folder, &[TRAILER_NAME]);

    if assets.poster.is_none() {
        assets.poster = find_nested(folder, &POSTER_NAMES);
    }
    if assets.trailer.is_none() {
        // تریلر فقط از زیرپوشه‌ای پذیرفته می‌شود که نام آن پوشه فصل همین اثر باشد
        // (Season/فصل/S01). زیرپوشه نامرتبط ممکن است تریلر اثر دیگری باشد.
        assets.trailer = find_nested_season_trailer(folder);
    }
    if assets.metadata.is_none() {
        assets.metadata = find_nested(folder, &[METADATA_NAMES[0]]);
    }

    let sources: Vec<PathBuf> = [
        assets.metadata.clone(),
        assets.catalog.clone(),
        assets.related.clone(),
    ]
    .into_iter()
    .flatten()
    .collect();
    for path in sources.iter() {
        if let Some(value) = read_json(path) {
            apply_json(&mut assets, &value);
        }
    }

    assets.is_kids = looks_kids(assets.age_rating.as_deref(), &assets.genres);
    assets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "cinematec-local-assets-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn reads_existing_metadata_and_assets() {
        let dir = temp_dir("read");
        std::fs::write(
            dir.join("metadata.json"),
            r#"{"title":"Dune","originalTitle":"Dune","year":2021,"genres":["Family"],"ageRating":"PG"}"#,
        )
        .unwrap();
        std::fs::write(dir.join("poster.jpg"), b"img").unwrap();
        std::fs::write(dir.join("trailer.mp4"), b"trailer").unwrap();

        let assets = discover(&dir);
        assert_eq!(assets.title.as_deref(), Some("Dune"));
        assert_eq!(assets.year, Some(2021));
        assert!(assets.poster.is_some());
        assert!(assets.trailer.is_some());
        assert!(assets.is_kids);
        assert!(assets.poster_data_url().is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_is_used_when_metadata_is_missing() {
        let dir = temp_dir("catalog");
        std::fs::write(
            dir.join("catalog.json"),
            r#"{"data":{"name":"Bluey","first_air_date":"2018-10-01","genres":[{"name":"Animation"}],"certification":"TV-Y"}}"#,
        )
        .unwrap();

        let assets = discover(&dir);
        assert_eq!(assets.title.as_deref(), Some("Bluey"));
        assert_eq!(assets.year, Some(2018));
        assert!(assets.is_kids);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nested_trailer_in_unrelated_folder_is_rejected() {
        let dir = temp_dir("nested-tr");
        let other = dir.join("Other Show");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("trailer.mp4"), b"x").unwrap();
        let assets = discover(&dir);
        assert!(assets.trailer.is_none(), "trailer from unrelated subfolder must be ignored");
        let season = dir.join("Season 01");
        std::fs::create_dir_all(&season).unwrap();
        std::fs::write(season.join("trailer.mp4"), b"x").unwrap();
        let assets = discover(&dir);
        assert!(assets.trailer.is_some(), "trailer inside season folder of same work is accepted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adult_rating_is_not_kids() {
        assert!(!looks_kids(Some("R"), &["Drama".to_string()]));
        assert!(looks_kids(Some("TV-Y7"), &[]));
        assert!(!looks_kids(None, &["Family".to_string()]));
        assert!(looks_kids(Some("TV-14"), &["Family".to_string()]) == false);
    }
}
