//! پیدا کردن فایل‌های قابل پخش (فیلم کامل، قسمت و تریلر) برای نمایش تمام‌صفحه.
//!
//! نسخه 1.2.0: ارجاع تریلر پیش از پخش اعتبارسنجی می‌شود. اگر مسیر ثبت‌شده
//! `trailer_path` به فایل اصلی/قسمت اشاره کند (مثل `01.mp4`)، پخش تریلر مسدود
//! می‌شود و «تریلر موجود نیست / نیازمند بررسی» گزارش می‌گردد. هیچ fallback از
//! تریلر به قسمت اول یا فیلم اصلی وجود ندارد.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{Manager, State};

use crate::commands::video_role::{has_sample_marker, has_trailer_marker};
use crate::models::MediaItem;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSources {
    pub folder_path: Option<String>,
    pub movie_path: Option<String>,
    pub movie_file_name: Option<String>,
    pub trailer_path: Option<String>,
    /// آدرس loopback با پشتیبانی Range برای پخش سریع فایل محلی.
    #[serde(default)]
    pub movie_stream_url: Option<String>,
    #[serde(default)]
    pub trailer_stream_url: Option<String>,
    pub remote_trailer_url: Option<String>,
    /// ارجاع تریلر به فایل اصلی/قسمت مسدود شد (نیاز به بازبینی و اصلاح)
    #[serde(default)]
    pub trailer_blocked: bool,
    #[serde(default)]
    pub trailer_block_reason: Option<String>,
    pub warnings: Vec<String>,
}

fn existing_file(path: Option<&str>) -> Option<PathBuf> {
    let raw = path?.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = PathBuf::from(raw);
    candidate.is_file().then_some(candidate)
}

fn normalize_path(path: &Path) -> String {
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = canonical.to_string_lossy().to_string();
    let raw = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();
    raw.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn same_path(left: &Path, right: &Path) -> bool {
    normalize_path(left) == normalize_path(right)
}

/// بزرگ‌ترین فایل ویدیویی مستقیم داخل یک پوشه (بدون زیرپوشه).
fn video_in_folder_flat(folder: &Path, preferred: Option<&str>) -> Option<PathBuf> {
    if !folder.is_dir() {
        return None;
    }
    if let Some(name) = preferred {
        let direct = folder.join(name);
        if direct.is_file() && is_playable_main_name(name) {
            return Some(direct);
        }
    }
    let mut best: Option<(u64, PathBuf)> = None;
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !crate::fsutil::is_video_file(&name) || !is_playable_main_name(&name) {
            continue;
        }
        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        match &best {
            Some((best_size, _)) if *best_size >= size => {}
            _ => best = Some((size, path)),
        }
    }
    best.map(|(_, path)| path)
}

/// نام‌هایی که می‌توانند محتوای اصلی باشند (تریلر/نمونه/نامشخص* نه).
/// نامشخص برای انتخاب خودکار نمی‌پذیریم؛ فقط نام‌های بدون شاهد تریلر/نمونه.
fn is_playable_main_name(name: &str) -> bool {
    !has_trailer_marker(name) && !has_sample_marker(name)
}

/// بزرگ‌ترین فایل ویدیویی پوشه؛ برای سریال‌ها یک سطح زیرپوشه (پوشه فصل) هم بررسی می‌شود.
fn video_in_folder(folder: &Path, preferred: Option<&str>) -> Option<PathBuf> {
    if let Some(direct) = video_in_folder_flat(folder, preferred) {
        return Some(direct);
    }
    if !folder.is_dir() {
        return None;
    }

    let mut best: Option<(u64, PathBuf)> = None;
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if let Some(found) = video_in_folder_flat(&path, None) {
            let size = found.metadata().map(|meta| meta.len()).unwrap_or(0);
            match &best {
                Some((best_size, _)) if *best_size >= size => {}
                _ => best = Some((size, found)),
            }
        }
    }
    best.map(|(_, path)| path)
}

/// هر فایل ویدیویی مستقیم پوشه که نام صریح تریلر دارد (trailer.mp4 یا
/// Movie.Trailer.1080p.mp4). نام‌های دیگر با validate_trailer_candidate سنجیده
/// می‌شوند و نمونه/فایل محافظت‌شده هرگز پذیرفته نمی‌شود.
fn trailer_in_folder(folder: &Path) -> Option<PathBuf> {
    if !folder.is_dir() {
        return None;
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if crate::fsutil::is_video_file(&name) && has_trailer_marker(&name) {
            found.push(path);
        }
    }
    found.sort();
    found.into_iter().next()
}

/// مسیر ثبت‌شده تریلر فقط وقتی «تأییدشده از منبع» است که داخل
/// `<catalog dir>/media/trailers/` باشد (محل ذخیره تریلر کاتالوگ در media.py).
fn is_catalog_trailer_path(catalog_dir: Option<&Path>, candidate: &Path) -> bool {
    let Some(dir) = catalog_dir else {
        return false;
    };
    let trailers_dir = dir.join("media").join("trailers");
    let (Ok(canon_dir), Ok(canon_candidate)) = (trailers_dir.canonicalize(), candidate.canonicalize())
    else {
        return false;
    };
    let same_parent = canon_candidate
        .parent()
        .map(|parent| normalize_path(parent) == normalize_path(&canon_dir))
        .unwrap_or(false);
    same_parent && canon_candidate.starts_with(&canon_dir)
        && dir.canonicalize().is_ok_and(|root| canon_dir.starts_with(root))
}

/// فایل نامزد تریلر فقط وقتی «تریلاِر قابل پخش» است که نام آن صریحاً تریلر باشد
/// (نه قسمت، نه نمونه) و با هیچ فایل اصلی/قسمت همان اثر یکی نباشد.
/// `source_confirmed` فقط برای ارجاع ثبت‌شده داخل پوشه تریلر کاتالوگ true است؛
/// قید نام تریلر را برمی‌دارد ولی قید نمونه و فایل محافظت‌شده همیشه می‌ماند.
fn validate_trailer_candidate_with(
    candidate: &Path,
    protected: &[PathBuf],
    source_confirmed: bool,
) -> Result<(), String> {
    if !candidate.is_file() {
        return Err("فایل تریلر روی دیسک پیدا نشد".to_string());
    }
    let name = candidate
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    if has_sample_marker(&name) {
        return Err("فایل نامزد تریلر، نمونه/پشت‌صحنه است".to_string());
    }
    if !source_confirmed && !has_trailer_marker(&name) {
        return Err(format!(
            "ارجاع تریلر به فایل «{}» است که نام تریلر ندارد؛ پخش مسدود شد",
            name
        ));
    }
    if let Some(protected_path) = protected.iter().find(|path| same_path(path, candidate)) {
        return Err(format!(
            "ارجاع تریلر به فایل اصلی/قسمت «{}» اشاره می‌کند؛ پخش تریلر مسدود شد",
            protected_path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default()
        ));
    }
    Ok(())
}

fn validate_trailer_candidate(candidate: &Path, protected: &[PathBuf]) -> Result<(), String> {
    validate_trailer_candidate_with(candidate, protected, false)
}

fn validate_source_confirmed_trailer(
    candidate: &Path,
    protected: &[PathBuf],
) -> Result<(), String> {
    validate_trailer_candidate_with(candidate, protected, true)
}

/// همه مسیرهای فایل‌های اصلی و قسمت‌ها که هرگز نباید به‌عنوان تریلر پخش شوند.
fn protected_content_paths(item: &MediaItem, folder: Option<&Path>, movie: Option<&Path>) -> Vec<PathBuf> {
    let mut protected: Vec<PathBuf> = Vec::new();
    if let Some(path) = movie {
        protected.push(path.to_path_buf());
    }
    if let Some(meta) = item.media_files.as_ref() {
        if let Some(raw) = meta.primary_file_path.as_deref().filter(|v| !v.trim().is_empty()) {
            protected.push(PathBuf::from(raw.trim()));
        }
        if let (Some(dir), Some(name)) = (
            folder,
            meta.primary_file_name
                .as_deref()
                .filter(|value| crate::fsutil::is_video_file(value)),
        ) {
            protected.push(dir.join(name));
        }
    }
    if let Some(dir) = folder {
        for season in item.seasons.iter() {
            let season_dir = season
                .folder_path
                .as_deref()
                .map(PathBuf::from)
                .or_else(|| {
                    season
                        .folder_name
                        .as_deref()
                        .map(|name| dir.join(name))
                });
            for episode in season.episode_files.iter().flatten() {
                if let Some(season_dir) = season_dir.as_ref() {
                    protected.push(season_dir.join(episode));
                }
                protected.push(dir.join(episode));
            }
        }
    }
    protected
}

pub(crate) fn collect_sources(item: &MediaItem, catalog_dir: Option<&Path>) -> PlaybackSources {
    collect_sources_excluding(item, catalog_dir, &[], &HashSet::new())
}

pub(crate) fn collect_sources_excluding(
    item: &MediaItem,
    catalog_dir: Option<&Path>,
    catalog_trailers: &[PathBuf],
    excluded: &HashSet<PathBuf>,
) -> PlaybackSources {
    let target = item.target_folder_path.as_deref().map(PathBuf::from);
    let source = item.source_path.as_deref().map(PathBuf::from);
    let media_files = item.media_files.as_ref();

    let folder = target
        .as_ref()
        .filter(|path| path.is_dir())
        .cloned()
        .or_else(|| source.as_ref().filter(|path| path.is_dir()).cloned())
        .or_else(|| target.clone());

    let preferred = media_files.and_then(|meta| meta.primary_file_name.as_deref());
    let mut movie = existing_file(media_files.and_then(|meta| meta.primary_file_path.as_deref()));
    if movie.is_none() {
        if let Some(dir) = folder.as_deref() {
            movie = video_in_folder(dir, preferred);
        }
    }
    if movie.is_none() {
        if let Some(path) = source.as_deref() {
            if path.is_file() && crate::fsutil::is_video_file(&path.to_string_lossy()) {
                movie = Some(path.to_path_buf());
            }
        }
    }

    let protected = protected_content_paths(item, folder.as_deref(), movie.as_deref());

    // نامزدها به ترتیب اولویت: مسیر ثبت‌شده، تریلر نام‌دار پوشه اثر، تریلر نام‌دار
    // کنار فایل اصلی. (مسیر، ثبت‌شده است؟) هیچ نامزدی بدون اعتبارسنجی نقش پذیرفته
    // نمی‌شود؛ فقط مسیر ثبت‌شده داخل media/trailers کاتالوگ از منبع تأیید شده است.
    let mut trailer_candidates: Vec<(PathBuf, bool)> = Vec::new();
    let mut push_candidate = |path: PathBuf, registered: bool| {
        let key = normalize_path(&path);
        if excluded.iter().any(|item| normalize_path(item) == key) {
            return;
        }
        if trailer_candidates
            .iter()
            .any(|(existing, _)| normalize_path(existing) == key)
        {
            return;
        }
        trailer_candidates.push((path, registered));
    };
    if let Some(path) = existing_file(media_files.and_then(|meta| meta.trailer_path.as_deref())) {
        push_candidate(path, true);
    }
    // Every valid trailer of the matched catalog title, not only the first.
    for path in catalog_trailers {
        if path.is_file() {
            push_candidate(path.clone(), true);
        }
    }
    if let Some(dir) = folder.as_deref() {
        if let Some(path) = trailer_in_folder(dir) {
            push_candidate(path, false);
        }
    }
    if let Some(dir) = movie.as_deref().and_then(|path| path.parent()) {
        if let Some(path) = trailer_in_folder(dir) {
            push_candidate(path, false);
        }
    }

    let mut warnings = Vec::new();
    let mut trailer: Option<PathBuf> = None;
    let mut trailer_block_reason: Option<String> = None;
    for (candidate, registered) in trailer_candidates.iter() {
        let verdict = if *registered && is_catalog_trailer_path(catalog_dir, candidate) {
            validate_source_confirmed_trailer(candidate, &protected)
        } else {
            validate_trailer_candidate(candidate, &protected)
        };
        match verdict {
            Ok(()) => {
                if trailer.is_none() {
                    trailer = Some(candidate.clone());
                }
            }
            Err(reason) => {
                if trailer_block_reason.is_none() {
                    trailer_block_reason = Some(reason);
                }
            }
        }
    }

    // Priority: validated local/catalog trailer first; YouTube/remote only when
    // neither local candidate is usable. With a local trailer the remote URL
    // is suppressed so the UI makes zero YouTube requests.
    let remote_trailer_url = if trailer.is_some() {
        None
    } else {
        let raw = item.trailer_url.trim();
        if raw.starts_with("http://") || raw.starts_with("https://") {
            Some(raw.to_string())
        } else {
            None
        }
    };

    let trailer_blocked = trailer.is_none() && trailer_block_reason.is_some();
    if let Some(reason) = trailer_block_reason.as_deref() {
        warnings.push(format!("{} (نیازمند بررسی و اصلاح نقش)", reason));
    }

    if movie.is_none() {
        warnings.push(
            "فایل ویدیویی این اثر پیدا نشد؛ ممکن است هنوز منتقل نشده یا هارد متصل نباشد."
                .to_string(),
        );
    }
    if trailer.is_none() && remote_trailer_url.is_none() && !trailer_blocked {
        warnings.push("تریلر موجود نیست؛ تریلر معتبر برای این اثر ثبت نشده است.".to_string());
    }

    PlaybackSources {
        folder_path: folder
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        movie_file_name: movie
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().to_string()),
        movie_path: movie
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        trailer_path: trailer
            .as_ref()
            .map(|path| path.to_string_lossy().to_string()),
        movie_stream_url: None,
        trailer_stream_url: None,
        remote_trailer_url,
        trailer_blocked,
        trailer_block_reason,
        warnings,
    }
}

/// Validate a trailer with the shared FFprobe cache (size + mtime key).
async fn verify_trailer_clip_cached(pool: &SqlitePool, path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if crate::commands::video_role::has_sample_marker(&name)
        || !crate::fsutil::is_video_file(&name)
        || crate::commands::organizer::normalize::parse_release_name(&name)
            .episode
            .is_some()
    {
        return false;
    }
    let Ok((info, _)) = crate::commands::probe_cache::probe_cached(pool, path).await else {
        return false;
    };
    !info.failed
        && info.has_video_stream
        && info.duration_secs.is_some_and(|seconds| seconds > 0.0 && seconds <= 300.0)
}

/// برای ردیف‌های تکراری قدیمی که مسیرشان دیگر روی دیسک نیست، فایل واقعی همان
/// اثر را از سایر ردیف‌های کتابخانه پیدا می‌کند (فیلم + تریلر).
async fn duplicate_media_paths(
    state: &AppState,
    item: &MediaItem,
) -> Option<(Option<PathBuf>, Option<PathBuf>)> {
    let rows = sqlx::query(
        "SELECT target_folder_path, source_path, primary_file_path, trailer_path \
         FROM media_items WHERE id <> ? AND ( \
             (tmdb_id IS NOT NULL AND tmdb_id = ?) OR \
             lower(title) = lower(?) OR \
             (original_title IS NOT NULL AND lower(original_title) = lower(?)) \
         ) LIMIT 40",
    )
    .bind(&item.id)
    .bind(item.tmdb_id.unwrap_or(-1))
    .bind(&item.title)
    .bind(item.original_title.as_deref().unwrap_or(&item.title))
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default();

    let mut movie: Option<PathBuf> = None;
    let mut trailer: Option<PathBuf> = None;
    for row in rows {
        use sqlx::Row;
        let candidates = [
            row.try_get::<Option<String>, _>("primary_file_path").ok().flatten(),
            row.try_get::<Option<String>, _>("source_path").ok().flatten(),
        ];
        for raw in candidates.into_iter().flatten() {
            let raw = raw.trim().to_string();
            if raw.is_empty() {
                continue;
            }
            let path = PathBuf::from(&raw);
            if path.is_file() && crate::fsutil::is_video_file(&raw) {
                if movie.is_none() && !has_trailer_marker(&raw) {
                    movie = Some(path);
                }
                continue;
            }
            if path.is_dir() {
                if movie.is_none() {
                    if let Some(found) = video_in_folder(&path, None) {
                        movie = Some(found);
                    }
                }
                if trailer.is_none() {
                    trailer = trailer_in_folder(&path);
                }
            }
        }
        if movie.is_some() && trailer.is_some() {
            break;
        }
        if movie.is_some() {
            if let Some(raw) = row
                .try_get::<Option<String>, _>("trailer_path")
                .ok()
                .flatten()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
            {
                let path = PathBuf::from(raw);
                if path.is_file() && has_trailer_marker(&path.to_string_lossy()) {
                    trailer = Some(path);
                }
            }
        }
    }
    if movie.is_none() && trailer.is_none() {
        None
    } else {
        Some((movie, trailer))
    }
}

/// مسیرهای واقعی فیلم و تریلر یک اثر را برمی‌گرداند (بررسی دیسک روی ترد مسدودکننده).
#[tauri::command]
pub async fn resolve_playback_sources(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    media_id: String,
) -> Result<PlaybackSources, String> {
    let mut item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let settings = super::settings::load_settings(&state.app_dir);
    let catalog_dir = super::organizer::resolve_catalog_dir(&state.app_dir, &settings);
    // Fast path only: no full-catalog scan or ffprobe on click. Everything that
    // needs disk checks is limited to this item's own paths.
    crate::commands::media::allow_library_artwork(&app, &state, std::slice::from_mut(&mut item)).await;
    let item_for_sources = item.clone();
    let dir_for_sources = catalog_dir.as_deref().ok().map(|dir| dir.to_path_buf());
    let dir = dir_for_sources.clone();
    let current = item_for_sources.clone();
    let mut sources = tauri::async_runtime::spawn_blocking(move || {
        collect_sources_excluding(&current, dir.as_deref(), &[], &HashSet::new())
    })
    .await
    .map_err(|error| format!("بررسی فایل‌های قابل پخش ناموفق بود: {error}"))?;

    // Fallback for legacy duplicate rows: if this row's paths are missing,
    // reuse the real file from another library row of the same work.
    if sources.movie_path.is_none() || sources.trailer_path.is_none() {
        if let Some((movie, trailer)) = duplicate_media_paths(&state, &item).await {
            if sources.movie_path.is_none() {
                if let Some(movie) = movie {
                    sources.movie_path = Some(movie.to_string_lossy().to_string());
                    sources.folder_path = movie
                        .parent()
                        .map(|value| value.to_string_lossy().to_string());
                    sources.movie_file_name = movie
                        .file_name()
                        .map(|value| value.to_string_lossy().to_string());
                }
            }
            if sources.trailer_path.is_none() {
                if let Some(trailer) = trailer {
                    sources.trailer_path = Some(trailer.to_string_lossy().to_string());
                }
            }
            if sources.movie_path.is_some() {
                sources
                    .warnings
                    .retain(|warning| !warning.contains("فایل ویدیویی این اثر پیدا نشد"));
            }
            if sources.trailer_path.is_some() || sources.remote_trailer_url.is_some() {
                sources
                    .warnings
                    .retain(|warning| !warning.contains("تریلر موجود نیست"));
            }
        }
    }

    // فقط همان فایل‌هایی که همین حالا برای پخش انتخاب شده‌اند مجاز می‌شوند؛
    // scope در tauri.conf.json خالی می‌ماند و کل فایل‌سیستم باز نمی‌شود.
    let scope = app.asset_protocol_scope();
    for path in [
        sources.movie_path.as_deref(),
        sources.trailer_path.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        scope
            .allow_file(path)
            .map_err(|error| format!("اجازه دسترسی به فایل پخش ناموفق بود: {error}"))?;
    }

    // سرو loopback با Range/206 تا پخش فایل محلی بدون تاخیر شروع و قابل پرش باشد.
    if let Some(path) = sources.movie_path.as_deref() {
        sources.movie_stream_url =
            super::media_server::stream_url_for(Path::new(path)).await;
    }
    if let Some(path) = sources.trailer_path.as_deref() {
        sources.trailer_stream_url =
            super::media_server::stream_url_for(Path::new(path)).await;
    }

    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MediaFileMeta, MediaType, SeasonInfo};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cinematec-playback-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn series_item(folder: &Path) -> MediaItem {
        let mut item = MediaItem::default();
        item.id = "m1".to_string();
        item.media_type = MediaType::Series;
        item.organization_status = Some("moved".to_string());
        item.target_folder_path = Some(folder.to_string_lossy().to_string());
        item.seasons = vec![SeasonInfo {
            season_number: 1,
            episode_count: 2,
            folder_name: Some("Season 01".to_string()),
            episode_files: Some(vec!["01.mp4".to_string(), "02.mp4".to_string()]),
            folder_path: Some(folder.join("Season 01").to_string_lossy().to_string()),
        }];
        item
    }

    #[test]
    fn trailer_path_pointing_to_episode_is_blocked() {
        let dir = temp_dir("conflict");
        let season = dir.join("Season 01");
        std::fs::create_dir_all(&season).unwrap();
        std::fs::write(season.join("01.mp4"), b"episode-one").unwrap();
        std::fs::write(season.join("02.mp4"), b"episode-two").unwrap();

        let mut item = series_item(&dir);
        item.media_files = Some(MediaFileMeta {
            trailer_path: Some(season.join("01.mp4").to_string_lossy().to_string()),
            ..Default::default()
        });
        let sources = collect_sources(&item, None);
        assert!(sources.trailer_path.is_none(), "episode must not play as trailer");
        assert!(sources.trailer_blocked);
        assert!(sources.warnings.iter().any(|w| w.contains("مسدود")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn series_without_trailer_has_no_trailer_and_movie_episode_available() {
        let dir = temp_dir("no-tr");
        let season = dir.join("Season 01");
        std::fs::create_dir_all(&season).unwrap();
        std::fs::write(season.join("01.mp4"), b"episode-one").unwrap();
        std::fs::write(season.join("02.mp4"), b"episode-two").unwrap();
        let item = series_item(&dir);
        let sources = collect_sources(&item, None);
        assert!(sources.trailer_path.is_none());
        assert!(!sources.trailer_blocked);
        assert!(sources.movie_path.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn valid_trailer_is_selected() {
        let dir = temp_dir("valid");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("movie.mkv"), b"movie").unwrap();
        std::fs::write(dir.join("trailer.mp4"), b"trailer").unwrap();
        let mut item = MediaItem::default();
        item.id = "m2".to_string();
        item.media_type = MediaType::Movie;
        item.target_folder_path = Some(dir.to_string_lossy().to_string());
        let sources = collect_sources(&item, None);
        assert_eq!(
            sources.trailer_path.as_deref(),
            Some(dir.join("trailer.mp4").to_string_lossy().as_ref())
        );
        assert_eq!(sources.movie_file_name.as_deref(), Some("movie.mkv"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn catalog_title_fixture(tag: &str, title_id: &str) -> (PathBuf, PathBuf) {
        let catalog = temp_dir(tag);
        let trailers = catalog.join("media").join("trailers");
        std::fs::create_dir_all(&trailers).unwrap();
        // media.py saves catalog trailers as media/trailers/<title_id>.mp4, with
        // no "trailer" word in the file name.
        let trailer = trailers.join(format!("{title_id}.mp4"));
        std::fs::write(&trailer, b"catalog-trailer").unwrap();
        (catalog, trailer)
    }

    #[test]
    fn catalog_named_trailer_inside_catalog_trailers_plays_and_suppresses_youtube() {
        let (catalog, catalog_trailer) = catalog_title_fixture("catalog-trailer", "f2m-123");
        let dir = temp_dir("catalog-movie");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("movie.mkv"), b"movie").unwrap();
        let mut item = MediaItem::default();
        item.id = "m3".to_string();
        item.media_type = MediaType::Movie;
        item.target_folder_path = Some(dir.to_string_lossy().to_string());
        item.trailer_url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string();
        item.media_files = Some(MediaFileMeta {
            trailer_path: Some(catalog_trailer.to_string_lossy().to_string()),
            ..Default::default()
        });
        let sources = collect_sources(&item, Some(&catalog));
        assert_eq!(
            sources.trailer_path.as_deref(),
            Some(catalog_trailer.to_string_lossy().as_ref())
        );
        assert!(!sources.trailer_blocked);
        assert!(
            sources.remote_trailer_url.is_none(),
            "a catalog trailer must suppress the YouTube URL"
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&catalog);
    }

    #[test]
    fn catalog_style_name_outside_catalog_trailers_is_still_blocked() {
        let (catalog, catalog_trailer) = catalog_title_fixture("catalog-outside", "f2m-124");
        let other = temp_dir("outside-trailers");
        let outside = other.join("f2m-124.mp4");
        std::fs::write(&outside, b"not-a-catalog-trailer").unwrap();
        let dir = temp_dir("outside-movie");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("movie.mkv"), b"movie").unwrap();
        let mut item = MediaItem::default();
        item.id = "m4".to_string();
        item.media_type = MediaType::Movie;
        item.target_folder_path = Some(dir.to_string_lossy().to_string());
        item.media_files = Some(MediaFileMeta {
            trailer_path: Some(outside.to_string_lossy().to_string()),
            ..Default::default()
        });
        let sources = collect_sources(&item, Some(&catalog));
        assert!(sources.trailer_path.is_none(), "name without trailer marker outside catalog is blocked");
        assert!(sources.trailer_blocked);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&other);
        let _ = std::fs::remove_dir_all(&catalog);
        let _ = catalog_trailer;
    }

    #[test]
    fn catalog_named_file_equal_to_an_episode_path_is_still_blocked() {
        let (catalog, trailer) = catalog_title_fixture("catalog-episode", "f2m-200");
        let _ = trailer;
        let mut item = MediaItem::default();
        item.id = "m5".to_string();
        item.media_type = MediaType::Series;
        item.target_folder_path = Some(catalog.to_string_lossy().to_string());
        item.seasons = vec![SeasonInfo {
            season_number: 1,
            episode_count: 1,
            folder_name: Some("Season 01".to_string()),
            episode_files: Some(vec!["media/trailers/f2m-200.mp4".to_string()]),
            folder_path: Some(catalog.to_string_lossy().to_string()),
        }];
        item.media_files = Some(MediaFileMeta {
            trailer_path: Some(trailer.to_string_lossy().to_string()),
            ..Default::default()
        });
        let sources = collect_sources(&item, Some(&catalog));
        assert!(sources.trailer_path.is_none(), "episode path must never play as trailer");
        assert!(sources.trailer_blocked);
        let _ = std::fs::remove_dir_all(&catalog);
    }

    #[test]
    fn archive_named_trailer_file_is_discovered_in_folder() {
        let dir = temp_dir("archive-trailer");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("movie.mkv"), b"movie").unwrap();
        let archive_trailer = dir.join("Movie.Trailer.1080p.mp4");
        std::fs::write(&archive_trailer, b"trailer").unwrap();
        let mut item = MediaItem::default();
        item.id = "m6".to_string();
        item.media_type = MediaType::Movie;
        item.target_folder_path = Some(dir.to_string_lossy().to_string());
        let sources = collect_sources(&item, None);
        assert_eq!(
            sources.trailer_path.as_deref(),
            Some(archive_trailer.to_string_lossy().as_ref())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
