//! اجرای خودکار با ویندوز (Autostart).
//!
//! ثبت در Registry توسط `tauri-plugin-autostart` انجام می‌شود و فرانت‌اند فقط
//! وضعیت را می‌خواند یا تغییر می‌دهد؛ هیچ مسیر رجیستری دستی نوشته نمی‌شود.

use tauri_plugin_autostart::ManagerExt;

fn map_error(error: impl std::fmt::Display) -> String {
    format!("مدیریت اجرای خودکار با ویندوز ناموفق بود: {error}")
}

#[tauri::command]
pub fn get_autostart_enabled(app: tauri::AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(map_error)
}

/// فعال/غیرفعال کردن اجرا هنگام روشن شدن ویندوز و برگرداندن وضعیت واقعی سیستم.
#[tauri::command]
pub fn set_autostart_enabled(
    app: tauri::AppHandle,
    enabled: bool,
) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(map_error)?;
    } else {
        manager.disable().map_err(map_error)?;
    }
    manager.is_enabled().map_err(map_error)
}
