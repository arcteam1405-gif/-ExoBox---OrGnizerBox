//! Read-only reading of metadata sidecars next to archive media.
//!
//! Supported sidecars:
//! * `metadata.json` — parsed with serde_json; malformed fields are ignored safely.
//! * `tvshow.nfo` — small tolerant XML tag reader (handles namespace prefixes,
//!   comments, attributes and malformed/unclosed tags without panicking).
//! * Presence of `poster.jpg`, `poster.webp`, `trailer.mp4`, `MM_PLAY_TIME.ini`
//!   is recorded, but these files never become episode records.
//!
//! Nothing in this module writes to disk. Sidecar values are evidence, not truth:
//! the caller combines them with filename and folder evidence.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::normalize;

const MAX_SIDECAR_BYTES: u64 = 1024 * 1024;
const SIDECAR_NAMES: [&str; 6] = [
    "metadata.json",
    "tvshow.nfo",
    "poster.jpg",
    "poster.webp",
    "trailer.mp4",
    "mm_play_time.ini",
];

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SidecarEvidence {
    /// Files whose values were actually used (for example `metadata.json`, `tvshow.nfo`).
    pub sources: Vec<String>,
    /// All recognized sidecar files found in the file's folders (read-only).
    pub found_files: Vec<String>,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub year: Option<i64>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
    /// `series` or `movie` when the sidecar declares it.
    pub media_type: Option<String>,
    pub warnings: Vec<String>,
}

impl SidecarEvidence {
    pub fn has_fields(&self) -> bool {
        self.title.is_some()
            || self.original_title.is_some()
            || self.year.is_some()
            || self.imdb_id.is_some()
            || self.tmdb_id.is_some()
            || self.media_type.is_some()
    }

    pub fn title_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for value in [self.title.as_deref(), self.original_title.as_deref()] {
            let Some(value) = value else {
                continue;
            };
            let key = normalize::title_norm(value);
            if !key.is_empty() && !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }

    pub fn source_label(&self) -> Option<String> {
        if self.sources.is_empty() {
            None
        } else {
            Some(self.sources.join("+"))
        }
    }

    fn push_warning(&mut self, warning: String) {
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    fn push_found(&mut self, name: &str) {
        if !self.found_files.iter().any(|item| item.eq_ignore_ascii_case(name)) {
            self.found_files.push(name.to_string());
        }
    }

    fn push_source(&mut self, name: &str) {
        if !self.sources.iter().any(|item| item.eq_ignore_ascii_case(name)) {
            self.sources.push(name.to_string());
        }
    }
}

fn same_dir(left: &Path, right: &Path) -> bool {
    let left_norm = left.to_string_lossy().replace('\\', "/").to_lowercase();
    let right_norm = right.to_string_lossy().replace('\\', "/").to_lowercase();
    left_norm.trim_end_matches('/') == right_norm.trim_end_matches('/')
}

/// Candidate folders for a media file: immediate parent first, then ancestors.
/// The scan root is included only when it is the series folder itself
/// (relative path has at most two parts, e.g. `s1/01.mkv`). Shared roots such as
/// an archive or `Downloads` folder are never read as a series sidecar folder.
fn candidate_dirs(
    path: Option<&str>,
    root: Option<&str>,
    relative: Option<&str>,
) -> Vec<PathBuf> {
    let relative_clean = relative.unwrap_or_default().trim().replace('\\', "/");
    let root_path = root
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let file_path = path
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            root_path.as_ref().and_then(|root_path| {
                let rel = relative_clean.trim();
                (!rel.is_empty()).then(|| root_path.join(rel))
            })
        });
    let Some(file_path) = file_path else {
        return Vec::new();
    };
    let mut current = file_path.parent().map(Path::to_path_buf);
    let relative_parts = relative_clean
        .split('/')
        .filter(|part| !part.is_empty())
        .count();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut depth = 0usize;
    while let Some(dir) = current {
        if dir.as_os_str().is_empty() {
            break;
        }
        if let Some(root_path) = root_path.as_ref() {
            if same_dir(&dir, root_path) {
                // `s1/01.mkv` -> relative_parts == 2; root is the series folder.
                if relative_parts <= 2 {
                    dirs.push(dir);
                }
                break;
            }
        }
        if !dirs.iter().any(|existing| same_dir(existing, &dir)) {
            dirs.push(dir.clone());
        }
        depth += 1;
        if depth >= 4 {
            break;
        }
        current = dir.parent().map(Path::to_path_buf);
    }
    dirs
}

fn read_sidecar_text(path: &Path) -> Result<String, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("خواندن اطلاعات فایل جانبی ناموفق بود: {error}"))?;
    if metadata.len() > MAX_SIDECAR_BYTES {
        return Err("حجم فایل جانبی بیش از ۱ مگابایت است و نادیده گرفته شد.".to_string());
    }
    let bytes = std::fs::read(path)
        .map_err(|error| format!("خواندن فایل جانبی ناموفق بود: {error}"))?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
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

fn json_text(value: &Value, keys: &[&str]) -> Option<String> {
    let raw = lookup(value, keys)?;
    match raw {
        Value::String(text) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn json_year(value: &Value) -> Option<i64> {
    let raw = lookup(
        value,
        &[
            "year",
            "releaseYear",
            "release_year",
            "productionYear",
            "first_air_date",
            "firstAirDate",
            "release_date",
            "releaseDate",
        ],
    )?;
    let candidate = match raw {
        Value::Number(number) => number.as_i64()?,
        Value::String(text) => {
            let digits: String = normalize::latin_digits(text)
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .take(4)
                .collect();
            digits.parse::<i64>().ok()?
        }
        _ => return None,
    };
    (1800..=2099).contains(&candidate).then_some(candidate)
}

fn apply_json_value(evidence: &mut SidecarEvidence, value: &Value) {
    let mut candidates: Vec<&Value> = vec![value];
    for key in ["data", "metadata", "tmdb", "details", "tv", "show", "series", "movie", "info"] {
        if let Some(child) = value.get(key) {
            if child.is_object() {
                candidates.push(child);
            }
        }
    }
    for candidate in candidates {
        if evidence.title.is_none() {
            evidence.title = json_text(candidate, &["title", "name", "showTitle", "filmName", "movieName"]);
        }
        if evidence.original_title.is_none() {
            evidence.original_title = json_text(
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
        if evidence.year.is_none() {
            evidence.year = json_year(candidate);
        }
        if evidence.imdb_id.is_none() {
            evidence.imdb_id = json_text(candidate, &["imdbId", "imdb_id", "imdb"])
                .and_then(|raw| normalize::find_imdb_id(&raw).or(Some(raw.trim().to_string())))
                .filter(|id| id.starts_with("tt"));
        }
        if evidence.tmdb_id.is_none() {
            evidence.tmdb_id = json_text(candidate, &["tmdbId", "tmdb_id", "tmdb"])
                .and_then(|raw| normalize::normalize_tmdb_id(&raw));
        }
        if evidence.media_type.is_none() {
            evidence.media_type = json_text(candidate, &["mediaType", "media_type", "type", "kind"])
                .map(|raw| raw.trim().to_lowercase())
                .filter(|raw| matches!(raw.as_str(), "series" | "tv" | "show" | "movie" | "film"))
                .map(|raw| match raw.as_str() {
                    "tv" | "show" | "series" => "series".to_string(),
                    _ => "movie".to_string(),
                });
        }
    }
}

fn parse_metadata_json(raw: &str, evidence: &mut SidecarEvidence) {
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(_) => {
            evidence.push_warning("metadata.json نامعتبر است و نادیده گرفته شد.".to_string());
            return;
        }
    };
    let mut local = SidecarEvidence::default();
    apply_json_value(&mut local, &parsed);
    let contributed = local.has_fields();
    merge_into(evidence, local);
    if contributed {
        evidence.push_source("metadata.json");
    }
}

fn decode_xml_entities(raw: &str) -> String {
    let mut decoded = raw
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    // Numeric entities are decoded in a second pass.
    let mut out = String::with_capacity(decoded.len());
    let mut rest = decoded.as_str();
    while let Some(start) = rest.find("&#") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let Some(end) = tail.find(';') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let number = &tail[..end];
        let parsed = if let Some(hex) = number.strip_prefix('x').or_else(|| number.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()
        } else {
            number.parse::<u32>().ok()
        };
        if let Some(ch) = parsed.and_then(char::from_u32) {
            out.push(ch);
            rest = &tail[end + 1..];
        } else {
            out.push_str(&rest[start..start + 2]);
            rest = &rest[start + 2..];
        }
    }
    out.push_str(rest);
    decoded = out;
    decoded.trim().to_string()
}

fn strip_xml_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    loop {
        let Some(start) = rest.find("<!--") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let tail = &rest[start + 4..];
        if let Some(end) = tail.find("-->") {
            rest = &tail[end + 3..];
        } else {
            break;
        }
    }
    out
}

fn local_tag_name(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('/')
        .trim()
        .rsplit(':')
        .next()
        .unwrap_or("")
        .to_lowercase()
}

fn tag_attribute(tag: &str, wanted: &str) -> Option<String> {
    let lowered = tag.to_lowercase();
    let wanted = wanted.to_lowercase();
    let index = lowered.find(&wanted)?;
    let tail = &tag[index + wanted.len()..];
    let tail = tail.trim_start();
    let tail = tail.strip_prefix('=')?;
    let tail = tail.trim_start();
    let quote = tail.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &tail[1..];
    let end = inner.find(quote)?;
    Some(inner[..end].trim().to_string())
}

/// Tolerant XML reader for `tvshow.nfo`. It extracts simple tags by local name
/// (namespace prefixes are ignored) and never panics on malformed input.
fn parse_tvshow_nfo(raw: &str, evidence: &mut SidecarEvidence) {
    let cleaned = strip_xml_comments(raw);
    if !cleaned.contains('<') {
        evidence.push_warning("tvshow.nfo ساختار XML معتبر ندارد و نادیده گرفته شد.".to_string());
        return;
    }
    let mut local = SidecarEvidence::default();
    let mut malformed = false;
    let mut cursor = 0usize;
    while let Some(open_rel) = cleaned[cursor..].find('<') {
        let open = cursor + open_rel;
        let Some(close_rel) = cleaned[open..].find('>') else {
            malformed = true;
            break;
        };
        let close = open + close_rel;
        let tag_content = &cleaned[open + 1..close];
        cursor = close + 1;
        if tag_content.starts_with('!')
            || tag_content.starts_with('?')
            || tag_content.trim_start().starts_with('/')
        {
            continue;
        }
        let self_closing = tag_content.trim_end().ends_with('/');
        let name_part = tag_content
            .trim_end_matches('/')
            .trim()
            .split_whitespace()
            .next()
            .unwrap_or("");
        let local_name = local_tag_name(name_part);
        if local_name.is_empty() || self_closing {
            continue;
        }
        let is_leaf = matches!(
            local_name.as_str(),
            "title"
                | "showtitle"
                | "originaltitle"
                | "original_title"
                | "year"
                | "premiered"
                | "firstaired"
                | "imdbid"
                | "imdb_id"
                | "imdb"
                | "tmdbid"
                | "tmdb_id"
                | "tmdb"
                | "id"
                | "uniqueid"
                | "type"
                | "mediatype"
        );
        // Container tags (tvshow, movie, ...) must not skip their children.
        if !is_leaf {
            continue;
        }
        // Find the matching closing tag by local name.
        let mut search = cursor;
        let mut inner: Option<(usize, usize)> = None;
        while let Some(close_start_rel) = cleaned[search..].find("</") {
            let close_start = search + close_start_rel;
            let Some(close_end_rel) = cleaned[close_start..].find('>') else {
                break;
            };
            let close_end = close_start + close_end_rel;
            let close_name = local_tag_name(&cleaned[close_start + 2..close_end]);
            if close_name == local_name {
                inner = Some((close_start, close_end));
                break;
            }
            search = close_end + 1;
        }
        let Some((inner_end_start, inner_end)) = inner else {
            malformed = true;
            continue;
        };
        let text = decode_xml_entities(&cleaned[cursor..inner_end_start]);
        cursor = inner_end + 1;
        match local_name.as_str() {
            "title" | "showtitle" if local.title.is_none() => {
                if !text.is_empty() {
                    local.title = Some(text);
                }
            }
            "originaltitle" | "original_title" if local.original_title.is_none() => {
                if !text.is_empty() {
                    local.original_title = Some(text);
                }
            }
            "year" | "premiered" | "firstaired" if local.year.is_none() => {
                let digits: String = text.chars().filter(|ch| ch.is_ascii_digit()).take(4).collect();
                if let Ok(year) = digits.parse::<i64>() {
                    if (1800..=2099).contains(&year) {
                        local.year = Some(year);
                    }
                }
            }
            "imdbid" | "imdb_id" | "imdb" if local.imdb_id.is_none() => {
                if let Some(id) = normalize::find_imdb_id(&text).or_else(|| {
                    let trimmed = text.trim();
                    trimmed.starts_with("tt").then(|| trimmed.to_string())
                }) {
                    local.imdb_id = Some(id);
                }
            }
            "tmdbid" | "tmdb_id" | "tmdb" if local.tmdb_id.is_none() => {
                local.tmdb_id = normalize::normalize_tmdb_id(&text);
            }
            "id" if local.imdb_id.is_none() && text.trim().starts_with("tt") => {
                local.imdb_id = normalize::find_imdb_id(&text);
            }
            "uniqueid" => {
                let kind = tag_attribute(tag_content, "type").unwrap_or_default().to_lowercase();
                if kind.contains("imdb") && local.imdb_id.is_none() {
                    local.imdb_id = normalize::find_imdb_id(&text).or_else(|| {
                        let trimmed = text.trim();
                        trimmed.starts_with("tt").then(|| trimmed.to_string())
                    });
                } else if (kind.contains("tmdb") || kind.contains("themoviedb")) && local.tmdb_id.is_none() {
                    local.tmdb_id = normalize::normalize_tmdb_id(&text);
                }
            }
            "type" | "mediatype" if local.media_type.is_none() => {
                let lowered = text.trim().to_lowercase();
                if matches!(lowered.as_str(), "series" | "tv" | "show" | "movie" | "film") {
                    local.media_type = Some(match lowered.as_str() {
                        "tv" | "show" | "series" => "series".to_string(),
                        _ => "movie".to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    if malformed {
        local.push_warning("tvshow.nfo کامل یا معتبر نیست؛ فقط بخش‌های سالم خوانده شد.".to_string());
    }
    let contributed = local.has_fields() || !local.warnings.is_empty();
    merge_into(evidence, local);
    if contributed {
        evidence.push_source("tvshow.nfo");
    }
}

fn merge_into(target: &mut SidecarEvidence, other: SidecarEvidence) {
    if target.title.is_none() {
        target.title = other.title;
    }
    if target.original_title.is_none() {
        target.original_title = other.original_title;
    }
    if target.year.is_none() {
        target.year = other.year;
    }
    if target.imdb_id.is_none() {
        target.imdb_id = other.imdb_id;
    }
    if target.tmdb_id.is_none() {
        target.tmdb_id = other.tmdb_id;
    }
    if target.media_type.is_none() {
        target.media_type = other.media_type;
    }
    for warning in other.warnings {
        target.push_warning(warning);
    }
}

/// Read supported metadata sidecars for one media request. Read-only.
pub fn read_for_request(
    path: Option<&str>,
    root: Option<&str>,
    relative: Option<&str>,
) -> SidecarEvidence {
    let mut evidence = SidecarEvidence::default();
    let dirs = candidate_dirs(path, root, relative);
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if SIDECAR_NAMES.iter().any(|wanted| name.eq_ignore_ascii_case(wanted)) {
                names.push(name);
            }
        }
        names.sort();
        for name in names {
            evidence.push_found(&name);
            let lower = name.to_lowercase();
            if lower == "metadata.json" && evidence.title.is_none() && evidence.original_title.is_none() {
                match read_sidecar_text(&dir.join(&name)) {
                    Ok(raw) => parse_metadata_json(&raw, &mut evidence),
                    Err(error) => evidence.push_warning(format!("{name}: {error}")),
                }
            } else if lower == "tvshow.nfo" {
                match read_sidecar_text(&dir.join(&name)) {
                    Ok(raw) => parse_tvshow_nfo(&raw, &mut evidence),
                    Err(error) => evidence.push_warning(format!("{name}: {error}")),
                }
            }
        }
    }
    evidence
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("exo-sidecar-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("s1")).unwrap();
        std::fs::write(dir.join("s1").join("01.mkv"), b"video").unwrap();
        dir
    }

    #[test]
    fn metadata_json_and_tvshow_nfo_are_parsed_read_only() {
        let dir = fixture_dir("both");
        let metadata = r#"{"title":"Game of Thrones","originalTitle":"Game of Thrones","year":2011,"imdbId":"tt0944947","tmdbId":1399,"mediaType":"series"}"#;
        let nfo = r#"<?xml version="1.0"?><tvshow xmlns:mp="http://example"><mp:title>بازی تاج‌وتخت</mp:title><originaltitle>Game of Thrones</originaltitle><year>2011</year><uniqueid type="imdb" default="true">tt0944947</uniqueid><uniqueid type="tmdb">1399</uniqueid></tvshow>"#;
        std::fs::write(dir.join("metadata.json"), metadata).unwrap();
        std::fs::write(dir.join("tvshow.nfo"), nfo).unwrap();
        std::fs::write(dir.join("poster.jpg"), b"jpg").unwrap();
        std::fs::write(dir.join("poster.webp"), b"webp").unwrap();
        std::fs::write(dir.join("trailer.mp4"), b"trailer").unwrap();
        std::fs::write(dir.join("MM_PLAY_TIME.ini"), b"time=0").unwrap();
        let before_meta = std::fs::read(dir.join("metadata.json")).unwrap();
        let before_nfo = std::fs::read(dir.join("tvshow.nfo")).unwrap();

        let file = dir.join("s1").join("01.mkv");
        let evidence = read_for_request(
            Some(&file.to_string_lossy()),
            Some(&dir.to_string_lossy()),
            Some("s1/01.mkv"),
        );
        assert_eq!(evidence.title.as_deref(), Some("Game of Thrones"));
        assert_eq!(evidence.year, Some(2011));
        assert_eq!(evidence.imdb_id.as_deref(), Some("tt0944947"));
        assert_eq!(evidence.tmdb_id.as_deref(), Some("1399"));
        assert_eq!(evidence.media_type.as_deref(), Some("series"));
        assert!(evidence.sources.iter().any(|s| s == "metadata.json"));
        assert!(evidence.sources.iter().any(|s| s == "tvshow.nfo"));
        for expected in ["metadata.json", "tvshow.nfo", "poster.jpg", "poster.webp", "trailer.mp4", "MM_PLAY_TIME.ini"] {
            assert!(evidence.found_files.iter().any(|f| f == expected), "missing {expected}");
        }
        assert_eq!(std::fs::read(dir.join("metadata.json")).unwrap(), before_meta);
        assert_eq!(std::fs::read(dir.join("tvshow.nfo")).unwrap(), before_nfo);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn malformed_sidecars_are_safe_and_namespaced_nfo_works() {
        let dir = fixture_dir("malformed");
        std::fs::write(dir.join("metadata.json"), b"{not json").unwrap();
        std::fs::write(dir.join("tvshow.nfo"), b"<tvshow><title>Broken").unwrap();
        let file = dir.join("s1").join("01.mkv");
        let evidence = read_for_request(
            Some(&file.to_string_lossy()),
            Some(&dir.to_string_lossy()),
            Some("s1/01.mkv"),
        );
        assert!(evidence.title.is_none());
        assert!(!evidence.warnings.is_empty());
        let _ = std::fs::remove_dir_all(&dir);

        let dir = fixture_dir("namespace");
        std::fs::write(
            dir.join("tvshow.nfo"),
            b"<ns:tvshow xmlns:ns=\"urn:test\"><ns:title>Dark</ns:title><ns:year>2017</ns:year></ns:tvshow>",
        )
        .unwrap();
        let file = dir.join("s1").join("01.mkv");
        let evidence = read_for_request(
            Some(&file.to_string_lossy()),
            Some(&dir.to_string_lossy()),
            Some("s1/01.mkv"),
        );
        assert_eq!(evidence.title.as_deref(), Some("Dark"));
        assert_eq!(evidence.year, Some(2017));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
