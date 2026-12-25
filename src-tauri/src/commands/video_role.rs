//! موتور مشترک تشخیص نقش ویدئو (مرحله ۲ نسخه 1.2.0).
//!
//! یک تصمیم‌گیر واحد در Rust که اسکن، کشف محلی، پخش، انتقال و ترمیم از آن
//! استفاده می‌کنند. UI فقط نتیجه و دلیل را نمایش می‌دهد.
//!
//! قواعد:
//! * هر فایل فیزیکی هم‌زمان نمی‌تواند قسمت و تریلر باشد.
//! * شاهد مثبت تریلر: نام صریح (trailer/teaser/تریلر/تیزر/پیش‌نمایش)، نقش
//!   تأییدشده منبع با تطبیق اثر، یا تأیید دستی معتبر. «کوچک‌ترین فایل»، «اولین
//!   فایل» یا «داخل پوشه والد» شاهد نیست.
//! * مدت < ۱۲۰ ثانیه با شاهد صریح و بدون تضاد = تریلر محتمل. مدت ۱۲۰ تا ۳۰۰
//!   ثانیه مبهم است و برای تریلر خودکار به دو قرینه مستقل نیاز دارد. بالای ۳۰۰
//!   ثانیه نشانه قوی محتوای اصلی است.
//! * حجم ۱۰۰٬۰۰۰٬۰۰۰ بایت مرز هشدار کم‌حجمی است و هرگز به‌تنهایی نقش را تعیین
//!   نمی‌کند.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::fsutil::to_latin_digits;

/// مرز هشدار کم‌حجمی برای آثار اصلی (دقیقاً ۱۰۰ میلیون بایت هشدار ندارد).
pub const SIZE_WARNING_THRESHOLD_BYTES: u64 = 100_000_000;
/// مدت کمتر از این مقدار برای تریلر با شاهد صریح کافی است.
pub const TRAILER_LIKELY_SECS: f64 = 120.0;
/// از این مقدار به بالا، محتوای اصلی محسوب می‌شود.
pub const TRAILER_REVIEW_SECS: f64 = 300.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoRole {
    /// فیلم یا اثر اصلی واحد
    MainMovie,
    /// قسمت سریال
    Episode,
    /// تریلر
    Trailer,
    /// پیش‌نمایش کوتاه تبلیغاتی
    ShortPreview,
    /// نمونه، اضافات، پشت‌صحنه
    SampleExtra,
    /// نامشخص
    Unknown,
    /// نامعتبر (بدون جریان ویدئوی واقعی / probe ناموفق)
    Invalid,
}

impl VideoRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            VideoRole::MainMovie => "main_movie",
            VideoRole::Episode => "episode",
            VideoRole::Trailer => "trailer",
            VideoRole::ShortPreview => "short_preview",
            VideoRole::SampleExtra => "sample_extra",
            VideoRole::Unknown => "unknown",
            VideoRole::Invalid => "invalid",
        }
    }

    pub fn from_db(raw: &str) -> Option<Self> {
        match raw.trim() {
            "main_movie" => Some(VideoRole::MainMovie),
            "episode" => Some(VideoRole::Episode),
            "trailer" => Some(VideoRole::Trailer),
            "short_preview" => Some(VideoRole::ShortPreview),
            "sample_extra" => Some(VideoRole::SampleExtra),
            "unknown" => Some(VideoRole::Unknown),
            "invalid" => Some(VideoRole::Invalid),
            _ => None,
        }
    }

    /// آیا این نقش می‌تواند در فهرست قسمت‌های سریال قرار بگیرد؟
    pub fn is_episode_like(&self) -> bool {
        matches!(self, VideoRole::Episode)
    }

    /// آیا این نقش محتوای اصلی فیلم است؟
    pub fn is_main_content(&self) -> bool {
        matches!(self, VideoRole::MainMovie | VideoRole::Episode)
    }
}

/// خلاصه خروجی ffprobe برای یک فایل.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProbeSummary {
    /// مدت معتبر container یا stream؛ `None` یعنی نامعلوم/N/A (صفر نمی‌شود).
    pub duration_secs: Option<f64>,
    pub has_video_stream: bool,
    pub has_audio_stream: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Real audio-stream languages from FFprobe (empty when unavailable).
    pub audio_languages: Vec<String>,
    /// Real subtitle-stream languages from FFprobe (empty when unavailable).
    pub subtitle_languages: Vec<String>,
    /// probe ناموفق یا خروجی نامعتبر
    pub failed: bool,
}

/// زمینه‌ای که تصمیم‌گیر برای هر فایل دریافت می‌کند.
#[derive(Debug, Clone)]
pub struct RoleContext {
    /// فایل داخل پوشه سریال/فصل است (شاهد قوی برای شماره خالی مثل `01.mp4`).
    pub series_context: bool,
    /// هویت اثر از مسیر/متادیتای معتبر معلوم است.
    pub work_identity_known: bool,
    /// اثر انیمیشن کوتاه یا فیلم کوتاه با هویت معتبر است.
    pub allow_short_feature: bool,
    /// منبع تأییدشده (اسکرپر/متادیتای معتبر) این فایل را تریلر معرفی کرده است.
    pub source_confirmed_trailer: bool,
    /// تأیید دستی معتبر کاربر با نقش مشخص (فقط یکی).
    pub manual_role: Option<VideoRole>,
    /// فایل داخل پوشه محتوای اضافی/پشت‌صحنه/تریلر است؛ هرگز قسمت عادی نیست.
    pub in_extras_folder: bool,
    /// probe واقعی در دسترس بود. اگر false باشد، فقط شواهد نام و ساختار پوشه
    /// ملاک است و نام کوتاه/مبهم خودکار انتخاب نمی‌شود.
    pub probe_available: bool,
}

impl Default for RoleContext {
    fn default() -> Self {
        Self {
            series_context: false,
            work_identity_known: false,
            allow_short_feature: false,
            source_confirmed_trailer: false,
            manual_role: None,
            in_extras_folder: false,
            probe_available: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleDecision {
    pub role: VideoRole,
    pub reasons: Vec<String>,
    pub needs_review: bool,
    pub low_size_warning: bool,
    /// شماره فصل/قسمت در صورت تشخیص
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
}

fn trailer_name_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:(?:^|[^a-z0-9])(?:trailer|teaser)(?:[^a-z0-9]|$))|تریلر|تیزر|پیش[\s_\-‌]*نمایش").unwrap()
    })
}

fn sample_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:(?:^|[^a-z0-9])(?:sample|behind[\s._-]*the[\s._-]*scenes|interview|featurette|extra|making[\s._-]*of)(?:[^a-z0-9]|$))|نمونه|پشت[\s_\-‌]*صحنه|مصاحبه|زیرنویس").unwrap()
    })
}

fn sxxexx_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(?:^|[^a-z0-9])s(\d{1,2})[ ._-]*e(\d{1,4})(?:[^a-z0-9]|$)").unwrap())
}

fn nxnn_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{1,3})(?:[^a-z0-9]|$)").unwrap())
}

fn e_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[^a-z0-9])(?:e|ep|episode)[ ._-]*(\d{1,4})(?:[^a-z0-9]|$)|قسمت[ ._-]*(\d{1,4})").unwrap()
    })
}

fn season_ep_fa_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)فصل[ ._-]*(\d{1,2})[ ._-]*قسمت[ ._-]*(\d{1,4})").unwrap())
}

fn bare_number_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:episode[ ._-]*)?(\d{1,3})$").unwrap())
}

fn year_only_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(19\d{2}|20[0-3]\d)$").unwrap())
}

fn extras_folder_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[^a-z0-9])(?:extras?|bonus|behind[ ._-]*the[ ._-]*scenes|interviews?|deleted[ ._-]*scenes?|featurettes?|samples?|trailers?|artwork|posters?|subtitles?|metadata|downloads?|temporary|temp|making[ ._-]*of)(?:[^a-z0-9]|$)|اضافه|اضافات|پشت[\s_\-‌]*صحنه|مصاحبه|صحنه[\s_\-‌]*های[\s_\-‌]*حذف|نمونه|تریلر|تیزر|زیرنویس|پوستر|فراداده|موقت",
        )
        .unwrap()
    })
}

fn irrelevant_folder_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:\d{3,4}p|4k|8k|uhd|hdr|hdr10|bluray|blu-ray|web[ ._-]*dl|webrip|hdrip|dvdrip|remux|dubbed|dub|dual|subbed|sub|hardsub|softsub|farsi|persian|انگلیسی|دوبله|دوزبانه|زیرنویس|کیفیت|نسخه)$")
            .unwrap()
    })
}

fn persian_number_word(token: &str) -> Option<i64> {
    let normalized = crate::fsutil::to_latin_digits(token).trim().to_lowercase();
    match normalized.as_str() {
        "اول" | "نخست" => Some(1),
        "دوم" => Some(2),
        "سوم" => Some(3),
        "چهارم" => Some(4),
        "پنجم" => Some(5),
        "ششم" => Some(6),
        "هفتم" => Some(7),
        "هشتم" => Some(8),
        "نهم" => Some(9),
        "دهم" => Some(10),
        "یازدهم" => Some(11),
        "دوازدهم" => Some(12),
        "سیزدهم" => Some(13),
        "چهاردهم" => Some(14),
        "پانزدهم" => Some(15),
        "شانزدهم" => Some(16),
        "هفدهم" => Some(17),
        "هجدهم" => Some(18),
        "نوزدهم" => Some(19),
        "بیستم" => Some(20),
        "one" | "first" => Some(1),
        "two" | "second" => Some(2),
        "three" | "third" => Some(3),
        "four" | "fourth" => Some(4),
        "five" | "fifth" => Some(5),
        "six" | "sixth" => Some(6),
        "seven" | "seventh" => Some(7),
        "eight" | "eighth" => Some(8),
        "nine" | "ninth" => Some(9),
        "ten" | "tenth" => Some(10),
        "eleven" | "eleventh" => Some(11),
        "twelve" | "twelfth" => Some(12),
        "thirteen" | "thirteenth" => Some(13),
        "fourteen" | "fourteenth" => Some(14),
        "fifteen" | "fifteenth" => Some(15),
        "sixteen" | "sixteenth" => Some(16),
        "seventeen" | "seventeenth" => Some(17),
        "eighteen" | "eighteenth" => Some(18),
        "nineteen" | "nineteenth" => Some(19),
        "twenty" | "twentieth" => Some(20),
        _ => normalized.parse::<i64>().ok(),
    }
}

/// شماره صریح پوشه فصل را برمی‌گرداند؛ پوشه عددی تنها (مثل `01`) فصل نیست.
/// الگوها: Season 1/Season 01/S01/S1/Series 1/فصل اول/فصل ۱/فصل ۲/فصل سوم.
pub fn parse_season_folder_number(folder_name: &str) -> Option<i64> {
    let digits = to_latin_digits(folder_name).trim().to_lowercase();
    if digits.is_empty() || extras_folder_regex().is_match(&digits) || irrelevant_folder_regex().is_match(&digits) {
        return None;
    }
    let cleaned = digits.replace(['_', '.', '-'], " ");
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    // S01 / S1 / S 01
    if let Some(first) = tokens.first() {
        if let Some(rest) = first.strip_prefix('s') {
            if !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()) {
                if let Ok(number) = rest.parse::<i64>() {
                    return ((1..=99).contains(&number)).then_some(number);
                }
            }
            if rest.is_empty() && tokens.len() == 2 {
                if let Some(number) = persian_number_word(tokens[1]) {
                    return ((1..=99).contains(&number)).then_some(number);
                }
            }
        }
        // Season1 / Season01 / Series2
        for prefix in ["season", "series"] {
            if let Some(rest) = first.strip_prefix(prefix) {
                if !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()) {
                    if let Ok(number) = rest.parse::<i64>() {
                        return ((1..=99).contains(&number)).then_some(number);
                    }
                }
            }
        }
        // فصل۱ / فصل ۱ / فصل اول
        if let Some(rest) = first.strip_prefix("فصل") {
            let value = if rest.is_empty() { tokens.get(1).copied() } else { Some(rest) };
            if let Some(number) = value.and_then(persian_number_word) {
                return ((1..=99).contains(&number)).then_some(number);
            }
        }
        if matches!(*first, "season" | "series" | "فصل") && tokens.len() >= 2 {
            if let Some(number) = persian_number_word(tokens[1]) {
                return ((1..=99).contains(&number)).then_some(number);
            }
        }
    }
    None
}

/// نام پوشه صریحاً یک فصل سریال است؟ (پوشه عددی محض یا کیفیت، فصل نیست)
pub fn is_series_folder_name(folder_name: &str) -> bool {
    parse_season_folder_number(folder_name).is_some()
}

/// پوشه محتوای اضافی/پشت‌صحنه/تریلر/نمونه است؟ هرگز فصل یا قسمت عادی نیست.
pub fn is_extras_folder_name(folder_name: &str) -> bool {
    let normalized = to_latin_digits(folder_name);
    extras_folder_regex().is_match(&normalized)
}

/// پوشه‌ای مثل 1080p/Dubbed/Subbed که نه فصل است و نه نام سریال.
pub fn is_irrelevant_folder_name(folder_name: &str) -> bool {
    let digits = to_latin_digits(folder_name);
    let normalized = digits.trim();
    if normalized.is_empty() {
        return true;
    }
    if normalized.chars().all(|ch| ch.is_ascii_digit()) {
        return true;
    }
    irrelevant_folder_regex().is_match(&normalized.to_lowercase())
        || req_tokens_are_technical(normalized)
}

fn req_tokens_are_technical(name: &str) -> bool {
    let lowered = name.to_lowercase();
    let tokens: Vec<&str> = lowered
        .split(|ch: char| !ch.is_alphanumeric() && ch != '\u{200C}')
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return true;
    }
    let technical = [
        "480p", "720p", "1080p", "2160p", "4k", "8k", "uhd", "hdr", "hdr10", "webdl",
        "webrip", "bluray", "brrip", "bdrip", "hdrip", "dvdrip", "remux", "x264", "x265",
        "hevc", "aac", "ac3", "dts", "dubbed", "dub", "dual", "sub", "subbed", "hardsub",
        "softsub", "farsi", "persian", "quality", "version", "دوبله", "دوزبانه", "زیرنویس",
        "کیفیت", "نسخه",
    ];
    tokens.iter().all(|token| technical.contains(token))
}

/// نام خام فایل بدون پسوند و نرمال‌شده (ارقام لاتین، حروف کوچک).
pub fn normalized_stem(name: &str) -> String {
    let without_ext = match name.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 5 => stem,
        _ => name,
    };
    to_latin_digits(without_ext).trim().to_lowercase()
}

/// شاهد صریح تریلر در نام فایل.
pub fn has_trailer_marker(name: &str) -> bool {
    trailer_name_regex().is_match(&normalized_stem(name))
}

/// شاهد نام صریح تریلر یا تیزر خودِ تریلر (بدون کلمات عمومی‌تر مثل «پیش‌نمایش»).
/// برای شمارش «دو قرینه مستقل» در بازه ۱۲۰ تا ۳۰۰ ثانیه استفاده می‌شود:
/// قرینه اول نام فایل، قرینه دوم نام/متادیتای منبع یا تأیید دستی.
pub fn has_explicit_trailer_name(name: &str) -> bool {
    let stem = normalized_stem(name);
    let re = Regex::new(r"(?i)(?:^|[^a-z0-9])(?:trailer|teaser)(?:[^a-z0-9]|$)|تریلر|تیزر").unwrap();
    re.is_match(&stem)
}

pub fn has_sample_marker(name: &str) -> bool {
    sample_regex().is_match(&normalized_stem(name))
}

fn multi_part_marker(name: &str) -> bool {
    let stem = normalized_stem(name);
    Regex::new(r"(?i)(?:^|[^a-z0-9])(?:cd|disc|part)[ ._-]*\d(?:[^a-z0-9]|$)")
        .map(|re| re.is_match(&stem))
        .unwrap_or(false)
}

fn parse_episode(name: &str) -> Option<(Option<u32>, Option<u32>)> {
    let stem = normalized_stem(name);
    if let Some(c) = sxxexx_regex().captures(&stem) {
        return Some((
            c.get(1).and_then(|m| m.as_str().parse().ok()),
            c.get(2).and_then(|m| m.as_str().parse().ok()),
        ));
    }
    if let Some(c) = season_ep_fa_regex().captures(&stem) {
        return Some((
            c.get(1).and_then(|m| m.as_str().parse().ok()),
            c.get(2).and_then(|m| m.as_str().parse().ok()),
        ));
    }
    if let Some(c) = nxnn_regex().captures(&stem) {
        return Some((
            c.get(1).and_then(|m| m.as_str().parse().ok()),
            c.get(2).and_then(|m| m.as_str().parse().ok()),
        ));
    }
    if let Some(c) = e_regex().captures(&stem) {
        let ep = c
            .get(1)
            .or_else(|| c.get(2))
            .and_then(|m| m.as_str().parse().ok());
        return Some((None, ep));
    }
    // Written Persian numbers: `فصل اول قسمت پنجم` / `قسمت سیزدهم`.
    {
        let tokens: Vec<&str> = stem
            .split(|ch: char| !ch.is_alphanumeric() && ch != '\u{200C}')
            .filter(|token| !token.is_empty())
            .collect();
        let mut season: Option<u32> = None;
        let mut episode: Option<u32> = None;
        for token in tokens.iter().copied() {
            let (kind, rest) = if let Some(rest) = token.strip_prefix("فصل") {
                ("season", rest)
            } else if let Some(rest) = token.strip_prefix("قسمت") {
                ("episode", rest)
            } else {
                continue;
            };
            if let Some(value) = persian_number_word(rest).and_then(|value| u32::try_from(value).ok()) {
                if kind == "season" {
                    season = Some(value);
                } else {
                    episode = Some(value);
                }
            }
        }
        for pair in tokens.windows(2) {
            let (kind, rest) = if let Some(rest) = pair[0].strip_prefix("فصل") {
                ("season", rest)
            } else if let Some(rest) = pair[0].strip_prefix("قسمت") {
                ("episode", rest)
            } else {
                continue;
            };
            if rest.is_empty() {
                if let Some(value) = persian_number_word(pair[1]).and_then(|value| u32::try_from(value).ok()) {
                    if kind == "season" {
                        season = Some(value);
                    } else {
                        episode = Some(value);
                    }
                }
            }
        }
        if season.is_some() || episode.is_some() {
            return Some((season, episode));
        }
    }
    if let Some(c) = bare_number_regex().captures(&stem) {
        let value: u32 = c.get(1)?.as_str().parse().ok()?;
        if year_only_regex().is_match(&stem) {
            return None;
        }
        return Some((None, Some(value)));
    }
    None
}

/// تصمیم واحد نقش یک فایل ویدئویی.
pub fn classify(name: &str, size_bytes: u64, probe: &ProbeSummary, ctx: &RoleContext) -> RoleDecision {
    let stem = normalized_stem(name);
    let mut reasons: Vec<String> = Vec::new();
    let mut needs_review = false;

    let make = |role: VideoRole,
                reasons: Vec<String>,
                needs_review: bool,
                season: Option<u32>,
                episode: Option<u32>| {
        let low_size_warning = matches!(role, VideoRole::MainMovie | VideoRole::Episode)
            && size_bytes < SIZE_WARNING_THRESHOLD_BYTES;
        RoleDecision {
            role,
            reasons,
            needs_review,
            low_size_warning,
            season_number: season,
            episode_number: episode,
        }
    };

    // ۱) ناقص/خراب/بدون ویدئوی واقعی یا probe ناموفق
    if probe.failed || !probe.has_video_stream {
        reasons.push(if probe.failed {
            "probe ویدئو ناموفق بود".to_string()
        } else {
            "جریان ویدئوی واقعی پیدا نشد".to_string()
        });
        return make(VideoRole::Invalid, reasons, true, None, None);
    }

    // تأیید دستی معتبر: فقط یک نقش. تضاد با نقش فیزیکی مشخص نشده را می‌پذیرد
    // اما فایل نمی‌تواند هم‌زمان قسمت و تریلر باشد (خود نقش واحد است).
    if let Some(manual) = ctx.manual_role {
        if manual != VideoRole::Invalid {
            reasons.push("نقش دستی تأییدشده کاربر".to_string());
            let (s, e) = parse_episode(name).map(|(s, e)| (s, e)).unwrap_or((None, None));
            return make(manual, reasons, false, s, e);
        }
    }

    if ctx.in_extras_folder {
        reasons.push("فایل داخل پوشه محتوای اضافی/پشت‌صحنه است؛ قسمت عادی محسوب نمی‌شود".to_string());
        return make(VideoRole::SampleExtra, reasons, false, None, None);
    }

    let trailer_name = has_trailer_marker(name);
    let explicit_trailer_name = has_explicit_trailer_name(name);
    let sample = has_sample_marker(name);
    let parsed_episode = parse_episode(name);
    let bare_only = parsed_episode.is_some()
        && !sxxexx_regex().is_match(&stem)
        && !season_ep_fa_regex().is_match(&stem)
        && !nxnn_regex().is_match(&stem)
        && !e_regex().is_match(&stem);

    let episode_evidence: Option<(Option<u32>, Option<u32>)> = match parsed_episode {
        Some((season, ep)) => {
            // شماره خالی فقط با پوشه سریال/فصل شاهد است؛ در پوشه نامعلوم یا سال، نه.
            if bare_only && !ctx.series_context {
                None
            } else if bare_only && year_only_regex().is_match(&stem) {
                None
            } else {
                Some((season, ep))
            }
        }
        None => None,
    };

    if episode_evidence.is_some() && trailer_name {
        // تضاد جدی مانند S01E01.Trailer.mp4
        reasons.push("تضاد نام قسمت و تریلر در یک فایل؛ نیازمند بررسی دستی".to_string());
        return make(VideoRole::Unknown, reasons, true, None, None);
    }

    if trailer_name {
        if !ctx.probe_available {
            reasons.push("نام صریح تریلر بدون probe؛ مدت باید بررسی شود".to_string());
            return make(VideoRole::Trailer, reasons, true, None, None);
        }
        let independent_second_evidence = ctx.source_confirmed_trailer;
        match probe.duration_secs {
            Some(d) if d >= 0.0 && d < TRAILER_LIKELY_SECS => {
                reasons.push(format!(
                    "نام صریح تریلر و مدت کوتاه ({:.1} ثانیه)",
                    d
                ));
                return make(VideoRole::Trailer, reasons, false, None, None);
            }
            Some(d) if d >= TRAILER_LIKELY_SECS && d <= TRAILER_REVIEW_SECS => {
                // قرینه ۱: نام صریح. قرینه ۲ مستقل: منبع تأییدشده یا نام صریح trailer/teaser
                // به همراه تأیید منبع. تکرار نام در JSON قرینه مستقل نیست.
                let second = independent_second_evidence
                    || (explicit_trailer_name && ctx.source_confirmed_trailer);
                if second {
                    reasons.push(format!(
                        "نام صریح تریلر و منبع تأییدشده؛ مدت در بازه مبهم ({:.1} ثانیه)",
                        d
                    ));
                    return make(VideoRole::Trailer, reasons, false, None, None);
                }
                reasons.push(format!(
                    "تریلر ادعایی با مدت {:.1} ثانیه در بازه مبهم و بدون قرینه مستقل؛ نیازمند بررسی",
                    d
                ));
                return make(VideoRole::Unknown, reasons, true, None, None);
            }
            Some(d) if d > TRAILER_REVIEW_SECS => {
                reasons.push(format!(
                    "نام تریلر اما مدت {:.0} ثانیه نشانه محتوای اصلی است؛ نیازمند بررسی",
                    d
                ));
                return make(VideoRole::Unknown, reasons, true, None, None);
            }
            _ => {
                reasons.push("نام تریلر اما مدت نامعلوم است؛ نیازمند بررسی".to_string());
                return make(VideoRole::Unknown, reasons, true, None, None);
            }
        }
    }

    if sample {
        reasons.push("نشانه نمونه/اضافات/پشت‌صحنه در نام".to_string());
        return make(VideoRole::SampleExtra, reasons, false, None, None);
    }

    if let Some((season, ep)) = episode_evidence {
        // تضاد با مدت طولانی؟ قسمت می‌تواند کوتاه یا بلند باشد؛ قرینه قوی قسمت
        // بدون تعارض، قسمت است حتی اگر کوتاه یا کوچک باشد.
        if multi_part_marker(name) {
            reasons.push("نشانه چندبخشی؛ به‌عنوان قسمت تنها ثبت نشد".to_string());
            return make(VideoRole::Unknown, reasons, true, season, ep);
        }
        reasons.push(if bare_only {
            "شماره قسمت داخل پوشه سریال/فصل".to_string()
        } else {
            "الگوی صریح فصل/قسمت در نام".to_string()
        });
        return make(VideoRole::Episode, reasons, false, season, ep);
    }

    if !ctx.probe_available {
        // بدون ffprobe/مدت: فقط هویت ساختار پوشه و نبود شاهد تریلر/نمونه کافی است،
        // اما نام عمومی/بی‌نام (clip، video، file، ...) خودکار انتخاب نمی‌شود.
        let generic = matches!(
            stem.trim(),
            "" | "clip" | "video" | "vid" | "file" | "new" | "untitled" | "unnamed" | "sample_clip"
        ) || stem.chars().all(|c| c.is_ascii_digit());
        if generic {
            reasons.push("نام فایل عمومی یا بی‌نام است؛ نیازمند بررسی".to_string());
            return make(VideoRole::Unknown, reasons, true, None, None);
        }
        if ctx.work_identity_known && !ctx.series_context {
            reasons.push("تنها ویدئوی اصلی پوشه اثر بدون شاهد تریلر/نمونه (بدون probe)".to_string());
            return make(VideoRole::MainMovie, reasons, false, None, None);
        }
        reasons.push("مدت نامعلوم و بدون شاهد نام کافی؛ نیازمند بررسی".to_string());
        return make(VideoRole::Unknown, reasons, true, None, None);
    }

    // بدون شاهد نام: تصمیم بر اساس مدت
    match probe.duration_secs {
        Some(d) if d > TRAILER_REVIEW_SECS => {
            if ctx.work_identity_known {
                reasons.push(format!(
                    "مدت {:.0} ثانیه (بالای ۳۰۰ ثانیه) و هویت اثر معلوم",
                    d
                ));
                return make(VideoRole::MainMovie, reasons, false, None, None);
            }
            reasons.push(format!(
                "مدت {:.0} ثانیه بدون هویت اثر؛ ممکن است پشت‌صحنه باشد",
                d
            ));
            return make(VideoRole::Unknown, reasons, true, None, None);
        }
        Some(d) if d < TRAILER_LIKELY_SECS => {
            if ctx.allow_short_feature && ctx.work_identity_known {
                reasons.push(format!(
                    "فیلم/انیمیشن کوتاه با هویت معتبر ({:.0} ثانیه)",
                    d
                ));
                return make(VideoRole::MainMovie, reasons, false, None, None);
            }
            reasons.push(format!(
                "فایل کوتاه {:.0} ثانیه بدون شاهد نام؛ نامشخص",
                d
            ));
            return make(VideoRole::Unknown, reasons, true, None, None);
        }
        Some(d) => {
            reasons.push(format!(
                "مدت {:.0} ثانیه در بازه مبهم بدون شاهد نام؛ نیازمند بررسی",
                d
            ));
            return make(VideoRole::Unknown, reasons, true, None, None);
        }
        None => {
            reasons.push("مدت نامعلوم یا probe ناموجود؛ نیازمند بررسی".to_string());
            return make(VideoRole::Unknown, reasons, true, None, None);
        }
    }
}

/// نقش تریلر فقط وقتی «تریلاِر معتبر» است که تصمیم‌گیر آن را Trailer بداند.
pub fn is_valid_trailer(name: &str, size_bytes: u64, probe: &ProbeSummary, ctx: &RoleContext) -> bool {
    classify(name, size_bytes, probe, ctx).role == VideoRole::Trailer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(duration: Option<f64>, video: bool) -> ProbeSummary {
        ProbeSummary {
            duration_secs: duration,
            has_video_stream: video,
            has_audio_stream: true,
            width: Some(1920),
            height: Some(1080),
            ..Default::default()
        }
    }

    fn movie_ctx() -> RoleContext {
        RoleContext {
            series_context: false,
            work_identity_known: true,
            allow_short_feature: false,
            source_confirmed_trailer: false,
            manual_role: None,
            in_extras_folder: false,
            probe_available: true,
        }
    }

    #[test]
    fn folder_names_distinguish_seasons_from_noise() {
        assert_eq!(parse_season_folder_number("Season 01"), Some(1));
        assert_eq!(parse_season_folder_number("Season 1"), Some(1));
        assert_eq!(parse_season_folder_number("S01"), Some(1));
        assert_eq!(parse_season_folder_number("S1"), Some(1));
        assert_eq!(parse_season_folder_number("Season1"), Some(1));
        assert_eq!(parse_season_folder_number("s2"), Some(2));
        assert_eq!(parse_season_folder_number("فصل اول"), Some(1));
        assert_eq!(parse_season_folder_number("فصل ۱"), Some(1));
        assert_eq!(parse_season_folder_number("فصل دوم"), Some(2));
        assert_eq!(parse_season_folder_number("فصل ۲"), Some(2));
        assert_eq!(parse_season_folder_number("فصل سوم"), Some(3));
        assert_eq!(parse_season_folder_number("فصل ۳"), Some(3));
        assert_eq!(parse_season_folder_number("01"), None);
        assert_eq!(parse_season_folder_number("1080p"), None);
        assert_eq!(parse_season_folder_number("Dubbed"), None);
        assert!(is_extras_folder_name("Extras"));
        assert!(is_extras_folder_name("Behind the Scenes"));
        assert!(is_extras_folder_name("پشت صحنه"));
        assert!(is_irrelevant_folder_name("1080p"));
        assert!(is_irrelevant_folder_name("Dubbed"));
    }

    #[test]
    fn file_inside_extras_folder_is_not_an_episode() {
        let mut ctx = series_ctx();
        ctx.in_extras_folder = true;
        let d = classify("01.mp4", 200_000_000, &probe(Some(600.0), true), &ctx);
        assert_eq!(d.role, VideoRole::SampleExtra);
    }

    fn series_ctx() -> RoleContext {
        RoleContext {
            series_context: true,
            work_identity_known: true,
            probe_available: true,
            ..RoleContext::default()
        }
    }

    #[test]
    fn episode_number_in_season_folder_is_episode() {
        let d = classify("01.mp4", 25_000_000, &probe(Some(70.0), true), &series_ctx());
        assert_eq!(d.role, VideoRole::Episode);
        assert_eq!(d.episode_number, Some(1));
        assert!(!d.needs_review);
    }

    #[test]
    fn persian_written_episode_numbers_are_episodes() {
        let one = classify("قسمت اول.mp4", 200_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_eq!(one.role, VideoRole::Episode);
        assert_eq!(one.episode_number, Some(1));
        let inline = classify("Show - فصل دوم قسمت پنجم.mkv", 200_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_eq!(inline.role, VideoRole::Episode);
        assert_eq!(inline.season_number, Some(2));
        assert_eq!(inline.episode_number, Some(5));
        let digits = classify("S05E139.mkv", 200_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_eq!(digits.role, VideoRole::Episode);
        assert_eq!(digits.season_number, Some(5));
        assert_eq!(digits.episode_number, Some(139));
    }

    #[test]
    fn bare_number_without_series_context_is_not_episode() {
        let d = classify("01.mp4", 25_000_000, &probe(Some(600.0), true), &movie_ctx());
        assert_ne!(d.role, VideoRole::Episode);
        assert_eq!(d.episode_number, None);
    }

    #[test]
    fn bare_year_is_not_episode() {
        let d = classify("2024.mp4", 25_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_ne!(d.role, VideoRole::Episode);
        assert_eq!(d.episode_number, None);
    }

    #[test]
    fn explicit_trailer_under_120s_is_trailer() {
        let d = classify("trailer.mp4", 44_000_000, &probe(Some(90.0), true), &movie_ctx());
        assert_eq!(d.role, VideoRole::Trailer);
        assert!(!d.needs_review);
    }

    #[test]
    fn trailer_missing_duration_is_review() {
        let d = classify("trailer.mp4", 44_000_000, &probe(None, true), &movie_ctx());
        assert_eq!(d.role, VideoRole::Unknown);
        assert!(d.needs_review);
    }

    #[test]
    fn ambiguous_120_to_300_needs_second_evidence() {
        let p = probe(Some(150.0), true);
        let alone = classify("trailer.mp4", 20_000_000, &p, &movie_ctx());
        assert_eq!(alone.role, VideoRole::Unknown);
        assert!(alone.needs_review);
        let mut ctx = movie_ctx();
        ctx.source_confirmed_trailer = true;
        let confirmed = classify("trailer.mp4", 20_000_000, &p, &ctx);
        assert_eq!(confirmed.role, VideoRole::Trailer);
    }

    #[test]
    fn trailer_with_45_minutes_flags_review() {
        let d = classify("trailer.mp4", 900_000_000, &probe(Some(2700.0), true), &movie_ctx());
        assert_eq!(d.role, VideoRole::Unknown);
        assert!(d.needs_review);
    }

    #[test]
    fn episode_and_trailer_name_conflict_needs_review() {
        let d = classify("S01E01.Trailer.mp4", 200_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_eq!(d.role, VideoRole::Unknown);
        assert!(d.needs_review);
    }

    #[test]
    fn sample_is_not_trailer() {
        let d = classify("movie.sample.mp4", 10_000_000, &probe(Some(60.0), true), &movie_ctx());
        assert_eq!(d.role, VideoRole::SampleExtra);
    }

    #[test]
    fn short_feature_with_identity_is_main_movie() {
        let mut ctx = movie_ctx();
        ctx.allow_short_feature = true;
        let d = classify("short_film.mp4", 30_000_000, &probe(Some(90.0), true), &ctx);
        assert_eq!(d.role, VideoRole::MainMovie);
        assert!(!d.needs_review);
    }

    #[test]
    fn unnamed_short_file_is_unknown() {
        let d = classify("clip.mp4", 30_000_000, &probe(Some(95.0), true), &movie_ctx());
        assert_eq!(d.role, VideoRole::Unknown);
        assert!(d.needs_review);
    }

    #[test]
    fn invalid_without_video_stream() {
        let mut p = probe(Some(90.0), true);
        p.has_video_stream = false;
        let d = classify("trailer.mp4", 1_000, &p, &movie_ctx());
        assert_eq!(d.role, VideoRole::Invalid);
    }

    #[test]
    fn size_threshold_exact_boundary() {
        let p = probe(Some(5100.0), true);
        let under = classify("movie.mkv", SIZE_WARNING_THRESHOLD_BYTES - 1, &p, &movie_ctx());
        assert!(under.low_size_warning);
        let exact = classify("movie.mkv", SIZE_WARNING_THRESHOLD_BYTES, &p, &movie_ctx());
        assert!(!exact.low_size_warning);
        let over = classify("movie.mkv", SIZE_WARNING_THRESHOLD_BYTES + 1, &p, &movie_ctx());
        assert!(!over.low_size_warning);
        assert_eq!(exact.role, VideoRole::MainMovie);
    }

    #[test]
    fn duration_boundaries() {
        let p = |d: f64| probe(Some(d), true);
        // نام تریلر: 119.9 قبول، 120 نیازمند قرینه، 300 نیازمند قرینه، 300.1 رد
        assert_eq!(classify("trailer.mp4", 1, &p(119.9), &movie_ctx()).role, VideoRole::Trailer);
        assert_eq!(classify("trailer.mp4", 1, &p(120.0), &movie_ctx()).role, VideoRole::Unknown);
        assert_eq!(classify("trailer.mp4", 1, &p(300.0), &movie_ctx()).role, VideoRole::Unknown);
        assert_eq!(classify("trailer.mp4", 1, &p(300.1), &movie_ctx()).role, VideoRole::Unknown);
        // نام عادی بدون شاهد: 300.1 با هویت = فیلم اصلی
        assert_eq!(classify("movie.mkv", 1, &p(300.1), &movie_ctx()).role, VideoRole::MainMovie);
        assert_eq!(classify("movie.mkv", 1, &p(300.0), &movie_ctx()).role, VideoRole::Unknown);
    }

    #[test]
    fn persian_and_arabic_digits_and_markers() {
        let d = classify("قسمت ۳.mp4", 25_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_eq!(d.role, VideoRole::Episode);
        assert_eq!(d.episode_number, Some(3));
        let tr = classify("تیزر فیلم.mp4", 10_000_000, &probe(Some(80.0), true), &movie_ctx());
        assert_eq!(tr.role, VideoRole::Trailer);
        let ep = classify("S01E02.mkv", 200_000_000, &probe(Some(600.0), true), &series_ctx());
        assert_eq!(ep.season_number, Some(1));
        assert_eq!(ep.episode_number, Some(2));
    }

    #[test]
    fn manual_role_wins_and_cannot_be_both() {
        let mut ctx = series_ctx();
        ctx.manual_role = Some(VideoRole::Trailer);
        let d = classify("01.mp4", 100, &probe(Some(90.0), true), &ctx);
        assert_eq!(d.role, VideoRole::Trailer);
        assert!(!d.role.is_episode_like());
    }

    #[test]
    fn series_folder_names() {
        assert!(is_series_folder_name("Season 01"));
        assert!(is_series_folder_name("فصل ۱"));
        assert!(is_series_folder_name("S02"));
        assert!(is_series_folder_name("S001"));
        assert!(is_series_folder_name("Season One"));
        assert!(is_series_folder_name("sEaSoN oNe"));
        assert!(is_series_folder_name("فصل ۰۱"));
        assert!(is_series_folder_name("فصل ٠٢"));
        assert_eq!(parse_season_folder_number("S001"), Some(1));
        assert_eq!(parse_season_folder_number("Season One"), Some(1));
        assert_eq!(parse_season_folder_number("فصل ۰۱"), Some(1));
        assert!(!is_series_folder_name("Zakhme Kari"));
        assert!(!is_series_folder_name("1080p"));
        assert!(!is_series_folder_name("WEB-DL"));
        assert!(!is_series_folder_name("BluRay"));
    }
}
