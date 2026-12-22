//! استخراج داده از فایل HTML ذخیره‌شده با CSS Selectorهای پروفایل سایت.
//!
//! این ماژول همان نقش `parse_saved_html` سند معماری را دارد: بدون مرورگر، با
//! `scraper` فایل HTML را پارس می‌کند و اگر پروفایل آموزشی وجود داشته باشد،
//! فیلدها را دقیقاً با Selectorهای همان سایت بیرون می‌کشد.

use std::path::Path;

use regex::Regex;
use scraper::{Html, Selector};
use serde::Serialize;
use std::sync::OnceLock;
use tauri_plugin_dialog::DialogExt;

use crate::models::*;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParsedHtmlPayload {
    pub folder_name: String,
    pub source_html_name: String,
    pub matched_profile_name: Option<String>,
    pub media_type: MediaType,
    pub title: String,
    pub original_title: String,
    pub year: Option<i64>,
    pub rating: f64,
    pub runtime: Option<i64>,
    pub director: String,
    pub cast: Vec<CastMember>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub overview: String,
    pub poster_url: String,
    /// همه تصاویر قابل انتخاب صفحه؛ کاربر در رابط کاربری نقش هر تصویر را تعیین می‌کند.
    pub images: Vec<String>,
    pub backdrop_url: String,
    pub trailer_url: String,
}

fn year_regex() -> &'static Regex {
    static YEAR: OnceLock<Regex> = OnceLock::new();
    YEAR.get_or_init(|| Regex::new(r"\b(19[2-9]\d|20[0-3]\d|13\d{2}|14[0-4]\d)\b").unwrap())
}

fn rating_regex() -> &'static Regex {
    static RATING: OnceLock<Regex> = OnceLock::new();
    RATING.get_or_init(|| Regex::new(r"(\d+(?:[.,]\d+)?)").unwrap())
}

fn country_label_regex() -> &'static Regex {
    static LABEL: OnceLock<Regex> = OnceLock::new();
    LABEL.get_or_init(|| {
        Regex::new(
            r"(?i)^(کشور(?:\s*سازنده)?|محصول(?:\s*کشور)?|country(?:\s*of\s*origin)?|countries?)\s*[:：-]?\s*",
        )
        .unwrap()
    })
}

fn release_noise_regex() -> &'static Regex {
    static NOISE: OnceLock<Regex> = OnceLock::new();
    NOISE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(2160p|1080p|720p|480p|4k|uhd|hdr|bluray|blu-ray|web-dl|webrip|x264|x265|h264|h265|hevc|10bit|aac|dts|farsi|dubbed|subbed)\b",
        )
        .unwrap()
    })
}

fn normalize_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// همه تصاویر معنادار صفحه را جمع می‌کند تا کاربر بتواند پوستر/بنر را انتخاب کند.
fn collect_image_candidates(document: &Html) -> Vec<String> {
    let mut images: Vec<String> = Vec::new();
    let mut push = |raw: &str| {
        let value = raw.trim();
        if value.is_empty()
            || value.starts_with("data:")
            || value.starts_with('#')
            || value.starts_with("javascript:")
        {
            return;
        }
        if !images.iter().any(|existing| existing == value) {
            images.push(value.to_string());
        }
    };

    if let Ok(selector) = Selector::parse(
        r#"meta[property="og:image"], meta[name="twitter:image"], meta[itemprop="image"]"#,
    ) {
        for element in document.select(&selector) {
            if let Some(content) = element.value().attr("content") {
                push(content);
            }
        }
    }

    if let Ok(selector) = Selector::parse("img") {
        for element in document.select(&selector) {
            let mut found = false;
            for attribute in ["src", "data-src", "data-original", "data-lazy-src"] {
                if let Some(value) = element.value().attr(attribute) {
                    if !value.trim().is_empty() {
                        push(value);
                        found = true;
                        break;
                    }
                }
            }
            if !found {
                if let Some(srcset) = element.value().attr("srcset") {
                    if let Some(first) = srcset.split(',').next() {
                        if let Some(url) = first.trim().split_whitespace().next() {
                            push(url);
                        }
                    }
                }
            }
        }
    }

    images.truncate(24);
    images
}

fn element_text(element: &scraper::ElementRef<'_>) -> String {
    normalize_whitespace(&element.text().collect::<Vec<_>>().join(" "))
}

fn select_first_text(document: &Html, selector: &str) -> String {
    if selector.trim().is_empty() {
        return String::new();
    }
    let Ok(parsed) = Selector::parse(selector) else {
        return String::new();
    };
    document
        .select(&parsed)
        .next()
        .map(|element| element_text(&element))
        .unwrap_or_default()
}

fn split_multi_value(raw: &str) -> Vec<String> {
    let parts: Vec<String> = raw
        .split([',', '،', '/', '|', '·'])
        .map(|part| part.trim().to_string())
        .filter(|part| part.chars().count() > 1)
        .collect();
    if parts.len() > 1 {
        parts
    } else if raw.trim().is_empty() {
        Vec::new()
    } else {
        vec![raw.trim().to_string()]
    }
}

fn select_texts(document: &Html, selector: &str) -> Vec<String> {
    if selector.trim().is_empty() {
        return Vec::new();
    }
    let Ok(parsed) = Selector::parse(selector) else {
        return Vec::new();
    };
    let nodes: Vec<String> = document
        .select(&parsed)
        .map(|element| element_text(&element))
        .filter(|value| !value.is_empty())
        .collect();

    if nodes.len() == 1 {
        split_multi_value(&nodes[0])
    } else {
        nodes
    }
}

fn extract_year(raw: &str) -> Option<i64> {
    year_regex()
        .find(raw)
        .and_then(|matched| matched.as_str().parse::<i64>().ok())
}

fn extract_rating(raw: &str) -> f64 {
    let Some(captures) = rating_regex().captures(raw) else {
        return 0.0;
    };
    let mut value = captures
        .get(1)
        .map(|m| m.as_str().replace(',', "."))
        .and_then(|raw| raw.parse::<f64>().ok())
        .unwrap_or(0.0);

    if !value.is_finite() || value <= 0.0 {
        return 0.0;
    }
    if (raw.contains('%') || raw.contains('٪')) && value > 10.0 && value <= 100.0 {
        value /= 10.0;
    }
    if value > 10.0 {
        return 0.0;
    }
    (value * 10.0).round() / 10.0
}

fn split_countries(raw: &str) -> Vec<String> {
    let cleaned = country_label_regex().replace(raw, "").to_string();
    let mut result: Vec<String> = Vec::new();
    for part in cleaned.split([',', '،', '/', '|', '·']) {
        let name = part.trim();
        if name.len() > 1 && !result.contains(&name.to_string()) {
            result.push(name.to_string());
        }
    }
    result.truncate(8);
    result
}

fn classify_media_type(text: &str, keywords: &SiteTypeKeywords) -> Option<MediaType> {
    let lower = text.to_lowercase();
    let match_any = |raw: &str| {
        raw.split([',', '،', '/', '|'])
            .map(|token| token.trim().to_lowercase())
            .filter(|token| !token.is_empty())
            .any(|token| lower.contains(&token))
    };

    let defaults = SiteTypeKeywords {
        movie: "سینمایی, فیلم, movie, film".to_string(),
        series: "سریال, series, tv, فصل".to_string(),
        animation: "انیمیشن, animation, انیمه, anime, کارتون".to_string(),
    };

    let animation = if keywords.animation.trim().is_empty() {
        &defaults.animation
    } else {
        &keywords.animation
    };
    let series = if keywords.series.trim().is_empty() {
        &defaults.series
    } else {
        &keywords.series
    };
    let movie = if keywords.movie.trim().is_empty() {
        &defaults.movie
    } else {
        &keywords.movie
    };

    if match_any(animation) {
        Some(MediaType::Animation)
    } else if match_any(series) {
        Some(MediaType::Series)
    } else if match_any(movie) {
        Some(MediaType::Movie)
    } else {
        None
    }
}

fn best_src_from_srcset(raw: &str) -> String {
    raw.split(',')
        .filter_map(|candidate| {
            let url = candidate.trim().split_whitespace().next()?;
            if url.is_empty() || url.to_lowercase().starts_with("data:image/svg+xml") {
                None
            } else {
                Some(url.to_string())
            }
        })
        .next_back()
        .unwrap_or_default()
}

fn url_from_style(raw: &str) -> String {
    static STYLE_URL: OnceLock<Regex> = OnceLock::new();
    let regex = STYLE_URL.get_or_init(|| {
        Regex::new(r#"url\(['"]?([^'")]+)['"]?\)"#).unwrap()
    });
    regex
        .captures(raw)
        .and_then(|captures| captures.get(1))
        .map(|matched| matched.as_str().trim().to_string())
        .unwrap_or_default()
}

fn poster_from_selector(document: &Html, selector: &str) -> String {
    if selector.trim().is_empty() {
        return String::new();
    }
    let Ok(parsed) = Selector::parse(selector) else {
        return String::new();
    };

    let image_selector = Selector::parse("img").ok();

    for element in document.select(&parsed) {
        // گره تصویر داخل کانتینر پیدا می‌شود؛ در نبود آن، خود کانتینر بررسی می‌شود.
        let nested_image = if element.value().name() == "img" {
            None
        } else {
            image_selector
                .as_ref()
                .and_then(|selector| element.select(selector).next())
        };
        let target = nested_image.unwrap_or(element);

        for attribute in ["data-src", "data-lazy-src", "data-original", "src"] {
            if let Some(value) = target.value().attr(attribute) {
                let trimmed = value.trim();
                if !trimmed.is_empty() && !trimmed.to_lowercase().starts_with("data:image/svg+xml") {
                    return trimmed.to_string();
                }
            }
        }

        for attribute in ["srcset", "data-srcset"] {
            if let Some(value) = target.value().attr(attribute) {
                let from_srcset = best_src_from_srcset(value);
                if !from_srcset.is_empty() {
                    return from_srcset;
                }
            }
        }

        if let Some(style) = target.value().attr("style") {
            let from_style = url_from_style(style);
            if !from_style.is_empty() {
                return from_style;
            }
        }
    }

    String::new()
}

fn trailer_from_selector(document: &Html, selector: &str) -> String {
    if !selector.trim().is_empty() {
        if let Ok(parsed) = Selector::parse(selector) {
            for element in document.select(&parsed) {
                for attribute in ["src", "href", "data-src", "data-trailer", "data-video"] {
                    if let Some(value) = element.value().attr(attribute) {
                        let trimmed = value.trim();
                        if !trimmed.is_empty()
                            && !trimmed.starts_with("blob:")
                            && !trimmed.starts_with('#')
                        {
                            return trimmed.to_string();
                        }
                    }
                }
            }
        }
    }

    for fallback in [
        "iframe[src*=\"youtube.com\"]",
        "iframe[src*=\"youtu.be\"]",
        "iframe[src*=\"aparat.com\"]",
        "video[src]",
        "a[href*=\"youtube.com/watch\"]",
        "a[href*=\"youtu.be/\"]",
        "a[href$=\".mp4\"]",
    ] {
        if let Ok(parsed) = Selector::parse(fallback) {
            if let Some(element) = document.select(&parsed).next() {
                for attribute in ["src", "href"] {
                    if let Some(value) = element.value().attr(attribute) {
                        if !value.trim().is_empty() {
                            return value.trim().to_string();
                        }
                    }
                }
            }
        }
    }

    String::new()
}

fn jsonld_nodes(document: &Html) -> Vec<serde_json::Value> {
    let Ok(selector) = Selector::parse(r#"script[type="application/ld+json"]"#) else {
        return Vec::new();
    };

    let mut nodes: Vec<serde_json::Value> = Vec::new();
    for script in document.select(&selector) {
        let raw = script.text().collect::<String>();
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let candidates: Vec<serde_json::Value> = if let Some(array) = parsed.as_array() {
            array.clone()
        } else if let Some(graph) = parsed.get("@graph").and_then(|value| value.as_array()) {
            graph.clone()
        } else {
            vec![parsed]
        };
        nodes.extend(candidates);
    }
    nodes
}

fn string_field(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|raw| {
            raw.as_str()
                .map(str::to_string)
                .or_else(|| raw.get("name").and_then(|name| name.as_str()).map(str::to_string))
                .or_else(|| raw.get("url").and_then(|url| url.as_str()).map(str::to_string))
        })
        .unwrap_or_default()
}

fn names_from_person(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::Array(items) => items.iter().map(|item| string_field(item, "name")).filter(|name| !name.is_empty()).collect(),
        serde_json::Value::String(name) => vec![name.clone()],
        other => {
            let name = string_field(other, "name");
            if name.is_empty() {
                Vec::new()
            } else {
                vec![name]
            }
        }
    }
}

/// پارس کامل HTML با پروفایل اختصاصی (اختیاری) و مکانیزم‌های پشتیبان.
pub fn parse_html_impl(
    html: &str,
    file_name: &str,
    folder_name: &str,
    profile: Option<&SiteProfile>,
) -> ParsedHtmlPayload {
    let document = Html::parse_document(html);

    let mut media_type = MediaType::Movie;
    let mut media_type_locked = false;
    let mut title = String::new();
    let mut original_title = String::new();
    let mut year: Option<i64> = None;
    let mut rating = 0.0f64;
    let mut director = String::new();
    let mut cast: Vec<CastMember> = Vec::new();
    let mut genres: Vec<String> = Vec::new();
    let mut countries: Vec<String> = Vec::new();
    let mut overview = String::new();
    let mut poster_url = String::new();
    let mut trailer_url = String::new();

    if let Some(profile) = profile {
        let selectors = &profile.selectors;

        title = select_first_text(&document, &selectors.title);
        original_title = select_first_text(&document, &selectors.original_title);

        let type_text = select_first_text(&document, &selectors.media_type);
        if !type_text.is_empty() {
            if let Some(kind) = classify_media_type(&type_text, &profile.type_keywords) {
                media_type = kind;
                media_type_locked = true;
            }
        }

        let year_text = select_first_text(&document, &selectors.year);
        if !year_text.is_empty() {
            year = extract_year(&year_text);
        }

        let rating_text = select_first_text(&document, &selectors.rating);
        if !rating_text.is_empty() {
            rating = extract_rating(&rating_text);
        }

        let directors = select_texts(&document, &selectors.director);
        if !directors.is_empty() {
            director = directors.into_iter().take(3).collect::<Vec<_>>().join("، ");
        }

        let cast_names = select_texts(&document, &selectors.cast);
        if !cast_names.is_empty() {
            cast = cast_names
                .into_iter()
                .filter(|name| name.chars().count() > 1)
                .take(14)
                .map(|name| CastMember {
                    name,
                    character: None,
                })
                .collect();
        }

        let genre_names = select_texts(&document, &selectors.genres);
        if !genre_names.is_empty() {
            genres = genre_names.into_iter().take(6).collect();
        }

        let raw_countries = select_texts(&document, &selectors.countries);
        if !raw_countries.is_empty() {
            for raw in raw_countries {
                for country in split_countries(&raw) {
                    if !countries.contains(&country) {
                        countries.push(country);
                    }
                }
            }
            countries.truncate(8);
        }

        if selectors.overview.trim().is_empty() {
            // هیچ سلکتوری برای خلاصه تعریف نشده است؛ در ادامه از og:description استفاده می‌شود.
        } else {
            overview = select_first_text(&document, &selectors.overview);
        }

        poster_url = poster_from_selector(&document, &selectors.poster_selector);
        trailer_url = trailer_from_selector(&document, &selectors.trailer_selector);
    }

    // --- JSON-LD (IMDb / TMDB / Letterboxd / schema.org) ---
    for node in jsonld_nodes(&document) {
        let schema_type = string_field(&node, "@type").to_lowercase();
        if !schema_type.contains("movie")
            && !schema_type.contains("tvseries")
            && !schema_type.contains("creativework")
        {
            continue;
        }

        if !media_type_locked && (schema_type.contains("tvseries") || schema_type.contains("episode")) {
            media_type = MediaType::Series;
            media_type_locked = true;
        }

        if title.is_empty() && !string_field(&node, "name").is_empty() {
            title = string_field(&node, "name");
        }
        if original_title.is_empty() && !string_field(&node, "alternateName").is_empty() {
            original_title = string_field(&node, "alternateName");
        }
        if overview.is_empty() && !string_field(&node, "description").is_empty() {
            overview = string_field(&node, "description");
        }
        if year.is_none() {
            let published = string_field(&node, "datePublished");
            if published.len() >= 4 {
                year = published.get(0..4).and_then(|part| part.parse::<i64>().ok());
            }
        }
        if rating == 0.0 {
            if let Some(value) = node
                .get("aggregateRating")
                .and_then(|aggregate| aggregate.get("ratingValue"))
                .and_then(|value| {
                    // JSON-LD نمره را هم عدد و هم رشته می‌پذیرد.
                    value.as_f64().or_else(|| {
                        value.as_str().and_then(|raw| {
                            raw.trim().replace(',', ".").parse::<f64>().ok()
                        })
                    })
                })
            {
                rating = (value.min(10.0).max(0.0) * 10.0).round() / 10.0;
            }
        }
        if director.is_empty() {
            if let Some(value) = node.get("director") {
                let names = names_from_person(value);
                if !names.is_empty() {
                    director = names.into_iter().take(3).collect::<Vec<_>>().join("، ");
                }
            }
        }
        if cast.is_empty() {
            if let Some(value) = node.get("actor") {
                cast = names_from_person(value)
                    .into_iter()
                    .take(14)
                    .map(|name| CastMember {
                        name,
                        character: None,
                    })
                    .collect();
            }
        }
        if genres.is_empty() {
            if let Some(value) = node.get("genre") {
                genres = match value {
                    serde_json::Value::Array(items) => items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .take(6)
                        .collect(),
                    serde_json::Value::String(raw) => split_multi_value(raw).into_iter().take(6).collect(),
                    _ => Vec::new(),
                };
            }
        }
        if countries.is_empty() {
            if let Some(value) = node.get("countryOfOrigin") {
                match value {
                    serde_json::Value::Array(items) => {
                        for item in items {
                            let name = string_field(item, "name");
                            if !name.is_empty() && !countries.contains(&name) {
                                countries.push(name);
                            }
                        }
                    }
                    serde_json::Value::String(raw) => countries = split_countries(raw),
                    _ => {}
                }
                countries.truncate(8);
            }
        }
        if poster_url.is_empty() {
            let image = string_field(&node, "image");
            if !image.is_empty() {
                poster_url = image;
            }
        }
        if trailer_url.is_empty() {
            let trailer = string_field(&node, "trailer");
            if !trailer.is_empty() {
                trailer_url = trailer;
            }
        }
    }

    // --- OpenGraph / Meta ---
    let og_title = select_first_text(&document, r#"meta[property="og:title"]"#);
    let page_title = select_first_text(&document, "title");
    let fallback_heading = if og_title.is_empty() {
        page_title
    } else {
        let content = document
            .select(&Selector::parse(r#"meta[property="og:title"]"#).unwrap_or_else(|_| {
                Selector::parse("body").expect("selector ثابت")
            }))
            .next()
            .and_then(|element| element.value().attr("content").map(str::to_string))
            .unwrap_or_default();
        if content.is_empty() {
            og_title
        } else {
            content
        }
    };

    if title.is_empty() && !fallback_heading.is_empty() {
        let cleaned = crate::commands::scanner::clean_media_title(&fallback_heading);
        title = cleaned.0;
        if year.is_none() {
            year = cleaned.1;
        }
    }

    if overview.is_empty() {
        let description = document
            .select(
                &Selector::parse(r#"meta[property="og:description"]"#)
                    .unwrap_or_else(|_| Selector::parse("body").expect("selector ثابت")),
            )
            .next()
            .and_then(|element| element.value().attr("content").map(str::to_string))
            .or_else(|| {
                document
                    .select(
                        &Selector::parse(r#"meta[name="description"]"#)
                            .unwrap_or_else(|_| Selector::parse("body").expect("selector ثابت")),
                    )
                    .next()
                    .and_then(|element| element.value().attr("content").map(str::to_string))
            })
            .unwrap_or_default();
        overview = normalize_whitespace(&description);
    }

    if poster_url.is_empty() {
        for selector in [r#"meta[property="og:image"]"#, r#"meta[itemprop="image"]"#] {
            if let Ok(parsed) = Selector::parse(selector) {
                if let Some(element) = document.select(&parsed).next() {
                    if let Some(content) = element.value().attr("content") {
                        poster_url = content.trim().to_string();
                        break;
                    }
                }
            }
        }
    }

    // --- itemprop (Microdata) ---
    if director.is_empty() {
        for selector in [
            r#"[itemprop="director"] [itemprop="name"]"#,
            r#"[itemprop="director"]"#,
        ] {
            if let Ok(parsed) = Selector::parse(selector) {
                let names: Vec<String> = document
                    .select(&parsed)
                    .map(|element| element_text(&element))
                    .filter(|name| !name.is_empty())
                    .take(2)
                    .collect();
                if !names.is_empty() {
                    director = names.join("، ");
                    break;
                }
            }
        }
    }

    if cast.is_empty() {
        if let Ok(parsed) = Selector::parse(r#"[itemprop="actor"] [itemprop="name"]"#) {
            cast = document
                .select(&parsed)
                .map(|element| CastMember {
                    name: element_text(&element),
                    character: None,
                })
                .filter(|member| member.name.chars().count() > 1)
                .take(12)
                .collect();
        }
    }

    if genres.is_empty() {
        if let Ok(parsed) = Selector::parse(r#"[itemprop="genre"]"#) {
            genres = document
                .select(&parsed)
                .map(|element| element_text(&element))
                .filter(|name| !name.is_empty())
                .take(6)
                .collect();
        }
    }

    if countries.is_empty() {
        if let Ok(parsed) = Selector::parse(r#"[itemprop="countryOfOrigin"]"#) {
            for element in document.select(&parsed) {
                for country in split_countries(&element_text(&element)) {
                    if !countries.contains(&country) {
                        countries.push(country);
                    }
                }
            }
            countries.truncate(8);
        }
    }

    if !media_type_locked
        && genres
            .iter()
            .any(|genre| genre.contains("انیمیشن") || genre.to_lowercase().contains("animation"))
    {
        media_type = MediaType::Animation;
    }

    if title.is_empty() {
        let cleaned = crate::commands::scanner::clean_media_title(folder_name);
        title = cleaned.0;
        if year.is_none() {
            year = cleaned.1;
        }
    }
    if original_title.is_empty() {
        original_title = title.clone();
    }
    if rating < 0.0 {
        rating = 0.0;
    }

    // نام فایل ممکن است حاوی سال باشد و عنوان خالی را پر کند
    if title.is_empty() {
        title = crate::commands::scanner::clean_media_title(file_name).0;
    }
    let title = release_noise_regex().replace_all(&title, " ").to_string();
    let title = normalize_whitespace(&title);

    let mut images = collect_image_candidates(&document);
    if !poster_url.is_empty() {
        images.retain(|image| image != &poster_url);
        images.insert(0, poster_url.clone());
    }
    let backdrop_url = images
        .iter()
        .find(|image| image.as_str() != poster_url.as_str())
        .cloned()
        .unwrap_or_default();

    ParsedHtmlPayload {
        folder_name: folder_name.to_string(),
        source_html_name: file_name.to_string(),
        matched_profile_name: profile.map(|profile| profile.name.clone()),
        media_type,
        title,
        original_title,
        year,
        rating,
        runtime: None,
        director,
        cast,
        genres,
        countries,
        overview,
        poster_url,
        images,
        backdrop_url,
        trailer_url,
    }
}

fn matches_html(profile: &SiteProfile, html_lower: &str) -> bool {
    profile
        .url_signature
        .split([',', '،', ' ', '\t', '\n'])
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .any(|token| html_lower.contains(&token.to_lowercase()))
}

fn match_profile<'a>(profiles: &'a [SiteProfile], html_lower: &str) -> Option<&'a SiteProfile> {
    for profile in profiles {
        if matches_html(profile, html_lower) {
            return Some(profile);
        }
    }
    None
}

/// مسیرهای نسبی تصاویر را کنار فایل HTML به مسیر مطلق تبدیل می‌کند تا
/// ذخیره‌سازی پوستر و انتخاب نقش تصویر روی دیسک کار کند.
fn absolutize_asset(raw: &str, base_dir: &Path) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return trimmed.to_string();
    }
    let candidate = Path::new(trimmed);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_dir.join(
            trimmed
                .trim_start_matches("./")
                .replace(['/', '\\'], &std::path::MAIN_SEPARATOR.to_string()),
        )
    };
    if resolved.exists() {
        resolved.to_string_lossy().to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
pub async fn parse_saved_html(
    state: tauri::State<'_, AppState>,
    html_path: String,
    profile_id: Option<String>,
) -> Result<ParsedHtmlPayload, String> {
    let path = Path::new(&html_path);
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("فایل HTML در دسترس نیست: {error}"))?;
    if !metadata.is_file() {
        return Err("مسیر انتخاب‌شده یک فایل HTML نیست.".to_string());
    }
    if metadata.len() > 64 * 1024 * 1024 {
        return Err("حجم فایل HTML بیش از حد مجاز (۶۴ مگابایت) است.".to_string());
    }

    let html = tokio::fs::read_to_string(path)
        .await
        .map_err(|error| format!("خواندن فایل HTML ناموفق بود: {error}"))?;

    let profiles = crate::commands::site_profiles::list_site_profiles_inner(&state.pool).await?;
    let selected_profile: Option<SiteProfile> = match profile_id.as_deref() {
        Some(id) if !id.is_empty() && id != "auto" => {
            profiles.iter().find(|profile| profile.id == id).cloned()
        }
        _ => {
            let html_lower = html.to_lowercase();
            match_profile(&profiles, &html_lower).cloned()
        }
    };

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let folder_name = path
        .parent()
        .and_then(|parent| parent.file_name())
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.clone());

    let base_dir = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();

    let mut payload = tauri::async_runtime::spawn_blocking(move || {
        parse_html_impl(&html, &file_name, &folder_name, selected_profile.as_ref())
    })
    .await
    .map_err(|error| format!("پارس HTML ناموفق بود: {error}"))?;

    payload.poster_url = absolutize_asset(&payload.poster_url, &base_dir);
    payload.backdrop_url = absolutize_asset(&payload.backdrop_url, &base_dir);
    payload.images = payload
        .images
        .iter()
        .map(|image| absolutize_asset(image, &base_dir))
        .collect();

    Ok(payload)
}

/// انتخاب بومی فایل HTML با دیالوگ ویندوز (بدون محدودیت sandbox مرورگر).
#[tauri::command]
pub async fn pick_html_file(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب فایل HTML ذخیره‌شده")
        .add_filter("HTML", &["html", "htm"])
        .blocking_pick_file();

    match picked {
        None => Ok(None),
        Some(file_path) => file_path
            .into_path()
            .map(|path| Some(path.to_string_lossy().to_string()))
            .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}")),
    }
}
