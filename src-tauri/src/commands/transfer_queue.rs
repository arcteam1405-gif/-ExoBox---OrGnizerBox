//! فرمان‌های Tauri صف واقعی انتقال — لایه نازک روی `transfer_engine`.

use std::path::{Path, PathBuf};

use tauri::State;
use transfer_engine::{EnqueueRequest, JobView};

use crate::commands::drives::{
    build_plan_for_drive, list_drives_inner, real_volume_space, reserved_by_volume,
    safety_margin_bytes, volume_key_for,
};
use crate::commands::mover::resolve_transfer_source;
use crate::fsutil::{human_bytes, strip_trailing_separators};
use crate::state::{db_error, AppState};

/// افزودن یک کار انتقال واقعی به صف (پس از اعتبارسنجی مسیر، مقصد و فضا).
#[tauri::command]
pub async fn enqueue_transfer_job(
    state: State<'_, AppState>,
    media_id: String,
    drive_id: String,
    delete_source: bool,
    source_path: Option<String>,
    priority: Option<i64>,
) -> Result<JobView, String> {
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let drives = list_drives_inner(&state.pool).await?;
    let drive = drives
        .iter()
        .find(|candidate| candidate.id == drive_id)
        .ok_or_else(|| format!("هارد مقصد با شناسه «{drive_id}» پیدا نشد."))?
        .clone();

    let plan = build_plan_for_drive(&item, &drive);
    let raw_source = resolve_transfer_source(&item, source_path.as_deref().map(Path::new))?;
    let allowed_root = PathBuf::from(strip_trailing_separators(&drive.root_label));
    let destination_root = allowed_root.join(
        plan.relative_folder_path
            .replace('/', std::path::MAIN_SEPARATOR_STR),
    );
    transfer_engine::validate_destination(&raw_source, &destination_root, &allowed_root)?;

    let entries = transfer_engine::scan_source_entries(&raw_source)?;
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

    // اعتبارسنجی ظرفیت با رزروهای فعال همان Volume و حاشیه امن.
    let volume_key = volume_key_for(Path::new(&drive.root_label));
    if let Some((_capacity, free)) = real_volume_space(Path::new(&drive.root_label)) {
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

    let disk_key = transfer_engine::physical_disk_key(&destination_root);
    let source_disk_key = transfer_engine::physical_disk_key(&raw_source);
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
    };
    let job_id = state.transfer.enqueue(request).await?;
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
    state.transfer.retry_job(&job_id).await
}

#[tauri::command]
pub async fn retry_failed_transfer_files(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<u64, String> {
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
