//! Stage C — pure identity helpers for Series → Season → Episode → Physical file.
//!
//! Identity layers are independent:
//! - Series identity: catalog id first, then a stable title + year fallback.
//! - Season identity: series + season; unknown is explicit, never Season 01.
//! - Episode identity: only real numbered episodes (`role = episode`) share a
//!   key across versions. Unnumbered files and extras keep a per-file key, so
//!   they never collapse into one episode or one version group.
//! - File identity: content hash first, then normalized path, then file name,
//!   then internal id. Each physical file keeps its own identity.
//!
//! This module is std-only so its unit tests can run with `rustc --test`.

fn normalize_identity_text(value: &str) -> String {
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

fn normalize_identity_path(value: &str) -> String {
    value
        .trim()
        .replace('\\', "/")
        .to_lowercase()
        .trim_end_matches('/')
        .to_string()
}

fn clean(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

/// Series identity: catalog id is the strongest evidence; title + year is the
/// fallback. An empty or generic-less fallback never invents an identity.
pub fn series_identity_key(
    series_id: Option<&str>,
    title_fallback: Option<&str>,
    year: Option<i64>,
) -> Option<String> {
    if let Some(id) = clean(series_id) {
        return Some(format!("catalog:{}", id.to_lowercase()));
    }
    let title = clean(title_fallback)
        .map(normalize_identity_text)
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }
    match year.filter(|value| *value > 0) {
        Some(year) => Some(format!("title:{title}|{year}")),
        None => Some(format!("title:{title}|")),
    }
}

/// Season identity: series + season number. A missing season stays
/// `season:unknown` and is never turned into `season:1`.
pub fn season_identity_key(
    series_key: Option<&str>,
    season_number: Option<i64>,
) -> Option<String> {
    let series_key = clean(series_key)?;
    let season = season_number
        .map(|number| number.to_string())
        .unwrap_or_else(|| "unknown".to_string());
    Some(format!("{series_key}|season:{season}"))
}

/// Episode identity: shared by real versions of one numbered episode.
/// Everything else (no episode number, extra, trailer, unknown role) gets a
/// per-file key and can never merge two different physical files.
pub fn episode_identity_key(
    series_key: &str,
    season_number: Option<i64>,
    episode_number: Option<i64>,
    media_role: Option<&str>,
    file_key: &str,
) -> String {
    let season = season_number
        .map(|number| number.to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let role = clean(media_role).unwrap_or_default();
    match episode_number {
        Some(number) if role == "episode" && number > 0 => {
            format!("{series_key}|season:{season}|episode:{number}")
        }
        _ => format!("{series_key}|season:{season}|file:{file_key}"),
    }
}

/// File identity: content hash first, then real paths, then physical file
/// name, then internal id. Two different physical files never share a key.
pub fn file_identity_key(
    source_path: Option<&str>,
    primary_file_path: Option<&str>,
    primary_file_name: Option<&str>,
    content_hash: Option<&str>,
    fallback_id: Option<&str>,
) -> Option<String> {
    if let Some(hash) = clean(content_hash) {
        return Some(format!("hash:{}", normalize_identity_path(hash)));
    }
    for candidate in [source_path, primary_file_path] {
        if let Some(path) = clean(candidate) {
            return Some(format!("path:{}", normalize_identity_path(path)));
        }
    }
    if let Some(name) = clean(primary_file_name) {
        return Some(format!("name:{}", name.to_lowercase()));
    }
    clean(fallback_id).map(|id| format!("id:{}", id.to_lowercase()))
}

/// Independent identity keys for one record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaIdentityKeys {
    pub series_key: Option<String>,
    pub season_key: Option<String>,
    pub episode_key: String,
    pub file_key: String,
}

/// Build all four keys from plain record fields. Movies keep only a file key.
pub fn media_identity_keys(
    series_like: bool,
    series_id: Option<&str>,
    title: Option<&str>,
    year: Option<i64>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
    media_role: Option<&str>,
    file_key: &str,
) -> MediaIdentityKeys {
    if !series_like {
        return MediaIdentityKeys {
            series_key: None,
            season_key: None,
            episode_key: format!("file:{file_key}"),
            file_key: file_key.to_string(),
        };
    }
    let series_key = series_identity_key(series_id, title, year);
    let season_key = season_identity_key(series_key.as_deref(), season_number);
    let episode_key = episode_identity_key(
        series_key.as_deref().unwrap_or("unknown"),
        season_number,
        episode_number,
        media_role,
        file_key,
    );
    MediaIdentityKeys {
        series_key,
        season_key,
        episode_key,
        file_key: file_key.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_identity_prefers_catalog_id_and_uses_title_year_fallback() {
        assert_eq!(
            series_identity_key(Some("t-dark"), Some("Dark"), Some(2017)).as_deref(),
            Some("catalog:t-dark")
        );
        assert_eq!(
            series_identity_key(None, Some("Dark"), Some(2017)).as_deref(),
            Some("title:dark|2017")
        );
        assert_ne!(
            series_identity_key(None, Some("Dark"), Some(2017)),
            series_identity_key(None, Some("Dark"), Some(2020))
        );
        assert_eq!(series_identity_key(None, Some("   "), None), None);
    }

    #[test]
    fn season_identity_keeps_unknown_explicit() {
        let series = series_identity_key(Some("t-dark"), None, None);
        assert_eq!(
            season_identity_key(series.as_deref(), Some(2)).as_deref(),
            Some("catalog:t-dark|season:2")
        );
        assert_eq!(
            season_identity_key(series.as_deref(), None).as_deref(),
            Some("catalog:t-dark|season:unknown")
        );
        assert_ne!(
            season_identity_key(series.as_deref(), None),
            season_identity_key(series.as_deref(), Some(1))
        );
        assert_eq!(season_identity_key(None, Some(1)), None);
    }

    #[test]
    fn episode_identity_groups_versions_but_not_different_episodes() {
        let first = episode_identity_key("catalog:t-dark", Some(1), Some(1), Some("episode"), "path:a");
        let second_version = episode_identity_key("catalog:t-dark", Some(1), Some(1), Some("episode"), "path:b");
        let other_episode = episode_identity_key("catalog:t-dark", Some(1), Some(2), Some("episode"), "path:a");
        let other_season = episode_identity_key("catalog:t-dark", Some(2), Some(1), Some("episode"), "path:a");
        assert_eq!(first, second_version);
        assert_ne!(first, other_episode);
        assert_ne!(first, other_season);
        assert_eq!(first, "catalog:t-dark|season:1|episode:1");
    }

    #[test]
    fn unnumbered_and_extra_files_keep_per_file_identity() {
        let unnumbered_a = episode_identity_key("catalog:t-dark", Some(1), None, Some("episode"), "path:a");
        let unnumbered_b = episode_identity_key("catalog:t-dark", Some(1), None, Some("episode"), "path:b");
        assert_ne!(unnumbered_a, unnumbered_b);
        assert!(!unnumbered_a.contains("|episode:"));
        let extra = episode_identity_key("catalog:t-dark", Some(1), Some(1), Some("extra"), "path:a");
        assert_ne!(extra, "catalog:t-dark|season:1|episode:1");
        let unknown_season = episode_identity_key("catalog:t-dark", None, None, Some("unknown"), "path:a");
        assert!(unknown_season.contains("season:unknown"));
        assert!(!unknown_season.contains("season:1"));
    }

    #[test]
    fn file_identity_prefers_hash_then_path_then_name_then_id() {
        assert_eq!(
            file_identity_key(Some("D:\\Archive\\A.mkv"), None, Some("A.mkv"), Some("ABC123"), Some("id")).as_deref(),
            Some("hash:abc123")
        );
        assert_eq!(
            file_identity_key(Some("D:\\Archive\\A.mkv"), None, Some("A.mkv"), None, Some("id")).as_deref(),
            Some("path:d:/archive/a.mkv")
        );
        assert_eq!(
            file_identity_key(None, None, Some("A.MKV"), None, Some("id")).as_deref(),
            Some("name:a.mkv")
        );
        assert_eq!(
            file_identity_key(None, None, None, None, Some("Org-ABC")).as_deref(),
            Some("id:org-abc")
        );
        assert_ne!(
            file_identity_key(Some("J:/A/01.mkv"), None, None, None, None),
            file_identity_key(Some("J:/A/02.mkv"), None, None, None, None)
        );
    }

    #[test]
    fn keys_are_independent_for_versions_of_one_episode() {
        let first = media_identity_keys(
            true,
            Some("t-dark"),
            Some("Dark"),
            Some(2017),
            Some(1),
            Some(1),
            Some("episode"),
            "path:d:/archive/dark/s01e01.1080p.mkv",
        );
        let second = media_identity_keys(
            true,
            Some("t-dark"),
            Some("Dark"),
            Some(2017),
            Some(1),
            Some(1),
            Some("episode"),
            "path:d:/archive/dark/s01e01.720p.mkv",
        );
        assert_eq!(first.series_key, second.series_key);
        assert_eq!(first.season_key, second.season_key);
        assert_eq!(first.episode_key, second.episode_key);
        assert_ne!(first.file_key, second.file_key);
        let movie = media_identity_keys(false, None, Some("Verity"), Some(2026), None, None, Some("movie"), "path:x");
        assert_eq!(movie.series_key, None);
        assert_eq!(movie.episode_key, "file:path:x");
    }
}
