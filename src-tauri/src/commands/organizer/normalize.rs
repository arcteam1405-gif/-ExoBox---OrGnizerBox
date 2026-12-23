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

/// Very small release-name parser (title, year, season/episode, quality, audio).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRelease {
    pub title: String,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub quality: Option<i64>,
    pub audio: Option<String>,
    pub filename_norm: String,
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

/// Parse a release file name into identification hints.
pub fn parse_release_name(input: &str) -> ParsedRelease {
    let digits = latin_digits(input);
    let stem = strip_extension(digits.trim()).replace('_', ".");
    let words = words_with_positions(&stem);
    let mut parsed = ParsedRelease {
        filename_norm: filename_norm(input),
        ..Default::default()
    };

    for (index, word) in words.iter().enumerate() {
        if parsed.season.is_none() {
            if let Some((season, episode)) = parse_sxxexx(&word.lower) {
                parsed.season = Some(season);
                parsed.episode = Some(episode);
            } else if let Some((season, episode)) = parse_nxnn(&word.lower) {
                parsed.season = Some(season);
                parsed.episode = Some(episode);
            } else if word.lower == "s" || word.lower == "season" {
                if let Some(next) = words.get(index + 1) {
                    if let Some(ep_word) = words.get(index + 2) {
                        if let Some(episode) = ep_word.lower.strip_prefix('e') {
                            if let (Ok(season), Ok(episode)) =
                                (next.lower.parse::<i64>(), episode.parse::<i64>())
                            {
                                if (1..=99).contains(&season) && (1..=999).contains(&episode) {
                                    parsed.season = Some(season);
                                    parsed.episode = Some(episode);
                                }
                            }
                        }
                    }
                }
            }
        }
        if parsed.year.is_none() && word.lower.len() == 4 {
            if let Ok(year) = word.lower.parse::<i64>() {
                if (1800..=2099).contains(&year) {
                    parsed.year = Some(year);
                }
            }
        }
        if parsed.quality.is_none() {
            let digits = word.lower.trim_end_matches('p');
            if digits != word.lower {
                if let Ok(quality) = digits.parse::<i64>() {
                    if matches!(quality, 480 | 720 | 1080 | 2160) {
                        parsed.quality = Some(quality);
                    }
                }
            }
        }
        if parsed.audio.is_none() {
            if matches!(
                word.lower.as_str(),
                "dubbed" | "dual" | "dublaj" | "دوبله"
            ) {
                parsed.audio = Some("dubbed_dual".to_string());
            } else if matches!(
                word.lower.as_str(),
                "sub" | "subbed" | "hardsub" | "zirnevis" | "زیرنویس"
            ) {
                parsed.audio = Some("hardsub".to_string());
            }
        }
    }

    let mut head_end = stem.len();
    for word in &words {
        let is_marker = parse_sxxexx(&word.lower).is_some()
            || parse_nxnn(&word.lower).is_some()
            || (word.lower.len() == 4
                && word.lower.parse::<i64>().map(|year| (1800..=2099).contains(&year)).unwrap_or(false));
        if is_marker {
            head_end = head_end.min(word.start);
        }
    }
    let head = stem[..head_end].trim_matches(|ch: char| {
        ch == '.' || ch == '-' || ch == ' ' || ch == '_'
    });
    parsed.title = head
        .replace('.', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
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
}
