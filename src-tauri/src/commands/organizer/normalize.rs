//! Text and release-name normalisation for the Organizer.
//!
//! The rules mirror `catalog_scraper/utils.py` (`title_norm`, `filename_norm`,
//! `parse_release_name`) so a file name produces the same lookup key as the
//! scraper database. This module uses only `std` so its tests can run alone.

const RELEASE_TOKENS: &[&str] = &[
    "480p", "720p", "1080p", "2160p", "4k", "8k", "fullhd", "webdl", "webrip", "bluray",
    "bdrip", "brrip", "hdrip", "dvdrip", "hdtv", "hdcam", "remux", "hevc", "x264", "x265",
    "h264", "h265", "10bit", "8bit", "aac", "ac3", "dts", "dd51", "ddp51", "farsi",
    "dubbed", "dual", "sub", "subbed", "hardsub", "softsub", "film2media", "zf", "zardfilm",
    "abrtech", "byndr", "pahe", "galaxyrg", "psa", "yts", "rarbg", "sample",
];

/// Convert Persian and Arabic digits to ASCII digits.
pub fn latin_digits(input: &str) -> String {
    input
        .chars()
        .map(|ch| match ch {
            '\u{06F0}'..='\u{06F9}' => char::from_u32('0' as u32 + (ch as u32 - '\u{06F0}' as u32)).unwrap_or(ch),
            '\u{0660}'..='\u{0669}' => char::from_u32('0' as u32 + (ch as u32 - '\u{0660}' as u32)).unwrap_or(ch),
            _ => ch,
        })
        .collect()
}

/// Unify Arabic/Persian letters and turn zero-width marks into spaces.
pub fn unify_persian(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'ي' => out.push('ی'),
            'ك' => out.push('ک'),
            'ى' => out.push('ی'),
            '\u{0640}' => {}
            '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ('\u{0600}'..='\u{06FF}').contains(&ch)
}

/// Canonical comparison key for a title (case/punctuation insensitive).
pub fn title_norm(input: &str) -> String {
    let lowered = latin_digits(&unify_persian(input)).to_lowercase();
    let expanded = lowered.replace('&', " and ");
    let tokens: Vec<String> = expanded
        .split(|ch: char| !is_word_char(ch))
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();
    let words = if tokens
        .first()
        .map(|first| matches!(first.as_str(), "the" | "a" | "an"))
        .unwrap_or(false)
    {
        &tokens[1..]
    } else {
        &tokens[..]
    };
    words.join(" ")
}

fn strip_extension(input: &str) -> &str {
    let trimmed = input.trim();
    if let Some((stem, ext)) = trimmed.rsplit_once('.') {
        if (2..=4).contains(&ext.len()) && ext.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            return stem;
        }
    }
    trimmed
}

struct Word {
    start: usize,
    end: usize,
    lower: String,
}

fn words_with_positions(input: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut start: Option<usize> = None;
    for (index, ch) in input.char_indices() {
        if is_word_char(ch) {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(begin) = start.take() {
            let lower = input[begin..index].to_lowercase();
            words.push(Word {
                start: begin,
                end: index,
                lower,
            });
        }
    }
    if let Some(begin) = start {
        let lower = input[begin..].to_lowercase();
        words.push(Word {
            start: begin,
            end: input.len(),
            lower,
        });
    }
    words
}

fn is_release_token(token: &str) -> bool {
    RELEASE_TOKENS.iter().any(|item| *item == token)
}

fn map_gap(gap: &str, out: &mut String) {
    let mut in_space = false;
    for ch in gap.chars() {
        if ch.is_whitespace() {
            if !in_space {
                out.push('.');
                in_space = true;
            }
        } else {
            out.push(ch);
            in_space = false;
        }
    }
}

fn finish_filename_norm(raw: &str) -> String {
    let mut collapsed = String::with_capacity(raw.len());
    let mut last_dot = false;
    for ch in raw.chars() {
        if ch == '.' {
            if !last_dot {
                collapsed.push('.');
            }
            last_dot = true;
        } else {
            collapsed.push(ch);
            last_dot = false;
        }
    }
    collapsed
        .trim_matches(|ch: char| ch == '.' || ch == '-' || ch == ' ')
        .to_string()
}

/// Normalise a release file name the same way as the scraper `links.filename_norm`.
pub fn filename_norm(input: &str) -> String {
    let digits = latin_digits(input);
    let stem = strip_extension(digits.trim());
    let normalized = stem
        .to_lowercase()
        .replace(['[', ']', '(', ')', '{', '}', '_'], ".")
        .replace("web-dl", ".")
        .replace("web dl", ".")
        .replace("full hd", ".")
        .replace("dd5 1", ".")
        .replace("ddp5 1", ".");
    let words = words_with_positions(&normalized);
    let mut remove = vec![false; words.len()];
    for (index, word) in words.iter().enumerate() {
        if is_release_token(&word.lower) {
            remove[index] = true;
        }
    }
    for index in 0..words.len().saturating_sub(1) {
        if remove[index] || remove[index + 1] {
            continue;
        }
        let pair = format!("{}{}", words[index].lower, words[index + 1].lower);
        if matches!(pair.as_str(), "webdl" | "fullhd" | "dd51" | "ddp51") {
            remove[index] = true;
            remove[index + 1] = true;
        }
    }
    let mut out = String::with_capacity(normalized.len());
    let mut cursor = 0usize;
    for (index, word) in words.iter().enumerate() {
        if word.start > cursor {
            map_gap(&normalized[cursor..word.start], &mut out);
        }
        if remove[index] {
            out.push('.');
        } else {
            out.push_str(&word.lower);
        }
        cursor = word.end;
    }
    if cursor < normalized.len() {
        map_gap(&normalized[cursor..], &mut out);
    }
    finish_filename_norm(&out)
}

/// Structured release-name parser. Every value keeps its evidence source.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRelease {
    pub title: String,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub quality: Option<i64>,
    pub audio: Option<String>,
    pub filename_norm: String,
    pub season_source: Option<String>,
    pub episode_source: Option<String>,
    pub title_source: Option<String>,
    pub is_extra: bool,
    pub warnings: Vec<String>,
}

fn parse_sxxexx(token: &str) -> Option<(i64, i64)> {
    let lower = token.to_lowercase();
    let rest = lower.strip_prefix('s')?;
    let (season_raw, episode_raw) = rest.split_once('e')?;
    if season_raw.is_empty() || episode_raw.is_empty() {
        return None;
    }
    if !season_raw.chars().all(|ch| ch.is_ascii_digit())
        || !episode_raw.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    let season = season_raw.parse::<i64>().ok()?;
    let episode = episode_raw.parse::<i64>().ok()?;
    if (1..=99).contains(&season) && (1..=999).contains(&episode) {
        Some((season, episode))
    } else {
        None
    }
}

fn parse_nxnn(token: &str) -> Option<(i64, i64)> {
    let (left, right) = token.split_once('x').or_else(|| token.split_once('X'))?;
    if left.is_empty() || right.is_empty() {
        return None;
    }
    if !left.chars().all(|ch| ch.is_ascii_digit())
        || !right.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    let season = left.parse::<i64>().ok()?;
    let episode = right.parse::<i64>().ok()?;
    if (1..=99).contains(&season) && (1..=999).contains(&episode) {
        Some((season, episode))
    } else {
        None
    }
}

fn persian_ordinal(token: &str) -> Option<i64> {
    let normalized = latin_digits(token).trim().to_lowercase();
    let value = match normalized.as_str() {
        "اول" | "نخست" => 1,
        "دوم" => 2,
        "سوم" => 3,
        "چهارم" => 4,
        "پنجم" => 5,
        "ششم" => 6,
        "هفتم" => 7,
        "هشتم" => 8,
        "نهم" => 9,
        "دهم" => 10,
        "یازدهم" => 11,
        "دوازدهم" => 12,
        "سیزدهم" => 13,
        "چهاردهم" => 14,
        "پانزدهم" => 15,
        "شانزدهم" => 16,
        "هفدهم" => 17,
        "هجدهم" => 18,
        "نوزدهم" => 19,
        "بیستم" => 20,
        other => other.parse::<i64>().ok()?,
    };
    (1..=999).contains(&value).then_some(value)
}

fn parse_e_token(token: &str) -> Option<i64> {
    let lower = token.to_lowercase();
    for prefix in ["episode", "ep", "e"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()) {
                let value = rest.parse::<i64>().ok()?;
                if (1..=999).contains(&value) {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn parse_s_token(token: &str) -> Option<i64> {
    let lower = token.to_lowercase();
    let rest = lower.strip_prefix('s')?;
    if rest.is_empty() || !rest.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let value = rest.parse::<i64>().ok()?;
    (1..=99).contains(&value).then_some(value)
}

/// A file stem that is only a small number (for example `01`). It is used as
/// an episode number ONLY when an explicit season-folder supplies context.
pub fn bare_episode_number(input: &str) -> Option<i64> {
    let digits = latin_digits(input);
    let stem = strip_extension(digits.trim());
    if stem.is_empty() || !stem.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let value = stem.parse::<i64>().ok()?;
    // Years (4 digits) and large numbers are not episode numbers.
    if (1..=99).contains(&value) {
        Some(value)
    } else {
        None
    }
}

fn has_extra_token(lower_name: &str) -> bool {
    let phrase = lower_name.to_lowercase();
    if [
        "behind the scenes",
        "behind.the.scenes",
        "behind_the_scenes",
        "making of",
        "making.of",
        "deleted scenes",
        "پشت صحنه",
        "پشت‌صحنه",
        "صحنه‌های حذف",
    ]
    .iter()
    .any(|needle| phrase.contains(needle))
    {
        return true;
    }
    let words = words_with_positions(&phrase.replace('_', "."));
    words.iter().any(|word| {
        matches!(
            word.lower.as_str(),
            "extras"
                | "extra"
                | "bonus"
                | "interview"
                | "interviews"
                | "featurette"
                | "featurettes"
                | "sample"
                | "samples"
                | "trailer"
                | "trailers"
                | "اضافات"
                | "اضافه"
                | "مصاحبه"
                | "نمونه"
                | "تریلر"
                | "تیزر"
        )
    })
}

/// Parse a release file name into identification hints.
pub fn parse_release_name(input: &str) -> ParsedRelease {
    let digits = latin_digits(input);
    let stem = strip_extension(digits.trim()).replace('_', ".");
    let words = words_with_positions(&stem);
    let mut parsed = ParsedRelease {
        filename_norm: filename_norm(input),
        ..Default::default()
    };
    let mut head_end = stem.len();
    let mut year_start: Option<usize> = None;
    let mut extra_seen = false;

    for (index, word) in words.iter().enumerate() {
        let lower = word.lower.as_str();
        let next_value = |offset: usize| -> Option<i64> {
            words.get(index + offset).and_then(|next| persian_ordinal(&next.lower))
        };
        let mut marker_start: Option<usize> = None;

        if parsed.season.is_none() {
            if let Some((season, episode)) = parse_sxxexx(lower) {
                parsed.season = Some(season);
                parsed.episode = Some(episode);
                parsed.season_source = Some("filename".to_string());
                parsed.episode_source = Some("filename".to_string());
                marker_start = Some(word.start);
            } else if let Some((season, episode)) = parse_nxnn(lower) {
                parsed.season = Some(season);
                parsed.episode = Some(episode);
                parsed.season_source = Some("filename".to_string());
                parsed.episode_source = Some("filename".to_string());
                marker_start = Some(word.start);
            } else if let Some(season) = parse_s_token(lower) {
                parsed.season = Some(season);
                parsed.season_source = Some("filename".to_string());
                marker_start = Some(word.start);
                if let Some(next) = words.get(index + 1) {
                    if let Some(episode) = parse_e_token(&next.lower) {
                        parsed.episode = Some(episode);
                        parsed.episode_source = Some("filename".to_string());
                    } else if matches!(next.lower.as_str(), "e" | "ep" | "episode")
                        && next_value(2).is_some()
                    {
                        parsed.episode = next_value(2);
                        parsed.episode_source = Some("filename".to_string());
                    }
                }
            } else if lower == "s" || lower == "season" || lower == "series" {
                if let Some(season) = next_value(1) {
                    if (1..=99).contains(&season) {
                        parsed.season = Some(season);
                        parsed.season_source = Some("filename".to_string());
                        marker_start = Some(word.start);
                        if let Some(next) = words.get(index + 2) {
                            if let Some(episode) = parse_e_token(&next.lower) {
                                parsed.episode = Some(episode);
                                parsed.episode_source = Some("filename".to_string());
                            } else if matches!(next.lower.as_str(), "e" | "ep" | "episode") {
                                if let Some(episode) = next_value(3) {
                                    parsed.episode = Some(episode);
                                    parsed.episode_source = Some("filename".to_string());
                                }
                            }
                        }
                    }
                }
            } else if let Some(rest) = lower.strip_prefix("فصل") {
                let season = if rest.is_empty() {
                    next_value(1)
                } else {
                    persian_ordinal(rest)
                };
                if let Some(season) = season.filter(|value| (1..=99).contains(value)) {
                    parsed.season = Some(season);
                    parsed.season_source = Some("filename".to_string());
                    marker_start = Some(word.start);
                    let offset = if rest.is_empty() { 2 } else { 1 };
                    if let Some(next) = words.get(index + offset) {
                        if next.lower == "قسمت" {
                            if let Some(episode) = next_value(offset + 1) {
                                if (1..=999).contains(&episode) {
                                    parsed.episode = Some(episode);
                                    parsed.episode_source = Some("filename".to_string());
                                }
                            }
                        }
                    }
                }
            } else if lower == "قسمت" {
                if let Some(episode) = next_value(1) {
                    if (1..=999).contains(&episode) {
                        parsed.episode = Some(episode);
                        parsed.episode_source = Some("filename".to_string());
                        marker_start = Some(word.start);
                    }
                }
            } else if lower == "e" || lower == "ep" || lower == "episode" {
                if let Some(episode) = next_value(1) {
                    if (1..=999).contains(&episode) {
                        parsed.episode = Some(episode);
                        parsed.episode_source = Some("filename".to_string());
                        marker_start = Some(word.start);
                    }
                }
            } else if let Some(episode) = parse_e_token(lower) {
                parsed.episode = Some(episode);
                parsed.episode_source = Some("filename".to_string());
                marker_start = Some(word.start);
            }
        }

        if let Some(start) = marker_start {
            head_end = head_end.min(start);
        }

        if parsed.year.is_none() && index > 0 && lower.len() == 4 {
            if let Ok(year) = lower.parse::<i64>() {
                if (1800..=2099).contains(&year) {
                    parsed.year = Some(year);
                    year_start = Some(word.start);
                    head_end = head_end.min(word.start);
                }
            }
        }
        if parsed.quality.is_none() {
            let quality_digits = lower.trim_end_matches('p');
            if quality_digits != lower {
                if let Ok(quality) = quality_digits.parse::<i64>() {
                    if matches!(quality, 480 | 720 | 1080 | 2160) {
                        parsed.quality = Some(quality);
                    }
                }
            }
        }
        if parsed.audio.is_none() {
            if matches!(lower, "dubbed" | "dual" | "dublaj" | "دوبله") {
                parsed.audio = Some("dubbed_dual".to_string());
            } else if matches!(lower, "sub" | "subbed" | "hardsub" | "zirnevis" | "زیرنویس") {
                parsed.audio = Some("hardsub".to_string());
            }
        }
        if index > 0 && is_release_token(lower) && marker_start.is_none() {
            head_end = head_end.min(word.start);
        }
        if matches!(lower, "extra" | "extras" | "bonus" | "featurette" | "featurettes" | "interview" | "interviews" | "sample" | "samples" | "trailer" | "trailers" | "اضافه" | "اضافات" | "مصاحبه" | "نمونه" | "تریلر" | "تیزر") {
            extra_seen = true;
        }
    }

    let head = stem[..head_end].trim_matches(|ch: char| {
        ch == '.' || ch == '-' || ch == ' ' || ch == '_' || ch == ',' || ch == '(' || ch == ')'
    });
    parsed.title = head
        .replace('.', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    parsed.title_source = if parsed.title.is_empty() {
        None
    } else {
        Some("filename".to_string())
    };
    // An explicit episode marker wins over an incidental word such as "Extras".
    parsed.is_extra = has_extra_token(&stem) && parsed.episode.is_none();
    if extra_seen && parsed.episode.is_some() {
        parsed.warnings.push("نشانه محتوای اضافی همراه با شماره قسمت در نام فایل دیده شد.".to_string());
    }
    let _ = year_start;
    parsed
}

/// Build a safe FTS5 phrase query from a normalized title.
pub fn fts_phrase(norm: &str) -> Option<String> {
    let tokens: Vec<&str> = norm.split_whitespace().filter(|item| !item.is_empty()).collect();
    if tokens.is_empty() {
        None
    } else {
        Some(format!("\"{}\"", tokens.join(" ")))
    }
}

/// Canonical IMDb id (`tt` + digits), if present in the text.
pub fn find_imdb_id(input: &str) -> Option<String> {
    let lowered = latin_digits(input).to_lowercase();
    let bytes = lowered.as_bytes();
    let mut index = 0usize;
    while index + 2 < bytes.len() {
        if bytes[index] == b't'
            && bytes[index + 1] == b't'
            && bytes[index + 2].is_ascii_digit()
        {
            let start = index;
            let mut end = index + 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end - start - 2 >= 5 {
                return Some(lowered[start..end].to_string());
            }
            index = end;
        } else {
            index += 1;
        }
    }
    None
}

/// Canonical numeric TMDb id.
pub fn normalize_tmdb_id(input: &str) -> Option<String> {
    let digits: String = latin_digits(input)
        .chars()
        .filter(|ch| ch.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        None
    } else {
        Some(digits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_norm_matches_scraper_examples() {
        assert_eq!(filename_norm("Verity.2026.1080p.WEB-DL.Film2Media.mkv"), "verity.2026");
        assert_eq!(filename_norm("Verity.2026.720p.WEBRip.Farsi.Dubbed.mkv"), "verity.2026");
        assert_eq!(
            filename_norm("Falling.Skies.S01E01.720p.WEB-DL.Farsi.Sub.Film2Media.mkv"),
            "falling.skies.s01e01"
        );
        assert_eq!(
            filename_norm("Sword_and_Silence_S01E09_1080p.mkv"),
            "sword.and.silence.s01e09"
        );
    }

    #[test]
    fn title_norm_handles_case_punctuation_and_persian() {
        assert_eq!(title_norm("The Lord of the Rings: The Fellowship"), "lord of the rings the fellowship");
        assert_eq!(title_norm("Sword & Silence"), "sword and silence");
        assert_eq!(title_norm("درباره‌ی الی"), title_norm("درباره ی الي"));
        assert_eq!(title_norm("فيلم ۱۲"), "فیلم 12");
    }

    #[test]
    fn release_name_parses_title_year_and_episode() {
        let parsed = parse_release_name("Dune.Part.Two.2024.1080p.WEB-DL.x265.Farsi.mkv");
        assert_eq!(parsed.title, "Dune Part Two");
        assert_eq!(parsed.year, Some(2024));
        assert_eq!(parsed.season, None);
        assert_eq!(parsed.quality, Some(1080));
        assert_eq!(parsed.audio, None);

        let episode =
            parse_release_name("Sword.and.Silence.S01E09.1080p.WEB-DL.Farsi.Sub.Film2Media.mkv");
        assert_eq!(episode.title, "Sword and Silence");
        assert_eq!(episode.season, Some(1));
        assert_eq!(episode.episode, Some(9));
        assert_eq!(episode.year, None);
        assert_eq!(episode.audio, Some("hardsub".to_string()));
    }

    #[test]
    fn fts_phrase_and_external_ids_are_safe() {
        assert_eq!(fts_phrase("falling skies"), Some("\"falling skies\"".to_string()));
        assert_eq!(fts_phrase(""), None);
        assert_eq!(find_imdb_id("Movie.2024.tt1234567.mkv"), Some("tt1234567".to_string()));
        assert_eq!(find_imdb_id("Movie.2024.mkv"), None);
        assert_eq!(normalize_tmdb_id(" tt 123 "), Some("123".to_string()));
    }

    #[test]
    fn release_patterns_cover_standard_and_persian_forms() {
        let cases = [
            ("Show.S01E01.mkv", "Show", Some(1), Some(1)),
            ("Show.S1E1.mkv", "Show", Some(1), Some(1)),
            ("Show.S01.E01.mkv", "Show", Some(1), Some(1)),
            ("Show.S01_E01.mkv", "Show", Some(1), Some(1)),
            ("Show.S01.E01.1080p.mkv", "Show", Some(1), Some(1)),
            ("Show.1x01.mkv", "Show", Some(1), Some(1)),
            ("Show.01x01.mkv", "Show", Some(1), Some(1)),
            ("Show.E01.mkv", "Show", None, Some(1)),
            ("Show.Episode.01.mkv", "Show", None, Some(1)),
            ("Show.Episode_01.mkv", "Show", None, Some(1)),
            ("Show.Season.01.Episode.01.mkv", "Show", Some(1), Some(1)),
            ("Show.Season 02 Episode 03.mkv", "Show", Some(2), Some(3)),
            ("Show - قسمت ۱۳.mkv", "Show", None, Some(13)),
            ("Show - فصل ۲ قسمت ۰۵.mkv", "Show", Some(2), Some(5)),
            ("Show - فصل دوم قسمت پنجم.mkv", "Show", Some(2), Some(5)),
        ];
        for (input, title, season, episode) in cases {
            let parsed = parse_release_name(input);
            assert_eq!(parsed.title, title, "title for {input}");
            assert_eq!(parsed.season, season, "season for {input}");
            assert_eq!(parsed.episode, episode, "episode for {input}");
        }
    }

    #[test]
    fn parser_rejects_incidental_numbers_and_extra_content() {
        let year = parse_release_name("Dune.Part.Two.2024.1080p.mkv");
        assert_eq!(year.year, Some(2024));
        assert_eq!(year.season, None);
        assert_eq!(year.episode, None);
        let movie = parse_release_name("1917.2019.1080p.mkv");
        assert_eq!(movie.year, Some(2019));
        assert_eq!(movie.episode, None);
        let disc = parse_release_name("Movie.Disc.2.1080p.mkv");
        assert_eq!(disc.episode, None);
        let bare = parse_release_name("01.mkv");
        assert_eq!(bare.episode, None);
        assert_eq!(bare.season, None);
        assert_eq!(bare_episode_number("01.mkv"), Some(1));
        assert_eq!(bare_episode_number("2024.mkv"), None);
        assert_eq!(bare_episode_number("101.mkv"), None);
        let extra = parse_release_name("Behind the Scenes.mkv");
        assert!(extra.is_extra);
        assert_eq!(extra.episode, None);
    }
}
