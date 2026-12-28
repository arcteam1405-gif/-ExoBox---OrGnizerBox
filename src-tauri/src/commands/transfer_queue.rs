//! فرمان‌های Tauri صف واقعی انتقال — لایه نازک روی `transfer_engine`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tauri::State;
use transfer_engine::{EnqueueManifestRequest, EnqueueRequest, JobView};

use crate::commands::disk_identity;
use crate::commands::drives::{
    build_plan_for_drive, full_display_path, list_drives_inner, real_volume_space,
    reserved_by_volume, safety_margin_bytes, volume_key_for,
};
use crate::commands::organizer::series;
use crate::commands::mover::resolve_transfer_source;
use crate::fsutil::{human_bytes, strip_trailing_separators};
use crate::state::{db_error, AppState};

static ENQUEUE_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

/// هویت پایدار واقعی Volume برای تشخیص «همان Volume» در موتور انتقال.
/// اگر هویت قابل تأیید نباشد رشته خالی برمی‌گردد تا موتور به‌جای rename اتمیک،
/// مسیر امن کپی + تأیید + سطل بازیافت را اجرا کند.
fn volume_identity_token(path: &Path) -> String {
    let mut current = path.to_path_buf();
    if current.is_file() {
        current.pop();
    }
    while !current.exists() {
        if !current.pop() {
            return String::new();
        }
    }
    let root = crate::commands::data_manager::volume_root_of(&current);
    let snap = disk_identity::probe_root(&root);
    if snap.identity_confirmed && !snap.stable_id.trim().is_empty() {
        snap.stable_id
    } else {
        String::new()
    }
}

/// کلید دیسک فیزیکی از هویت واقعی Volume (چند دیسک فیزیکی با هم).
fn physical_disk_key_for(path: &Path) -> String {
    let snap = disk_identity::probe_root(path);
    if !snap.physical_disks.is_empty() {
        let mut disks = snap.physical_disks.clone();
        disks.sort_unstable();
        disks.dedup();
        return disks
            .iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("-");
    }
    transfer_engine::physical_disk_key(path)
}

/// افزودن یک کار انتقال واقعی به صف (پس از اعتبارسنجی مسیر، مقصد، هویت هارد و فضا).
#[tauri::command]
pub async fn enqueue_transfer_job(
    state: State<'_, AppState>,
    media_id: String,
    drive_id: String,
    delete_source: bool,
    source_path: Option<String>,
    priority: Option<i64>,
    expected_destination: Option<String>,
    expected_subtitles: Option<Vec<String>>,
) -> Result<JobView, String> {
    // رزرو/بررسی فضا و ثبت کار باید سریال باشد تا دو درخواست هم‌زمان
    // نتوانند یک فضای آزاد را دو بار رزرو کنند.
    let lock = ENQUEUE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _guard = lock.lock().await;

    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let drives = list_drives_inner(&state.pool).await?;
    let drive = drives
        .iter()
        .find(|candidate| candidate.id == drive_id)
        .ok_or_else(|| format!("هارد مقصد با شناسه «{drive_id}» پیدا نشد."))?
        .clone();

    let plan = build_plan_for_drive(&item, &drive);

    // Organizer series safety: an uncertain series identity, a non-episode role,
    // or a missing episode number must stop automatic transfer. Legacy library
    // items (non `org-` ids) keep their existing transfer behaviour.
    let organizer_origin = item.id.starts_with("org-");
    let series_like = matches!(item.media_type, crate::models::MediaType::Series)
        || (matches!(item.media_type, crate::models::MediaType::Animation)
            && item.animation_format == Some(crate::models::AnimationFormat::Series));
    if let Some(reason) = series::organizer_series_block_reason(
        organizer_origin,
        series_like,
        item.media_role.as_deref(),
        item.series_id.as_deref(),
        item.season_number,
        item.episode_number,
    ) {
        return Err(reason);
    }

    // Backend is authoritative for the destination. When the caller supplies the
    // destination it previewed, the freshly computed destination must match it
    // exactly; otherwise nothing is queued and the user must preview again.
    if let Some(expected) = expected_destination
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let planned = full_display_path(&drive.root_label, &plan.relative_folder_path);
        if !series::same_destination_text(&planned, expected) {
            return Err(format!(
                "مقصد محاسبه‌شده با پیش‌نمایش یکسان نیست؛ انتقال متوقف شد و به پیش‌نمایش دوباره نیاز است. پیش‌نمایش: «{expected}» — مقصد فعلی: «{planned}»."
            ));
        }
    }

    let raw_source = resolve_transfer_source(&item, source_path.as_deref().map(Path::new))?;
    // Re-validate source existence at enqueue: a missing source becomes one
    // clear needs-review message instead of repeated failed attempts.
    if !raw_source.is_file() {
        return Err(format!(
            "فایل منبع «{}» پیدا نشد یا در دسترس نیست؛ این کار نیازمند بررسی است و به صف اضافه نشد.",
            raw_source.display()
        ));
    }
    let allowed_root = PathBuf::from(strip_trailing_separators(&drive.root_label));
    let destination_root = allowed_root.join(
        plan.relative_folder_path
            .replace('/', std::path::MAIN_SEPARATOR_STR),
    );
    transfer_engine::validate_destination(&raw_source, &destination_root, &allowed_root)?;

    if organizer_origin {
        let name=raw_source.file_name().and_then(|n|n.to_str()).unwrap_or_default();
        if !raw_source.is_file() || !crate::fsutil::is_video_file(name) {
            return Err("این مسیر فایل ویدیویی معتبر نیست.".into());
        }
        let (info,_) = super::probe_cache::probe_cached(&state.pool,&raw_source).await?;
        if !info.failed && !info.has_video_stream {
            return Err("جریان ویدیویی واقعی پیدا نشد. تصویر جلد ویدیو نیست.".into());
        }
        if info.failed && super::trailer_opt::resolve_tool("ffprobe").is_some() {
            return Err("بررسی محتوای فایل ناموفق بود. پیش از انتقال فایل را بازبینی کنید.".into());
        }
    }
    let entries = transfer_engine::preview_entries(&raw_source, expected_subtitles.as_deref())?;
    let total_bytes: u64 = entries.iter().map(|entry| entry.size).sum();

    // کار تکراری فعال برای همین اثر و مقصد ساخته نمی‌شود.
    let active_duplicate: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transfer_jobs
         WHERE media_id = ? AND drive_id = ? AND mode = ? AND state IN ('queued','running','paused','finalizing')",
    )
    .bind(&media_id)
    .bind(&drive_id)
    .bind(if delete_source { "move" } else { "copy_only" })
    .fetch_one(&state.pool)
    .await
    .map_err(db_error)?;
    if active_duplicate > 0 {
        return Err(
            "این اثر هم‌اکنون در صف انتقال برای همین هارد قرار دارد؛ ابتدا همان کار را پیگیری کنید."
                .to_string(),
        );
    }

    // بررسی هویت هارد: اگر برای این هارد Volume GUID ثبت شده و هارد دیگری
    // روی همان مسیر نشسته باشد، انتقال پیش از هر نوشتن متوقف می‌شود.
    let allowed_path = Path::new(&allowed_root);
    if allowed_path.exists() {
        let recorded_raw: Option<String> = sqlx::query_scalar(
            "SELECT volume_guid FROM storage_drives WHERE id = ?",
        )
        .bind(&drive.id)
        .fetch_optional(&state.pool)
        .await
        .map_err(db_error)?
        .flatten();
        let recorded_guid = recorded_raw
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(recorded_guid) = recorded_guid {
            let snap = disk_identity::probe_root(allowed_path);
            if snap.volume_guid.is_none() {
                return Err("هویت هارد مقصد قابل تأیید نیست.".into());
            }
            if let Some(current_guid) = snap.volume_guid.as_deref() {
                let same = recorded_guid
                    .trim_start_matches("vol:")
                    .trim_matches('\\')
                    .eq_ignore_ascii_case(current_guid.trim_matches('\\'));
                if !same {
                    return Err(format!(
                        "هارد دیگری جایگزین هارد ثبت‌شده شده است (هویت ثبت‌شده «{recorded_guid}» با هویت فعلی «{current_guid}» یکی نیست)؛ انتقال متوقف شد."
                    ));
                }
            }
        }
    }

    // Move روی همان Volume نیاز به کپی و فضای اضافه ندارد؛ هویت واقعی Volume
    // مقایسه می‌شود، نه فقط حرف درایو.
    let source_volume_id = volume_identity_token(&raw_source);
    let destination_volume_id = volume_identity_token(&allowed_root);
    let same_volume_move = delete_source
        && !source_volume_id.is_empty()
        && source_volume_id.eq_ignore_ascii_case(&destination_volume_id);

    // اعتبارسنجی ظرفیت با رزروهای فعال همان Volume و حاشیه امن.
    let volume_key = volume_key_for(allowed_path);
    if !same_volume_move {
        if let Some((_capacity, free)) = real_volume_space(allowed_path) {
            let reserved = reserved_by_volume(&state.pool).await?;
            let already_reserved = *reserved.get(&volume_key).unwrap_or(&0);
            let allocatable = free.saturating_sub(already_reserved);
            let safety = safety_margin_bytes(total_bytes);
            let needed = total_bytes.saturating_add(safety);
            if allocatable < needed {
                return Err(format!(
                    "فضای قابل تخصیص ({}) برای حجم کار ({}) به‌علاوه حاشیه امن ({}) کافی نیست؛ کار به صف اضافه نشد.",
                    human_bytes(allocatable),
                    human_bytes(total_bytes),
                    human_bytes(safety)
                ));
            }
        }
    }

    let disk_key = physical_disk_key_for(&destination_root);
    let source_disk_key = physical_disk_key_for(&raw_source);
    let request = EnqueueRequest {
        media_id: media_id.clone(),
        title: item.title.clone(),
        drive_id: drive.id.clone(),
        source_path: raw_source.to_string_lossy().to_string(),
        destination_root: destination_root.to_string_lossy().to_string(),
        allowed_root: allowed_root.to_string_lossy().to_string(),
        volume_key,
        disk_key,
        source_disk_key,
        mode: if delete_source { "move".to_string() } else { "copy_only".to_string() },
        priority: priority.unwrap_or(0),
        source_volume_id,
        destination_volume_id,
    };
    let job_id = state.transfer.enqueue_previewed(request,expected_subtitles.as_deref()).await?;
    state.transfer.get_job(&job_id).await
}

#[tauri::command]
pub async fn list_transfer_jobs(state: State<'_, AppState>) -> Result<Vec<JobView>, String> {
    state.transfer.list_jobs().await
}

#[tauri::command]
pub async fn start_transfer_queue(state: State<'_, AppState>) -> Result<(), String> {
    state.transfer.start_queue().await
}

#[tauri::command]
pub async fn pause_transfer_queue(state: State<'_, AppState>) -> Result<(), String> {
    state.transfer.pause_queue().await
}

#[tauri::command]
pub async fn pause_transfer_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    state.transfer.pause_job(&job_id).await
}

#[tauri::command]
pub async fn resume_transfer_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    state.transfer.resume_job(&job_id).await
}

#[tauri::command]
pub async fn skip_transfer_current_file(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
    state.transfer.skip_current_file(&job_id).await
}

#[tauri::command]
pub async fn skip_transfer_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    state.transfer.skip_job(&job_id).await
}

#[tauri::command]
pub async fn cancel_transfer_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    state.transfer.cancel_job(&job_id).await
}

#[tauri::command]
pub async fn retry_transfer_job(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    ensure_retry_capacity(&state.pool, &state.transfer, &job_id).await?;
    state.transfer.retry_job(&job_id).await
}

#[tauri::command]
pub async fn retry_failed_transfer_files(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<u64, String> {
    ensure_retry_capacity(&state.pool, &state.transfer, &job_id).await?;
    state.transfer.retry_failed_files(&job_id).await
}

#[tauri::command]
pub async fn clear_completed_transfer_jobs(state: State<'_, AppState>) -> Result<u64, String> {
    state.transfer.clear_completed().await
}

#[tauri::command]
pub async fn set_transfer_job_priority(
    state: State<'_, AppState>,
    job_id: String,
    priority: i64,
) -> Result<(), String> {
    state.transfer.set_priority(&job_id, priority).await
}

/// باز کردن پوشه مقصد یک کار انتقال در فایل‌منیجر.
#[tauri::command]
pub async fn open_transfer_destination(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
    let job = state.transfer.get_job(&job_id).await?;
    let target = PathBuf::from(&job.destination_root);
    if !target.exists() {
        return Err(format!(
            "پوشه مقصد «{}» در دسترس نیست (هارد آفلاین است یا هنوز ساخته نشده).",
            target.display()
        ));
    }
    crate::commands::files::reveal_path(target.to_string_lossy().to_string())
}

/// افزودن کار Manifest (افزودن قسمت جدید / Inbox) به موتور واحد با همان قفل
/// سریال، بررسی هویت هارد، بررسی اتمیک ظرفیت و رزرو.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn enqueue_manifest_job(
    pool: &sqlx::SqlitePool,
    engine: &transfer_engine::TransferEngine,
    drive_id: &str,
    media_id: &str,
    title: &str,
    source_path: &Path,
    destination_root: &Path,
    mode: &str,
    kind: &str,
    payload: &str,
    entries: Vec<transfer_engine::ManifestEntry>,
) -> Result<String, String> {
    if entries.is_empty() {
        return Err("هیچ فایلی برای انتقال مشخص نشده است.".to_string());
    }
    transfer_engine::schema::ensure(pool).await?;
    let lock = ENQUEUE_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _guard = lock.lock().await;

    let drives = list_drives_inner(pool).await?;
    let drive = drives
        .iter()
        .find(|candidate| candidate.id == drive_id)
        .ok_or_else(|| format!("هارد مقصد با شناسه «{drive_id}» پیدا نشد."))?
        .clone();
    let allowed_root = PathBuf::from(strip_trailing_separators(&drive.root_label));
    transfer_engine::validate_destination(source_path, destination_root, &allowed_root)?;

    // رزرو تکراری ممنوع: برای همین اثر/مقصد/نوع نباید کار فعال دیگری باشد.
    let active_duplicate: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transfer_jobs
         WHERE media_id = ? AND drive_id = ? AND kind = ? AND mode = ?
           AND state IN ('queued','running','paused','finalizing')",
    )
    .bind(media_id)
    .bind(drive_id)
    .bind(kind)
    .bind(mode)
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    if active_duplicate > 0 {
        return Err(
            "کاری برای همین اثر و مقصد هم‌اکنون در صف انتقال فعال است؛ ابتدا همان کار را پیگیری کنید."
                .to_string(),
        );
    }

    // هویت هارد: اگر Volume GUID ثبت شده با هارد فعلی یکی نباشد، متوقف می‌شود.
    if allowed_root.exists() {
        let recorded_raw: Option<String> =
            sqlx::query_scalar("SELECT volume_guid FROM storage_drives WHERE id = ?")
                .bind(&drive.id)
                .fetch_optional(pool)
                .await
                .map_err(db_error)?
                .flatten();
        let recorded_guid = recorded_raw
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(recorded_guid) = recorded_guid {
            let snap = disk_identity::probe_root(&allowed_root);
            if let Some(current_guid) = snap.volume_guid.as_deref() {
                let same = recorded_guid
                    .trim_start_matches("vol:")
                    .trim_matches('\\')
                    .eq_ignore_ascii_case(current_guid.trim_matches('\\'));
                if !same {
                    return Err(format!(
                        "هارد دیگری جایگزین هارد ثبت‌شده شده است (هویت ثبت‌شده «{recorded_guid}» با هویت فعلی «{current_guid}» یکی نیست)؛ انتقال متوقف شد."
                    ));
                }
            }
        }
    }

    // اعتبارسنجی ظرفیت با رزروهای فعال همان Volume و حاشیه امن.
    let total_bytes: u64 = entries
        .iter()
        .map(|entry| {
            std::fs::metadata(&entry.source_path)
                .map(|meta| meta.len())
                .unwrap_or(0)
        })
        .sum();
    let source_volume_id = volume_identity_token(source_path);
    let destination_volume_id = volume_identity_token(&allowed_root);
    let same_volume_move = mode == "move"
        && !source_volume_id.is_empty()
        && source_volume_id.eq_ignore_ascii_case(&destination_volume_id);
    let volume_key = volume_key_for(&allowed_root);
    if !same_volume_move {
        if let Some((_capacity, free)) = real_volume_space(&allowed_root) {
            let reserved = reserved_by_volume(pool).await?;
            let already_reserved = *reserved.get(&volume_key).unwrap_or(&0);
            let allocatable = free.saturating_sub(already_reserved);
            let safety = safety_margin_bytes(total_bytes);
            let needed = total_bytes.saturating_add(safety);
            if allocatable < needed {
                return Err(format!(
                    "فضای قابل تخصیص ({}) برای حجم کار ({}) به‌علاوه حاشیه امن ({}) کافی نیست؛ کار به صف اضافه نشد.",
                    human_bytes(allocatable),
                    human_bytes(total_bytes),
                    human_bytes(safety)
                ));
            }
        }
    }

    let disk_key = physical_disk_key_for(destination_root);
    let source_disk_key = physical_disk_key_for(source_path);
    let request = EnqueueManifestRequest {
        media_id: media_id.to_string(),
        title: title.to_string(),
        drive_id: drive.id.clone(),
        source_path: source_path.to_string_lossy().to_string(),
        destination_root: destination_root.to_string_lossy().to_string(),
        allowed_root: allowed_root.to_string_lossy().to_string(),
        volume_key,
        disk_key,
        source_disk_key,
        mode: mode.to_string(),
        priority: 0,
        source_volume_id,
        destination_volume_id,
        kind: kind.to_string(),
        payload: payload.to_string(),
        entries,
    };
    engine.enqueue_manifest(request).await
}

/// پیش از Retry/Retry Failed، فضای آزاد واقعی Volume منهای رزرو کارهای دیگر
/// دوباره بررسی می‌شود (رزرو تکراری یا نادیده‌گرفتن فضای واقعی مجاز نیست).
pub(crate) async fn ensure_retry_capacity(
    pool: &sqlx::SqlitePool,
    engine: &transfer_engine::TransferEngine,
    job_id: &str,
) -> Result<(), String> {
    let job = engine.get_job(job_id).await?;
    let allowed:String=sqlx::query_scalar("SELECT allowed_root FROM transfer_jobs WHERE id=?")
        .bind(job_id).fetch_one(pool).await.map_err(db_error)?;
    let path = Path::new(&allowed);
    let recorded:Option<String>=sqlx::query_scalar("SELECT volume_guid FROM storage_drives WHERE id=?")
        .bind(&job.drive_id).fetch_optional(pool).await.map_err(db_error)?.flatten();
    if let Some(id) = recorded.filter(|v|!v.trim().is_empty()) {
        let current=disk_identity::probe_root(path).volume_guid.unwrap_or_default();
        if !current.trim_matches('\\').eq_ignore_ascii_case(id.trim_start_matches("vol:").trim_matches('\\')) {
            return Err("هویت هارد مقصد برای تلاش مجدد تأیید نشد.".into());
        }
    }
    if !path.exists() {
        return Err(format!(
            "پوشه مقصد «{}» برای تلاش مجدد در دسترس نیست (هارد آفلاین است؟).",
            job.destination_root
        ));
    }
    // Move روی همان Volume با rename اتمیک نیاز به فضای اضافه ندارد.
    let same_volume_flag: i64 = sqlx::query_scalar(
        "SELECT same_volume FROM transfer_jobs WHERE id = ?",
    )
    .bind(job_id)
    .fetch_optional(pool)
    .await
    .map_err(db_error)?
    .unwrap_or(0);
    if job.mode == "move" && same_volume_flag != 0 {
        return Ok(());
    }
    let volume_key = volume_key_for(path);
    let Some((_capacity, free)) = real_volume_space(path) else {
        return Ok(());
    };
    let reserved = reserved_by_volume(pool).await?;
    let reserved_total = *reserved.get(&volume_key).unwrap_or(&0);
    let own_reserved: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(reserved_bytes), 0) FROM storage_reservations
         WHERE job_id = ? AND state = 'reserved'",
    )
    .bind(job_id)
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    let reserved_others = reserved_total.saturating_sub(own_reserved.max(0) as u64);
    let remaining = job
        .remaining_bytes
        .max(job.total_bytes.saturating_sub(job.copied_bytes));
    let allocatable = free.saturating_sub(reserved_others);
    let safety = safety_margin_bytes(job.total_bytes);
    let needed = remaining.saturating_add(safety);
    if allocatable < needed {
        return Err(format!(
            "فضای قابل تخصیص ({}) برای ادامه این کار ({}) به‌علاوه حاشیه امن ({}) کافی نیست؛ تلاش مجدد انجام نشد.",
            human_bytes(allocatable),
            human_bytes(remaining),
            human_bytes(safety)
        ));
    }
    Ok(())
}

/// پس از بازیابی، هویت هارد مقصد کارهای در انتظار/متوقف را دوباره بررسی می‌کند.
/// اگر هارد جایگزین شده باشد، کار ناموفق می‌شود و رزروش آزاد می‌شود.
pub async fn revalidate_recovered_jobs(
    pool: &sqlx::SqlitePool,
    engine: &transfer_engine::TransferEngine,
) -> Result<u64, String> {
    let rows = sqlx::query(
        "SELECT id, drive_id, allowed_root AS destination_root, volume_key, total_bytes, mode, same_volume FROM transfer_jobs
         WHERE state IN ('queued','paused')",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let mut blocked = 0u64;
    for row in rows.iter() {
        use sqlx::Row;
        let id: String = row.try_get("id").unwrap_or_default();
        let drive_id: String = row.try_get("drive_id").unwrap_or_default();
        let destination_root: String = row.try_get("destination_root").unwrap_or_default();
        let volume_key: String = row.try_get("volume_key").unwrap_or_default();
        let total_bytes: i64 = row.try_get("total_bytes").unwrap_or(0);
        let recorded: Option<String> = sqlx::query_scalar(
            "SELECT volume_guid FROM storage_drives WHERE id = ?",
        )
        .bind(&drive_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?
        .flatten()
        .map(|raw: String| raw.trim().to_string())
        .filter(|raw| !raw.is_empty());
        let Some(recorded_guid) = recorded else {
            continue;
        };
        let path = Path::new(&destination_root);
        let snap = disk_identity::probe_root(path);
        let current_guid = snap.volume_guid.as_deref().unwrap_or_default();
        let same = path.is_dir() && !current_guid.is_empty() && recorded_guid
            .trim_start_matches("vol:")
            .trim_matches('\\')
            .eq_ignore_ascii_case(current_guid.trim_matches('\\'));
        if !same {
            let message = format!(
                "هارد مقصد پس از بازیابی با هارد دیگری جایگزین شده است (ثبت‌شده «{recorded_guid}»، فعلی «{current_guid}»)؛ کار متوقف شد."
            );
            let now = transfer_engine::now_millis();
            sqlx::query(
                "UPDATE transfer_jobs SET state='failed', error=?, message=?, updated_at=?, finished_at=? WHERE id=?",
            )
            .bind(&message)
            .bind(&message)
            .bind(now)
            .bind(now)
            .bind(&id)
            .execute(pool)
            .await
            .map_err(db_error)?;
            let _ = sqlx::query(
                "UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=? AND state='reserved'",
            )
            .bind(now)
            .bind(&id)
            .execute(pool)
            .await;
            blocked += 1;
            continue;
        }

        // Move روی همان Volume با rename اتمیک نیازی به فضای اضافه ندارد.
        let mode: String = row.try_get("mode").unwrap_or_default();
        let same_volume: i64 = row.try_get("same_volume").unwrap_or(0);
        if mode == "move" && same_volume != 0 {
            continue;
        }

        // بازاعتبارسنجی ظرفیت برای کار بازیابی‌شده: اگر فضای آزاد واقعی Volume با
        // احتساب رزروهای دیگر برای ادامه فایل‌های باقی‌مانده + حاشیه امن کافی
        // نباشد، کار پیش از نوشتن متوقف و رزروش آزاد می‌شود.
        if volume_key.trim().is_empty() {
            continue;
        }
        let Some((_capacity, free)) = real_volume_space(path) else {
            continue;
        };
        let reserved = reserved_by_volume(pool).await?;
        let reserved_total = *reserved.get(&volume_key).unwrap_or(&0);
        let own_reserved: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(reserved_bytes), 0) FROM storage_reservations
             WHERE job_id = ? AND state = 'reserved'",
        )
        .bind(&id)
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
        let reserved_others = reserved_total.saturating_sub(own_reserved.max(0) as u64);
        let remaining_files: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM transfer_files
             WHERE job_id = ? AND state NOT IN ('done','skipped')",
        )
        .bind(&id)
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
        let remaining_bytes = (remaining_files.max(0) as u64).min(total_bytes.max(0) as u64);
        let allocatable = free.saturating_sub(reserved_others);
        let safety = safety_margin_bytes(total_bytes.max(0) as u64);
        let needed = remaining_bytes.saturating_add(safety);
        if allocatable < needed {
            let message = format!(
                "پس از بازیابی، فضای قابل تخصیص ({}) برای ادامه این کار ({}) به‌علاوه حاشیه امن ({}) کافی نیست؛ کار متوقف شد و رزرو آزاد شد.",
                human_bytes(allocatable),
                human_bytes(remaining_bytes),
                human_bytes(safety)
            );
            let now = transfer_engine::now_millis();
            sqlx::query(
                "UPDATE transfer_jobs SET state='failed', error=?, message=?, updated_at=?, finished_at=? WHERE id=?",
            )
            .bind(&message)
            .bind(&message)
            .bind(now)
            .bind(now)
            .bind(&id)
            .execute(pool)
            .await
            .map_err(db_error)?;
            let _ = sqlx::query(
                "UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=? AND state='reserved'",
            )
            .bind(now)
            .bind(&id)
            .execute(pool)
            .await;
            blocked += 1;
        }
    }
    let _ = engine;
    Ok(blocked)
}
