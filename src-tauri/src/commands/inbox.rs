//! پوشه‌های «دانلود خام / Inbox»: اسکن بومی، تشخیص فصل و قسمت،
//! نام‌گذاری استاندارد (`s1`, `s2`, `01.mp4`, ...) و انتقال با تأیید کاربر.
//!
//! قواعد:
//! * در پوشه سریال، هر زیرپوشه‌ای که ویدیو دارد = یک فصل؛ اگر زیرپوشه فصل نبود،
//!   فایل‌های سطح اول = فصل ۱.
//! * پوشه فصل در مقصد همیشه `s{number}` نام می‌گیرد.
//! * قسمت‌ها به ترتیب شماره قسمت (یا نام طبیعی فایل) مرتب و به `01.ext`, `02.ext` ...
//!   تغییر نام می‌یابند؛ هیچ فایل مقصدی بازنویسی نمی‌شود.
//! * مبدأ فقط پس از کپی و راستی‌آزمایی اندازه حذف می‌شود.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader, BufWriter};

use crate::commands::drives::{
    build_plan_for_drive, compute_plan_for, list_drives_inner, now_millis,
};
use crate::commands::scanner::{clean_media_title, is_animation_name, parse_season_number};
use crate::fsutil::{
    human_bytes, is_video_file, natural_cmp, sanitize_path_part, same_volume,
    strip_trailing_separators,
};
use crate::models::{AnimationFormat, MediaFileMeta, MediaItem, MediaType, RoutingPlan, StorageDrive};
use crate::state::{db_error, AppState};

const PART_SUFFIX: &str = ".part";
const COPY_BUFFER: usize = 4 * 1024 * 1024;
const READ_CHUNK: usize = 1024 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxFolder {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxEpisode {
    pub source_path: String,
    pub source_name: String,
    pub size_bytes: u64,
    pub episode_number: u32,
    pub target_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxSeason {
    pub season_number: u32,
    pub folder_name: String,
    pub episodes: Vec<InboxEpisode>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxCandidate {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub media_type: MediaType,
    pub animation_format: Option<AnimationFormat>,
    pub source_path: String,
    pub total_size_bytes: u64,
    pub files_count: usize,
    pub seasons: Vec<InboxSeason>,
    pub proposed_drive_id: Option<String>,
    pub proposed_drive_name: Option<String>,
    pub proposed_relative_path: String,
    pub proposed_full_path: String,
    pub proposed_reason: String,
    /// نتیجه جستجوی فوری TMDb هنگام شناسایی (پوستر data URL آماده نمایش).
    pub poster_url: Option<String>,
    pub poster_cache_path: Option<String>,
    pub trailer_url: Option<String>,
    pub overview: Option<String>,
    pub rating: Option<f64>,
    pub tmdb_id: Option<i64>,
    pub enrichment_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxScanError {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxScanReport {
    pub folders: Vec<InboxFolder>,
    pub candidates: Vec<InboxCandidate>,
    pub errors: Vec<InboxScanError>,
    pub scanned_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InboxTransferRequest {
    pub id: String,
    pub source_path: String,
    pub drive_id: Option<String>,
    pub delete_source: bool,
}

impl Default for InboxTransferRequest {
    fn default() -> Self {
        Self {
            id: String::new(),
            source_path: String::new(),
            drive_id: None,
            delete_source: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxSeasonPath {
    pub season_number: u32,
    pub folder_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxTransferResult {
    pub item_id: String,
    pub ok: bool,
    pub title: String,
    pub destination_path: String,
    pub moved_files: usize,
    pub poster_path: Option<String>,
    pub trailer_path: Option<String>,
    pub metadata_path: Option<String>,
    pub warnings: Vec<String>,
    pub season_paths: Vec<InboxSeasonPath>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InboxProgress {
    item_id: String,
    title: String,
    file_name: String,
    copied_bytes: u64,
    total_bytes: u64,
    percent: f64,
    phase: String,
    files_done: usize,
    files_total: usize,
    message: String,
}

struct Progress {
    app: tauri::AppHandle,
    item_id: String,
    title: String,
    total_bytes: u64,
    copied_bytes: u64,
    files_total: usize,
    files_done: usize,
    last_emit: Instant,
}

impl Progress {
    fn new(
        app: tauri::AppHandle,
        item_id: String,
        title: String,
        total_bytes: u64,
        files_total: usize,
    ) -> Self {
        Self {
            app,
            item_id,
            title,
            total_bytes,
            copied_bytes: 0,
            files_total,
            files_done: 0,
            last_emit: Instant::now() - PROGRESS_INTERVAL,
        }
    }

    fn emit(&mut self, phase: &str, file_name: &str, message: &str) {
        self.last_emit = Instant::now();
        let percent = if self.total_bytes == 0 {
            0.0
        } else {
            (self.copied_bytes as f64 / self.total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        };
        let _ = self.app.emit(
            "inbox-progress",
            InboxProgress {
                item_id: self.item_id.clone(),
                title: self.title.clone(),
                file_name: file_name.to_string(),
                copied_bytes: self.copied_bytes,
                total_bytes: self.total_bytes,
                percent: (percent * 10.0).round() / 10.0,
                phase: phase.to_string(),
                files_done: self.files_done,
                files_total: self.files_total,
                message: message.to_string(),
            },
        );
    }

    fn emit_throttled(&mut self, phase: &str, file_name: &str, message: &str) {
        if self.last_emit.elapsed() >= PROGRESS_INTERVAL {
            self.emit(phase, file_name, message);
        }
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn episode_regex() -> &'static Regex {
    static EPISODE: OnceLock<Regex> = OnceLock::new();
    EPISODE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:s\d{1,2}[ ._-]*)?e(?:p(?:isode)?)?[ ._-]*(\d{1,4})\b|(?:episode|ep|قسمت|پارت|part)[ ._-]*(\d{1,4})\b",
        )
        .unwrap_or_else(|_| Regex::new(r"$^").unwrap())
    })
}

fn number_regex() -> &'static Regex {
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    NUMBER.get_or_init(|| Regex::new(r"\d{1,4}").unwrap())
}

/// شماره قسمت را از نام فایل استخراج می‌کند (S02E05، Episode 12، قسمت ۳، 03.mkv ...).
fn episode_number_from_name(name: &str) -> Option<u32> {
    let latin = crate::fsutil::to_latin_digits(name);
    if let Some(captures) = episode_regex().captures(&latin) {
        for index in 1..=2 {
            if let Some(value) = captures
                .get(index)
                .and_then(|matched| matched.as_str().parse::<u32>().ok())
            {
                return Some(value);
            }
        }
    }
    // اگر الگوی قسمت پیدا نشد، عدد موجود در نام (مثل «05.mkv») را می‌گیریم.
    number_regex()
        .find_iter(&latin)
        .filter_map(|matched| matched.as_str().parse::<u32>().ok())
        .last()
}

fn target_file_name(index: usize, total: usize, source_name: &str) -> String {
    let width = total.to_string().len().max(2);
    let extension = source_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_else(|| "mp4".to_string());
    format!("{index:0width$}.{extension}")
}

fn collect_videos(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut videos: Vec<(PathBuf, u64)> = Vec::new();
    for entry in jwalk::WalkDir::new(dir).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = file_name_of(&path);
        if !is_video_file(&name) || name.to_lowercase().ends_with(PART_SUFFIX) {
            continue;
        }
        let size = entry
            .metadata()
            .map(|meta| meta.len())
            .unwrap_or_else(|_| std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0));
        videos.push((path, size));
    }
    videos
}

fn direct_videos(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut videos: Vec<(PathBuf, u64)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return videos;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = file_name_of(&path);
        if !is_video_file(&name) || name.to_lowercase().ends_with(PART_SUFFIX) {
            continue;
        }
        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        videos.push((path, size));
    }
    videos
}

fn direct_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return dirs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        }
    }
    dirs.sort_by(|a, b| natural_cmp(&file_name_of(a), &file_name_of(b)));
    dirs
}

/// ساخت یک فصل استاندارد از فایل‌های یک پوشه، با مرتب‌سازی و شماره‌گذاری قسمت‌ها.
fn build_season(season_number: u32, files: Vec<(PathBuf, u64)>) -> Option<InboxSeason> {
    if files.is_empty() {
        return None;
    }
    let mut ordered: Vec<(PathBuf, u64, Option<u32>)> = files
        .into_iter()
        .map(|(path, size)| {
            let number = episode_number_from_name(&file_name_of(&path));
            (path, size, number)
        })
        .collect();

    ordered.sort_by(|a, b| {
        let left = a.2.unwrap_or(u32::MAX);
        let right = b.2.unwrap_or(u32::MAX);
        left.cmp(&right)
            .then_with(|| natural_cmp(&file_name_of(&a.0), &file_name_of(&b.0)))
    });

    let total = ordered.len();
    let episodes: Vec<InboxEpisode> = ordered
        .into_iter()
        .enumerate()
        .map(|(index, (path, size, parsed))| {
            let source_name = file_name_of(&path);
            InboxEpisode {
                target_name: target_file_name(index + 1, total, &source_name),
                source_path: path.to_string_lossy().to_string(),
                source_name,
                size_bytes: size,
                episode_number: parsed.unwrap_or(index as u32 + 1),
            }
        })
        .collect();

    Some(InboxSeason {
        season_number,
        folder_name: format!("s{season_number}"),
        episodes,
    })
}

fn media_kind_of(name: &str) -> (MediaType, Option<AnimationFormat>) {
    if is_animation_name(name) {
        (MediaType::Animation, Some(AnimationFormat::Movie))
    } else {
        (MediaType::Movie, None)
    }
}

fn scan_movie_candidate(path: &Path, size: u64, title_source: &str) -> InboxCandidate {
    let (title, year) = clean_media_title(title_source);
    let (media_type, animation_format) = media_kind_of(title_source);
    let source_path = path.to_string_lossy().to_string();
    InboxCandidate {
        id: source_path.clone(),
        kind: "movie_file".to_string(),
        title,
        year,
        media_type,
        animation_format,
        source_path,
        total_size_bytes: size,
        files_count: 1,
        seasons: Vec::new(),
        proposed_drive_id: None,
        proposed_drive_name: None,
        proposed_relative_path: String::new(),
        proposed_full_path: String::new(),
        proposed_reason: "هیچ هاردی تعریف نشده است".to_string(),
        poster_url: None,
        poster_cache_path: None,
        trailer_url: None,
        overview: None,
        rating: None,
        tmdb_id: None,
        enrichment_error: None,
    }
}

/// اسکن یک مسیر به‌صورت کاندید انتقال.
pub fn scan_candidate(path: &Path, drives: &[StorageDrive]) -> Result<InboxCandidate, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("دسترسی به مسیر ناموفق بود: {error}"))?;

    let mut candidate = if metadata.is_file() {
        let name = file_name_of(path);
        if !is_video_file(&name) {
            return Err("این فایل یک ویدیوی پشتیبانی‌شده نیست.".to_string());
        }
        let mut candidate = scan_movie_candidate(path, metadata.len(), &name);
        // عنوان فیلم از نام فایل، ولی مسیر مبدأ همان فایل است.
        candidate.kind = "movie_file".to_string();
        candidate
    } else if metadata.is_dir() {
        scan_folder_candidate(path)?
    } else {
        return Err("مسیر انتخاب‌شده نه فایل است و نه پوشه.".to_string());
    };

    apply_proposed_plan(&mut candidate, drives);
    Ok(candidate)
}

fn scan_folder_candidate(root: &Path) -> Result<InboxCandidate, String> {
    let root_name = file_name_of(root);
    let root_files = direct_videos(root);
    let subdirs: Vec<(PathBuf, Vec<(PathBuf, u64)>)> = direct_subdirs(root)
        .into_iter()
        .map(|dir| {
            let videos = collect_videos(&dir);
            (dir, videos)
        })
        .filter(|(_, videos)| !videos.is_empty())
        .collect();

    if root_files.is_empty() && subdirs.is_empty() {
        return Err(
            "در این پوشه هیچ فایل ویدیویی معتبری (.mkv, .mp4, .avi, .mov...) یافت نشد."
                .to_string(),
        );
    }

    // یک فایل تکی و بدون پوشه فصل = فیلم
    if subdirs.is_empty() && root_files.len() == 1 {
        let (file_path, size) = &root_files[0];
        let mut candidate = scan_movie_candidate(file_path, *size, &root_name);
        candidate.source_path = file_path.to_string_lossy().to_string();
        candidate.id = candidate.source_path.clone();
        candidate.kind = "movie_file".to_string();
        return Ok(candidate);
    }

    let (media_type, animation_format) = if is_animation_name(&root_name) {
        (MediaType::Animation, Some(AnimationFormat::Series))
    } else {
        (MediaType::Series, None)
    };

    let mut seasons: Vec<InboxSeason> = Vec::new();
    let mut total_size = 0u64;
    let mut files_count = 0usize;

    if !root_files.is_empty() {
        let size: u64 = root_files.iter().map(|(_, size)| *size).sum();
        if let Some(season) = build_season(1, root_files) {
            total_size += size;
            files_count += season.episodes.len();
            seasons.push(season);
        }
    }

    for (index, (dir, videos)) in subdirs.iter().enumerate() {
        let dir_name = file_name_of(dir);
        let number = parse_season_number(&dir_name, index as u32 + 1);
        let size: u64 = videos.iter().map(|(_, size)| *size).sum();
        if let Some(season) = build_season(number, videos.clone()) {
            total_size += size;
            files_count += season.episodes.len();
            seasons.push(season);
        }
    }

    // ادغام فصل‌های هم‌شماره (مثلاً دو پوشه با نام Season 1)
    let mut merged: BTreeMap<u32, InboxSeason> = BTreeMap::new();
    for season in seasons.into_iter() {
        match merged.get_mut(&season.season_number) {
            Some(existing) => {
                existing.episodes.extend(season.episodes);
            }
            None => {
                merged.insert(season.season_number, season);
            }
        }
    }

    let mut seasons: Vec<InboxSeason> = merged.into_values().collect();
    // شماره‌گذاری دوباره فایل‌ها بعد از ادغام تا ترتیب پیوسته بماند.
    for season in seasons.iter_mut() {
        let total = season.episodes.len();
        for (index, episode) in season.episodes.iter_mut().enumerate() {
            episode.target_name = target_file_name(index + 1, total, &episode.source_name);
        }
    }

    let (title, year) = clean_media_title(&root_name);
    Ok(InboxCandidate {
        id: root.to_string_lossy().to_string(),
        kind: "series_folder".to_string(),
        title,
        year,
        media_type,
        animation_format,
        source_path: root.to_string_lossy().to_string(),
        total_size_bytes: total_size,
        files_count,
        seasons,
        proposed_drive_id: None,
        proposed_drive_name: None,
        proposed_relative_path: String::new(),
        proposed_full_path: String::new(),
        proposed_reason: String::new(),
        poster_url: None,
        poster_cache_path: None,
        trailer_url: None,
        overview: None,
        rating: None,
        tmdb_id: None,
        enrichment_error: None,
    })
}

fn candidate_to_item(candidate: &InboxCandidate) -> MediaItem {
    MediaItem {
        id: candidate.id.clone(),
        media_type: candidate.media_type,
        animation_format: candidate.animation_format,
        title: candidate.title.clone(),
        year: candidate.year,
        poster_url: candidate.poster_url.clone().unwrap_or_default(),
        trailer_url: candidate.trailer_url.clone().unwrap_or_default(),
        overview: candidate.overview.clone().unwrap_or_default(),
        rating: candidate.rating.unwrap_or(0.0),
        tmdb_id: candidate.tmdb_id,
        media_files: Some(MediaFileMeta {
            total_size_bytes: Some(candidate.total_size_bytes),
            ..Default::default()
        }),
        seasons: candidate
            .seasons
            .iter()
            .map(|season| crate::models::SeasonInfo {
                season_number: season.season_number,
                episode_count: season.episodes.len() as u32,
                folder_name: Some(season.folder_name.clone()),
                episode_files: Some(
                    season
                        .episodes
                        .iter()
                        .map(|episode| episode.target_name.clone())
                        .collect(),
                ),
                folder_path: None,
            })
            .collect(),
        ..Default::default()
    }
}

fn apply_proposed_plan(candidate: &mut InboxCandidate, drives: &[StorageDrive]) {
    let item = candidate_to_item(candidate);
    let plan = compute_plan_for(&item, drives);
    if let Some(drive) = plan.drive.clone() {
        candidate.proposed_drive_id = Some(drive.id);
        candidate.proposed_drive_name = Some(drive.name);
        candidate.proposed_relative_path = plan.relative_folder_path.clone();
        candidate.proposed_full_path = plan.full_display_path.clone();
    }
    candidate.proposed_reason = plan.reason;
}

fn folder_structs(pool_paths: Vec<String>) -> Vec<InboxFolder> {
    pool_paths
        .into_iter()
        .map(|path| InboxFolder {
            name: Path::new(&path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.clone()),
            path,
        })
        .collect()
}

async fn ensure_table(pool: &sqlx::SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS inbox_folders (
            path TEXT PRIMARY KEY,
            added_at INTEGER NOT NULL
        )",
    )
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

pub async fn list_inbox_folders_inner(
    pool: &sqlx::SqlitePool,
) -> Result<Vec<InboxFolder>, String> {
    ensure_table(pool).await?;
    let rows = sqlx::query_as::<_, (String,)>("SELECT path FROM inbox_folders ORDER BY added_at ASC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(folder_structs(rows.into_iter().map(|(path,)| path).collect()))
}

#[tauri::command]
pub async fn list_inbox_folders(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<InboxFolder>, String> {
    list_inbox_folders_inner(&state.pool).await
}

#[tauri::command]
pub async fn set_inbox_folders(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<InboxFolder>, String> {
    ensure_table(&state.pool).await?;

    let mut cleaned: Vec<String> = Vec::new();
    for raw in paths {
        let trimmed = strip_trailing_separators(&raw);
        if trimmed.is_empty() {
            continue;
        }
        if !cleaned.iter().any(|existing| {
            existing.eq_ignore_ascii_case(&trimmed)
        }) {
            cleaned.push(trimmed);
        }
    }

    let mut transaction = state.pool.begin().await.map_err(db_error)?;
    sqlx::query("DELETE FROM inbox_folders")
        .execute(&mut *transaction)
        .await
        .map_err(db_error)?;
    let now = now_millis();
    for path in cleaned.iter() {
        sqlx::query("INSERT OR REPLACE INTO inbox_folders (path, added_at) VALUES (?, ?)")
            .bind(path)
            .bind(now)
            .execute(&mut *transaction)
            .await
            .map_err(db_error)?;
    }
    transaction.commit().await.map_err(db_error)?;

    list_inbox_folders_inner(&state.pool).await
}

fn scan_folders_sync(folders: Vec<InboxFolder>, drives: Vec<StorageDrive>) -> InboxScanReport {
    let mut candidates: Vec<InboxCandidate> = Vec::new();
    let mut errors: Vec<InboxScanError> = Vec::new();

    for folder in folders.iter() {
        let dir = PathBuf::from(&folder.path);
        if !dir.is_dir() {
            errors.push(InboxScanError {
                path: folder.path.clone(),
                message: "پوشه در دسترس نیست (حذف شده یا هارد متصل نیست).".to_string(),
            });
            continue;
        }

        for child in direct_subdirs(&dir) {
            match scan_candidate(&child, &drives) {
                Ok(candidate) => candidates.push(candidate),
                Err(message) => errors.push(InboxScanError {
                    path: child.to_string_lossy().to_string(),
                    message,
                }),
            }
        }
        for (file_path, _) in direct_videos(&dir) {
            match scan_candidate(&file_path, &drives) {
                Ok(candidate) => candidates.push(candidate),
                Err(message) => errors.push(InboxScanError {
                    path: file_path.to_string_lossy().to_string(),
                    message,
                }),
            }
        }
    }

    candidates.sort_by(|a, b| natural_cmp(&a.title, &b.title));

    InboxScanReport {
        folders,
        candidates,
        errors,
        scanned_at: now_millis(),
    }
}

#[tauri::command]
pub async fn scan_inbox_folders(
    state: tauri::State<'_, AppState>,
) -> Result<InboxScanReport, String> {
    let folders = list_inbox_folders_inner(&state.pool).await?;
    if folders.is_empty() {
        return Ok(InboxScanReport {
            folders,
            candidates: Vec::new(),
            errors: Vec::new(),
            scanned_at: now_millis(),
        });
    }
    let drives = list_drives_inner(&state.pool).await?;

    let report = tauri::async_runtime::spawn_blocking(move || scan_folders_sync(folders, drives))
        .await
        .map_err(|error| format!("اسکن پوشه‌های خام ناموفق بود: {error}"))?;

    Ok(enrich_report(&state, report).await)
}

/// جستجوی فوری TMDb برای همهٔ کاندیدهای تازه‌پیداشده (موازی، ۴تایی).
/// خطای شبکه/فیلتر جلوی نمایش کاندیدها را نمی‌گیرد و فقط در فیلد خطا می‌آید.
async fn enrich_report(state: &AppState, mut report: InboxScanReport) -> InboxScanReport {
    let queries: Vec<(String, Option<i64>, String)> = report
        .candidates
        .iter()
        .map(|candidate| {
            let is_series = candidate.media_type == MediaType::Series
                || candidate.animation_format == Some(AnimationFormat::Series);
            (
                candidate.title.clone(),
                candidate.year,
                if is_series { "series" } else { "movie" }.to_string(),
            )
        })
        .collect();

    let enrichments = crate::commands::enrichment::enrich_batch(state, &queries).await;
    for (candidate, enrichment) in report.candidates.iter_mut().zip(enrichments) {
        candidate.poster_url = enrichment.poster_url.clone();
        candidate.poster_cache_path = enrichment.poster_cache_path.clone();
        candidate.trailer_url = enrichment.trailer_url.clone();
        candidate.overview = if enrichment.overview.is_empty() {
            None
        } else {
            Some(enrichment.overview.clone())
        };
        candidate.rating = enrichment.rating;
        candidate.tmdb_id = enrichment.tmdb_id;
        candidate.enrichment_error = enrichment.error.clone();
    }
    report
}

async fn sha256_of(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|error| format!("باز کردن فایل برای checksum ناموفق بود: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; READ_CHUNK];
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|error| format!("خواندن فایل ناموفق بود: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

async fn copy_verified(
    source: &Path,
    destination: &Path,
    progress: &mut Progress,
    verify_hash: bool,
) -> Result<(), String> {
    let name = file_name_of(source);
    let source_len = tokio::fs::metadata(source)
        .await
        .map_err(|error| format!("خواندن حجم فایل مبدأ ناموفق بود: {error}"))?
        .len();

    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("ساخت پوشه مقصد ناموفق بود: {error}"))?;
    }

    let temporary = PathBuf::from(format!("{}{}", destination.to_string_lossy(), PART_SUFFIX));
    let _ = tokio::fs::remove_file(&temporary).await;

    let reader_file = tokio::fs::File::open(source)
        .await
        .map_err(|error| format!("باز کردن فایل مبدأ ناموفق بود: {error}"))?;
    let writer_file = tokio::fs::File::create(&temporary)
        .await
        .map_err(|error| format!("ساخت فایل موقت در مقصد ناموفق بود: {error}"))?;

    let mut reader = BufReader::with_capacity(COPY_BUFFER, reader_file);
    let mut writer = BufWriter::with_capacity(COPY_BUFFER, writer_file);
    let mut buffer = vec![0u8; READ_CHUNK];

    loop {
        let read = match reader.read(&mut buffer).await {
            Ok(value) => value,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temporary).await;
                return Err(format!("خواندن فایل مبدأ ناموفق بود: {error}"));
            }
        };
        if read == 0 {
            break;
        }
        if let Err(error) = writer.write_all(&buffer[..read]).await {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(format!("نوشتن در فایل مقصد ناموفق بود: {error}"));
        }
        progress.copied_bytes += read as u64;
        progress.emit_throttled("copying", &name, "در حال کپی به هارد مقصد...");
    }

    if let Err(error) = writer.flush().await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("تخلیه بافر فایل مقصد ناموفق بود: {error}"));
    }
    let file = writer.into_inner();
    let _ = file.sync_all().await;
    drop(file);

    progress.emit("verifying", &name, "بررسی اندازه فایل منتقل‌شده...");

    let destination_len = tokio::fs::metadata(&temporary)
        .await
        .map_err(|error| format!("خواندن حجم فایل مقصد ناموفق بود: {error}"))?
        .len();
    if destination_len != source_len {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "اندازه فایل مقصد با مبدأ یکسان نیست ({} در برابر {}). فایل ناقص حذف شد.",
            human_bytes(destination_len),
            human_bytes(source_len)
        ));
    }

    if verify_hash {
        let source_hash = sha256_of(source).await?;
        let destination_hash = sha256_of(&temporary).await?;
        if source_hash != destination_hash {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err("checksum مقصد با مبدأ یکسان نیست؛ فایل ناقص حذف شد.".to_string());
        }
    }

    if destination.exists() {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "فایل مقصد از قبل وجود دارد: {}",
            destination.display()
        ));
    }

    tokio::fs::rename(&temporary, destination)
        .await
        .map_err(|error| format!("ثبت فایل مقصد ناموفق بود: {error}"))?;
    Ok(())
}

/// پوشه‌های خالی مبدأ را از پایین به بالا حذف می‌کند (پس از موفقیت کامل انتقال).
fn remove_empty_source_dirs(root: &Path) {
    if !root.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            remove_empty_source_dirs(&path);
        }
    }
    if std::fs::read_dir(root)
        .map(|mut items| items.next().is_none())
        .unwrap_or(false)
    {
        let _ = std::fs::remove_dir(root);
    }
}

fn plan_for_request(
    candidate: &InboxCandidate,
    drives: &[StorageDrive],
    drive_id: Option<&str>,
) -> Result<(StorageDrive, RoutingPlan), String> {
    let item = candidate_to_item(candidate);
    if let Some(selected_id) = drive_id {
        let drive = drives
            .iter()
            .find(|drive| drive.id == selected_id)
            .ok_or_else(|| format!("هارد مقصد با شناسه «{selected_id}» پیدا نشد."))?
            .clone();
        let plan = build_plan_for_drive(&item, &drive);
        return Ok((drive, plan));
    }

    let plan = compute_plan_for(&item, drives);
    match plan.drive.clone() {
        Some(drive) => Ok((drive, plan)),
        None => Err(format!(
            "هیچ هارد مناسبی برای این مورد پیدا نشد: {}",
            plan.reason
        )),
    }
}

struct TransferOp {
    source: PathBuf,
    destination: PathBuf,
    size: u64,
}

fn build_transfer_ops(
    candidate: &InboxCandidate,
    destination_root: &Path,
) -> Result<Vec<TransferOp>, String> {
    let mut ops: Vec<TransferOp> = Vec::new();

    if candidate.kind == "movie_file" {
        let source = PathBuf::from(&candidate.source_path);
        let name = sanitize_path_part(&file_name_of(&source));
        if name.is_empty() {
            return Err("نام فایل مبدأ قابل استفاده نیست.".to_string());
        }
        ops.push(TransferOp {
            destination: destination_root.join(name),
            size: candidate.total_size_bytes,
            source,
        });
    } else {
        for season in candidate.seasons.iter() {
            let season_dir = destination_root.join(&season.folder_name);
            for episode in season.episodes.iter() {
                ops.push(TransferOp {
                    source: PathBuf::from(&episode.source_path),
                    destination: season_dir.join(&episode.target_name),
                    size: episode.size_bytes,
                });
            }
        }
    }

    if ops.is_empty() {
        return Err("هیچ فایل ویدیویی برای انتقال پیدا نشد.".to_string());
    }

    for op in ops.iter() {
        if op.destination.exists() {
            return Err(format!(
                "فایل مقصد از قبل وجود دارد و برای جلوگیری از بازنویسی متوقف شد: {}",
                op.destination.display()
            ));
        }
        if !op.source.exists() {
            return Err(format!(
                "فایل مبدأ در دسترس نیست: {}",
                op.source.display()
            ));
        }
    }

    Ok(ops)
}

async fn transfer_one(
    app: tauri::AppHandle,
    state: &AppState,
    request: &InboxTransferRequest,
) -> InboxTransferResult {
    let empty_result = |message: String| InboxTransferResult {
        item_id: request.id.clone(),
        ok: false,
        title: String::new(),
        destination_path: String::new(),
        moved_files: 0,
        poster_path: None,
        trailer_path: None,
        metadata_path: None,
        warnings: Vec::new(),
        season_paths: Vec::new(),
        message,
    };

    if request.source_path.trim().is_empty() {
        return empty_result("مسیر مبدأ خالی است.".to_string());
    }

    let drives = match list_drives_inner(&state.pool).await {
        Ok(drives) => drives,
        Err(error) => return empty_result(error),
    };

    let source_path = PathBuf::from(&request.source_path);
    let candidate = match scan_candidate(&source_path, &drives) {
        Ok(candidate) => candidate,
        Err(error) => return empty_result(error),
    };

    let (drive, plan) = match plan_for_request(&candidate, &drives, request.drive_id.as_deref()) {
        Ok(value) => value,
        Err(error) => return empty_result(error),
    };

    let destination_root = PathBuf::from(strip_trailing_separators(&drive.root_label)).join(
        plan.relative_folder_path
            .replace('/', std::path::MAIN_SEPARATOR_STR),
    );

    let canonical_source =
        std::fs::canonicalize(&source_path).unwrap_or_else(|_| source_path.clone());
    let canonical_destination = std::fs::canonicalize(&destination_root)
        .unwrap_or_else(|_| destination_root.clone());
    if canonical_destination.starts_with(&canonical_source) {
        return empty_result("مسیر مقصد داخل پوشه مبدأ است؛ این انتقال امن نیست.".to_string());
    }

    let ops = match build_transfer_ops(&candidate, &destination_root) {
        Ok(ops) => ops,
        Err(error) => return empty_result(error),
    };

    let total_bytes: u64 = ops.iter().map(|op| op.size).sum();
    let mut progress = Progress::new(
        app.clone(),
        candidate.id.clone(),
        candidate.title.clone(),
        total_bytes,
        ops.len(),
    );
    progress.emit("preparing", "", "آماده‌سازی انتقال از پوشه خام...");

    let mut moved_files = 0usize;
    let mut warnings: Vec<String> = Vec::new();

    for op in ops.iter() {
        let name = file_name_of(&op.source);
        if let Some(parent) = op.destination.parent() {
            if let Err(error) = tokio::fs::create_dir_all(parent).await {
                progress.emit("error", &name, "ساخت پوشه مقصد ناموفق بود");
                return empty_result(format!(
                    "انتقال متوقف شد؛ ساخت پوشه مقصد ناموفق بود: {error}"
                ));
            }
        }

        let mut renamed = false;
        if same_volume(&op.source, &op.destination) {
            if tokio::fs::rename(&op.source, &op.destination).await.is_ok() {
                renamed = true;
            }
        }

        if !renamed {
            if let Err(error) =
                copy_verified(&op.source, &op.destination, &mut progress, true).await
            {
                progress.emit("error", &name, &error);
                return empty_result(format!(
                    "انتقال «{}» متوقف شد؛ فایل‌های مبدأ دست‌نخورده باقی ماندند: {error}",
                    candidate.title
                ));
            }
        } else {
            progress.copied_bytes += op.size;
        }

        moved_files += 1;
        progress.files_done += 1;
        progress.emit(
            "copying",
            &name,
            &format!(
                "{}/{} فایل منتقل شد",
                progress.files_done, progress.files_total
            ),
        );
    }

    if request.delete_source {
        for op in ops.iter() {
            if op.source.exists() {
                if let Err(error) = tokio::fs::remove_file(&op.source).await {
                    warnings.push(format!(
                        "انتقال انجام شد اما حذف فایل مبدأ ناموفق بود ({}): {error}",
                        op.source.display()
                    ));
                }
            }
        }
        if source_path.is_dir() {
            remove_empty_source_dirs(&source_path);
        }
    }

    progress.emit("done", "", "انتقال با موفقیت انجام شد");

    // متادیتا، پوستر، NFO و تریلر داخل پوشه مقصد ذخیره می‌شوند؛ هیچ داده‌ای
    // فقط در حافظه یا فقط آنلاین نمی‌ماند.
    let mut item_for_sidecars = candidate_to_item(&candidate);
    item_for_sidecars.source_path = Some(source_path.to_string_lossy().to_string());
    if candidate.kind == "movie_file" {
        if let Some(first) = ops.first() {
            item_for_sidecars.media_files = Some(MediaFileMeta {
                primary_file_name: Some(file_name_of(&first.destination)),
                total_size_bytes: Some(candidate.total_size_bytes),
                ..Default::default()
            });
        }
    }
    let video_relative: Vec<String> = ops
        .iter()
        .filter_map(|op| op.destination.strip_prefix(&destination_root).ok())
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    let package = crate::commands::mover::write_sidecars(
        &destination_root,
        &item_for_sidecars,
        &app,
        state,
        &video_relative,
        false,
    )
    .await;
    warnings.extend(package.warnings.iter().cloned());

    let destination_path = destination_root.to_string_lossy().to_string();

    let season_paths: Vec<InboxSeasonPath> = candidate
        .seasons
        .iter()
        .map(|season| InboxSeasonPath {
            season_number: season.season_number,
            folder_path: Some(
                destination_root
                    .join(&season.folder_name)
                    .to_string_lossy()
                    .to_string(),
            ),
        })
        .collect();

    InboxTransferResult {
        item_id: candidate.id,
        ok: true,
        title: candidate.title,
        destination_path: destination_path.clone(),
        moved_files,
        poster_path: package
            .poster
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        trailer_path: package
            .trailer
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        metadata_path: package
            .metadata
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        warnings,
        season_paths,
        message: format!(
            "{} فایل با موفقیت به «{}» منتقل شد.",
            moved_files, destination_path
        ),
    }
}

#[tauri::command]
pub async fn transfer_inbox_items(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    items: Vec<InboxTransferRequest>,
) -> Result<Vec<InboxTransferResult>, String> {
    let mut results: Vec<InboxTransferResult> = Vec::new();
    for request in items.iter() {
        results.push(transfer_one(app.clone(), &state, request).await);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_episode_numbers_from_common_patterns() {
        assert_eq!(episode_number_from_name("Show.S02E07.1080p.mkv"), Some(7));
        assert_eq!(episode_number_from_name("Episode 12.mp4"), Some(12));
        assert_eq!(episode_number_from_name("قسمت ۳.mkv"), Some(3));
        assert_eq!(episode_number_from_name("05.mkv"), Some(5));
    }

    #[test]
    fn names_episode_files_zero_padded() {
        assert_eq!(target_file_name(1, 9, "random.name.MKV"), "01.mkv");
        assert_eq!(target_file_name(9, 12, "ep.avi"), "09.avi");
        assert_eq!(target_file_name(10, 120, "x.mp4"), "010.mp4");
    }

    #[test]
    fn builds_season_one_from_flat_folder() {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-inbox-test-{}-{}",
            std::process::id(),
            now_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["Ep02.mkv", "Ep01.mkv", "Ep10.mkv"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }

        let candidate = scan_folder_candidate(&dir).expect("scan");
        assert_eq!(candidate.seasons.len(), 1);
        let season = &candidate.seasons[0];
        assert_eq!(season.season_number, 1);
        assert_eq!(season.folder_name, "s1");
        let names: Vec<&str> = season
            .episodes
            .iter()
            .map(|episode| episode.target_name.as_str())
            .collect();
        assert_eq!(names, vec!["01.mkv", "02.mkv", "03.mkv"]);
        assert_eq!(season.episodes[0].source_name, "Ep01.mkv");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn detects_named_season_folders() {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-inbox-seasons-{}-{}",
            std::process::id(),
            now_millis()
        ));
        std::fs::create_dir_all(dir.join("Season 2")).unwrap();
        std::fs::create_dir_all(dir.join("Season 10")).unwrap();
        std::fs::write(dir.join("Season 2").join("e1.mkv"), b"x").unwrap();
        std::fs::write(dir.join("Season 10").join("e1.mkv"), b"x").unwrap();

        let candidate = scan_folder_candidate(&dir).expect("scan");
        let numbers: Vec<u32> = candidate
            .seasons
            .iter()
            .map(|season| season.season_number)
            .collect();
        assert_eq!(numbers, vec![2, 10]);
        assert_eq!(candidate.seasons[0].folder_name, "s2");
        assert_eq!(candidate.seasons[1].folder_name, "s10");

        std::fs::remove_dir_all(&dir).ok();
    }
}
