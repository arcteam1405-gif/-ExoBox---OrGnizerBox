//! تنظیمات محلی برنامه.
//!
//! کلید TMDB هرگز در فرانت‌اند یا پایگاه‌داده عمومی ذخیره نمی‌شود؛ فقط در
//! `app_data_dir()/settings.json` (یا متغیر محیطی `TMDB_API_KEY`) نگهداری می‌شود
//! و درخواست‌های شبکه تنها از سمت Rust انجام می‌گیرند.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::db_path;
use crate::state::AppState;

pub const SETTINGS_FILE_NAME: &str = "settings.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SettingsFile {
    #[serde(default)]
    pub tmdb_api_key: Option<String>,
    /// کانفیگ VLESS برای موتور پروکسی محلی.
    #[serde(default)]
    pub vless_uri: Option<String>,
    #[serde(default)]
    pub proxy_enabled: Option<bool>,
    #[serde(default)]
    pub proxy_http_port: Option<u16>,
    #[serde(default)]
    pub proxy_socks_port: Option<u16>,
    #[serde(default)]
    pub proxy_core_path: Option<String>,
    /// مسیر پراکسی اختصاصی هر سایت (کلید: شناسه سایت مثل zarfilm).
    #[serde(default)]
    pub site_proxies: std::collections::HashMap<String, String>,
    /// استفاده از پروکسی محلی برنامه فقط برای زرفیلم.
    #[serde(default)]
    pub zarfilm_proxy_enabled: Option<bool>,
    /// مسیر yt-dlp در صورت نصب دستی.
    #[serde(default)]
    pub ytdlp_path: Option<String>,
    /// توکن پل افزونه مرورگر.
    #[serde(default)]
    pub extension_token: Option<String>,
    #[serde(default)]
    pub extension_port: Option<u16>,
    /// پوشه‌ی ریشه‌ی داده‌های کاتالوگ (دیتابیس، پوستر، بنر، تریلر).
    /// خالی/None یعنی پوشه‌ی پیش‌فرض `app_dir/catalog`. با تغییر این مسیر،
    /// کل آرشیو قابل جابه‌جایی است چون مسیرهای داخل دیتابیس نسبی‌اند.
    #[serde(default)]
    pub storage_dir: Option<String>,
    /// شناسه پایدار Volume (Volume GUID/Serial) درایوی که `storage_dir` روی آن
    /// است؛ برای تشخیص تعویض حرف درایو یا هارد دیگر. فقط با انتخاب/تأیید کاربر ثبت می‌شود.
    #[serde(default)]
    pub storage_volume_id: Option<String>,
}

/// ریشه‌ی ذخیره‌سازی کاتالوگ (مطلق).
pub fn catalog_storage_dir(app_data_dir: &Path, settings: &SettingsFile) -> PathBuf {
    match settings.storage_dir.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => {
            let path = PathBuf::from(raw);
            if path.is_absolute() {
                path
            } else {
                app_data_dir.join(path)
            }
        }
        _ => app_data_dir.join("catalog"),
    }
}

pub fn settings_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(SETTINGS_FILE_NAME)
}

pub fn load_settings(app_data_dir: &Path) -> SettingsFile {
    std::fs::read_to_string(settings_path(app_data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str::<SettingsFile>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_settings(app_data_dir: &Path, settings: &SettingsFile) -> Result<(), String> {
    std::fs::create_dir_all(app_data_dir)
        .map_err(|error| format!("ساخت پوشه تنظیمات ناموفق بود: {error}"))?;
    let raw = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("سریال‌سازی تنظیمات ناموفق بود: {error}"))?;

    // نوشتن در فایل موقت و سپس جایگزینی: اگر نوشتن نیمه‌کاره بماند، کلید قبلی حفظ می‌شود.
    let target = settings_path(app_data_dir);
    let temporary = app_data_dir.join(format!("{SETTINGS_FILE_NAME}.{}.tmp", uuid::Uuid::new_v4()));
    std::fs::write(&temporary, raw)
        .map_err(|error| format!("نوشتن فایل تنظیمات ناموفق بود: {error}"))?;
    std::fs::rename(&temporary, &target).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        format!("جایگزینی فایل تنظیمات ناموفق بود: {error}")
    })
}

pub fn env_tmdb_key() -> Option<String> {
    std::env::var("TMDB_API_KEY")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && value != "MY_TMDB_API_KEY")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub app_dir: String,
    pub database_path: String,
    pub settings_path: String,
}

#[tauri::command]
pub fn set_tmdb_api_key(
    state: tauri::State<'_, AppState>,
    api_key: String,
) -> Result<bool, String> {
    let cleaned = api_key.trim().to_string();
    let mut settings = load_settings(&state.app_dir);
    settings.tmdb_api_key = if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.clone())
    };
    save_settings(&state.app_dir, &settings)?;

    if let Ok(mut guard) = state.tmdb_key.write() {
        *guard = settings.tmdb_api_key.clone();
    }

    Ok(settings.tmdb_api_key.is_some())
}

#[tauri::command]
pub fn get_app_paths(state: tauri::State<'_, AppState>) -> Result<AppPaths, String> {
    Ok(AppPaths {
        app_dir: state.app_dir.to_string_lossy().to_string(),
        database_path: db_path(&state.app_dir).to_string_lossy().to_string(),
        settings_path: settings_path(&state.app_dir).to_string_lossy().to_string(),
    })
}
