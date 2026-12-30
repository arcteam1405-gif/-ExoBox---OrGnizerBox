//! بارگذاری یک‌جای کل وضعیت پایدار برنامه در شروع اجرا.

use crate::commands::{actors, drives, files, media, site_profiles};
use crate::models::AppSnapshot;
use crate::state::AppState;

#[tauri::command]
pub async fn load_app_snapshot(
    state: tauri::State<'_, AppState>,
) -> Result<AppSnapshot, String> {
    // وضعیت‌های «منتقل‌شده» بدون فایل/پوشه واقعی اصلاح می‌شوند تا کتابخانه
    // هیچ آیتم جعلیِ منتقل‌شده نشان ندهد.
    let _ = files::reconcile_moved_inner(&state.pool).await;

    let mut library = media::fetch_library(&state.pool).await?;
    for item in library.iter_mut() {
        media::apply_safe_classification(item);
    }
    Ok(AppSnapshot {
        library,
        drives: drives::list_drives_inner(&state.pool).await?,
        actors: actors::list_actors_inner(&state.pool).await?,
        site_profiles: site_profiles::list_site_profiles_inner(&state.pool).await?,
    })
}
