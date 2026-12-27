//! Pure helpers for Organizer series identity, folder-leaf detection, season
//! record merging and destination verification.
//!
//! This module uses only `std` so its tests can run standalone with `rustc --test`
//! as well as inside the crate. No database or filesystem writes happen here.

use std::cmp::Ordering;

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

/// Technical folder names are never series titles.
pub fn is_technical_folder_name(name: &str) -> bool {
    let compact: String = name
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if compact.is_empty() {
        return true;
    }
    const TECHNICAL: &[&str] = &[
        "480p", "720p", "1080p", "2160p", "4k", "8k", "uhd", "hdr", "hdr10", "webdl",
        "webrip", "bluray", "brrip", "bdrip", "hdrip", "dvdrip", "remux", "x264", "x265",
        "hevc", "aac", "ac3", "dts", "dubbed", "dub", "dual", "sub", "subbed", "hardsub",
        "softsub", "farsi", "persian", "quality", "version", "دوبله", "دوزبانه", "زیرنویس",
        "کیفیت", "نسخه",
    ];
    if TECHNICAL.contains(&compact.as_str()) {
        return true;
    }
    let tokens: Vec<String> = name
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect();
    !tokens.is_empty() && tokens.iter().all(|token| TECHNICAL.contains(&token.as_str()))
}

/// A folder-derived title must carry at least one letter and must not be a
/// technical quality/codec folder or a generic folder name such as `Series`,
/// `Folder` or `New folder`. Numeric-only folder names such as `01` are never
/// accepted as series title evidence.
pub fn folder_title_candidate(title: &str) -> Option<&str> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return None;
    }
    let has_letter = trimmed
        .chars()
        .any(|ch| ch.is_alphabetic() && !ch.is_ascii_digit());
    if !has_letter || is_technical_folder_name(trimmed) || is_generic_folder_name(trimmed) {
        return None;
    }
    Some(trimmed)
}

/// Generic folder names such as `Folder`, `New folder`, `Series`, `Collection`
/// carry no series identity. `Movie` stays a valid folder title (for example
/// `Movie.2024`) so existing folder-title behaviour is preserved.
pub fn is_generic_folder_name(title: &str) -> bool {
    let normalized = latin_digits(title).to_lowercase();
    let tokens: Vec<String> = normalized
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return true;
    }
    const FOLDER_GENERIC: &[&str] = &[
        "episode", "ep", "video", "clip", "part", "sample", "unknown", "vid", "file",
        "folder", "folders", "collection", "collections", "series", "serial", "tv", "tvshow",
        "tvshows", "download", "downloads", "misc", "other", "media", "temp", "temporary",
        "stuff", "new", "قسمت", "ویدیو", "پارت", "پوشه", "مجموعه", "سریال", "دانلود",
        "جدید",
    ];
    tokens.iter().all(|token| {
        let stem = token.trim_end_matches(|ch: char| ch.is_ascii_digit());
        stem.is_empty() || FOLDER_GENERIC.contains(&stem)
    })
}

/// Generic file/folder names such as `episode.mkv`, `episode1.mkv`,
/// `video.mp4`, `Folder`, `Series` or `Collection` carry no title identity, so
/// the parent folder title is used instead. Trailing digits are ignored during
/// the check (`episode1` is still generic).
pub fn is_generic_title(title: &str) -> bool {
    let normalized = latin_digits(title).to_lowercase();
    let tokens: Vec<String> = normalized
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return true;
    }
    const GENERIC: &[&str] = &[
        "episode", "ep", "video", "movie", "film", "clip", "part", "sample", "unknown",
        "vid", "file", "folder", "folders", "collection", "collections", "series", "serial",
        "tv", "tvshow", "tvshows", "download", "downloads", "misc", "other", "media", "temp",
        "temporary", "stuff", "new", "قسمت", "فیلم", "ویدیو", "پارت", "پوشه", "مجموعه",
        "سریال", "دانلود", "جدید",
    ];
    tokens.iter().all(|token| {
        let stem = token.trim_end_matches(|ch: char| ch.is_ascii_digit());
        stem.is_empty() || GENERIC.contains(&stem)
    })
}

/// Missing numbers in a legacy numbered sequence (for example 1,2,4,5 -> [3]).
/// The original numbers are kept as-is; missing numbers are only reported.
pub fn missing_original_numbers(numbers: &[Option<i64>]) -> Vec<i64> {
    let present: Vec<i64> = numbers.iter().filter_map(|value| *value).collect();
    if present.len() < 2 {
        return Vec::new();
    }
    let min = *present.iter().min().unwrap_or(&1);
    let max = *present.iter().max().unwrap_or(&1);
    let mut missing = Vec::new();
    let mut value = min;
    while value <= max {
        if !present.contains(&value) {
            missing.push(value);
        }
        value += 1;
    }
    missing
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

/// Advisory size hint from the mother prompt (70 MB): useful evidence, never
/// a hard rule for deciding series vs movie.
pub const LARGE_FILE_HINT_BYTES: u64 = 70 * 1024 * 1024;

/// One video file inside a folder, with its size for group evidence.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacyFileInput {
    pub name: String,
    pub size_bytes: u64,
}

/// Folder-level evidence for legacy/unnumbered series files.
///
/// This is evidence, not a decision: it never invents a season or an episode
/// number. The original file names are preserved in `natural_order`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacyFolderGroup {
    pub folder_title: Option<String>,
    pub video_count: usize,
    pub extensions: Vec<String>,
    pub mixed_extensions: bool,
    /// `numbered` | `unnumbered` | `mixed` | `explicit` | `empty`.
    pub pattern: String,
    /// Original names in natural display order (never renamed).
    pub natural_order: Vec<String>,
    /// Numbers taken from the original file names, aligned with `natural_order`.
    pub original_numbers: Vec<Option<i64>>,
    /// Proposed episode numbers; always `None` for legacy bare numbers so a
    /// position or a gap is never turned into a fabricated episode number.
    pub proposed_episodes: Vec<Option<i64>>,
    /// Unknown season stays `None` (no fake Season 01).
    pub season: Option<i64>,
    /// Jalali year preserved as evidence; never converted automatically.
    pub jalali_year: Option<i64>,
    pub large_file_hint: bool,
    pub series_likely: bool,
    pub reason: String,
}

fn latin_digits(input: &str) -> String {
    input
        .chars()
        .map(|ch| match ch {
            '\u{06F0}'..='\u{06F9}' => char::from_u32('0' as u32 + (ch as u32 - '\u{06F0}' as u32)).unwrap_or(ch),
            '\u{0660}'..='\u{0669}' => char::from_u32('0' as u32 + (ch as u32 - '\u{0660}' as u32)).unwrap_or(ch),
            other => other,
        })
        .collect()
}

fn strip_media_suffix(name: &str) -> &str {
    let trimmed = name.trim();
    if let Some((stem, extension)) = trimmed.rsplit_once('.') {
        let lower = extension.to_ascii_lowercase();
        if MEDIA_EXTENSIONS.iter().any(|candidate| *candidate == lower) {
            return stem;
        }
    }
    trimmed
}

/// A bare file number such as `1.mkv` or `۰۴.avi`. It is original file
/// evidence only, not an automatic episode number.
pub fn bare_file_number(name: &str) -> Option<i64> {
    let stem = latin_digits(strip_media_suffix(name).trim());
    if stem.is_empty() || !stem.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let value = stem.parse::<i64>().ok()?;
    if (1..=999).contains(&value) {
        Some(value)
    } else {
        None
    }
}

/// Split a Jalali (Persian) year from a title/folder name. The year is kept in
/// the returned tuple and is never converted to Gregorian.
pub fn split_jalali_year(input: &str) -> (String, Option<i64>) {
    let normalized = latin_digits(input);
    let mut kept: Vec<&str> = Vec::new();
    let mut year: Option<i64> = None;
    for token in normalized.split_whitespace() {
        if year.is_none()
            && token.len() == 4
            && token.chars().all(|ch| ch.is_ascii_digit())
        {
            if let Ok(value) = token.parse::<i64>() {
                if (1300..=1499).contains(&value) {
                    year = Some(value);
                    continue;
                }
            }
        }
        kept.push(token);
    }
    if year.is_none() {
        return (input.trim().to_string(), None);
    }
    (kept.join(" "), year)
}

enum NaturalToken {
    Number(u128),
    Text(String),
}

fn natural_tokens(input: &str) -> Vec<NaturalToken> {
    let folded = latin_digits(input).to_lowercase();
    let mut tokens: Vec<NaturalToken> = Vec::new();
    let mut buffer = String::new();
    let mut current_is_digit: Option<bool> = None;
    for ch in folded.chars() {
        let is_digit = ch.is_ascii_digit();
        match current_is_digit {
            Some(value) if value == is_digit => buffer.push(ch),
            Some(value) => {
                tokens.push(if value {
                    NaturalToken::Number(buffer.parse::<u128>().unwrap_or(0))
                } else {
                    NaturalToken::Text(buffer.to_lowercase())
                });
                buffer = String::from(ch);
                current_is_digit = Some(is_digit);
            }
            None => {
                buffer.push(ch);
                current_is_digit = Some(is_digit);
            }
        }
    }
    if let Some(value) = current_is_digit {
        tokens.push(if value {
            NaturalToken::Number(buffer.parse::<u128>().unwrap_or(0))
        } else {
            NaturalToken::Text(buffer.to_lowercase())
        });
    }
    tokens
}

/// Natural comparison used for display order. Persian/Arabic digits are
/// normalized for comparison only; the original strings are never changed.
pub fn natural_compare(left: &str, right: &str) -> Ordering {
    let left_tokens = natural_tokens(left);
    let right_tokens = natural_tokens(right);
    for (l, r) in left_tokens.iter().zip(right_tokens.iter()) {
        let ordering = match (l, r) {
            (NaturalToken::Number(x), NaturalToken::Number(y)) => x.cmp(y),
            (NaturalToken::Text(x), NaturalToken::Text(y)) => x.cmp(y),
            (NaturalToken::Number(_), NaturalToken::Text(_)) => Ordering::Less,
            (NaturalToken::Text(_), NaturalToken::Number(_)) => Ordering::Greater,
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left_tokens.len().cmp(&right_tokens.len())
}

fn has_explicit_episode_marker(name: &str) -> bool {
    let lower = latin_digits(name).to_lowercase();
    for token in lower.split(|ch: char| !ch.is_ascii_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if let Some(rest) = token.strip_prefix('s') {
            if let Some((season, episode)) = rest.split_once('e') {
                if !season.is_empty()
                    && !episode.is_empty()
                    && season.chars().all(|ch| ch.is_ascii_digit())
                    && episode.chars().all(|ch| ch.is_ascii_digit())
                {
                    return true;
                }
            }
        }
        if let Some((left, right)) = token.split_once('x') {
            if !left.is_empty()
                && !right.is_empty()
                && left.chars().all(|ch| ch.is_ascii_digit())
                && right.chars().all(|ch| ch.is_ascii_digit())
            {
                return true;
            }
        }
    }
    false
}

fn has_series_title_hint(title: Option<&str>) -> bool {
    let Some(title) = title else {
        return false;
    };
    let lower = title.to_lowercase();
    lower.contains("series")
        || lower.contains("serial")
        || title.contains("سریال")
        || title.contains("سریال‌")
}

/// Analyse the video files of one folder as a possible legacy series group.
/// Mixed extensions never split the group; a folder of unrelated movie files
/// is not forced to be a series; no episode or season number is fabricated.
pub fn analyze_legacy_folder(
    folder_title: Option<&str>,
    files: &[LegacyFileInput],
) -> LegacyFolderGroup {
    let raw_title = folder_title.unwrap_or("");
    let (cleaned_title, folder_year) = split_jalali_year(raw_title);
    let title = folder_title_candidate(&cleaned_title).map(str::to_string);
    let names: Vec<String> = files
        .iter()
        .map(|file| file.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect();
    let video_count = names.len();
    let mut extensions: Vec<String> = names
        .iter()
        .filter_map(|name| media_extension(name))
        .collect();
    extensions.sort();
    extensions.dedup();
    let mixed_extensions = extensions.len() > 1;

    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|left, right| natural_compare(&names[*left], &names[*right]));
    let natural_order: Vec<String> = order.iter().map(|index| names[*index].clone()).collect();
    let original_numbers: Vec<Option<i64>> = natural_order
        .iter()
        .map(|name| bare_file_number(name))
        .collect();
    let proposed_episodes: Vec<Option<i64>> = vec![None; natural_order.len()];

    let explicit_count = names
        .iter()
        .filter(|name| has_explicit_episode_marker(name))
        .count();
    let numbered_count = original_numbers
        .iter()
        .filter(|number| number.is_some())
        .count();
    let pattern = if video_count == 0 {
        "empty"
    } else if explicit_count > 0 {
        "explicit"
    } else if numbered_count == video_count {
        "numbered"
    } else if numbered_count == 0 {
        "unnumbered"
    } else {
        "mixed"
    };

    let mut jalali_year = folder_year;
    if jalali_year.is_none() {
        for name in &names {
            let (_, year) = split_jalali_year(name);
            if year.is_some() {
                jalali_year = year;
                break;
            }
        }
    }
    let large_file_hint = files
        .iter()
        .any(|file| file.size_bytes >= LARGE_FILE_HINT_BYTES);

    let (series_likely, reason) = if video_count == 0 {
        (false, "پوشه فایل ویدئویی ندارد.".to_string())
    } else if video_count < 2 {
        (false, "یک فایل منفرد برای تشخیص سریال کافی نیست.".to_string())
    } else if explicit_count >= 2 {
        (
            true,
            "چند فایل با نشانه صریح فصل/قسمت در یک پوشه یافت شد.".to_string(),
        )
    } else if pattern == "numbered" {
        // A bare file number alone is not series evidence. A folder identity
        // (valid, non-generic title) is required; large files without a title
        // are more likely standalone movies/clips and need manual review.
        let identity = title.as_deref().filter(|value| !is_generic_title(value));
        if let Some(identity) = identity {
            (
                true,
                format!(
                    "چند فایل شماره‌دار در پوشه «{identity}» یافت شد؛ شماره فایل به‌تنهایی شماره قسمت قطعی نیست و فصل نامشخص است."
                ),
            )
        } else if large_file_hint {
            (
                false,
                "فایل‌های شماره‌دار با حجم بزرگ در پوشه‌ای بدون نام معتبر یافت شد؛ احتمال فیلم یا کلیپ مستقل است و نیاز به بازبینی دارد.".to_string(),
            )
        } else {
            (
                false,
                "فایل‌های شماره‌دار بدون نام پوشه معتبر سریال‌بودن را ثابت نمی‌کنند؛ فقط به‌عنوان گروه نامشخص نگه داشته می‌شوند.".to_string(),
            )
        }
    } else if pattern == "unnumbered" && has_series_title_hint(title.as_deref()) {
        (
            true,
            "نام پوشه نشانه سریال دارد و فایل‌ها بدون شماره قسمت گروه می‌شوند.".to_string(),
        )
    } else {
        (
            false,
            "چند فایل بدون شاهد کافی سریال‌بودن هستند؛ فقط به‌عنوان گروه نامشخص نگه داشته می‌شوند.".to_string(),
        )
    };

    LegacyFolderGroup {
        folder_title: title,
        video_count,
        extensions,
        mixed_extensions,
        pattern: pattern.to_string(),
        natural_order,
        original_numbers,
        proposed_episodes,
        season: None,
        jalali_year,
        large_file_hint,
        series_likely,
        reason,
    }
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
    match episode_number {
        None => {
            return Some(
                "شماره قسمت مشخص نیست؛ انتقال خودکار سریال بدون شماره قسمت انجام نمی‌شود."
                    .to_string(),
            );
        }
        // Only negative numbers are invalid. Long-running shows and absolute
        // anime numbering can pass 999, so no small upper limit applies here.
        Some(episode) if episode < 0 => {
            return Some(format!(
                "شماره قسمت نامعتبر است ({episode})؛ انتقال خودکار متوقف شد."
            ));
        }
        Some(_) => {}
    }
    if let Some(season) = season_number {
        if !(0..=99).contains(&season) {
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
        for technical in ["1080p", "720p", "WEB-DL", "BluRay", "x265", "HDR"] {
            assert_eq!(folder_title_candidate(technical), None, "{technical}");
        }
        for generic in ["Series", "Folder", "New folder", "Collection", "سریال", "پوشه"] {
            assert_eq!(folder_title_candidate(generic), None, "{generic}");
        }
        assert_eq!(folder_title_candidate("Show"), Some("Show"));
        assert_eq!(folder_title_candidate("Movie"), Some("Movie"));
        assert_eq!(folder_title_candidate("Series Name 1080p"), Some("Series Name 1080p"));
        assert!(is_generic_title("episode"));
        assert!(is_generic_title("episode1"));
        assert!(is_generic_title("video"));
        assert!(is_generic_title("Folder"));
        assert!(is_generic_title("New folder"));
        assert!(!is_generic_title("Dark"));
        assert!(!is_generic_title("Show"));
        assert!(!is_generic_title("سریال قدیمی"));
        assert_eq!(missing_original_numbers(&[Some(1), Some(2), Some(4), Some(5)]), vec![3]);
        assert_eq!(missing_original_numbers(&[Some(1), Some(2)]), Vec::<i64>::new());
        assert_eq!(missing_original_numbers(&[None, None]), Vec::<i64>::new());
    }

    #[test]
    fn numbered_files_alone_are_not_certain_series_evidence() {
        // Scenario A: bare numbers in a generic folder are not a certain series.
        let generic = analyze_legacy_folder(
            Some("Folder"),
            &[
                legacy_file("01.mp4", 200_000_000),
                legacy_file("02.mp4", 210_000_000),
                legacy_file("03.mp4", 205_000_000),
            ],
        );
        assert_eq!(generic.pattern, "numbered");
        assert_eq!(generic.folder_title, None);
        assert!(!generic.series_likely, "generic folder + bare numbers needs review");
        assert!(generic.proposed_episodes.iter().all(|value| value.is_none()));
        assert_eq!(generic.season, None);

        // Scenario B: explicit S01E01 markers are real series evidence.
        let explicit = analyze_legacy_folder(
            Some("Folder"),
            &[
                legacy_file("Show.S01E01.mkv", 300_000_000),
                legacy_file("Show.S01E02.mkv", 300_000_000),
                legacy_file("Show.S01E03.mkv", 300_000_000),
            ],
        );
        assert_eq!(explicit.pattern, "explicit");
        assert!(explicit.series_likely);
        assert_eq!(explicit.season, None, "legacy group never invents a season");

        // Scenario C: numbered files in a named folder are a possible series
        // group, but the numbers are still not certain episode numbers.
        let named = analyze_legacy_folder(
            Some("Show"),
            &[
                legacy_file("1.mp4", 300_000_000),
                legacy_file("2.mp4", 300_000_000),
                legacy_file("3.mp4", 300_000_000),
            ],
        );
        assert_eq!(named.folder_title.as_deref(), Some("Show"));
        assert!(named.series_likely);
        assert!(named.proposed_episodes.iter().all(|value| value.is_none()));
        assert_eq!(named.original_numbers, vec![Some(1), Some(2), Some(3)]);

        // Scenario D: mixed formats stay one group.
        let mixed = analyze_legacy_folder(
            Some("Show"),
            &[
                legacy_file("01.mp4", 1),
                legacy_file("02.mkv", 1),
                legacy_file("03.avi", 1),
            ],
        );
        assert_eq!(mixed.video_count, 3);
        assert_eq!(mixed.extensions, vec!["avi", "mkv", "mp4"]);
        assert!(mixed.mixed_extensions);

        // Scenario E: unrelated files are not a certain series.
        let unrelated = analyze_legacy_folder(
            Some("Collection"),
            &[
                legacy_file("01.mp4", 1),
                legacy_file("02.mkv", 1),
                legacy_file("Trailer.avi", 1),
            ],
        );
        assert_eq!(unrelated.folder_title, None);
        assert_eq!(unrelated.pattern, "mixed");
        assert!(!unrelated.series_likely);

        // Large files without a folder identity are movies/clips until reviewed.
        let large = analyze_legacy_folder(
            Some("Folder"),
            &[
                legacy_file("01.mp4", 900_000_000),
                legacy_file("02.mp4", 1_000_000_000),
            ],
        );
        assert!(large.large_file_hint);
        assert!(!large.series_likely);
        assert!(large.reason.contains("بازبینی"), "{}", large.reason);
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
        // S00 is the specials season. Negative and out-of-range seasons remain invalid.
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(0), Some(1)).is_none());
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(-1), Some(1)).is_some());
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(100), Some(1)).is_some());
        // Episode numbers above 999 stay valid for long-running shows and anime.
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-one-piece"), Some(1), Some(1001)).is_none());
        assert!(organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(1), Some(0)).is_none());
        let negative_episode = organizer_series_block_reason(true, true, Some("episode"), Some("t-dark"), Some(1), Some(-2));
        assert!(negative_episode.as_deref().is_some_and(|message| message.contains("نامعتبر")));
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

    fn legacy_file(name: &str, size_bytes: u64) -> LegacyFileInput {
        LegacyFileInput {
            name: name.to_string(),
            size_bytes,
        }
    }

    #[test]
    fn b3_legacy_iranian_numbered_files_group_without_fake_episode_or_year_conversion() {
        let files = vec![
            legacy_file("1.mkv", 150_000_000),
            legacy_file("2.mp4", 160_000_000),
            legacy_file("4.avi", 155_000_000),
            legacy_file("5.mkv", 158_000_000),
        ];
        let group = analyze_legacy_folder(Some("سریال قدیمی"), &files);
        assert_eq!(group.folder_title.as_deref(), Some("سریال قدیمی"));
        assert_eq!(group.video_count, 4);
        assert_eq!(group.extensions, vec!["avi", "mkv", "mp4"]);
        assert!(group.mixed_extensions);
        assert_eq!(group.pattern, "numbered");
        assert_eq!(group.natural_order, vec!["1.mkv", "2.mp4", "4.avi", "5.mkv"]);
        assert_eq!(
            group.original_numbers,
            vec![Some(1), Some(2), Some(4), Some(5)]
        );
        assert!(group
            .proposed_episodes
            .iter()
            .all(|episode| episode.is_none()));
        assert_eq!(group.season, None);
        assert!(group.series_likely);
        assert_eq!(
            split_jalali_year("سریال قدیمی ۱۳۷۵"),
            ("سریال قدیمی".to_string(), Some(1375))
        );
        assert_eq!(split_jalali_year("سریال قدیمی 1375").1, Some(1375));
        assert_eq!(split_jalali_year("Movie 2024"), ("Movie 2024".to_string(), None));
    }

    #[test]
    fn b4_mixed_formats_stay_in_one_group_and_movies_are_not_forced_as_series() {
        let six = (1..=6)
            .map(|index| {
                legacy_file(
                    &format!("{index}.{}", ["mkv", "mp4", "avi"][(index - 1) % 3]),
                    120_000_000,
                )
            })
            .collect::<Vec<_>>();
        let group = analyze_legacy_folder(Some("قدیمی"), &six);
        assert_eq!(group.video_count, 6);
        assert!(group.mixed_extensions);
        assert!(group.series_likely, "numbered mixed formats are one series group");

        let movies = vec![
            legacy_file("Movie.A.2020.mkv", 900_000_000),
            legacy_file("Movie.B.2021.mp4", 850_000_000),
        ];
        let movies_group = analyze_legacy_folder(Some("My Movies"), &movies);
        assert_eq!(movies_group.pattern, "unnumbered");
        assert!(
            !movies_group.series_likely,
            "different movie names must not become a series"
        );
        assert_eq!(movies_group.natural_order, vec!["Movie.A.2020.mkv", "Movie.B.2021.mp4"]);

        let single = analyze_legacy_folder(Some("Old Series"), &[legacy_file("1.mkv", 100)]);
        assert!(!single.series_likely, "a single file is not series evidence");
    }

    #[test]
    fn b5_unnumbered_legacy_files_keep_names_and_never_fake_episode_or_season() {
        let files = vec![
            legacy_file("video-b.mp4", 140_000_000),
            legacy_file("video-a.mkv", 141_000_000),
            legacy_file("video-c.avi", 139_000_000),
        ];
        let group = analyze_legacy_folder(Some("Old Series"), &files);
        assert_eq!(group.video_count, 3);
        assert_eq!(group.pattern, "unnumbered");
        assert_eq!(group.natural_order, vec!["video-a.mkv", "video-b.mp4", "video-c.avi"]);
        assert!(group.original_numbers.iter().all(|value| value.is_none()));
        assert!(group
            .proposed_episodes
            .iter()
            .all(|episode| episode.is_none()));
        assert_eq!(group.season, None);
        assert!(group.series_likely);

        let names = ["10.mkv", "2.mkv", "1.mkv"];
        let mut sorted: Vec<&str> = names.to_vec();
        sorted.sort_by(|left, right| natural_compare(left, right));
        assert_eq!(sorted, ["1.mkv", "2.mkv", "10.mkv"]);
    }
}
