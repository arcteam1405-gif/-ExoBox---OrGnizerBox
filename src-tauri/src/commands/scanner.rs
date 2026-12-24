//! موتور اسکن فایل فیلم و پوشه سریال.
//!
//! قوانین (نسخه 1.2.0):
//! * هر فایل ویدئویی نخست از موتور مشترک `video_role` نقش می‌گیرد.
//! * تریلر، نمونه، نامشخص و نامعتبر هرگز وارد فهرست قسمت‌ها یا فیلم اصلی نمی‌شوند.
//! * هر زیرپوشه فصل = یک فصل؛ فصل‌ها عددی مرتب می‌شوند.
//! * وجود دو فایل ویدئویی به‌تنهایی سریال نمی‌سازد (فیلم + تریلر = فیلم).
//! * فایل‌های `.part` نادیده گرفته می‌شوند.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;
use tauri_plugin_dialog::DialogExt;

use crate::commands::enrichment;
use crate::commands::video_role::{
    classify, has_sample_marker, has_trailer_marker, is_series_folder_name, ProbeSummary,
    RoleContext, VideoRole,
};
use crate::fsutil::{guessed_format, is_video_file, natural_cmp, to_latin_digits};
use crate::models::{AnimationFormat, MediaType, SeasonInfo};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    pub relative_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    /// نقش تشخیص‌داده‌شده توسط موتور مشترک `video_role`
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub role_reasons: Vec<String>,
    #[serde(default)]
    pub needs_review: bool,
    /// Real audio-stream languages from FFprobe (empty when unavailable).
    #[serde(default)]
    pub audio_languages: Vec<String>,
    /// Real subtitle-stream languages from FFprobe (empty when unavailable).
    #[serde(default)]
    pub subtitle_languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    /// `movie_file` یا `series_folder`
    pub kind: String,
    pub suggested_media_type: MediaType,
    pub suggested_animation_format: Option<AnimationFormat>,
    pub title: String,
    pub year: Option<i64>,
    pub root_folder_name: String,
    pub source_path: String,
    pub primary_file_name: String,
    pub total_size_bytes: u64,
    pub format: String,
    pub files_count: usize,
    pub seasons: Vec<SeasonInfo>,
    pub seasons_count: Option<usize>,
    pub episodes_count: Option<usize>,
    pub files: Vec<ScannedFile>,
    /// فایل‌های تریلر معتبر (خارج از فهرست قسمت‌ها و فیلم اصلی)
    #[serde(default)]
    pub trailer_files: Vec<String>,
    /// نتیجه جستجوی فوری TMDb (پوستر data URL، تریلر، خلاصه...) هنگام شناسایی.
    pub enrichment: Option<crate::commands::enrichment::MediaEnrichment>,
}

fn noise_regex() -> &'static Regex {
    static NOISE: OnceLock<Regex> = OnceLock::new();
    NOISE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(2160p|1080p|720p|480p|4k|uhd|hdr10|hdr|bluray|blu-ray|bdrip|brrip|web-dl|webdl|webrip|hdrip|dvdrip|x264|x265|h264|h265|hevc|10bit|aac|dts|ac3|ddp5\.1|yify|rarbg|farsi|dubbed|subbed|softsub|hardsub|film2movie|zarfilm|digimoviez|imdb|tmdb)\b",
        )
        .unwrap_or_else(|_| Regex::new(r"$^").unwrap())
    })
}

fn year_regex() -> &'static Regex {
    static YEAR: OnceLock<Regex> = OnceLock::new();
    YEAR.get_or_init(|| Regex::new(r"\b(19[2-9]\d|20[0-3]\d|13\d{2}|14[0-4]\d)\b").unwrap())
}

fn extension_regex() -> &'static Regex {
    static EXT: OnceLock<Regex> = OnceLock::new();
    EXT.get_or_init(|| {
        Regex::new(r"(?i)\.(html?|mkv|mp4|avi|mov|m4v|ts|webm|wmv|flv|mpe?g|srt)$").unwrap()
    })
}

fn site_suffix_regex() -> &'static Regex {
    static SUFFIX: OnceLock<Regex> = OnceLock::new();
    SUFFIX.get_or_init(|| {
        Regex::new(
            r"(?i)\s*[-|–—]\s*(imdb|tmdb|the movie database|wikipedia|letterboxd|rotten tomatoes|دانلود فیلم|دانلود سریال|دانلود انیمیشن|زرد\s*فیلم|زر\s*فیلم).*$",
        )
        .unwrap()
    })
}

fn download_prefix_regex() -> &'static Regex {
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    PREFIX.get_or_init(|| {
        Regex::new(r"(?i)^دانلود\s+(رایگان\s+)?(فیلم|سریال|انیمیشن)\s+").unwrap()
    })
}

fn trailer_noise_regex() -> &'static Regex {
    static TRAILER: OnceLock<Regex> = OnceLock::new();
    TRAILER.get_or_init(|| {
        Regex::new(
            r"(?i)\s+(قسمت\s+\d+\s+تا\s+آخر|رایگان\s+و\s+کامل|با\s+لینک\s+مستقیم|دوبله\s+فارسی|زیرنویس\s+چسبیده).*$",
        )
        .unwrap()
    })
}

fn animation_regex() -> &'static Regex {
    static ANIMATION: OnceLock<Regex> = OnceLock::new();
    ANIMATION.get_or_init(|| {
        Regex::new(r"(?i)anime|animation|انیمیشن|انیمه|کارتون").unwrap()
    })
}

fn season_regex() -> &'static Regex {
    static SEASON: OnceLock<Regex> = OnceLock::new();
    SEASON.get_or_init(|| {
        Regex::new(r"(?i)(?:season|series|فصل|s)\s*[-_.]?\s*(\d{1,2})\b").unwrap()
    })
}

fn bare_number_regex() -> &'static Regex {
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    NUMBER.get_or_init(|| Regex::new(r"\b(\d{1,2})\b").unwrap())
}

fn episode_marker_regex() -> &'static Regex {
    static EP: OnceLock<Regex> = OnceLock::new();
    EP.get_or_init(|| {
        Regex::new(r"(?i)s\d{1,2}[ ._-]*e\d{1,4}|\d{1,2}x\d{1,3}|\be\d{1,3}\b|episode[ ._-]*\d|قسمت").unwrap()
    })
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// استخراج عنوان تمیز و سال از نام فایل یا پوشه.
pub fn clean_media_title(raw: &str) -> (String, Option<i64>) {
    let mut cleaned = to_latin_digits(raw);
    cleaned = extension_regex().replace(&cleaned, "").to_string();
    cleaned = cleaned.replace(['-', '_'], " ");
    cleaned = collapse_whitespace(&cleaned);

    cleaned = site_suffix_regex().replace(&cleaned, "").to_string();
    cleaned = download_prefix_regex().replace(&cleaned, "").to_string();
    cleaned = trailer_noise_regex().replace(&cleaned, "").to_string();

    let year = year_regex()
        .find(&cleaned)
        .and_then(|matched| matched.as_str().parse::<i64>().ok());

    if let Some(value) = year {
        cleaned = cleaned.replace(&value.to_string(), " ");
    }

    cleaned = noise_regex().replace_all(&cleaned, " ").to_string();
    cleaned = cleaned.replace(['[', ']', '(', ')'], " ");
    cleaned = cleaned.replace('.', " ");
    cleaned = collapse_whitespace(&cleaned);

    if cleaned.is_empty() {
        (collapse_whitespace(raw), year)
    } else {
        (cleaned, year)
    }
}

pub fn is_animation_name(value: &str) -> bool {
    animation_regex().is_match(value)
}

pub fn parse_season_number(folder_name: &str, fallback: u32) -> u32 {
    crate::commands::video_role::parse_season_folder_number(folder_name)
        .map(|number| number as u32)
        .unwrap_or(fallback)
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn root_name_of(path: &Path) -> String {
    file_name_of(path)
}

fn build_movie_result(path: &Path, size: u64) -> ScanResult {
    let file_name = file_name_of(path);
    let (title, year) = clean_media_title(&file_name);
    let is_animation = is_animation_name(&file_name);
    let format = guessed_format(&file_name);
    let source_path = path.to_string_lossy().to_string();

    ScanResult {
        kind: "movie_file".to_string(),
        suggested_media_type: if is_animation {
            MediaType::Animation
        } else {
            MediaType::Movie
        },
        suggested_animation_format: if is_animation {
            Some(AnimationFormat::Movie)
        } else {
            None
        },
        title,
        year,
        root_folder_name: root_name_of(path),
        source_path,
        primary_file_name: file_name.clone(),
        total_size_bytes: size,
        format,
        files_count: 1,
        seasons: Vec::new(),
        seasons_count: None,
        episodes_count: None,
        files: vec![ScannedFile {
            relative_path: file_name.clone(),
            file_name,
            size_bytes: size,
            role: VideoRole::MainMovie.as_str().to_string(),
            role_reasons: vec!["فایل انتخاب‌شده توسط کاربر".to_string()],
            needs_review: false,
            audio_languages: Vec::new(),
            subtitle_languages: Vec::new(),
        }],
        trailer_files: Vec::new(),
        enrichment: None,
    }
}

pub fn scan_movie_impl(path: &Path) -> Result<ScanResult, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("خواندن اطلاعات فایل ناموفق بود: {error}"))?;
    if !metadata.is_file() {
        return Err("مسیر انتخاب‌شده یک فایل نیست.".to_string());
    }
    Ok(build_movie_result(path, metadata.len()))
}

pub fn scan_folder_impl(root: &Path) -> Result<ScanResult, String> {
    scan_folder_core(root, &HashMap::new())
}

/// اسکن پوشه با Probe واقعی FFprobe و کش پایدار SQLite. Probeها هم‌زمان آغاز
/// می‌شوند و Semaphore داخلی هم‌زمانی را محدود می‌کند. فایل بدون تغییر در اسکن
/// بعدی دوباره Probe نمی‌شود.
pub async fn scan_folder_cached(
    root: &Path,
    pool: &sqlx::SqlitePool,
) -> Result<ScanResult, String> {
    let metadata = std::fs::metadata(root)
        .map_err(|error| format!("دسترسی به پوشه ناموفق بود: {error}"))?;
    if !metadata.is_dir() {
        return Err("مسیر انتخاب‌شده یک پوشه نیست.".to_string());
    }
    let mut jobs = tokio::task::JoinSet::new();
    for entry in jwalk::WalkDir::new(root).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let file_name = file_name_of(&path);
        if !is_video_file(&file_name) || file_name.to_lowercase().ends_with(".part") {
            continue;
        }
        let relative_path = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .to_path_buf()
            .to_string_lossy()
            .replace('\\', "/");
        let pool = pool.clone();
        jobs.spawn(async move {
            let result = crate::commands::probe_cache::probe_cached(&pool, &path).await;
            (relative_path, result)
        });
    }
    let mut probes: HashMap<String, ProbeSummary> = HashMap::new();
    while let Some(joined) = jobs.join_next().await {
        if let Ok((relative_path, Ok((info, _)))) = joined {
            if !info.failed {
                probes.insert(relative_path, info.summary());
            }
        }
    }
    scan_folder_core(root, &probes)
}

/// اسکن مسیر (فایل یا پوشه) با Probe و کش؛ برای فایل تکی هم Probe می‌شود.
pub async fn scan_path_cached(
    path: &Path,
    pool: &sqlx::SqlitePool,
) -> Result<ScanResult, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("مسیر انتخاب‌شده در دسترس نیست: {error}"))?;
    if metadata.is_dir() {
        scan_folder_cached(path, pool).await
    } else {
        let _ = crate::commands::probe_cache::probe_cached(pool, path).await;
        scan_movie_impl(path)
    }
}

fn scan_folder_core(
    root: &Path,
    probes: &HashMap<String, ProbeSummary>,
) -> Result<ScanResult, String> {
    let metadata = std::fs::metadata(root)
        .map_err(|error| format!("دسترسی به پوشه ناموفق بود: {error}"))?;
    if !metadata.is_dir() {
        return Err("مسیر انتخاب‌شده یک پوشه نیست.".to_string());
    }

    struct RawFile {
        relative_path: String,
        file_name: String,
        size: u64,
    }
    let mut raw_files: Vec<RawFile> = Vec::new();
    for entry in jwalk::WalkDir::new(root).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let file_name = file_name_of(&path);
        if !is_video_file(&file_name) || file_name.to_lowercase().ends_with(".part") {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .to_path_buf();
        let relative_path = relative.to_string_lossy().replace('\\', "/");
        let size = entry
            .metadata()
            .map(|meta| meta.len())
            .unwrap_or_else(|_| std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0));
        raw_files.push(RawFile {
            relative_path,
            file_name,
            size,
        });
    }

    if raw_files.is_empty() {
        return Err(
            "در این پوشه هیچ فایل ویدیویی معتبری (.mkv, .mp4, .avi, .mov...) یافت نشد.".to_string(),
        );
    }

    let root_name = root_name_of(root);
    let (title, year) = clean_media_title(&root_name);
    let is_animation = is_animation_name(&root_name);

    // زمینه سریال بودن پوشه ریشه: زیرپوشه فصل دارد یا چند قسمت با شماره/الگوی
    // قسمت در سطح ریشه دارد. دو فایل ویدئویی به‌تنهایی سریال نمی‌سازد.
    let has_season_subfolder = raw_files.iter().any(|file| {
        if !file.relative_path.contains('/') {
            return false;
        }
        file.relative_path
            .split('/')
            .next()
            .map(is_series_folder_name)
            .unwrap_or(false)
    });
    let root_content: Vec<&RawFile> = raw_files
        .iter()
        .filter(|file| !file.relative_path.contains('/'))
        .filter(|file| !has_trailer_marker(&file.file_name) && !has_sample_marker(&file.file_name))
        .collect();
    let root_numbered = root_content
        .iter()
        .filter(|file| {
            let normalized = to_latin_digits(&file.file_name).to_lowercase();
            let no_ext = normalized.rsplit_once('.').map(|(a, _)| a).unwrap_or(&normalized);
            !no_ext.is_empty() && no_ext.len() <= 3 && no_ext.chars().all(|c| c.is_ascii_digit())
        })
        .count();
    let root_has_episode_marker = root_content
        .iter()
        .any(|file| episode_marker_regex().is_match(&to_latin_digits(&file.file_name)));
    let root_series_context = has_season_subfolder
        || root_has_episode_marker
        || (root_numbered >= 2 && root_content.len() >= 2);

    let mut files: Vec<ScannedFile> = Vec::new();
    let mut trailer_files: Vec<String> = Vec::new();
    let mut main_files: Vec<ScannedFile> = Vec::new();
    let mut season_groups: Vec<(String, Vec<ScannedFile>)> = Vec::new();
    let mut root_episodes: Vec<ScannedFile> = Vec::new();

    for raw in raw_files.iter() {
        let parts: Vec<&str> = raw
            .relative_path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        let in_subfolder = parts.len() >= 2;
        let parents: Vec<&str> = parts
            .iter()
            .take(parts.len().saturating_sub(1))
            .copied()
            .collect();
        let in_extras_folder = parents
            .iter()
            .any(|folder| crate::commands::video_role::is_extras_folder_name(folder));
        let season_number = parents.iter().rev().find_map(|folder| {
            crate::commands::video_role::parse_season_folder_number(folder)
        });
        let has_explicit_season_folder = season_number.is_some();
        let series_context = if in_subfolder {
            has_explicit_season_folder || in_extras_folder || root_series_context
        } else {
            root_series_context
        };
        let probed = probes.get(&raw.relative_path).filter(|p| !p.failed);
        let probe = probed.cloned().unwrap_or(ProbeSummary {
            duration_secs: None,
            has_video_stream: true,
            has_audio_stream: false,
            ..Default::default()
        });
        let ctx = RoleContext {
            series_context,
            work_identity_known: true,
            allow_short_feature: is_animation,
            source_confirmed_trailer: false,
            manual_role: None,
            in_extras_folder,
            probe_available: probed.is_some(),
        };
        let decision = classify(&raw.file_name, raw.size, &probe, &ctx);
        let scanned = ScannedFile {
            relative_path: raw.relative_path.clone(),
            file_name: raw.file_name.clone(),
            size_bytes: raw.size,
            role: decision.role.as_str().to_string(),
            role_reasons: decision.reasons.clone(),
            needs_review: decision.needs_review,
            audio_languages: probe.audio_languages.clone(),
            subtitle_languages: probe.subtitle_languages.clone(),
        };
        files.push(scanned.clone());

        match decision.role {
            VideoRole::Trailer => {
                trailer_files.push(raw.relative_path.clone());
            }
            VideoRole::MainMovie => {
                main_files.push(scanned.clone());
            }
            VideoRole::Episode => {
                // Explicit filename season wins; otherwise explicit folder season.
                // Never invent Season 01 from alphabetical folder order.
                let effective_season = decision
                    .season_number
                    .map(|value| value as i64)
                    .or(season_number);
                if let Some(season) = effective_season {
                    let folder = parents
                        .iter()
                        .find(|folder| {
                            crate::commands::video_role::parse_season_folder_number(folder)
                                == Some(season)
                        })
                        .map(|folder| folder.to_string())
                        .unwrap_or_else(|| format!("Season {season:02}"));
                    match season_groups.iter_mut().find(|(name, _)| name == &folder) {
                        Some((_, bucket)) => bucket.push(scanned),
                        None => season_groups.push((folder, vec![scanned])),
                    }
                } else {
                    root_episodes.push(scanned);
                }
            }
            // Sample/Unknown/Invalid در `files` با دلیل می‌مانند اما هرگز به فهرست
            // قسمت‌ها یا فیلم اصلی تحویل داده نمی‌شوند.
            _ => {}
        }
    }

    let main_size_total: u64 = files
        .iter()
        .filter(|file| {
            file.role == VideoRole::MainMovie.as_str() || file.role == VideoRole::Episode.as_str()
        })
        .map(|file| file.size_bytes)
        .sum();
    let format_of_first = |list: &[ScannedFile]| {
        guessed_format(&list.first().map(|f| f.file_name.clone()).unwrap_or_default())
    };

    let episode_count_total: usize =
        root_episodes.len() + season_groups.iter().map(|(_, bucket)| bucket.len()).sum::<usize>();

    if episode_count_total == 0 {
        let primary = main_files.first();
        return Ok(ScanResult {
            kind: "movie_file".to_string(),
            suggested_media_type: if is_animation {
                MediaType::Animation
            } else {
                MediaType::Movie
            },
            suggested_animation_format: if is_animation {
                Some(AnimationFormat::Movie)
            } else {
                None
            },
            title,
            year,
            root_folder_name: root_name,
            source_path: match primary {
                Some(file) => root
                    .join(file.relative_path.replace('/', std::path::MAIN_SEPARATOR_STR))
                    .to_string_lossy()
                    .to_string(),
                None => root.to_string_lossy().to_string(),
            },
            primary_file_name: primary.map(|file| file.file_name.clone()).unwrap_or_default(),
            total_size_bytes: main_size_total,
            format: format_of_first(&main_files),
            files_count: main_files.len(),
            seasons: Vec::new(),
            seasons_count: None,
            episodes_count: None,
            files,
            trailer_files,
            enrichment: None,
        });
    }

    if !root_episodes.is_empty() {
        root_episodes.sort_by(|a, b| natural_cmp(&a.file_name, &b.file_name));
        if season_groups.is_empty() {
            let episode_files: Vec<String> = root_episodes
                .iter()
                .map(|f| f.file_name.clone())
                .collect();
            let season = SeasonInfo {
                season_number: 1,
                episode_count: episode_files.len() as u32,
                folder_name: Some(root_name.clone()),
                episode_files: Some(episode_files.clone()),
                ..Default::default()
            };
            return Ok(ScanResult {
                kind: "series_folder".to_string(),
                suggested_media_type: if is_animation {
                    MediaType::Animation
                } else {
                    MediaType::Series
                },
                suggested_animation_format: if is_animation {
                    Some(AnimationFormat::Series)
                } else {
                    None
                },
                title,
                year,
                root_folder_name: root_name,
                source_path: root.to_string_lossy().to_string(),
                primary_file_name: format!("{} فایل قسمت", episode_files.len()),
                total_size_bytes: main_size_total,
                format: format_of_first(&root_episodes),
                files_count: episode_files.len(),
                seasons: vec![season],
                seasons_count: Some(1),
                episodes_count: Some(episode_files.len()),
                files,
                trailer_files,
                enrichment: None,
            });
        }
        season_groups.push((String::new(), root_episodes));
    }

    season_groups.sort_by(|a, b| natural_cmp(&a.0, &b.0));

    let mut by_number: std::collections::BTreeMap<u32, SeasonInfo> =
        std::collections::BTreeMap::new();

    for (index, (folder_name, mut bucket)) in season_groups.into_iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        bucket.sort_by(|a, b| natural_cmp(&a.file_name, &b.file_name));
        let number = if folder_name.is_empty() {
            1
        } else {
            crate::commands::video_role::parse_season_folder_number(&folder_name)
                .map(|value| value as u32)
                .unwrap_or_else(|| parse_season_number(&folder_name, index as u32 + 1))
        };
        let episode_files: Vec<String> = bucket.iter().map(|f| f.file_name.clone()).collect();

        let entry = by_number.entry(number).or_insert_with(|| SeasonInfo {
            season_number: number,
            episode_count: 0,
            folder_name: if folder_name.is_empty() {
                None
            } else {
                Some(folder_name.clone())
            },
            episode_files: Some(Vec::new()),
            ..Default::default()
        });
        entry.episode_count += episode_files.len() as u32;
        if let Some(existing) = entry.episode_files.as_mut() {
            existing.extend(episode_files);
        }
        if entry.folder_name.is_none() && !folder_name.is_empty() {
            entry.folder_name = Some(folder_name);
        }
    }

    let seasons: Vec<SeasonInfo> = by_number.into_values().collect();
    let episodes_total: usize = seasons.iter().map(|season| season.episode_count as usize).sum();

    Ok(ScanResult {
        kind: "series_folder".to_string(),
        suggested_media_type: if is_animation {
            MediaType::Animation
        } else {
            MediaType::Series
        },
        suggested_animation_format: if is_animation {
            Some(AnimationFormat::Series)
        } else {
            None
        },
        title,
        year,
        root_folder_name: root_name,
        source_path: root.to_string_lossy().to_string(),
        primary_file_name: format!(
            "{} فایل قسمت در {} پوشه فصل",
            episodes_total,
            seasons.len()
        ),
        total_size_bytes: main_size_total,
        format: guessed_format(
            &files
                .iter()
                .find(|f| f.role == VideoRole::Episode.as_str())
                .map(|f| f.file_name.clone())
                .unwrap_or_default(),
        ),
        files_count: episodes_total,
        seasons_count: Some(seasons.len()),
        episodes_count: if episodes_total > 0 {
            Some(episodes_total)
        } else {
            None
        },
        seasons,
        files,
        trailer_files,
        enrichment: None,
    })
}

pub fn scan_path_impl(path: &Path) -> Result<ScanResult, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("مسیر انتخاب‌شده در دسترس نیست: {error}"))?;
    if metadata.is_dir() {
        scan_folder_impl(path)
    } else {
        scan_movie_impl(path)
    }
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

/// پوشه اثر برای بررسی دارایی‌های محلی (سریال: خود پوشه، فیلم: پوشه پدر).
fn media_folder_of(scan: &ScanResult) -> PathBuf {
    let path = Path::new(&scan.source_path);
    if scan.kind == "series_folder" {
        path.to_path_buf()
    } else {
        path.parent()
            .map(|parent| parent.to_path_buf())
            .unwrap_or_else(|| path.to_path_buf())
    }
}

/// پس از اسکن، اول دارایی‌های محلی بررسی می‌شوند و فقط اگر چیزی نبود TMDb
/// جستجو می‌شود؛ تا پوستر و متادیتای موجود دوباره دانلود نشود.
async fn enriched(state: &AppState, scan: ScanResult) -> ScanResult {
    let folder = media_folder_of(&scan);
    if let Some(local) = enrichment::from_local_folder(&folder) {
        let mut scan = scan;
        if !local.matched_title.trim().is_empty() {
            scan.title = local.matched_title.clone();
        }
        if local.year.is_some() {
            scan.year = local.year;
        }
        scan.enrichment = Some(local);
        return scan;
    }

    let is_series = scan.suggested_media_type == MediaType::Series
        || scan.suggested_animation_format == Some(AnimationFormat::Series);
    let kind = if is_series { "series" } else { "movie" };
    let enrichment = enrichment::enrich_for(state, &scan.title, scan.year, kind).await;
    let mut scan = scan;
    scan.enrichment = Some(enrichment);
    scan
}

#[tauri::command]
pub async fn scan_movie_file(
    state: tauri::State<'_, AppState>,
    file_path: String,
) -> Result<ScanResult, String> {
    let scan = tauri::async_runtime::spawn_blocking(move || scan_movie_impl(Path::new(&file_path)))
        .await
        .map_err(|error| format!("اسکن فایل ناموفق بود: {error}"))??;
    Ok(enriched(state.inner(), scan).await)
}

#[tauri::command]
pub async fn scan_series_folder(
    state: tauri::State<'_, AppState>,
    folder_path: String,
) -> Result<ScanResult, String> {
    let scan = tauri::async_runtime::spawn_blocking(move || scan_folder_impl(Path::new(&folder_path)))
        .await
        .map_err(|error| format!("اسکن پوشه ناموفق بود: {error}"))??;
    Ok(enriched(state.inner(), scan).await)
}

#[tauri::command]
pub async fn scan_media_path(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<ScanResult, String> {
    let scan = tauri::async_runtime::spawn_blocking(move || scan_path_impl(Path::new(&path)))
        .await
        .map_err(|error| format!("اسکن مسیر ناموفق بود: {error}"))??;
    Ok(enriched(state.inner(), scan).await)
}

/// باز کردن دیالوگ سیستم برای انتخاب پوشه سریال و اسکن فوری آن.
#[tauri::command]
pub async fn pick_media_folder(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<ScanResult>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب پوشه سریال یا پوشه فیلم")
        .blocking_pick_folder();

    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path: PathBuf = file_path
        .into_path()
        .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}"))?;

    let result = tauri::async_runtime::spawn_blocking(move || scan_path_impl(&path))
        .await
        .map_err(|error| format!("اسکن مسیر ناموفق بود: {error}"))??;
    Ok(Some(enriched(state.inner(), result).await))
}

/// انتخاب یک فایل ویدیو با دیالوگ بومی ویندوز (بدون input file مرورگر).
#[tauri::command]
pub async fn pick_media_file(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Option<ScanResult>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب فایل فیلم")
        .add_filter(
            "فایل ویدیویی",
            &["mkv", "mp4", "avi", "mov", "m4v", "ts", "webm", "wmv", "flv"],
        )
        .blocking_pick_file();

    let Some(file_path) = picked else {
        return Ok(None);
    };
    let path: PathBuf = file_path
        .into_path()
        .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}"))?;

    let result = tauri::async_runtime::spawn_blocking(move || scan_movie_impl(&path))
        .await
        .map_err(|error| format!("اسکن فایل ناموفق بود: {error}"))??;
    Ok(Some(enriched(state.inner(), result).await))
}

/// انتخاب یک پوشه خالی/موجود برای ریشه هارد.
#[tauri::command]
pub async fn pick_directory(app: tauri::AppHandle, title: Option<String>) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .set_title(title.unwrap_or_else(|| "انتخاب پوشه".to_string()))
        .blocking_pick_folder();

    match picked {
        None => Ok(None),
        Some(file_path) => file_path
            .into_path()
            .map(|path| Some(path.to_string_lossy().to_string()))
            .map_err(|error| format!("مسیر انتخاب‌شده معتبر نیست: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_release_tags_from_file_names() {
        let (title, year) =
            clean_media_title("Dune.Part.Two.2024.1080p.WEB-DL.x265.Farsi.mkv");
        assert_eq!(year, Some(2024));
        assert!(title.starts_with("Dune Part Two"));
        assert!(!title.contains("1080p"));
    }

    #[test]
    fn parses_persian_season_folder() {
        assert_eq!(parse_season_number("فصل ۳", 9), 3);
        assert_eq!(parse_season_number("Season 02", 9), 2);
        assert_eq!(parse_season_number("S05", 9), 5);
        assert_eq!(parse_season_number("something", 4), 4);
    }

    #[test]
    fn compares_natural_order() {
        assert_eq!(natural_cmp("Ep2", "Ep10"), std::cmp::Ordering::Less);
    }

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-scan-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path, size: usize) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, vec![0u8; size]).unwrap();
    }

    #[test]
    fn series_without_trailer_has_twelve_episodes_and_empty_trailer() {
        let root = temp_root("zakhme");
        for i in 1..=12 {
            touch(&root.join("Season 01").join(format!("{:02}.mp4", i)), 2048);
        }
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "series_folder");
        assert_eq!(scan.episodes_count, Some(12));
        assert_eq!(scan.seasons.len(), 1);
        assert_eq!(scan.seasons[0].episode_files.as_ref().unwrap().len(), 12);
        assert!(scan.trailer_files.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn series_with_trailer_keeps_trailer_out_of_episodes() {
        let root = temp_root("zakhme_tr");
        for i in 1..=12 {
            touch(&root.join("Season 01").join(format!("{:02}.mp4", i)), 2048);
        }
        touch(&root.join("trailer.mp4"), 1024);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.episodes_count, Some(12));
        assert_eq!(scan.seasons[0].episode_files.as_ref().unwrap().len(), 12);
        assert_eq!(scan.trailer_files, vec!["trailer.mp4".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn movie_with_trailer_is_movie_not_series() {
        let root = temp_root("movie_tr");
        touch(&root.join("movie.mkv"), 4096);
        touch(&root.join("trailer.mp4"), 1024);
        touch(&root.join("poster.jpg"), 16);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "movie_file");
        assert_eq!(scan.seasons_count, None);
        assert_eq!(scan.primary_file_name, "movie.mkv");
        assert_eq!(scan.trailer_files, vec!["trailer.mp4".to_string()]);
        assert_eq!(scan.total_size_bytes, 4096);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unnamed_short_file_is_not_auto_primary() {
        let root = temp_root("unnamed");
        touch(&root.join("clip.mp4"), 1024);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "movie_file");
        assert_eq!(scan.primary_file_name, "");
        assert!(scan.files[0].needs_review);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn season_folders_keep_same_episode_numbers_separate() {
        let root = temp_root("two_seasons");
        touch(&root.join("Season 01").join("01.mp4"), 2048);
        touch(&root.join("Season 01").join("02.mp4"), 2048);
        touch(&root.join("Season 02").join("01.mp4"), 2048);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "series_folder");
        assert_eq!(scan.seasons.len(), 2);
        assert_eq!(scan.seasons[0].season_number, 1);
        assert_eq!(scan.seasons[1].season_number, 2);
        assert_eq!(scan.seasons[0].episode_count, 2);
        assert_eq!(scan.seasons[1].episode_count, 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extras_folder_is_not_a_season() {
        let root = temp_root("extras_season");
        touch(&root.join("Season 01").join("01.mp4"), 2048);
        touch(&root.join("Extras").join("Behind the Scenes.mp4"), 2048);
        touch(&root.join("Extras").join("02.mp4"), 2048);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "series_folder");
        assert_eq!(scan.seasons.len(), 1);
        assert_eq!(scan.seasons[0].season_number, 1);
        assert_eq!(scan.seasons[0].episode_count, 1);
        assert!(scan.files.iter().any(|file| file.file_name == "Behind the Scenes.mp4" && file.role == "sample_extra"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn episode_and_trailer_name_conflict_goes_to_review() {
        let root = temp_root("conflict");
        touch(&root.join("Season 01").join("S01E01.Trailer.mp4"), 2048);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.episodes_count, None);
        assert!(scan.files.iter().any(|f| f.needs_review));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn short_s1_s2_folders_with_numeric_episodes_are_series() {
        let root = temp_root("short_seasons");
        touch(&root.join("s1").join("01.mkv"), 2048);
        touch(&root.join("s1").join("02.mkv"), 2048);
        touch(&root.join("s2").join("01.mkv"), 2048);
        touch(&root.join("s2").join("14.mp4"), 2048);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "series_folder");
        assert_eq!(scan.seasons.len(), 2);
        assert_eq!(scan.seasons[0].season_number, 1);
        assert_eq!(scan.seasons[1].season_number, 2);
        assert_eq!(scan.seasons[0].episode_count, 2);
        assert_eq!(scan.seasons[1].episode_count, 2);
        assert_eq!(scan.episodes_count, Some(4));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mixed_archive_root_keeps_nested_series_episodes_and_root_movie() {
        let root = temp_root("mixed_archive");
        touch(&root.join("Game of Thrones").join("s1").join("01.mkv"), 2048);
        touch(&root.join("Game of Thrones").join("s2").join("01.mkv"), 2048);
        touch(&root.join("Some.Movie.2020.1080p.mkv"), 4096);
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "series_folder");
        assert_eq!(scan.seasons.len(), 2);
        assert_eq!(scan.seasons[0].season_number, 1);
        assert_eq!(scan.seasons[1].season_number, 2);
        assert!(scan.files.iter().any(|file| {
            file.relative_path.ends_with("s1/01.mkv") && file.role == "episode"
        }));
        assert!(scan.files.iter().any(|file| {
            file.relative_path == "Some.Movie.2020.1080p.mkv" && file.role == "main_movie"
        }));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sidecars_and_trailer_are_not_episode_records() {
        let root = temp_root("sidecar_series");
        touch(&root.join("s1").join("01.mkv"), 2048);
        touch(&root.join("trailer.mp4"), 1024);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("metadata.json"), b"{\"title\":\"Game of Thrones\"}").unwrap();
        std::fs::write(root.join("tvshow.nfo"), b"<tvshow><title>Game of Thrones</title></tvshow>").unwrap();
        std::fs::write(root.join("poster.jpg"), b"img").unwrap();
        std::fs::write(root.join("poster.webp"), b"img").unwrap();
        std::fs::write(root.join("MM_PLAY_TIME.ini"), b"time=0").unwrap();
        let scan = scan_folder_impl(&root).unwrap();
        assert_eq!(scan.kind, "series_folder");
        assert_eq!(scan.seasons.len(), 1);
        assert_eq!(scan.seasons[0].season_number, 1);
        assert_eq!(scan.seasons[0].episode_count, 1);
        assert_eq!(scan.trailer_files, vec!["trailer.mp4".to_string()]);
        assert!(!scan.files.iter().any(|file| file.file_name == "trailer.mp4" && file.role == "episode"));
        assert!(!scan.files.iter().any(|file| file.file_name == "poster.jpg"));
        assert!(!scan.files.iter().any(|file| file.file_name == "metadata.json"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
