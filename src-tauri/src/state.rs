//! وضعیت مشترک برنامه که در تمام Commandها تزریق می‌شود.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

use sqlx::SqlitePool;

use crate::commands::enrichment::MediaEnrichment;
use crate::commands::extension_bridge::ExtensionServerHandle;
use crate::commands::proxy::ProxyRuntime;

pub struct AppState {
    pub pool: SqlitePool,
    pub app_dir: PathBuf,
    /// کلاینت مستقیم (بدون پروکسی).
    pub http: reqwest::Client,
    pub tmdb_key: RwLock<Option<String>>,
    /// موتور پروکسی محلی VLESS و کلاینت عبوری آن.
    pub proxy: Mutex<ProxyRuntime>,
    /// سرور محلی دریافت داده از افزونه مرورگر.
    pub extension: Mutex<Option<ExtensionServerHandle>>,
    /// کش کوتاه‌مدت نتایج TMDb برای اسکن‌های تکراری.
    pub enrich_cache: RwLock<HashMap<String, MediaEnrichment>>,
    /// شناسه فرایند اسکرپر فیلم‌۲مدیا هنگام اجرا در پس‌زمینه.
    pub f2m_pid: Mutex<Option<u32>>,
    /// موتور صف واقعی انتقال (SQLite + tokio).
    pub transfer: std::sync::Arc<transfer_engine::TransferEngine>,
}

pub fn db_error(error: sqlx::Error) -> String {
    format!("خطای پایگاه‌داده: {error}")
}
