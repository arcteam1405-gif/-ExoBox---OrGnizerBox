//! Pure helpers for Organizer series identity, folder-leaf detection, season
//! record merging and destination verification.
//!
//! This module uses only `std` so its tests can run standalone with `rustc --test`
//! as well as inside the crate. No database or filesystem writes happen here.

/// Media container extensions that are accepted as a real video file leaf.
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "m4v", "ts", "wmv", "flv", "mpg", "mpeg", "m2ts",
    "mts", "3gp", "ogv", "rmvb", "divx", "vob", "m2v", "asf",
];

/// Return the lowercase media extension when `name` ends with a real media
/// container extension. Folder suffixes such as `Dark.S01` or `Movie.2024`
/// are not media extensions.
pub fn media_extension(name: &str) -> Option<String> {
    let trimmed = name.trim().trim_end_matches(['/', '\\']).trim_matches('"');
    let (_, extension) = trimmed.rsplit_once('.')?;
    let lower = extension.to_ascii_lowercase();
    MEDIA_EXTENSIONS
        .iter()
        .any(|candidate| *candidate == lower)
        .then_some(lower)
}

fn stem_without_media_extension(name: &str) -> Option<&str> {
    let trimmed = name.trim().trim_end_matches(['/', '\\']).trim_matches('"');
    let (stem, extension) = trimmed.rsplit_once('.')?;
    let lower = extension.to_ascii_lowercase();
    MEDIA_EXTENSIONS
        .iter()
        .any(|candidate| *candidate == lower)
        .then_some(stem)
}

/// Decide whether the last segment of a path is the file leaf (and must be
/// removed before reading parent folders) or a folder (and must be kept as
/// folder evidence).
///
/// A dot alone is never proof of a file: `Dark.S01`, `Movie.2024` and
/// `My.Series.Release` are folder names. The leaf is a file only when it is
/// the known file name, carries a real media extension, or is the extensionless
/// stem of the known media file name.
pub fn is_file_leaf(value: &str, raw_name: &str) -> bool {
    let leaf = value
        .trim()
        .trim_end_matches(['/', '\\'])
        .trim_matches('"')
        .trim();
    if leaf.is_empty() || leaf.ends_with(':') {
        return false;
    }
    let raw = raw_name.trim().trim_matches('"').trim();
    if !raw.is_empty() && leaf.eq_ignore_ascii_case(raw) {
        return true;
    }
    if media_extension(leaf).is_some() {
        return true;
    }
    if let Some(stem) = stem_without_media_extension(raw) {
        if !stem.is_empty() && leaf.eq_ignore_ascii_case(stem) {
            return true;
        }
    }
    false
}

/// A folder-derived title must carry at least one letter. Numeric-only folder
/// names such as `01` are never accepted as series title evidence.
pub fn folder_title_candidate(title: &str) -> Option<&str> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return None;
    }
    let has_letter = trimmed
        .chars()
        .any(|ch| ch.is_alphabetic() && !ch.is_ascii_digit());
    has_letter.then_some(trimmed)
}

/// Union episode file names, keep first-seen order and ignore case-only
/// duplicates. Existing entries stay first so stored data is never lost.
pub fn merge_episode_files(existing: &[String], incoming: &[String]) -> Vec<String> {
    let mut merged: Vec<String> = Vec::with_capacity(existing.len() + incoming.len());
    for name in existing.iter().chain(incoming.iter()) {
        let clean = name.trim();
        if clean.is_empty() {
            continue;
        }
        if merged
            .iter()
            .any(|item| item.eq_ignore_ascii_case(clean))
        {
            continue;
        }
        merged.push(clean.to_string());
    }
    merged
}

/// Episode count for a merged season row: never below the stored count, the
/// incoming count, or the number of known files.
pub fn merge_episode_count(existing: u32, incoming: u32, files_len: usize) -> u32 {
    existing
        .max(incoming)
        .max(u32::try_from(files_len).unwrap_or(u32::MAX))
}

/// Canonical text for comparing a destination folder preview with the
/// destination the backend computes at enqueue time.
pub fn normalize_destination_text(value: &str) -> String {
    let replaced = value.trim().trim_matches('"').replace('\\', "/");
    let mut collapsed = String::with_capacity(replaced.len());
    let mut last_slash = false;
    for ch in replaced.chars() {
        if ch == '/' {
            if !last_slash && !collapsed.is_empty() {
                collapsed.push('/');
            }
            last_slash = true;
        } else {
            collapsed.push(ch);
            last_slash = false;
        }
    }
    collapsed
        .trim_end_matches('/')
        .trim()
        .to_lowercase()
}

/// True when both destination folders are the same Windows-style path,
/// ignoring case and slash direction.
pub fn same_destination_text(left: &str, right: &str) -> bool {
    !left.trim().is_empty()
        && normalize_destination_text(left) == normalize_destination_text(right)
}

/// Safety gate for automatic Organizer transfer of series files.
///
/// Applies only to Organizer-originated items (`organizer_origin`), so legacy
/// library items that represent a whole series keep their existing transfer
/// behaviour. A missing season number is allowed and never turned into
/// `Season 01`; an uncertain series identity, a non-episode role, or a missing
/// episode number blocks automatic transfer.
pub fn organizer_series_block_reason(
    organizer_origin: bool,
    series_like: bool,
    media_role: Option<&str>,
    series_id: Option<&str>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
) -> Option<String> {
    if !organizer_origin || !series_like {
        return None;
    }
    let series_id = series_id.map(str::trim).unwrap_or_default();
    if series_id.is_empty() {
        return Some(
            "هویت سریال از کاتالوگ مشخص نیست؛ انتقال خودکار متوقف شد و نیاز به تأیید دستی دارد."
                .to_string(),
        );
    }
    let role = media_role.map(str::trim).unwrap_or_default();
    if role != "episode" {
        return Some(format!(
            "نقش فایل برای سریال «{}» است و به‌عنوان قسمت عادی منتقل نمی‌شود؛ بررسی دستی لازم است.",
            if role.is_empty() { "نامشخص" } else { role }
        ));
    }
    if episode_number.is_none() {
        return Some(
            "شماره قسمت مشخص نیست؛ انتقال خودکار سریال بدون شماره قسمت انجام نمی‌شود."
                .to_string(),
        );
    }
    if let Some(season) = season_number {
        if season < 1 {
            return Some(format!(
                "شماره فصل نامعتبر است ({season})؛ انتقال خودکار متوقف شد."
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_folders_are_not_files() {
        assert!(!is_file_leaf("Dark.S01", "01.mkv"));
        assert!(!is_file_leaf("Dark.S02", "01.mkv"));
        assert!(!is_file_leaf("Dark.2024", "episode.mkv"));
        assert!(!is_file_leaf("Dark.2024", ""));
        assert!(!is_file_leaf("Movie.2024", "film.mkv"));
        assert!(!is_file_leaf("My.Series.Release", "episode.mkv"));
        assert!(!is_file_leaf("C:", "01.mkv"));
        assert!(!is_file_leaf("", "01.mkv"));
    }

    #[test]
    fn real_file_leaves_are_recognized() {
        assert!(is_file_leaf("01.mkv", "01.mkv"));
        assert!(is_file_leaf("Breaking.Bad.S01E01.mkv", "Breaking.Bad.S01E01.mkv"));
        assert!(is_file_leaf("episode.mp4", ""));
        assert!(is_file_leaf("01.MKV", "01.mkv"));
        // Extensionless leaf that is the stem of the known media file name.
        assert!(is_file_leaf("01", "01.mkv"));
        assert!(is_file_leaf("episode", "episode.mp4"));
        // Case-only differences are still the same file.
        assert!(is_file_leaf("EPISODE.MKV", "episode.mkv"));
    }

    #[test]
    fn leaf_detection_works_for_required_path_shapes() {
        let cases = [
            ("Dark.S01/01.mkv", "01.mkv", true),
            ("Dark.S02/01.mkv", "01.mkv", true),
            ("Dark.2024", "episode.mkv", false),
            ("Movie.2024", "film.mkv", false),
            ("My.Series.Release/episode.mkv", "episode.mkv", true),
            ("Breaking.Bad.S01E01.mkv", "Breaking.Bad.S01E01.mkv", true),
            ("Series.Name/Season 01/01.mkv", "01.mkv", true),
        ];
        for (path, raw_name, expected) in cases {
            let leaf = path
                .split(['/', '\\'])
                .filter(|part| !part.is_empty())
                .last()
                .unwrap();
            assert_eq!(is_file_leaf(leaf, raw_name), expected, "leaf {leaf} of {path}");
        }
    }

    #[test]
    fn folder_title_candidates_require_letters() {
        assert_eq!(folder_title_candidate("Dark"), Some("Dark"));
        assert_eq!(folder_title_candidate("تاریک"), Some("تاریک"));
        assert_eq!(folder_title_candidate("01"), None);
        assert_eq!(folder_title_candidate("  "), None);
        assert_eq!(folder_title_candidate("2024"), None);
    }

    #[test]
    fn episode_file_merge_is_additive_and_idempotent() {
        let existing = vec!["01.mkv".to_string(), "01-720p.mkv".to_string()];
        let incoming = vec!["01.MKV".to_string(), "01-1080p.mkv".to_string(), " ".to_string()];
        let merged = merge_episode_files(&existing, &incoming);
        assert_eq!(merged, vec!["01.mkv", "01-720p.mkv", "01-1080p.mkv"]);
        // Repeating the same input changes nothing.
        assert_eq!(merge_episode_files(&merged, &incoming), merged);
        // Empty incoming keeps all stored files.
        assert_eq!(merge_episode_files(&merged, &[]), merged);
    }

    #[test]
    fn episode_count_never_shrinks() {
        assert_eq!(merge_episode_count(3, 1, 2), 3);
        assert_eq!(merge_episode_count(1, 4, 2), 4);
        assert_eq!(merge_episode_count(0, 1, 3), 3);
    }

    #[test]
    fn destination_text_comparison_ignores_case_and_slashes() {
        assert!(same_destination_text(
            "D:\\Series\\Dark (2017)\\Season 01",
            "d:/series/dark (2017)/season 01/"
        ));
        assert!(!same_destination_text(
            "D:\\Series\\Dark (2017)\\Season 01",
            "D:\\Series\\Dark (2017)\\Season 02"
        ));
        assert!(!same_destination_text("", "D:\\Series"));
        assert!(!same_destination_text("D:\\\\Series\\\\Dark", "E:\\Series\\Dark"));
    }

    #[test]
    fn series_transfer_gate_blocks_only_uncertain_organizer_series() {
        // Valid episode, known season.
        assert_eq!(
            organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(1), Some(1)),
            None
        );
        // Unknown season is allowed and is never a reason to invent Season 01.
        assert_eq!(
            organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), None, Some(4)),
            None
        );
        // Missing episode number.
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(1), None).is_some());
        // Extra / unknown role.
        assert!(organizer_series_block_reason(true, true, Some("extra"), Some("t-dark"), Some(1), Some(1)).is_some());
        assert!(organizer_series_block_reason(true, true, Some("unknown"), Some("t-dark"), Some(1), Some(1)).is_some());
        // Missing series identity.
        assert!(organizer_series_block_reason(true, true, Some("episode"), None, Some(1), Some(1)).is_some());
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("  "), Some(1), Some(1)).is_some());
        // Invalid season number.
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(0), Some(1)).is_some());
        // Legacy non-organizer series items and movies are untouched by this gate.
        assert_eq!(
            organizer_series_block_reason(false, true, None, None, None, None),
            None
        );
        assert_eq!(
            organizer_series_block_reason(true, false, Some("movie"), None, None, None),
            None
        );
    }
}
