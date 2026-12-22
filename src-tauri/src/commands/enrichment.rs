//! غنی‌سازی فوری متادیتا با TMDb هنگام «پیدا شدن» فیلم/سریال.
//!
//! به‌محض شناسایی یک اثر (اسکن پوشه خام یا اسکن دستی مسیر)، عنوان به TMDb
//! فرستاده می‌شود و پوستر بلافاصله به‌صورت data URL (برای نمایش بدون تأخیر و
//! بدون وابستگی به دسترسی مستقیم به image.tmdb.org) و نسخه cache‌شدهٔ محلی
//! برمی‌گردد. تریلر یوتیوب هم از همان پاسخ استخراج می‌شود.
//! همهٔ درخواست‌ها از مسیر پروکسی محلی (در صورت فعال بودن) عبور می‌کنند.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;

use base64::Engine as _;
use serde::Serialize;

use crate::commands::proxy;
use crate::commands::tmdb;
use crate::state::AppState;

const POSTER_MAX_BYTES: u64 = 6 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaEnrichment {
    pub tmdb_id: Option<i64>,
    pub media_type: Option<String>,
    pub matched_title: String,
    pub year: Option<i64>,
    /// data URL آماده نمایش؛ حتی وقتی image.tmdb.org فیلتر است کار می‌کند.
    pub poster_url: Option<String>,
    pub poster_remote_url: Option<String>,
    pub poster_cache_path: Option<String>,
    pub backdrop_url: Option<String>,
    pub trailer_url: Option<String>,
    pub overview: String,
    pub rating: Option<f64>,
    /// رده سنی محتوا (از متادیتای محلی یا TMDb).
    pub age_rating: Option<String>,
    /// محتوای مناسب کودکان (برای مسیریابی جداگانه).
    pub is_kids: bool,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub director: String,
    pub runtime: Option<i64>,
    pub seasons_count: Option<i64>,
    pub episodes_count: Option<i64>,
    pub error: Option<String>,
}

fn normalize(value: &str) -> String {
    let cleaned: String = value
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || ('\u{0600}'..='\u{06FF}').contains(&character) {
                character
            } else if character == '&' {
                ' '
            } else {
                ' '
            }
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ").replace('&', "and")
}

fn title_score(query: &str, candidate: &str) -> i32 {
    let left = normalize(query);
    let right = normalize(candidate);
    if left.is_empty() || right.is_empty() {
        return 0;
    }
    if left == right {
        return 100;
    }

    let left_words: Vec<&str> = left.split_whitespace().collect();
    let right_words: Vec<&str> = right.split_whitespace().collect();
    if !left_words.is_empty()
        && right_words.len() >= left_words.len()
        && right_words[..left_words.len()] == left_words[..]
    {
        let extra = right_words.len() - left_words.len();
        // عنوان اصلی فیلم معمولاً دنباله کوتاهی دارد؛ عنوان‌های خیلی طولانی
        // (مثل «Inception: Music from the Motion Picture») امتیاز کمتری می‌گیرند.
        return if extra <= 2 { 82 } else { 58 };
    }
    if right.contains(&left) || left.contains(&right) {
        return 55;
    }
    let shared = left_words
        .iter()
        .filter(|word| right_words.contains(word))
        .count();
    ((shared * 45) / left_words.len().max(1)) as i32
}

fn search_endpoint(kind: &str) -> (&'static str, &'static str) {
    if kind == "series" || kind == "tv" || kind == "animation_series" {
        ("/search/tv", "first_air_date_year")
    } else {
        ("/search/movie", "year")
    }
}

fn pick_match<'a>(
    results: &'a [serde_json::Value],
    title: &str,
    year: Option<i64>,
) -> Option<&'a serde_json::Value> {
    results
        .iter()
        .filter(|entry| {
            entry
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0)
                > 0
        })
        .max_by_key(|entry| {
            let name = entry
                .get("title")
                .or_else(|| entry.get("name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let original = entry
                .get("original_title")
                .or_else(|| entry.get("original_name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let release = entry
                .get("release_date")
                .or_else(|| entry.get("first_air_date"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let entry_year = release.get(0..4).and_then(|part| part.parse::<i64>().ok());
            // عنوان بومی/فارسی ممکن است کاملاً متفاوت باشد؛ عنوان اصلی هم
            // بررسی می‌شود تا «Inception» با عنوان فارسی «تلقین» پیدا شود.
            let mut score = title_score(title, name).max(title_score(title, original));
            if let (Some(expected), Some(actual)) = (year, entry_year) {
                if expected == actual {
                    score += 30;
                } else if (expected - actual).abs() <= 1 {
                    score += 10;
                } else {
                    score -= 15;
                }
            }
            // محبوبیت و تعداد رأی، تکراری‌های کم‌بازدید را عقب می‌اندازد.
            let popularity = entry
                .get("popularity")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            let votes = entry
                .get("vote_count")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            score += popularity.ln_1p() as i32 + votes.ln_1p() as i32;
            score
        })
        .filter(|entry| {
            let name = entry
                .get("title")
                .or_else(|| entry.get("name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let original = entry
                .get("original_title")
                .or_else(|| entry.get("original_name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            title_score(title, name).max(title_score(title, original)) > 0
        })
}

fn string_list(value: &serde_json::Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn poster_cache_file(state: &AppState, tmdb_id: i64, kind: &str, url: &str) -> std::path::PathBuf {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    state
        .app_dir
        .join("poster-cache")
        .join(format!("{kind}-{tmdb_id}-{:x}.img", hasher.finish()))
}

fn content_type_extension(content_type: &str, url: &str) -> (&'static str, &'static str) {
    let marker = content_type.to_lowercase();
    let lower = url.to_lowercase();
    if marker.contains("png") || lower.contains(".png") {
        ("image/png", "png")
    } else if marker.contains("webp") || lower.contains(".webp") {
        ("image/webp", "webp")
    } else if marker.contains("avif") || lower.contains(".avif") {
        ("image/avif", "avif")
    } else {
        ("image/jpeg", "jpg")
    }
}

async fn download_poster_data_url(
    state: &AppState,
    tmdb_id: i64,
    kind: &str,
    remote: &str,
) -> Result<(String, String), String> {
    let client = proxy::network_client(state);
    let response = client
        .get(remote)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|error| format!("POSTER_DOWNLOAD: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "POSTER_DOWNLOAD: HTTP {}",
            response.status().as_u16()
        ));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_string();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("POSTER_DOWNLOAD: {error}"))?;
    if bytes.is_empty() || bytes.len() as u64 > POSTER_MAX_BYTES {
        return Err("POSTER_DOWNLOAD: حجم تصویر نامعتبر است.".to_string());
    }

    let (mime, extension) = content_type_extension(&content_type, remote);
    let folder = state.app_dir.join("poster-cache");
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|error| format!("POSTER_CACHE: ساخت پوشه ناموفق بود: {error}"))?;
    let mut path = poster_cache_file(state, tmdb_id, kind, remote);
    path.set_extension(extension);
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|error| format!("POSTER_CACHE: نوشتن تصویر ناموفق بود: {error}"))?;

    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok((
        format!("data:{mime};base64,{encoded}"),
        path.to_string_lossy().to_string(),
    ))
}

async fn enrich_inner(
    state: &AppState,
    title: &str,
    year: Option<i64>,
    kind: &str,
) -> MediaEnrichment {
    let mut enrichment = MediaEnrichment {
        year,
        ..Default::default()
    };

    if tmdb::tmdb_key(state).is_none() {
        enrichment.error =
            Some("TMDB_API_KEY_MISSING: کلید TMDB در تنظیمات ثبت نشده است.".to_string());
        return enrichment;
    }

    let normalized_kind = if kind == "series" || kind == "tv" || kind == "animation_series" {
        "series"
    } else {
        "movie"
    };
    let (endpoint, year_param) = search_endpoint(normalized_kind);

    let year_text = year.map(|value| value.to_string()).unwrap_or_default();
    let mut params: Vec<(&str, &str)> = vec![
        ("query", title),
        ("language", "fa-IR"),
        ("include_adult", "false"),
        ("page", "1"),
    ];
    if !year_text.is_empty() {
        params.push((year_param, year_text.as_str()));
    }

    let search = match tokio::time::timeout(
        Duration::from_secs(18),
        tmdb::get_json(state, endpoint, &params),
    )
    .await
    {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            enrichment.error = Some(error);
            return enrichment;
        }
        Err(_) => {
            enrichment.error = Some("TMDB_TIMEOUT: جستجوی TMDb طول کشید.".to_string());
            return enrichment;
        }
    };

    let results = search
        .get("results")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(chosen) = pick_match(&results, title, year) else {
        enrichment.error = Some("TMDB_NOT_FOUND: موردی با این عنوان پیدا نشد.".to_string());
        return enrichment;
    };

    let tmdb_id = chosen
        .get("id")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if tmdb_id <= 0 {
        enrichment.error = Some("TMDB_NOT_FOUND: شناسه معتبر برنگشت.".to_string());
        return enrichment;
    }

    enrichment.tmdb_id = Some(tmdb_id);
    enrichment.media_type = Some(normalized_kind.to_string());
    enrichment.matched_title = chosen
        .get("title")
        .or_else(|| chosen.get("name"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(title)
        .to_string();

    let details = match tokio::time::timeout(
        Duration::from_secs(25),
        tmdb::details_value(state, normalized_kind, tmdb_id),
    )
    .await
    {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            // حداقل پوستر و عنوان از نتیجه جستجو قابل استفاده است.
            enrichment.error = Some(error);
            let poster_path = chosen
                .get("poster_path")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let remote = tmdb::poster_url(poster_path, "w500");
            if !remote.is_empty() {
                if let Ok((data, cache)) =
                    download_poster_data_url(state, tmdb_id, normalized_kind, &remote).await
                {
                    enrichment.poster_url = Some(data);
                    enrichment.poster_cache_path = Some(cache);
                }
                enrichment.poster_remote_url = Some(remote);
            }
            return enrichment;
        }
        Err(_) => {
            enrichment.error = Some("TMDB_TIMEOUT: دریافت جزئیات طول کشید.".to_string());
            return enrichment;
        }
    };

    enrichment.year = details
        .get("year")
        .and_then(serde_json::Value::as_i64)
        .or(year);
    enrichment.overview = details
        .get("overview")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    enrichment.rating = details.get("rating").and_then(serde_json::Value::as_f64);
    enrichment.age_rating = details
        .get("ageRating")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let adult = details
        .get("adult")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if enrichment.age_rating.is_none() && adult {
        enrichment.age_rating = Some("18+".to_string());
    }
    enrichment.genres = string_list(&details, "genres");
    enrichment.countries = string_list(&details, "countries");
    enrichment.director = details
        .get("director")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    enrichment.runtime = details.get("runtime").and_then(serde_json::Value::as_i64);
    enrichment.seasons_count = details
        .get("seasonsCount")
        .and_then(serde_json::Value::as_i64);
    enrichment.episodes_count = details
        .get("episodesCount")
        .and_then(serde_json::Value::as_i64);
    enrichment.trailer_url = details
        .get("trailerUrl")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    enrichment.backdrop_url = details
        .get("backdropUrl")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .filter(|value| !value.is_empty());
    enrichment.is_kids = crate::commands::local_assets::looks_kids(
        enrichment.age_rating.as_deref(),
        &enrichment.genres,
    );

    let remote = details
        .get("posterUrl")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string();
    if !remote.is_empty() {
        enrichment.poster_remote_url = Some(remote.clone());
        match download_poster_data_url(state, tmdb_id, normalized_kind, &remote).await {
            Ok((data, cache)) => {
                enrichment.poster_url = Some(data);
                enrichment.poster_cache_path = Some(cache);
            }
            Err(error) => {
                if enrichment.error.is_none() {
                    enrichment.error = Some(error);
                }
            }
        }
    }

    enrichment
}

/// غنی‌سازی از فایل‌های موجود داخل پوشه فیلم؛ هیچ درخواست شبکه‌ای ارسال نمی‌کند.
/// اگر پوشه متادیتا/پوستر/تریلر محلی داشته باشد، همان استفاده می‌شود.
pub fn from_local_folder(folder: &std::path::Path) -> Option<MediaEnrichment> {
    let assets = crate::commands::local_assets::discover(folder);
    if !assets.has_any() {
        return None;
    }

    let mut enrichment = MediaEnrichment {
        matched_title: assets.title.clone().unwrap_or_default(),
        year: assets.year,
        overview: assets.overview.clone().unwrap_or_default(),
        rating: assets.rating,
        age_rating: assets.age_rating.clone(),
        is_kids: assets.is_kids,
        genres: assets.genres.clone(),
        countries: assets.countries.clone(),
        director: assets.director.clone().unwrap_or_default(),
        runtime: assets.runtime,
        ..Default::default()
    };

    if let Some((data, cache)) = assets.poster_data_url() {
        enrichment.poster_url = Some(data);
        enrichment.poster_cache_path = Some(cache);
    }
    if let Some(path) = assets.backdrop.as_ref() {
        enrichment.backdrop_url = Some(path.to_string_lossy().to_string());
    }
    if let Some(path) = assets.trailer.as_ref() {
        enrichment.trailer_url = Some(path.to_string_lossy().to_string());
    }

    Some(enrichment)
}

fn cache_key(title: &str, year: Option<i64>, kind: &str) -> String {
    format!(
        "{}|{}|{}",
        kind,
        year.unwrap_or(0),
        normalize(title)
    )
}

/// غنی‌سازی یک عنوان؛ نتیجه در حافظه cache می‌شود تا اسکن‌های بعدی آنی باشند.
pub async fn enrich_for(
    state: &AppState,
    title: &str,
    year: Option<i64>,
    kind: &str,
) -> MediaEnrichment {
    let cleaned = title.trim();
    if cleaned.is_empty() {
        return MediaEnrichment {
            error: Some("EMPTY_TITLE: عنوان برای جستجو خالی است.".to_string()),
            ..Default::default()
        };
    }

    let key = cache_key(cleaned, year, kind);
    if let Ok(cache) = state.enrich_cache.read() {
        if let Some(hit) = cache.get(&key) {
            return hit.clone();
        }
    }

    let result = enrich_inner(state, cleaned, year, kind).await;
    if let Ok(mut cache) = state.enrich_cache.write() {
        cache.insert(key, result.clone());
        if cache.len() > 150 {
            cache.clear();
        }
    }
    result
}

/// غنی‌سازی موازیِ حداکثر ۴ موردی برای لیست کاندیدهای اسکن.
pub async fn enrich_batch(
    state: &AppState,
    queries: &[(String, Option<i64>, String)],
) -> Vec<MediaEnrichment> {
    let mut results: Vec<MediaEnrichment> = Vec::with_capacity(queries.len());
    for chunk in queries.chunks(4) {
        match chunk.len() {
            1 => results.push(enrich_for(state, &chunk[0].0, chunk[0].1, &chunk[0].2).await),
            2 => {
                let (a, b) = tokio::join!(
                    enrich_for(state, &chunk[0].0, chunk[0].1, &chunk[0].2),
                    enrich_for(state, &chunk[1].0, chunk[1].1, &chunk[1].2)
                );
                results.push(a);
                results.push(b);
            }
            3 => {
                let (a, b, c) = tokio::join!(
                    enrich_for(state, &chunk[0].0, chunk[0].1, &chunk[0].2),
                    enrich_for(state, &chunk[1].0, chunk[1].1, &chunk[1].2),
                    enrich_for(state, &chunk[2].0, chunk[2].1, &chunk[2].2)
                );
                results.push(a);
                results.push(b);
                results.push(c);
            }
            _ => {
                let (a, b, c, d) = tokio::join!(
                    enrich_for(state, &chunk[0].0, chunk[0].1, &chunk[0].2),
                    enrich_for(state, &chunk[1].0, chunk[1].1, &chunk[1].2),
                    enrich_for(state, &chunk[2].0, chunk[2].1, &chunk[2].2),
                    enrich_for(state, &chunk[3].0, chunk[3].1, &chunk[3].2)
                );
                results.push(a);
                results.push(b);
                results.push(c);
                results.push(d);
            }
        }
    }
    results
}

#[tauri::command]
pub async fn enrich_media_lookup(
    state: tauri::State<'_, AppState>,
    query: String,
    kind: Option<String>,
    year: Option<i64>,
) -> Result<MediaEnrichment, String> {
    let kind = kind.unwrap_or_else(|| "movie".to_string());
    Ok(enrich_for(&state, &query, year, &kind).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scores_exact_title_highest() {
        assert!(title_score("Dune", "Dune") > title_score("Dune", "Dune Part Two"));
        assert!(title_score("dune part two", "Dune: Part Two") > 0);
    }

    #[test]
    fn picks_year_matching_candidate() {
        let results = vec![
            json!({"id": 1, "title": "Dune", "release_date": "1984-12-14"}),
            json!({"id": 2, "title": "Dune", "release_date": "2021-10-22"}),
        ];
        let chosen = pick_match(&results, "Dune", Some(2021)).unwrap();
        assert_eq!(chosen["id"], json!(2));
    }

    #[test]
    fn prefers_matching_original_title_over_long_duplicate() {
        let results = vec![
            json!({
                "id": 973484,
                "title": "Inception: Music from the Motion Picture",
                "original_title": "Inception: Music from the Motion Picture",
                "release_date": "2010-12-07",
                "popularity": 0.2,
                "vote_count": 3
            }),
            json!({
                "id": 27205,
                "title": "تلقین",
                "original_title": "Inception",
                "release_date": "2010-07-15",
                "popularity": 55.2,
                "vote_count": 40949
            }),
        ];
        let chosen = pick_match(&results, "Inception", Some(2010)).unwrap();
        assert_eq!(chosen["id"], json!(27205));
    }

    #[test]
    fn cache_key_normalizes_title() {
        assert_eq!(cache_key("Dune: Part Two", Some(2024), "movie"), cache_key("dune part two", Some(2024), "movie"));
    }
}
