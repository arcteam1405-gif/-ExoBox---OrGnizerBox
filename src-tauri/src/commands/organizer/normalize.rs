//! Text and release-name normalisation for the Organizer.
//!
//! The rules mirror `catalog_scraper/utils.py` (`title_norm`, `filename_norm`,
//! `parse_release_name`) so a file name produces the same lookup key as the
//! scraper database. This module uses only `std` so its tests can run alone.

/// Upper bound for explicit episode numbers. Long-running shows and absolute
/// anime numbering pass 999, so a 999 cap would drop valid episodes. Bare
/// unlabelled numbers still use a much smaller bound (see `bare_episode_number`).
const EPISODE_MAX: i64 = 9999;

const RELEASE_TOKENS: &[&str] = &[
    "480p", "540p", "720p", "1080p", "2160p", "4k", "8k", "fullhd", "webdl", "webrip", "bluray",
    "bdrip", "brrip", "hdrip", "dvdrip", "hdtv", "hdcam", "remux", "hevc", "x264", "x265",
    "h264", "h265", "10bit", "8bit", "aac", "ac3", "dts", "dd51", "ddp51", "farsi",
    "dubbed", "dub", "dual", "sub", "subbed", "hardsub", "softsub", "film2media", "zf", "zardfilm",
    "abrtech", "byndr", "pahe", "galaxyrg", "psa", "yts", "rarbg", "sample", "original",
];

const RELEASE_GROUPS: &[&str] = &[
    "film2media", "film2movie", "pahe", "zardfilm", "zf", "abrtech", "byndr", "galaxyrg",
    "psa", "yts", "rarbg", "shaanig", "hdhub4u", "mkvcinemas", "moviesmod", "vegamovies",
    "worldfree4u", "galaxytv", "eztv", "ettv", "fum", "ntg", "tgx",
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

fn strip_extension_with(input: &str, strip_any_alpha: bool) -> &str {
    let trimmed = input.trim();
    if let Some((stem, ext)) = trimmed.rsplit_once('.') {
        // Real media extensions are alphabetic (`mkv`, `avi`, ...) or known
        // alphanumeric containers (`mp4`, `m4v`, ...). Folder suffixes such as
        // `Dark.S01` or `Movie.2024` are NOT extensions and must keep their
        // season/year token. For folder names only a known media container
        // suffix is stripped, so `Series.Name` keeps `Name` in the title.
        let lower = ext.to_ascii_lowercase();
        let alpha_ext = ext.chars().all(|ch| ch.is_ascii_alphabetic());
        let media_ext = matches!(
            lower.as_str(),
            "mkv" | "mp4" | "m4v" | "avi" | "mov" | "wmv" | "flv" | "webm"
                | "mpg" | "mpeg" | "ts" | "m2ts" | "mts" | "3gp" | "3g2" | "ogv"
                | "rmvb" | "divx" | "vob" | "m2v" | "asf" | "m4a" | "mp3"
        );
        if (2..=4).contains(&ext.len()) && (media_ext || (strip_any_alpha && alpha_ext)) {
            return stem;
        }
    }
    trimmed
}

fn strip_extension(input: &str) -> &str {
    strip_extension_with(input, true)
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

fn is_edition_token(token: &str) -> bool {
    let lower = token.to_lowercase();
    let mut chars = lower.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !('2'..='9').contains(&first) {
        return false;
    }
    matches!(chars.as_str(), "dubbed" | "dub" | "dooble" | "doobled")
}

fn is_release_token(token: &str) -> bool {
    RELEASE_TOKENS.iter().any(|item| *item == token)
        || is_edition_token(token)
        || matches!(token, "480" | "540" | "720" | "1080" | "2160")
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
    pub episodes: Vec<i64>,
    pub episode_date: Option<String>,
    pub tags: Vec<String>,
    pub quality: Option<i64>,
    /// `dubbed` | `dual_audio` | `original`; subtitle tags do not imply dubbing.
    pub audio: Option<String>,
    /// `sub` | `hardsub` | `softsub`.
    pub subtitle: Option<String>,
    /// `farsi` | `english` | `multi`.
    pub language: Option<String>,
    /// `WEB-DL` | `WEBRip` | `BluRay` | `HDRip`.
    pub source_tag: Option<String>,
    pub release_group: Option<String>,
    pub container: Option<String>,
    /// Release-specific edition token such as `2Dooble` or `3Dubbed`.
    pub edition: Option<String>,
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
    let (season_raw, tail) = rest.split_once('e')?;
    let mut parts = tail.split('e');
    let episode_raw = parts.next()?;
    if parts.any(|p| !matches!(p.parse::<i64>(), Ok(1..=EPISODE_MAX))) {return None;}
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
    if (0..=99).contains(&season) && (1..=EPISODE_MAX).contains(&episode) {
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
    if (0..=99).contains(&season) && (1..=EPISODE_MAX).contains(&episode) {
        Some((season, episode))
    } else {
        None
    }
}

fn persian_ordinal(token: &str) -> Option<i64> {
    let normalized = latin_digits(token).trim().to_lowercase();
    let value = match normalized.as_str() {
        "یکم" | "اول" | "نخست" => 1,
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
        "one" | "first" => 1,
        "two" | "second" => 2,
        "three" | "third" => 3,
        "four" | "fourth" => 4,
        "five" | "fifth" => 5,
        "six" | "sixth" => 6,
        "seven" | "seventh" => 7,
        "eight" | "eighth" => 8,
        "nine" | "ninth" => 9,
        "ten" | "tenth" => 10,
        "eleven" | "eleventh" => 11,
        "twelve" | "twelfth" => 12,
        "thirteen" | "thirteenth" => 13,
        "fourteen" | "fourteenth" => 14,
        "fifteen" | "fifteenth" => 15,
        "sixteen" | "sixteenth" => 16,
        "seventeen" | "seventeenth" => 17,
        "eighteen" | "eighteenth" => 18,
        "nineteen" | "nineteenth" => 19,
        "twenty" | "twentieth" => 20,
        other => other.parse::<i64>().ok()?,
    };
    (1..=EPISODE_MAX).contains(&value).then_some(value)
}

fn parse_e_token(token: &str) -> Option<i64> {
    let lower = token.to_lowercase();
    for prefix in ["episode", "ep", "e"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()) {
                let value = rest.parse::<i64>().ok()?;
                if (1..=EPISODE_MAX).contains(&value) {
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
    (0..=99).contains(&value).then_some(value)
}

/// Episode number taken from the end of a file name when a Season folder
/// already supplies context: `ABSHARE JAZEBEH (07).avi`, `Show [12].mkv`,
/// `Episode-03.mp4` or a trailing number. Years and resolutions are rejected.
pub fn contextual_episode_number(input: &str) -> Option<i64> {
    let digits = unify_persian(&latin_digits(input));
    let stem = strip_extension(digits.trim()).trim();
    let trimmed = stem.trim_end_matches([')', ']', '}', ' ']);
    let mut start = trimmed.len();
    for ch in trimmed.chars().rev() {
        if ch.is_ascii_digit() {
            start -= ch.len_utf8();
        } else {
            break;
        }
    }
    if start == trimmed.len() {
        return None;
    }
    let token = &trimmed[start..];
    if token.len() > 3 {
        return None;
    }
    let value = token.parse::<i64>().ok()?;
    if (1..=EPISODE_MAX).contains(&value) && !(1888..=2035).contains(&value) {
        Some(value)
    } else {
        None
    }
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

fn container_of(input: &str) -> Option<String> {
    let digits = latin_digits(input);
    let trimmed = digits.trim();
    let (_, extension) = trimmed.rsplit_once('.')?;
    if extension.is_empty() || extension.len() > 5 {
        return None;
    }
    let mut chars = extension.chars();
    let starts_alpha = chars.next().map(|ch| ch.is_ascii_alphabetic()).unwrap_or(false);
    if starts_alpha && extension.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        Some(extension.to_ascii_uppercase())
    } else {
        None
    }
}

fn merge_language(current: &mut Option<String>, next: &str) {
    match current.as_deref() {
        None => *current = Some(next.to_string()),
        Some(existing) if existing != next => *current = Some("multi".to_string()),
        Some(_) => {}
    }
}

/// Parse a release file name into identification hints.
pub fn parse_release_name(input: &str) -> ParsedRelease {
    parse_release_name_with(input, true)
}

/// Parse a folder name as folder evidence. Unlike a file name, a folder such
/// as `Series.Name` never loses its trailing word as a fake extension (for
/// example `.name`); only a real media container suffix is stripped.
pub fn parse_folder_name(input: &str) -> ParsedRelease {
    parse_release_name_with(input, false)
}

// Consume only clearly labelled decorations. Unknown bracketed text may be a title.
fn undecorated(mut s: &str) -> &str {
    loop {
        s = s.trim_start_matches([' ','.','_','-']);
        if let Some((tag,rest)) = s.strip_prefix('[').and_then(|v|v.split_once(']')) {
            let tag = tag.to_ascii_lowercase();
            if RELEASE_GROUPS.contains(&tag.as_str()) || tag.starts_with("www.") ||
                [".com",".ir",".net",".org"].iter().any(|suffix|tag.ends_with(suffix)) {
                s=rest;
                continue;
            }
        }
        if let Some(rest)=["دانلود رایگان فیلم ","دانلود رایگان سریال ","دانلود فیلم ","دانلود سریال ","دانلود انیمیشن "]
            .iter().find_map(|prefix|s.strip_prefix(prefix)) {
            s=rest;
            continue;
        }
        return s;
    }
}

fn ordinal_at(words:&[Word], index:usize) -> Option<i64> {
    let get=|i:usize| words.get(i).map(|w|w.lower.as_str());
    let first=get(index)?;
    let tens=match first {
        "بیست"|"بیستم"=>20, "سی"|"سی‌ام"=>30, "چهل"|"چهلم"=>40,
        "پنجاه"|"پنجاهم"=>50, "شصت"|"شصتم"=>60, "هفتاد"|"هفتادم"=>70,
        "هشتاد"|"هشتادم"=>80, "نود"|"نودم"=>90,
        _=>return persian_ordinal(first),
    };
    if get(index+1)==Some("و") {
        return persian_ordinal(get(index+2)?).filter(|n| *n<=9).map(|n|tens+n);
    }
    Some(tens)
}

fn broadcast_date(words:&[Word],i:usize,year:i64)->Option<String>{
    let month=&words.get(i+1)?.lower;
    let day=&words.get(i+2)?.lower;
    if month.len()!=2 || day.len()!=2 {return None;}
    let m=month.parse::<i64>().ok()?;
    let d=day.parse::<i64>().ok()?;
    let max=match m {
        2 if year%4==0 && (year%100!=0 || year%400==0)=>29,
        2=>28, 4|6|9|11=>30, 1..=12=>31, _=>return None,
    };
    (1..=max).contains(&d).then(||format!("{year}-{month}-{day}"))
}

fn episode_list(stem:&str,words:&[Word], first:i64) -> Vec<i64> {
    let mut list=vec![first];
    for (i,w) in words.iter().enumerate() {
        let Some((_,tail))=w.lower.strip_prefix('s').and_then(|t|t.split_once('e')) else {continue};
        if tail.split('e').next().and_then(|t|t.parse().ok())!=Some(first){continue;}
        for n in tail.split('e').skip(1).filter_map(|s|s.parse::<i64>().ok()).take(50){
            if (1..=EPISODE_MAX).contains(&n) && !list.contains(&n) {list.push(n);}
        }
        if let Some(next)=words.get(i+1) {
            if stem[w.end..next.start].trim()=="-" {
                let raw=next.lower.strip_prefix('e').unwrap_or(&next.lower);
                if let Ok(end)=raw.parse::<i64>() {
                    if end>first && end-first<=50 && end<=EPISODE_MAX && list.len()==1 {
                        list.extend(first+1..=end);
                    }
                }
            }
        }
        break;
    }
    list
}

fn parse_release_name_with(input: &str, strip_any_alpha: bool) -> ParsedRelease {
    let digits = latin_digits(input);
    let digits=unify_persian(&digits);
    let stem = undecorated(strip_extension_with(digits.trim(), strip_any_alpha)).replace('_', ".");
    let words = words_with_positions(&stem);
    let mut parsed = ParsedRelease {
        filename_norm: filename_norm(input),
        container: container_of(input),
        ..Default::default()
    };
    let mut head_end = stem.len();
    let mut year_marker=None;
    let mut extra_seen = false;

    for (index, word) in words.iter().enumerate() {
        let lower = word.lower.as_str();
        let next_value = |offset: usize| -> Option<i64> {
            ordinal_at(&words,index+offset)
        };
        let mut marker_start: Option<usize> = None;

        let next=words.get(index+1).map(|w|w.lower.as_str());
        let prev=index.checked_sub(1).map(|i|words[i].lower.as_str());
        if parsed.season.is_none() && parsed.episode.is_none() {
            if matches!(lower,"special"|"ova"|"oad") && next_value(1).is_some(){
                parsed.season=Some(0);
                parsed.episode=next_value(1);
                parsed.season_source=Some("special".into());
                parsed.episode_source=Some("filename".into());
                marker_start=Some(word.start);
            } else if index>0 && lower.chars().all(|ch| ch.is_ascii_digit()) &&
                stem[words[index-1].end..word.start].trim()=="-" &&
                next.is_some_and(|t|is_release_token(t)) && !matches!(prev,Some("part"|"chapter"|"disc"|"cd")) &&
                matches!(lower.parse::<i64>(), Ok(value)
                    if (1..=EPISODE_MAX).contains(&value) && !(1888..=2035).contains(&value)) {
                parsed.episode=lower.parse().ok();
                parsed.episode_source=Some("absolute".into());
                marker_start=Some(word.start);
            } else if let Some((season, episode)) = parse_sxxexx(lower) {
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
            } else if lower == "season" || lower == "series" ||
                (lower=="s" && !stem[..word.start].ends_with(['\'','’'])) {
                if let Some(season) = next_value(1).or_else(||matches!(next,Some("0"|"00")).then_some(0)) {
                    if (0..=99).contains(&season) {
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
                                if (1..=EPISODE_MAX).contains(&episode) {
                                    parsed.episode = Some(episode);
                                    parsed.episode_source = Some("filename".to_string());
                                }
                            }
                        }
                    }
                }
            } else if lower.starts_with("قسمت") && lower!="قسمت" {
                if let Some(n)=persian_ordinal(&lower["قسمت".len()..]) {
                    parsed.episode=Some(n);
                    parsed.episode_source=Some("filename".into());
                    marker_start=Some(word.start);
                }
            } else if lower == "قسمت" {
                if let Some(episode) = next_value(1) {
                    if (1..=EPISODE_MAX).contains(&episode) {
                        parsed.episode = Some(episode);
                        parsed.episode_source = Some("filename".to_string());
                        marker_start = Some(word.start);
                    }
                }
            } else if lower == "e" || lower == "ep" || lower == "episode" {
                if let Some(episode) = next_value(1) {
                    if (1..=EPISODE_MAX).contains(&episode) {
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

        if parsed.episode.is_none() && lower=="قسمت" {
            if let Some(n)=next_value(1) {
                parsed.episode=Some(n);
                parsed.episode_source=Some("filename".into());
                marker_start=Some(word.start);
            }
        }
        if let Some(start) = marker_start {
            head_end = head_end.min(start);
        }

        // A leading year-like token can be the title. Keep earlier years in
        // the title, e.g. Class of 1984 (1982). Never treat an air date as
        // the series release year.
        if index>0 && word.start<head_end && lower.len()==4 {
            if let Ok(year @ 1888..=2035)=lower.parse::<i64>() {
                if let Some(date)=broadcast_date(&words,index,year) {
                    parsed.episode_date=Some(date);
                    parsed.episode_source=Some("broadcast_date".into());
                    head_end=word.start;
                } else if !matches!(prev,Some("part"|"chapter"|"cd"|"disc")) {
                    year_marker=Some((word.start,year));
                }
            }
        }
        let tag=match lower {
            "hdr"=>Some("HDR"), "hdr10"=>Some("HDR10"), "dv"=>Some("Dolby Vision"),
            "dolby" if next==Some("vision")=>Some("Dolby Vision"),
            "av1"=>Some("AV1"), "hevc"=>Some("HEVC"), "10bit"=>Some("10bit"),
            "remux"=>Some("REMUX"), "x264"=>Some("x264"), "x265"=>Some("x265"), _=>None,
        };
        if let Some(value)=tag {
            parsed.tags.push(value.to_string());
            if index>0 {head_end=head_end.min(word.start);}
        }
        if index>0 && ((lower=="web" && matches!(next,Some("dl"|"rip"))) ||
            (lower=="blu" && next==Some("ray")) ||
            (matches!(lower,"cd"|"disc") && next_value(1).is_some()) ||
            lower.strip_prefix("cd").is_some_and(|s|s.parse::<u8>().is_ok())) {
            head_end=head_end.min(word.start);
        }
        if index>0 && parsed.edition.is_none() {
            let edition=match (lower,next) {
                ("director",Some("s")) if words.get(index+2).is_some_and(|w|w.lower=="cut")=>Some("Director's Cut"),
                ("directors",Some("cut"))=>Some("Director's Cut"),
                ("extended",Some("edition"|"cut"))=>Some("Extended"),
                _=>None
            };
            if let Some(value)=edition {
                parsed.edition=Some(value.into());
                head_end=head_end.min(word.start);
            }
        }
        if parsed.quality.is_none() {
            if lower == "4k" {
                parsed.quality = Some(2160);
            } else {
                let quality_digits = lower.trim_end_matches('p');
                let candidate = if quality_digits != lower {
                    quality_digits.parse::<i64>().ok()
                } else if matches!(lower, "480" | "540" | "720" | "1080" | "2160") {
                    lower.parse::<i64>().ok()
                } else {
                    None
                };
                if let Some(quality) = candidate {
                    if matches!(quality, 480 | 540 | 720 | 1080 | 2160) {
                        parsed.quality = Some(quality);
                    }
                }
            }
        }
        // Separate release tags. Tags are evidence only; they are not proof
        // of real audio/subtitle streams (FFprobe is the stream authority).
        if matches!(lower, "dubbed" | "dub" | "dublaj" | "دوبله" | "دوبله‌فارسی") {
            if parsed.audio.as_deref() != Some("dual_audio") {
                parsed.audio = Some("dubbed".to_string());
            }
        } else if matches!(lower, "dual" | "دوزبانه") {
            parsed.audio = Some("dual_audio".to_string());
        } else if lower == "original" && parsed.audio.is_none() {
            parsed.audio = Some("original".to_string());
        }
        if lower == "hardsub" {
            parsed.subtitle = Some("hardsub".to_string());
        } else if lower == "softsub" {
            parsed.subtitle = Some("softsub".to_string());
        } else if matches!(lower, "sub" | "subbed" | "zirnevis" | "زیرنویس") {
            if parsed.subtitle.as_deref() != Some("hardsub") {
                parsed.subtitle = Some("sub".to_string());
            }
        }
        if matches!(lower, "farsi" | "persian" | "فارسی") {
            merge_language(&mut parsed.language, "farsi");
        } else if matches!(lower, "english" | "eng" | "انگلیسی") {
            merge_language(&mut parsed.language, "english");
        }
        if parsed.source_tag.is_none() {
            let next = words.get(index + 1).map(|w| w.lower.as_str());
            if matches!(lower, "webdl" | "web-dl") {
                parsed.source_tag = Some("WEB-DL".to_string());
            } else if lower == "web" && matches!(next, Some("dl")) {
                parsed.source_tag = Some("WEB-DL".to_string());
            } else if matches!(lower, "webrip") || (lower == "web" && matches!(next, Some("rip"))) {
                parsed.source_tag = Some("WEBRip".to_string());
            } else if matches!(lower, "bluray") || (lower == "blu" && matches!(next, Some("ray"))) {
                parsed.source_tag = Some("BluRay".to_string());
            } else if lower == "hdrip" {
                parsed.source_tag = Some("HDRip".to_string());
            }
        }
        if parsed.release_group.is_none() && RELEASE_GROUPS.contains(&lower) {
            parsed.release_group = Some(stem[word.start..word.end].to_string());
        }
        if parsed.edition.is_none() && is_edition_token(lower) {
            parsed.edition = Some(stem[word.start..word.end].to_string());
        }
        if index > 0 && is_release_token(lower) && marker_start.is_none()
            && (!matches!(lower,"original"|"dual"|"sub"|"dub"|"farsi"|"sample") || next.is_none()
                || next.is_some_and(|s|is_release_token(s)||s=="audio") || parsed.quality.is_some())
        {
            head_end = head_end.min(word.start);
        }
        if matches!(lower, "extra" | "extras" | "bonus" | "featurette" | "featurettes" | "interview" | "interviews" | "sample" | "samples" | "trailer" | "trailers" | "اضافه" | "اضافات" | "مصاحبه" | "نمونه" | "تریلر" | "تیزر") {
            extra_seen = true;
        }
    }

    if let Some((pos,year))=year_marker {
        head_end=head_end.min(pos);
        parsed.year=Some(year);
    }
    if let Some(first)=parsed.episode {
        parsed.episodes=episode_list(&stem,&words,first);
    }
    let head = stem[..head_end].trim_matches(|ch: char| {
        ch == '.' || ch == '-' || ch == ' ' || ch == '_' || ch == ',' || ch == '(' || ch == ')' || ch == '[' || ch == ']'
    });
    parsed.title = head
        .replace(['.', '-', '_'], " ")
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
        assert_eq!(episode.audio, None);
        assert_eq!(episode.subtitle, Some("sub".to_string()));
        assert_eq!(episode.language, Some("farsi".to_string()));
    }

    #[test]
    fn real_archive_release_filenames_are_parsed() {
        let al = parse_release_name(
            "Al.Hashasheen.S01E02.720p.WEBRip.Farsi.Sub.Film2Media.mkv",
        );
        assert_eq!(al.title, "Al Hashasheen");
        assert_eq!(al.season, Some(1));
        assert_eq!(al.episode, Some(2));
        assert_eq!(al.quality, Some(720));
        assert_eq!(al.source_tag.as_deref(), Some("WEBRip"));
        assert_eq!(al.audio, None);
        assert_eq!(al.subtitle.as_deref(), Some("sub"));
        assert_eq!(al.language.as_deref(), Some("farsi"));
        assert_eq!(al.release_group.as_deref(), Some("Film2Media"));
        assert_eq!(al.container.as_deref(), Some("MKV"));

        let kizilcik = parse_release_name(
            "Kizilcik-Serbeti.S05E139.HardSub.540p.WEB-DL.Farsi.Dubbed.Film2Media.mkv",
        );
        assert_eq!(kizilcik.title, "Kizilcik Serbeti");
        assert_eq!(kizilcik.season, Some(5));
        assert_eq!(kizilcik.episode, Some(139));
        assert_eq!(kizilcik.quality, Some(540));
        assert_eq!(kizilcik.source_tag.as_deref(), Some("WEB-DL"));
        assert_eq!(kizilcik.audio.as_deref(), Some("dubbed"));
        assert_eq!(kizilcik.subtitle.as_deref(), Some("hardsub"));
        assert_eq!(kizilcik.language.as_deref(), Some("farsi"));
        assert_eq!(kizilcik.release_group.as_deref(), Some("Film2Media"));

        let wednesday = parse_release_name(
            "Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv",
        );
        assert_eq!(wednesday.title, "Wednesday");
        assert_eq!(wednesday.season, Some(2));
        assert_eq!(wednesday.episode, Some(1));
        assert_eq!(wednesday.quality, Some(480));
        assert_eq!(wednesday.audio.as_deref(), Some("dubbed"));
        assert_eq!(wednesday.language.as_deref(), Some("farsi"));
        assert_eq!(wednesday.edition.as_deref(), Some("2Dooble"));
        assert_eq!(wednesday.release_group.as_deref(), Some("Film2Media"));

        let you = parse_release_name("You-Are-The-One-I-Love-S01E11-DUB_480.mp4");
        assert_eq!(you.title, "You Are The One I Love");
        assert_eq!(you.season, Some(1));
        assert_eq!(you.episode, Some(11));
        assert_eq!(you.quality, Some(480));
        assert_eq!(you.audio.as_deref(), Some("dubbed"));
        assert_eq!(you.container.as_deref(), Some("MP4"));
        assert_eq!(you.language, None);
    }

    #[test]
    fn edition_tokens_are_not_episode_numbers_and_sub_is_not_dubbed() {
        for token in ["2Dubbed", "3Dubbed", "4Dooble", "5Dubbed"] {
            let parsed = parse_release_name(&format!("Show.{token}.1080p.mkv"));
            assert_eq!(parsed.season, None, "{token}");
            assert_eq!(parsed.episode, None, "{token}");
            assert_eq!(parsed.edition.as_deref(), Some(token), "{token}");
        }
        let original = parse_release_name("Show.S01E01.Original.1080p.BluRay.mkv");
        assert_eq!(original.audio.as_deref(), Some("original"));
        assert_eq!(original.source_tag.as_deref(), Some("BluRay"));
        let dual = parse_release_name("Show.S01E01.1080p.HDRip.Dual.Audio.mkv");
        assert_eq!(dual.audio.as_deref(), Some("dual_audio"));
        assert_eq!(dual.source_tag.as_deref(), Some("HDRip"));
        let sub = parse_release_name("Show.S01E01.Farsi.Sub.mkv");
        assert_eq!(sub.audio, None);
        assert_eq!(sub.subtitle.as_deref(), Some("sub"));
        let dubbed = parse_release_name("Show.S01E01.Farsi.Dubbed.mkv");
        assert_eq!(dubbed.audio.as_deref(), Some("dubbed"));
        let bolum = parse_release_name("Film.2020.Bolum.2.1080p.mkv");
        assert_eq!(bolum.title, "Film");
        assert_eq!(bolum.year, Some(2020));
        assert_eq!(bolum.season, None);
        assert_eq!(bolum.episode, None);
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
    fn folder_like_season_suffix_is_not_treated_as_extension() {
        let suffixed = parse_release_name("Dark.S01");
        assert_eq!(suffixed.title, "Dark");
        assert_eq!(suffixed.season, Some(1));
        assert_eq!(suffixed.episode, None);
        let year_folder = parse_release_name("Movie.2024");
        assert_eq!(year_folder.title, "Movie");
        assert_eq!(year_folder.year, Some(2024));
        assert_eq!(year_folder.season, None);
        // Alphanumeric container extensions must still be recognised so bare
        // episode files like `01.mp4` keep working.
        let mp4 = parse_release_name("01.mp4");
        assert_eq!(mp4.container.as_deref(), Some("MP4"));
        assert_eq!(bare_episode_number("01.mp4"), Some(1));
        assert_eq!(bare_episode_number("01.mkv"), Some(1));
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

    #[test]
    fn season_folder_names_cover_all_stage_b_variants() {
        let cases = [
            ("S1", 1),
            ("S01", 1),
            ("S001", 1),
            ("s001", 1),
            ("Season 1", 1),
            ("Season 01", 1),
            ("Season One", 1),
            ("sEaSoN oNe", 1),
            ("فصل ۱", 1),
            ("فصل اول", 1),
            ("فصل ۰۱", 1),
            ("فصل ٠٢", 2),
        ];
        for (folder, season) in cases {
            let parsed = parse_folder_name(folder);
            assert_eq!(parsed.season, Some(season), "season for {folder}");
            assert_eq!(parsed.episode, None, "episode for {folder}");
            assert_eq!(parsed.title, "", "title for {folder}");
        }
    }

    #[test]
    fn folder_names_keep_trailing_words_and_dotted_seasons() {
        let series_name = parse_folder_name("Series.Name");
        assert_eq!(series_name.title, "Series Name");
        assert_eq!(series_name.season, None);
        assert_eq!(series_name.episode, None);
        let dark_s01 = parse_folder_name("Dark.S01");
        assert_eq!(dark_s01.title, "Dark");
        assert_eq!(dark_s01.season, Some(1));
        assert_eq!(dark_s01.episode, None);
        let dark_s02 = parse_folder_name("Dark.S02");
        assert_eq!(dark_s02.title, "Dark");
        assert_eq!(dark_s02.season, Some(2));
        let movie_year = parse_folder_name("Movie.2024");
        assert_eq!(movie_year.title, "Movie");
        assert_eq!(movie_year.year, Some(2024));
        assert_eq!(movie_year.season, None);
        let release_folder = parse_folder_name("My.Series.Release");
        assert_eq!(release_folder.title, "My Series Release");
        assert_eq!(release_folder.season, None);
        // File names keep stripping alpha extensions such as `.mkv`.
        let file = parse_release_name("Series.Name.mkv");
        assert_eq!(file.title, "Series Name");
        assert_eq!(file.container.as_deref(), Some("MKV"));
    }
}

#[test]
fn intelligence_dates_editions_and_multi_episode_evidence() {
    for (name, numbers) in [("S01E01E02",vec![1,2]), ("S01E01-E03",vec![1,2,3]), ("S01E01-03",vec![1,2,3]), ("S01E01-720p",vec![1])] {
        let p = parse_release_name(&format!("Show.{name}.mkv"));
        assert_eq!(p.episodes,numbers,"{name}");
    }
    let daily = parse_release_name("Daily.News.2024.02.29.1080p.mkv");
    assert_eq!(daily.episode_date.as_deref(),Some("2024-02-29"));
    assert_eq!(daily.year,None);
    assert_eq!(daily.title,"Daily News");
    assert!(parse_release_name("Daily.News.2023.02.29.mkv").episode_date.is_none());
    let p = parse_release_name("Film.Director's.Cut.2160p.Dolby.Vision.AV1.10bit.mkv");
    assert_eq!(p.title,"Film");
    assert_eq!(p.edition.as_deref(),Some("Director's Cut"));
    assert_eq!(p.tags,["Dolby Vision","AV1","10bit"]);
    for movie in ["Racing.Part.2.1080p", "2001.A.Space.Odyssey","Movie.DDP5.1","Film.1920x1080","Chapter.4.2023","Show.720p","Film - 300 (2006)"] {
        assert!(parse_release_name(&format!("{movie}.mkv")).episode.is_none(),"{movie}");
    }
}
