//! موتور صف واقعی انتقال فایل — پایدار در SQLite، قابل بازیابی پس از قطع.
//!
//! این crate هیچ وابستگی به Tauri ندارد تا بتوان آن را جدا از پنجره برنامه
//! ساخت و آزمایش کرد. لایه Tauri فقط فرمان‌ها و ثبت نهایی (sidecar/پایگاه‌داده
//! آرشیو) را از طریق `FinalizeFn` به موتور وصل می‌کند.
//!
//! قواعد کلیدی:
//! * وضعیت هر کار و هر فایل در SQLite نگه‌داری می‌شود.
//! * فایل مقصد فقط پس از نوشتن در فایل موقت اختصاصی، `sync_all`، بررسی اندازه و
//!   SHA-256 مستقل، با تغییر نام ساخته می‌شود.
//! * حذف مبدأ (حالت move) فقط پس از تأیید همه فایل‌ها و موفقیت ثبت نهایی انجام
//!   می‌شود؛ هر فایل پیش از حذف دوباره بررسی می‌شود.
//! * فایل موقت باقی‌مانده از قطع برنامه خودکار حذف نمی‌شود؛ برای ادامه یا بازبینی
//!   نگه داشته می‌شود.
//! * هم‌زمانی بر اساس کلید دیسک فیزیکی است: هر دیسک مقصد حداکثر یک کار فعال
//!   دارد و دیسک‌های مستقل موازی اجرا می‌شوند.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{broadcast, Notify};

pub mod schema;

const READ_CHUNK: usize = 1024 * 1024;

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// انواع عمومی
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct FaultMode {
    /// پس از نوشتن این تعداد بایت، نوشتن با پیام داده‌شده شکست می‌خورد (یک‌بار).
    pub after_bytes: u64,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// حداکثر کارهای فعال هم‌زمان در کل صف.
    pub max_parallel_jobs: usize,
    /// حداکثر کار فعال روی هر دیسک فیزیکی مقصد (کنترل فشار HDD).
    pub max_jobs_per_destination_disk: usize,
    /// حداکثر کار فعال روی هر دیسک فیزیکی مبدأ (کنترل فشار خواندن HDD).
    pub max_jobs_per_source_disk: usize,
    /// اندازه ثابت بافر هر کار فعال (RAM محدود).
    pub buffer_bytes: usize,
    /// محدودسازی سرعت فقط برای آزمایش‌ها (None در برنامه واقعی).
    pub throttle_bytes_per_second: Option<u64>,
    /// فاصله نوشتن پیشرفت در SQLite.
    pub progress_db_interval_ms: u64,
    /// فاصله انتشار رویداد پیشرفت.
    pub progress_event_interval_ms: u64,
    /// تزریق خطای آزمایشی.
    pub fault: Option<FaultMode>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            max_parallel_jobs: 3,
            max_jobs_per_destination_disk: 1,
            max_jobs_per_source_disk: 1,
            buffer_bytes: READ_CHUNK,
            throttle_bytes_per_second: None,
            progress_db_interval_ms: 256,
            progress_event_interval_ms: 120,
            fault: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueRequest {
    pub media_id: String,
    #[serde(default)]
    pub title: String,
    pub drive_id: String,
    pub source_path: String,
    pub destination_root: String,
    pub allowed_root: String,
    #[serde(default)]
    pub volume_key: String,
    pub disk_key: String,
    #[serde(default)]
    pub source_disk_key: String,
    /// `move` یا `copy_only`
    pub mode: String,
    #[serde(default)]
    pub priority: i64,
    /// Stable identity of the source volume (from the host). When both source
    /// and destination identities are present and equal for a `move` job, the
    /// engine renames atomically instead of copying and trashing the source.
    #[serde(default)]
    pub source_volume_id: String,
    #[serde(default)]
    pub destination_volume_id: String,
}

/// یک فایل صریح در Manifest انتقال (برای انواع کار تخصصی).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub source_path: String,
    /// مسیر نسبی مقصد نسبت به `destination_root` (با `/`).
    pub relative_path: String,
}

/// درخواست کار از نوع Manifest: نقشه «مبدأ ← مقصد» صریح است و موتور همان
/// موتور واحد است (فقط منبع فایل‌ها از اسکن پوشه به فهرست صریح تغییر می‌کند).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueManifestRequest {
    pub media_id: String,
    #[serde(default)]
    pub title: String,
    pub drive_id: String,
    /// مسیر مبدأ برای گزارش و پاک‌سازی پوشه خالی پس از انتقال.
    pub source_path: String,
    pub destination_root: String,
    pub allowed_root: String,
    #[serde(default)]
    pub volume_key: String,
    pub disk_key: String,
    #[serde(default)]
    pub source_disk_key: String,
    /// `move` یا `copy_only`
    pub mode: String,
    #[serde(default)]
    pub priority: i64,
    /// Stable identity of the source volume (from the host).
    #[serde(default)]
    pub source_volume_id: String,
    #[serde(default)]
    pub destination_volume_id: String,
    /// نوع تخصصی کار: `media` (پیش‌فرض)، `add_episodes`، `inbox`
    #[serde(default = "default_job_kind")]
    pub kind: String,
    /// داده تکمیلی ثبت نهایی (JSON؛ برای Inbox مثلاً اثر برای فایل‌های جانبی)
    #[serde(default)]
    pub payload: String,
    pub entries: Vec<ManifestEntry>,
}

fn default_job_kind() -> String {
    "media".to_string()
}

/// Same-volume rename is used only for `move` jobs where the host supplied
/// two confirmed and equal volume identities. Missing or unconfirmed
/// identities never count as the same volume (the safe copy path is used).
fn request_same_volume(mode: &str, source_volume_id: &str, destination_volume_id: &str) -> bool {
    mode == "move"
        && !source_volume_id.trim().is_empty()
        && !destination_volume_id.trim().is_empty()
        && source_volume_id
            .trim()
            .eq_ignore_ascii_case(destination_volume_id.trim())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: String,
    pub media_id: String,
    pub title: String,
    pub drive_id: String,
    pub mode: String,
    pub kind: String,
    pub priority: i64,
    pub state: String,
    pub message: String,
    pub error: String,
    pub source_path: String,
    pub destination_root: String,
    pub disk_key: String,
    pub current_file: String,
    pub total_bytes: u64,
    pub copied_bytes: u64,
    pub remaining_bytes: u64,
    pub percent: f64,
    pub speed_bps: f64,
    pub eta_seconds: u64,
    pub files_total: u64,
    pub files_done: u64,
    pub files_failed: u64,
    pub files_skipped: u64,
    pub attempts: u64,
    pub finalized: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferEvent {
    pub kind: String,
    pub job: JobView,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryReport {
    pub interrupted_jobs: u64,
    pub resuming_files: u64,
    pub verified_files_kept: u64,
    pub leftover_temp_files: Vec<String>,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CopyStats {
    pub files_copied: u64,
    pub files_reused_verified: u64,
    pub files_failed: u64,
    pub files_skipped: u64,
    pub bytes_copied: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizeContext {
    pub job_id: String,
    pub media_id: String,
    pub title: String,
    pub drive_id: String,
    pub mode: String,
    pub kind: String,
    pub payload: String,
    pub source_path: String,
    pub destination_root: String,
    pub relative_files: Vec<String>,
    pub already_finalized: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizeResult {
    pub message: String,
    pub warnings: Vec<String>,
}

pub type FinalizeFuture = Pin<Box<dyn Future<Output = Result<FinalizeResult, String>> + Send>>;
pub type FinalizeFn = Arc<dyn Fn(FinalizeContext) -> FinalizeFuture + Send + Sync>;

/// Verified source file handed to the Trash handler after the destination copy
/// is finalized. The handler must move the source to the internal Trash and
/// keep the original untouched on failure.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashContext {
    pub job_id: String,
    pub media_id: String,
    pub title: String,
    pub drive_id: String,
    pub kind: String,
    pub source_path: String,
    pub destination_path: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashResult {
    pub trash_item_id: String,
    pub trashed_path: String,
}

pub type TrashFuture = Pin<Box<dyn Future<Output = Result<TrashResult, String>> + Send>>;
pub type TrashFn = Arc<dyn Fn(TrashContext) -> TrashFuture + Send + Sync>;

// ---------------------------------------------------------------------------
// ردیف‌های داخلی
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct JobRow {
    id: String,
    media_id: String,
    title: String,
    drive_id: String,
    source_path: String,
    destination_root: String,
    allowed_root: String,
    volume_key: String,
    disk_key: String,
    source_disk_key: String,
    mode: String,
    same_volume: bool,
    kind: String,
    payload: String,
    priority: i64,
    state: String,
    message: String,
    error: String,
    current_file: String,
    total_bytes: u64,
    copied_bytes: u64,
    files_total: u64,
    files_done: u64,
    files_failed: u64,
    finalized: bool,
    speed_bps: f64,
    attempts: u64,
    created_at: i64,
    updated_at: i64,
    started_at: Option<i64>,
    finished_at: Option<i64>,
}

#[derive(Debug, Clone)]
struct FileRow {
    id: i64,
    job_id: String,
    relative_path: String,
    source_path: String,
    destination_path: String,
    size_bytes: u64,
    sha256: String,
    state: String,
    copied_bytes: u64,
    temp_path: String,
    attempts: u64,
    error: String,
}

fn job_from_row(row: &SqliteRow) -> JobRow {
    let g = |name: &str| row.try_get::<i64, _>(name).unwrap_or(0).max(0) as u64;
    let gs = |name: &str| row.try_get::<String, _>(name).unwrap_or_default();
    let gi = |name: &str| row.try_get::<i64, _>(name).unwrap_or(0);
    JobRow {
        id: gs("id"),
        media_id: gs("media_id"),
        title: gs("title"),
        drive_id: gs("drive_id"),
        source_path: gs("source_path"),
        destination_root: gs("destination_root"),
        allowed_root: gs("allowed_root"),
        volume_key: gs("volume_key"),
        disk_key: gs("disk_key"),
        source_disk_key: gs("source_disk_key"),
        mode: gs("mode"),
        same_volume: gi("same_volume") != 0,
        kind: {
            let kind: String = row.try_get("kind").unwrap_or_default();
            if kind.trim().is_empty() {
                "media".to_string()
            } else {
                kind
            }
        },
        payload: gs("payload"),
        priority: gi("priority"),
        state: gs("state"),
        message: gs("message"),
        error: gs("error"),
        current_file: gs("current_file"),
        total_bytes: g("total_bytes"),
        copied_bytes: g("copied_bytes"),
        files_total: g("files_total"),
        files_done: g("files_done"),
        files_failed: g("files_failed"),
        finalized: gi("finalized") != 0,
        speed_bps: row.try_get::<f64, _>("speed_bps").unwrap_or(0.0),
        attempts: g("attempts"),
        created_at: gi("created_at"),
        updated_at: gi("updated_at"),
        started_at: row.try_get::<Option<i64>, _>("started_at").ok().flatten(),
        finished_at: row.try_get::<Option<i64>, _>("finished_at").ok().flatten(),
    }
}

fn file_from_row(row: &SqliteRow) -> FileRow {
    let g = |name: &str| row.try_get::<i64, _>(name).unwrap_or(0).max(0) as u64;
    let gs = |name: &str| row.try_get::<String, _>(name).unwrap_or_default();
    FileRow {
        id: row.try_get::<i64, _>("id").unwrap_or(0),
        job_id: gs("job_id"),
        relative_path: gs("relative_path"),
        source_path: gs("source_path"),
        destination_path: gs("destination_path"),
        size_bytes: g("size_bytes"),
        sha256: gs("sha256"),
        state: gs("state"),
        copied_bytes: g("copied_bytes"),
        temp_path: gs("temp_path"),
        attempts: g("attempts"),
        error: gs("error"),
    }
}

fn job_view(job: &JobRow, files_skipped: u64) -> JobView {
    let total = job.total_bytes;
    let copied = job.copied_bytes.min(total).max(0);
    let remaining = total.saturating_sub(copied);
    let percent = if total == 0 {
        if job.state == "completed" {
            100.0
        } else {
            0.0
        }
    } else {
        (copied as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
    };
    let speed = job_speed(job);
    let eta = if speed > 1.0 {
        (remaining as f64 / speed).ceil().max(0.0) as u64
    } else {
        0
    };
    JobView {
        id: job.id.clone(),
        media_id: job.media_id.clone(),
        title: job.title.clone(),
        drive_id: job.drive_id.clone(),
        mode: job.mode.clone(),
        kind: job.kind.clone(),
        priority: job.priority,
        state: job.state.clone(),
        message: job.message.clone(),
        error: job.error.clone(),
        source_path: job.source_path.clone(),
        destination_root: job.destination_root.clone(),
        disk_key: job.disk_key.clone(),
        current_file: job.current_file.clone(),
        total_bytes: total,
        copied_bytes: copied,
        remaining_bytes: remaining,
        percent: (percent * 10.0).round() / 10.0,
        speed_bps: speed,
        eta_seconds: eta,
        files_total: job.files_total,
        files_done: job.files_done,
        files_failed: job.files_failed,
        files_skipped,
        attempts: job.attempts,
        finalized: job.finalized,
        created_at: job.created_at,
        updated_at: job.updated_at,
        started_at: job.started_at,
        finished_at: job.finished_at,
    }
}

fn job_speed(job: &JobRow) -> f64 {
    if job.speed_bps.is_finite() && job.speed_bps > 0.0 {
        job.speed_bps
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// کنترل‌های درون‌حافظه‌ای
// ---------------------------------------------------------------------------

#[derive(Default)]
struct JobCtl {
    pause: AtomicBool,
    cancel: AtomicBool,
    skip_job: AtomicBool,
    skip_file: AtomicBool,
}

struct Inner {
    pool: SqlitePool,
    config: EngineConfig,
    finalizer: RwLock<Option<FinalizeFn>>,
    trash: RwLock<Option<TrashFn>>,
    events: broadcast::Sender<TransferEvent>,
    wake: Notify,
    active: Mutex<HashMap<String, String>>, // job_id -> disk_key
    controls: Mutex<HashMap<String, Arc<JobCtl>>>,
    stop: AtomicBool,
    fault_fired: AtomicBool,
    stats: Mutex<CopyStats>,
    throttle: AtomicU64,
}

pub struct TransferEngine {
    inner: Arc<Inner>,
}

impl Clone for TransferEngine {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl TransferEngine {
    pub fn new(pool: SqlitePool, config: EngineConfig) -> Self {
        let (events, _) = broadcast::channel(256);
        let throttle = config.throttle_bytes_per_second.unwrap_or(0);
        Self {
            inner: Arc::new(Inner {
                pool,
                config,
                finalizer: RwLock::new(None),
                trash: RwLock::new(None),
                events,
                wake: Notify::new(),
                active: Mutex::new(HashMap::new()),
                controls: Mutex::new(HashMap::new()),
                stop: AtomicBool::new(false),
                fault_fired: AtomicBool::new(false),
                stats: Mutex::new(CopyStats::default()),
                throttle: AtomicU64::new(throttle),
            }),
        }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.inner.pool
    }

    pub fn set_finalizer(&self, finalizer: FinalizeFn) {
        if let Ok(mut guard) = self.inner.finalizer.write() {
            *guard = Some(finalizer);
        }
    }

    /// Register the internal Trash handler. When set, a Move operation moves
    /// the verified source file into the Trash instead of deleting it.
    pub fn set_trash_handler(&self, handler: TrashFn) {
        if let Ok(mut guard) = self.inner.trash.write() {
            *guard = Some(handler);
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<TransferEvent> {
        self.inner.events.subscribe()
    }

    pub fn stats(&self) -> CopyStats {
        self.inner
            .stats
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn reset_stats(&self) {
        if let Ok(mut guard) = self.inner.stats.lock() {
            *guard = CopyStats::default();
        }
    }

    pub fn clear_fault(&self) {
        self.inner.fault_fired.store(false, Ordering::SeqCst);
    }

    pub fn set_throttle(&self, bytes_per_second: Option<u64>) {
        self.inner
            .throttle
            .store(bytes_per_second.unwrap_or(0), Ordering::SeqCst);
    }

    // -----------------------------------------------------------------------
    // بازیابی پس از قطع
    // -----------------------------------------------------------------------

    pub async fn recover(&self) -> Result<RecoveryReport, String> {
        schema::ensure(&self.inner.pool).await?;
        let now = now_millis();
        let mut report = RecoveryReport::default();

        let running: Vec<JobRow> = sqlx::query(
            "SELECT * FROM transfer_jobs WHERE state IN ('running','finalizing','cancelling')",
        )
        .fetch_all(&self.inner.pool)
        .await
        .map_err(db_err)?
        .iter()
        .map(job_from_row)
        .collect();

        for job in running.iter() {
            if job.state == "cancelling" {
                sqlx::query(
                    "UPDATE transfer_jobs SET state='cancelled', error='لغو توسط کاربر', updated_at=?, finished_at=? WHERE id=?",
                )
                .bind(now)
                .bind(now)
                .bind(&job.id)
                .execute(&self.inner.pool)
                .await
                .map_err(db_err)?;
                sqlx::query(
                    "UPDATE transfer_files SET state='pending', updated_at=? WHERE job_id=? AND state IN ('copying','verifying')",
                )
                .bind(now)
                .bind(&job.id)
                .execute(&self.inner.pool)
                .await
                .map_err(db_err)?;
                continue;
            }
            let message = if job.finalized {
                "بازیابی پس از قطع برنامه: ثبت نهایی انجام شده بود؛ بررسی و ادامه حذف مبدأ"
            } else {
                "بازیابی پس از قطع برنامه: کار نیمه‌تمام شناسایی شد و از محل تأییدشده ادامه می‌یابد"
            };
            sqlx::query(
                "UPDATE transfer_jobs SET state='queued', message=?, updated_at=?, finished_at=NULL WHERE id=?",
            )
            .bind(message)
            .bind(now)
            .bind(&job.id)
            .execute(&self.inner.pool)
            .await
            .map_err(db_err)?;
            report.interrupted_jobs += 1;
            report.messages.push(format!(
                "کار {} («{}») از وضعیت {} به صف بازیابی برگشت.",
                job.id, job.title, job.state
            ));

            // فایل‌های در حال کپی/بررسی به pending برمی‌گردند و فایل موقت‌شان حفظ می‌شود.
            let copying: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM transfer_files WHERE job_id=? AND state IN ('copying','verifying')",
            )
            .bind(&job.id)
            .fetch_one(&self.inner.pool)
            .await
            .map_err(db_err)?;
            report.resuming_files += copying.max(0) as u64;
            sqlx::query(
                "UPDATE transfer_files SET state='pending', error='بازیابی پس از قطع برنامه؛ فایل موقت حفظ شد', updated_at=?
                 WHERE job_id=? AND state IN ('copying','verifying')",
            )
            .bind(now)
            .bind(&job.id)
            .execute(&self.inner.pool)
            .await
            .map_err(db_err)?;

            let done: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM transfer_files WHERE job_id=? AND state='done'",
            )
            .bind(&job.id)
            .fetch_one(&self.inner.pool)
            .await
            .map_err(db_err)?;
            report.verified_files_kept += done.max(0) as u64;

            // فایل‌های موقت باقی‌مانده فقط شناسایی می‌شوند؛ هرگز حذف نمی‌شوند.
            let files: Vec<FileRow> = sqlx::query("SELECT * FROM transfer_files WHERE job_id=?")
                .bind(&job.id)
                .fetch_all(&self.inner.pool)
                .await
                .map_err(db_err)?
                .iter()
                .map(file_from_row)
                .collect();
            for file in files.iter() {
                if !file.temp_path.is_empty() && Path::new(&file.temp_path).exists() {
                    report.leftover_temp_files.push(file.temp_path.clone());
                } else if let Some(found) = find_temp_for(&file.destination_path) {
                    report.leftover_temp_files.push(found);
                }
            }
        }

        // تطبیق رزروها با وضعیت واقعی کارها: رزرو کارهای پایانی‌یافته آزاد و
        // رزرو کارهای فعال/متوقف که به اشتباه آزاد شده‌اند دوباره فعال می‌شود.
        release_terminal_reservations(&self.inner.pool, now).await?;

        // فایل‌های موقت بی‌صاحب در پوشه مقصد و ریشه مجاز کارهای ناتمام شناسایی
        // می‌شوند (بدون حذف).
        let roots: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT destination_root FROM transfer_jobs WHERE state IN ('queued','paused','failed','cancelled','skipped')",
        )
        .fetch_all(&self.inner.pool)
        .await
        .map_err(db_err)?;
        let allowed_roots: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT allowed_root FROM transfer_jobs WHERE state IN ('queued','paused','failed','cancelled','skipped')",
        )
        .fetch_all(&self.inner.pool)
        .await
        .map_err(db_err)?;
        for root in roots.iter().chain(allowed_roots.iter()) {
            collect_orphan_parts(Path::new(root), &mut report.leftover_temp_files);
        }
        report.leftover_temp_files.sort();
        report.leftover_temp_files.dedup();
        if !report.leftover_temp_files.is_empty() {
            report.messages.push(format!(
                "{} فایل موقت باقی‌مانده شناسایی شد؛ هیچ فایل مشکوکی خودکار حذف نشد.",
                report.leftover_temp_files.len()
            ));
        }
        Ok(report)
    }

    /// اجرای موتور در پس‌زمینه (idempotent).
    pub fn start(&self) {
        let engine = self.clone();
        tokio::spawn(async move {
            loop {
                if engine.inner.stop.load(Ordering::SeqCst) {
                    break;
                }
                if let Err(error) = engine.tick().await {
                    eprintln!("[transfer-queue] tick error: {error}");
                }
                let has_active = engine.has_active();
                if has_active {
                    let notified = engine.inner.wake.notified();
                    tokio::select! {
                        _ = notified => {},
                        _ = tokio::time::sleep(Duration::from_millis(250)) => {},
                    }
                } else {
                    let notified = engine.inner.wake.notified();
                    tokio::select! {
                        _ = notified => {},
                        _ = tokio::time::sleep(Duration::from_millis(750)) => {},
                    }
                }
            }
        });
    }

    pub fn shutdown(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        self.inner.wake.notify_waiters();
    }

    pub fn wake(&self) {
        self.inner.wake.notify_waiters();
    }

    fn has_active(&self) -> bool {
        self.inner
            .active
            .lock()
            .map(|g| !g.is_empty())
            .unwrap_or(false)
    }

    // -----------------------------------------------------------------------
    // صف‌گذاری
    // -----------------------------------------------------------------------

    pub async fn enqueue(&self, request: EnqueueRequest) -> Result<String, String> {
        self.enqueue_previewed(request,None).await
    }

    pub async fn enqueue_previewed(&self, request: EnqueueRequest, subtitles:Option<&[String]>) -> Result<String, String> {
        let mode = match request.mode.as_str() {
            "move" | "copy_only" => request.mode.clone(),
            other => return Err(format!("حالت انتقال نامعتبر است: {other}")),
        };
        let source = PathBuf::from(&request.source_path);
        let destination_root = PathBuf::from(&request.destination_root);
        let allowed_root = PathBuf::from(&request.allowed_root);
        // Source existence is validated by the command layer before enqueue and
        // re-validated by source_check_before_start before any byte is written.
        // Do not reject here: previewed sources can be directories, and a path
        // created later must fail as needs_review at execution, not at enqueue.
        let entries = preview_entries(&source,subtitles)?;
        validate_destination(&source, &destination_root, &allowed_root)?;
        let total_bytes: u64 = entries.iter().map(|e| e.size).sum();
        let same_volume = request_same_volume(
            &mode,
            &request.source_volume_id,
            &request.destination_volume_id,
        );
        // Atomic rename on the same volume needs no extra free space.
        let reservation_bytes: i64 = if same_volume {
            0
        } else {
            total_bytes as i64
        };
        let job_id = format!("job-{}", uuid::Uuid::new_v4());
        let now = now_millis();

        let mut tx = self.inner.pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_err)?;
        let duplicate:i64=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM transfer_jobs
            WHERE media_id=? AND drive_id=? AND mode=? AND source_path=? COLLATE NOCASE
            AND destination_root=? COLLATE NOCASE AND state IN ('queued','running','paused','finalizing'))")
            .bind(&request.media_id).bind(&request.drive_id).bind(&mode).bind(&request.source_path)
            .bind(&request.destination_root).fetch_one(&mut *tx).await.map_err(db_err)?;
        if duplicate!=0 {return Err("درخواست تکراری در صف فعال است.".into());}
        sqlx::query(
            "INSERT INTO transfer_jobs
             (id, media_id, title, drive_id, source_path, destination_root, allowed_root,
              volume_key, disk_key, source_disk_key, mode, same_volume, priority, state, message, error,
              current_file, total_bytes, copied_bytes, files_total, files_done, files_failed,
              finalized, attempts, created_at, updated_at)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?, 'queued', '', '', '', ?, 0, ?, 0, 0, 0, 0, ?, ?)",
        )
        .bind(&job_id)
        .bind(&request.media_id)
        .bind(&request.title)
        .bind(&request.drive_id)
        .bind(&request.source_path)
        .bind(&request.destination_root)
        .bind(&request.allowed_root)
        .bind(&request.volume_key)
        .bind(&request.disk_key)
        .bind(&request.source_disk_key)
        .bind(&mode)
        .bind(if same_volume { 1i64 } else { 0i64 })
        .bind(request.priority)
        .bind(total_bytes as i64)
        .bind(entries.len() as i64)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

        for entry in entries.iter() {
            let destination = destination_root.join(
                entry
                    .relative
                    .replace('/', std::path::MAIN_SEPARATOR_STR),
            );
            sqlx::query(
                "INSERT INTO transfer_files
                 (job_id, relative_path, source_path, destination_path, size_bytes, sha256, state,
                  copied_bytes, temp_path, attempts, error, updated_at)
                 VALUES (?,?,?,?,?, '', 'pending', 0, '', 0, '', ?)",
            )
            .bind(&job_id)
            .bind(&entry.relative)
            .bind(entry.source.to_string_lossy().to_string())
            .bind(destination.to_string_lossy().to_string())
            .bind(entry.size as i64)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        if !request.volume_key.is_empty() {
            sqlx::query(
                "INSERT INTO storage_reservations
                 (job_id, volume_key, drive_id, media_id, reserved_bytes, state, created_at, updated_at)
                 VALUES (?,?,?,?,?, 'reserved', ?, ?)
                 ON CONFLICT(job_id) DO UPDATE SET reserved_bytes=excluded.reserved_bytes, state='reserved', updated_at=excluded.updated_at",
            )
            .bind(&job_id)
            .bind(&request.volume_key)
            .bind(&request.drive_id)
            .bind(&request.media_id)
            .bind(reservation_bytes)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;
        self.emit_job(&job_id).await;
        self.wake();
        Ok(job_id)
    }

    /// صف‌گذاری کار با Manifest صریح (افزودن قسمت جدید، Inbox).
    /// همان جدول‌ها، همان رزرو، همان کپی تأییدشده و همان ثبت نهایی موتور.
    pub async fn enqueue_manifest(&self, request: EnqueueManifestRequest) -> Result<String, String> {
        schema::ensure(&self.inner.pool).await?;
        let mode = match request.mode.as_str() {
            "move" | "copy_only" => request.mode.clone(),
            other => return Err(format!("حالت انتقال نامعتبر است: {other}")),
        };
        let kind = if request.kind.trim().is_empty() {
            "media".to_string()
        } else {
            request.kind.clone()
        };
        if request.entries.is_empty() {
            return Err("هیچ فایلی برای انتقال مشخص نشده است.".to_string());
        }
        let source_root = PathBuf::from(&request.source_path);
        let destination_root = PathBuf::from(&request.destination_root);
        let allowed_root = PathBuf::from(&request.allowed_root);
        validate_destination(&source_root, &destination_root, &allowed_root)?;

        let mut seen: HashSet<String> = HashSet::new();
        let mut files: Vec<(ManifestEntry, PathBuf, u64)> = Vec::with_capacity(request.entries.len());
        for entry in request.entries.iter() {
            let relative = entry.relative_path.replace('\\', "/");
            let clean = relative.trim().trim_start_matches('/').to_string();
            if clean.is_empty() {
                return Err("مسیر نسبی مقصد در Manifest خالی است.".to_string());
            }
            if Path::new(&clean).is_absolute()
                || clean
                    .split('/')
                    .any(|part| part.is_empty() || part == "." || part == ".." || part.contains(':'))
            {
                return Err(format!("مسیر نسبی مقصد نامعتبر است: {}", entry.relative_path));
            }
            if !seen.insert(clean.to_lowercase()) {
                return Err(format!("فایل تکراری در Manifest وجود دارد: {clean}"));
            }
            let source = PathBuf::from(&entry.source_path);
            if !source.is_file() {
                return Err(format!(
                    "فایل مبدأ در دسترس نیست: {} ؛ این کار نیازمند بررسی است و به صف اضافه نشد.",
                    source.display()
                ));
            }
            let size = tokio::fs::metadata(&source)
                .await
                .map_err(|error| format!("خواندن حجم فایل مبدأ ناموفق بود (نیازمند بررسی): {error}"))?
                .len();
            let destination = destination_root.join(clean.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !destination.starts_with(&destination_root) {
                return Err(format!("مسیر مقصد خارج از پوشه مقصد است: {clean}"));
            }
            files.push((
                ManifestEntry {
                    source_path: source.to_string_lossy().to_string(),
                    relative_path: clean,
                },
                destination,
                size,
            ));
        }

        let total_bytes: u64 = files.iter().map(|(_, _, size)| *size).sum();
        let same_volume = request_same_volume(
            &mode,
            &request.source_volume_id,
            &request.destination_volume_id,
        );
        // Atomic rename on the same volume needs no extra free space.
        let reservation_bytes: i64 = if same_volume {
            0
        } else {
            total_bytes as i64
        };
        let job_id = format!("job-{}", uuid::Uuid::new_v4());
        let now = now_millis();
        let mut tx = self.inner.pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_err)?;
        let duplicate:i64=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM transfer_jobs
            WHERE media_id=? AND drive_id=? AND mode=? AND source_path=? COLLATE NOCASE
            AND destination_root=? COLLATE NOCASE AND state IN ('queued','running','paused','finalizing'))")
            .bind(&request.media_id).bind(&request.drive_id).bind(&mode).bind(&request.source_path)
            .bind(&request.destination_root).fetch_one(&mut *tx).await.map_err(db_err)?;
        if duplicate!=0 {return Err("درخواست تکراری در صف فعال است.".into());}
        sqlx::query(
            "INSERT INTO transfer_jobs
             (id, media_id, title, drive_id, source_path, destination_root, allowed_root,
              volume_key, disk_key, source_disk_key, mode, same_volume, kind, payload, priority, state,
              message, error, current_file, total_bytes, copied_bytes, files_total, files_done,
              files_failed, finalized, attempts, created_at, updated_at)
             VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?, 'queued', '', '', '', ?, 0, ?, 0, 0, 0, 0, ?, ?)",
        )
        .bind(&job_id)
        .bind(&request.media_id)
        .bind(&request.title)
        .bind(&request.drive_id)
        .bind(&request.source_path)
        .bind(&request.destination_root)
        .bind(&request.allowed_root)
        .bind(&request.volume_key)
        .bind(&request.disk_key)
        .bind(&request.source_disk_key)
        .bind(&mode)
        .bind(if same_volume { 1i64 } else { 0i64 })
        .bind(&kind)
        .bind(&request.payload)
        .bind(request.priority)
        .bind(total_bytes as i64)
        .bind(files.len() as i64)
        .bind(now)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

        for (entry, destination, size) in files.iter() {
            sqlx::query(
                "INSERT INTO transfer_files
                 (job_id, relative_path, source_path, destination_path, size_bytes, sha256, state,
                  copied_bytes, temp_path, attempts, error, updated_at)
                 VALUES (?,?,?,?,?, '', 'pending', 0, '', 0, '', ?)",
            )
            .bind(&job_id)
            .bind(&entry.relative_path)
            .bind(&entry.source_path)
            .bind(destination.to_string_lossy().to_string())
            .bind(*size as i64)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        if !request.volume_key.is_empty() {
            sqlx::query(
                "INSERT INTO storage_reservations
                 (job_id, volume_key, drive_id, media_id, reserved_bytes, state, created_at, updated_at)
                 VALUES (?,?,?,?,?, 'reserved', ?, ?)
                 ON CONFLICT(job_id) DO UPDATE SET reserved_bytes=excluded.reserved_bytes, state='reserved', updated_at=excluded.updated_at",
            )
            .bind(&job_id)
            .bind(&request.volume_key)
            .bind(&request.drive_id)
            .bind(&request.media_id)
            .bind(reservation_bytes)
            .bind(now)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;
        self.emit_job(&job_id).await;
        self.wake();
        Ok(job_id)
    }

    /// انتظار تا پایان کار (برای فرمان‌های همگام مانند افزودن قسمت و Inbox).
    pub async fn wait_terminal(&self, job_id: &str, timeout: Duration) -> Result<JobView, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let view = self.get_job(job_id).await?;
            if matches!(
                view.state.as_str(),
                "completed" | "failed" | "cancelled" | "skipped" | "needs_review"
            ) {
                return Ok(view);
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "مهلت انتظار برای پایان کار {} تمام شد (وضعیت فعلی: {}). کار در صف باقی ماند.",
                    job_id, view.state
                ));
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub async fn list_jobs(&self) -> Result<Vec<JobView>, String> {
        let rows = sqlx::query(
            "SELECT * FROM transfer_jobs
             ORDER BY CASE state WHEN 'running' THEN 0 WHEN 'finalizing' THEN 1 WHEN 'queued' THEN 2
                     WHEN 'paused' THEN 3 WHEN 'failed' THEN 4 ELSE 5 END,
                      priority DESC, created_at ASC",
        )
        .fetch_all(&self.inner.pool)
        .await
        .map_err(db_err)?;
        let mut views = Vec::new();
        for row in rows.iter() {
            let job = job_from_row(row);
            views.push(job_view(&job, self.skipped_count(&job.id).await));
        }
        Ok(views)
    }

    pub async fn get_job(&self, job_id: &str) -> Result<JobView, String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        Ok(job_view(&job, self.skipped_count(job_id).await))
    }

    async fn skipped_count(&self, job_id: &str) -> u64 {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM transfer_files WHERE job_id=? AND state='skipped'",
        )
        .bind(job_id)
        .fetch_one(&self.inner.pool)
        .await
        .unwrap_or(0)
        .max(0) as u64
    }

    // -----------------------------------------------------------------------
    // کنترل صف و کارها
    // -----------------------------------------------------------------------

    pub async fn queue_paused(&self) -> Result<bool, String> {
        let paused: i64 =
            sqlx::query_scalar("SELECT paused FROM transfer_queue_state WHERE id=1")
                .fetch_optional(&self.inner.pool)
                .await
                .map_err(db_err)?
                .unwrap_or(0);
        Ok(paused != 0)
    }

    /// شروع صف: توقف سراسری برداشته می‌شود و کارهای queued اجرا می‌شوند.
    pub async fn start_queue(&self) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO transfer_queue_state (id, paused, updated_at) VALUES (1, 0, ?)
             ON CONFLICT(id) DO UPDATE SET paused=0, updated_at=excluded.updated_at",
        )
        .bind(now_millis())
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        self.wake();
        Ok(())
    }

    /// توقف سراسری صف: کارهای در حال اجرا در مرز امن متوقف می‌شوند.
    pub async fn pause_queue(&self) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO transfer_queue_state (id, paused, updated_at) VALUES (1, 1, ?)
             ON CONFLICT(id) DO UPDATE SET paused=1, updated_at=excluded.updated_at",
        )
        .bind(now_millis())
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        for ctl in self.controls_snapshot() {
            ctl.pause.store(true, Ordering::SeqCst);
        }
        self.wake();
        Ok(())
    }

    fn controls_snapshot(&self) -> Vec<Arc<JobCtl>> {
        self.inner
            .controls
            .lock()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default()
    }

    fn ctl_for(&self, job_id: &str) -> Arc<JobCtl> {
        let mut guard = self
            .inner
            .controls
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard
            .entry(job_id.to_string())
            .or_insert_with(|| Arc::new(JobCtl::default()))
            .clone()
    }

    pub async fn pause_job(&self, job_id: &str) -> Result<(), String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        match job.state.as_str() {
            "queued" => {
                sqlx::query(
                    "UPDATE transfer_jobs SET state='paused', message='توقف موقت توسط کاربر', updated_at=? WHERE id=?",
                )
                .bind(now_millis())
                .bind(job_id)
                .execute(&self.inner.pool)
                .await
                .map_err(db_err)?;
            }
            "running" | "finalizing" => {
                let ctl = self.ctl_for(job_id);
                ctl.pause.store(true, Ordering::SeqCst);
                sqlx::query(
                    "UPDATE transfer_jobs SET message='در حال توقف موقت...', updated_at=? WHERE id=?",
                )
                .bind(now_millis())
                .bind(job_id)
                .execute(&self.inner.pool)
                .await
                .map_err(db_err)?;
            }
            other => {
                return Err(format!("کار در وضعیت «{other}» قابل توقف نیست."));
            }
        }
        self.emit_job(job_id).await;
        Ok(())
    }

    pub async fn resume_job(&self, job_id: &str) -> Result<(), String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        if job.state != "paused" {
            return Err(format!("فقط کار متوقف‌شده قابل ادامه است (وضعیت فعلی: {}).", job.state));
        }
        let ctl = self.ctl_for(job_id);
        ctl.pause.store(false, Ordering::SeqCst);
        sqlx::query(
            "UPDATE transfer_jobs SET state='queued', message='ادامه از محل توقف', updated_at=? WHERE id=? AND state='paused'",
        )
        .bind(now_millis())
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        self.emit_job(job_id).await;
        self.wake();
        Ok(())
    }

    pub async fn skip_current_file(&self, job_id: &str) -> Result<(), String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        if job.state != "running" {
            return Err("رد کردن فایل فقط هنگام اجرای کار ممکن است.".to_string());
        }
        let ctl = self.ctl_for(job_id);
        ctl.skip_file.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub async fn skip_job(&self, job_id: &str) -> Result<(), String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        let running = matches!(job.state.as_str(), "running" | "finalizing");
        if running {
            let ctl = self.ctl_for(job_id);
            ctl.skip_job.store(true, Ordering::SeqCst);
        }
        let now = now_millis();
        sqlx::query(
            "UPDATE transfer_jobs SET state='skipped', message='رد شدن کار توسط کاربر', updated_at=?, finished_at=? WHERE id=?",
        )
        .bind(now)
        .bind(now)
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        self.release_reservation(job_id).await?;
        self.emit_job(job_id).await;
        self.wake();
        Ok(())
    }

    pub async fn cancel_job(&self, job_id: &str) -> Result<(), String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        if job.state == "completed" {
            return Err("کار تکمیل‌شده قابل لغو نیست.".to_string());
        }
        if matches!(job.state.as_str(), "running" | "finalizing") {
            let ctl = self.ctl_for(job_id);
            ctl.cancel.store(true, Ordering::SeqCst);
        }
        let now = now_millis();
        sqlx::query(
            "UPDATE transfer_jobs SET state='cancelled', message='لغو کار توسط کاربر', error='لغو توسط کاربر', updated_at=?, finished_at=? WHERE id=?",
        )
        .bind(now)
        .bind(now)
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        self.release_reservation(job_id).await?;
        self.emit_job(job_id).await;
        self.wake();
        Ok(())
    }

    pub async fn retry_job(&self, job_id: &str) -> Result<(), String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        if !matches!(job.state.as_str(), "failed" | "cancelled" | "skipped" | "needs_review") {
            return Err(format!("کار در وضعیت «{}» قابل تلاش مجدد نیست.", job.state));
        }
        let now = now_millis();
        if !job.finalized {
            sqlx::query(
                "UPDATE transfer_files SET state='pending', error='', attempts=attempts+1, updated_at=?
                 WHERE job_id=? AND state IN ('failed','skipped')",
            )
            .bind(now)
            .bind(job_id)
            .execute(&self.inner.pool)
            .await
            .map_err(db_err)?;
        }
        sqlx::query(
            "UPDATE transfer_jobs SET state='queued', message='تلاش مجدد', error='', attempts=attempts+1,
             finished_at=NULL, updated_at=? WHERE id=?",
        )
        .bind(now)
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        let job = load_job(&self.inner.pool, job_id).await?;
        self.reserve_again(&job).await?;
        self.emit_job(job_id).await;
        self.wake();
        Ok(())
    }

    pub async fn retry_failed_files(&self, job_id: &str) -> Result<u64, String> {
        let job = load_job(&self.inner.pool, job_id).await?;
        if !matches!(job.state.as_str(), "failed" | "completed") {
            return Err(format!(
                "تلاش مجدد فایل‌های ناموفق فقط برای کار ناموفق ممکن است (وضعیت فعلی: {}).",
                job.state
            ));
        }
        let now = now_millis();
        let affected = sqlx::query(
            "UPDATE transfer_files SET state='pending', error='', attempts=attempts+1, updated_at=?
             WHERE job_id=? AND state='failed'",
        )
        .bind(now)
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?
        .rows_affected();
        if affected == 0 {
            return Err("فایل ناموفقی برای تلاش مجدد وجود ندارد.".to_string());
        }
        sqlx::query(
            "UPDATE transfer_jobs SET state='queued', message='تلاش مجدد فایل‌های ناموفق', error='',
             finished_at=NULL, updated_at=? WHERE id=?",
        )
        .bind(now)
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        let job = load_job(&self.inner.pool, job_id).await?;
        self.reserve_again(&job).await?;
        self.emit_job(job_id).await;
        self.wake();
        Ok(affected)
    }

    pub async fn clear_completed(&self) -> Result<u64, String> {
        let removed = sqlx::query("DELETE FROM transfer_jobs WHERE state='completed'")
            .execute(&self.inner.pool)
            .await
            .map_err(db_err)?
            .rows_affected();
        Ok(removed)
    }

    pub async fn set_priority(&self, job_id: &str, priority: i64) -> Result<(), String> {
        sqlx::query(
            "UPDATE transfer_jobs SET priority=?, updated_at=? WHERE id=? AND state IN ('queued','paused','failed')",
        )
        .bind(priority)
        .bind(now_millis())
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        self.emit_job(job_id).await;
        self.wake();
        Ok(())
    }

    async fn reserve_again(&self, job: &JobRow) -> Result<(), String> {
        if job.volume_key.is_empty() {
            return Ok(());
        }
        let now = now_millis();
        sqlx::query(
            "INSERT INTO storage_reservations
             (job_id, volume_key, drive_id, media_id, reserved_bytes, state, created_at, updated_at)
             VALUES (?,?,?,?,?, 'reserved', ?, ?)
             ON CONFLICT(job_id) DO UPDATE SET state='reserved', reserved_bytes=excluded.reserved_bytes, updated_at=excluded.updated_at",
        )
        .bind(&job.id)
        .bind(&job.volume_key)
        .bind(&job.drive_id)
        .bind(&job.media_id)
        .bind(if job.same_volume {
            0i64
        } else {
            job.total_bytes as i64
        })
        .bind(now)
        .bind(now)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn release_reservation(&self, job_id: &str) -> Result<(), String> {
        sqlx::query(
            "UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=?",
        )
        .bind(now_millis())
        .bind(job_id)
        .execute(&self.inner.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // زمان‌بند
    // -----------------------------------------------------------------------

    /// یک نوبت زمان‌بندی: کارهای queued را با رعایت قید دیسک فیزیکی اجرا می‌کند.
    pub async fn tick(&self) -> Result<usize, String> {
        if self.queue_paused().await? {
            return Ok(0);
        }
        let jobs: Vec<JobRow> = sqlx::query(
            "SELECT * FROM transfer_jobs WHERE state='queued' ORDER BY priority DESC, created_at ASC",
        )
        .fetch_all(&self.inner.pool)
        .await
        .map_err(db_err)?
        .iter()
        .map(job_from_row)
        .collect();

        let mut spawned = 0usize;
        for job in jobs {
            let (active_total, dest_count, src_count, already) = {
                let guard = self
                    .inner
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let already = guard.contains_key(&job.id);
                let dest_count = guard
                    .values()
                    .filter(|key| **key == job.disk_key && !job.disk_key.is_empty())
                    .count();
                let src_count = guard
                    .values()
                    .filter(|key| **key == job.source_disk_key && !job.source_disk_key.is_empty())
                    .count();
                (guard.len(), dest_count, src_count, already)
            };
            if already {
                continue;
            }
            if active_total >= self.inner.config.max_parallel_jobs.max(1) {
                break;
            }
            if !job.disk_key.is_empty()
                && dest_count >= self.inner.config.max_jobs_per_destination_disk.max(1)
            {
                continue;
            }
            if !job.source_disk_key.is_empty()
                && src_count >= self.inner.config.max_jobs_per_source_disk.max(1)
                && job.source_disk_key != job.disk_key
            {
                continue;
            }
            if self.spawn_job(&job).await? {
                spawned += 1;
            }
        }
        Ok(spawned)
    }

    async fn spawn_job(&self, job: &JobRow) -> Result<bool, String> {
        {
            let mut guard = self
                .inner
                .active
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if guard.contains_key(&job.id) {
                return Ok(false);
            }
            guard.insert(job.id.clone(), job.disk_key.clone());
        }
        let inner = self.inner.clone();
        let job_id = job.id.clone();
        tokio::spawn(async move {
            run_job(inner.clone(), job_id.clone()).await;
            if let Ok(mut guard) = inner.active.lock() {
                guard.remove(&job_id);
            }
            inner.wake.notify_waiters();
        });
        Ok(true)
    }

    /// اجرای کار به‌صورت مستقیم (برای آزمون قطع ناگهانی با abort).
    pub async fn run_job_now(&self, job_id: &str) {
        let disk_key = load_job(&self.inner.pool, job_id)
            .await
            .map(|j| j.disk_key)
            .unwrap_or_default();
        {
            let mut guard = self
                .inner
                .active
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard.insert(job_id.to_string(), disk_key);
        }
        run_job(self.inner.clone(), job_id.to_string()).await;
        if let Ok(mut guard) = self.inner.active.lock() {
            guard.remove(job_id);
        }
    }

    /// اجرای کامل صف تا خالی شدن (بدون نیاز به تسک پس‌زمینه؛ برای آزمایش).
    pub async fn run_until_idle(&self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if Instant::now() > deadline {
                return Err("اجرای صف در مهلت آزمایشی تمام نشد.".to_string());
            }
            self.tick().await?;
            if self.has_active() {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
            let queued: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM transfer_jobs WHERE state='queued'")
                    .fetch_one(&self.inner.pool)
                    .await
                    .map_err(db_err)?;
            if queued == 0 {
                break;
            }
            if self.queue_paused().await? {
                break;
            }
            // کارهای در انتظار ممکن است با قید دیسک مسدود باشند؛ صبر کوتاه.
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Ok(())
    }

    async fn emit_job(&self, job_id: &str) {
        if let Ok(job) = load_job(&self.inner.pool, job_id).await {
            let view = job_view(&job, self.skipped_count(job_id).await);
            let _ = self.inner.events.send(TransferEvent {
                kind: "job-updated".to_string(),
                job: view,
            });
        }
    }
}

// ---------------------------------------------------------------------------
// اجرای کار
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum StepResult {
    Done { sha: String, already: bool },
    Skipped,
    Paused { copied: u64, temp: String },
    Cancelled,
    SkipJob,
    Failed { error: String, copied: u64, temp: String },
}

struct LiveState {
    done_bytes: u64,
    copied_bytes: u64,
    current_file: String,
    sample_time: Instant,
    sample_bytes: u64,
    speed_bps: f64,
    last_db: Instant,
    last_event: Instant,
}

impl LiveState {
    fn new(done_bytes: u64) -> Self {
        Self {
            done_bytes,
            copied_bytes: done_bytes,
            current_file: String::new(),
            sample_time: Instant::now(),
            sample_bytes: done_bytes,
            speed_bps: 0.0,
            last_db: Instant::now() - Duration::from_secs(1),
            last_event: Instant::now() - Duration::from_secs(1),
        }
    }

    fn update_speed(&mut self) {
        let elapsed = self.sample_time.elapsed().as_secs_f64();
        if elapsed >= 0.2 {
            let delta = self.copied_bytes.saturating_sub(self.sample_bytes) as f64;
            if delta > 0.0 {
                self.speed_bps = delta / elapsed;
            }
            self.sample_time = Instant::now();
            self.sample_bytes = self.copied_bytes;
        }
    }
}

async fn run_job(inner: Arc<Inner>, job_id: String) {
    let ctl = {
        let mut guard = inner.controls.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .entry(job_id.clone())
            .or_insert_with(|| Arc::new(JobCtl::default()))
            .clone()
    };
    ctl.pause.store(false, Ordering::SeqCst);
    ctl.cancel.store(false, Ordering::SeqCst);
    ctl.skip_job.store(false, Ordering::SeqCst);
    ctl.skip_file.store(false, Ordering::SeqCst);

    let started = sqlx::query(
        "UPDATE transfer_jobs SET state='running', message='در حال انتقال...', error='', started_at=COALESCE(started_at, ?),
         updated_at=? WHERE id=? AND state='queued'",
    )
    .bind(now_millis())
    .bind(now_millis())
    .bind(&job_id)
    .execute(&inner.pool)
    .await;

    match started {
        Ok(result) if result.rows_affected() == 0 => {
            finish_task(&inner, &job_id, &ctl).await;
            return;
        }
        Err(error) => {
            eprintln!("[transfer-queue] start job {job_id}: {error}");
            finish_task(&inner, &job_id, &ctl).await;
            return;
        }
        _ => {}
    }

    let outcome = execute_job(&inner, &job_id, &ctl).await;
    if let Err(error) = outcome {
        // خطای اجرایی/پایگاه‌داده: کار ناموفق ثبت می‌شود ولی فایل مبدأ دست نمی‌خورد.
        let _ = sqlx::query(
            "UPDATE transfer_jobs SET state=CASE WHEN state IN ('cancelled','skipped') THEN state ELSE 'failed' END,
             error=?, message=?, updated_at=?, finished_at=? WHERE id=?",
        )
        .bind(&error)
        .bind(format!("خطا: {error}"))
        .bind(now_millis())
        .bind(now_millis())
        .bind(&job_id)
        .execute(&inner.pool)
        .await;
        let _ = release_reservation(&inner.pool, &job_id).await;
    }
    finish_task(&inner, &job_id, &ctl).await;
}

async fn finish_task(inner: &Arc<Inner>, job_id: &str, ctl: &Arc<JobCtl>) {
    // پاک کردن پرچم‌های کنترلی؛ خود وضعیت در DB ماندگار است.
    ctl.pause.store(false, Ordering::SeqCst);
    ctl.cancel.store(false, Ordering::SeqCst);
    ctl.skip_job.store(false, Ordering::SeqCst);
    ctl.skip_file.store(false, Ordering::SeqCst);
    if let Ok(mut guard) = inner.controls.lock() {
        guard.remove(job_id);
    }
    if let Ok(job) = load_job(&inner.pool, job_id).await {
        let skipped = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM transfer_files WHERE job_id=? AND state='skipped'",
        )
        .bind(job_id)
        .fetch_one(&inner.pool)
        .await
        .unwrap_or(0)
        .max(0) as u64;
        let view = job_view(&job, skipped);
        let _ = inner.events.send(TransferEvent {
            kind: "job-updated".to_string(),
            job: view,
        });
    }
}

fn controls_requested(ctl: &JobCtl) -> Option<&'static str> {
    if ctl.cancel.load(Ordering::SeqCst) {
        Some("cancel")
    } else if ctl.skip_job.load(Ordering::SeqCst) {
        Some("skip_job")
    } else if ctl.pause.load(Ordering::SeqCst) {
        Some("pause")
    } else {
        None
    }
}

/// Pre-flight source revalidation before a job writes any byte. Returns
/// `Some(reason)` when a pending file's source is missing or its size changed,
/// so the job is flagged once as needs_review with zero bytes written.
async fn source_check_before_start(files: &[FileRow]) -> Option<String> {
    for file in files.iter() {
        if matches!(file.state.as_str(), "done" | "failed" | "skipped") {
            continue;
        }
        let source = PathBuf::from(&file.source_path);
        match tokio::fs::metadata(&source).await {
            Ok(meta) if meta.is_file() => {
                if meta.len() != file.size_bytes {
                    return Some(format!(
                        "حجم فایل منبع پس از صف‌بندی تغییر کرده است ({} در برابر {})؛ این کار نیازمند بررسی است و به‌صورت خودکار دوباره تلاش نمی‌شود: {}",
                        meta.len(), file.size_bytes, source.display()
                    ));
                }
            }
            _ => {
                // Crash recovery after an atomic same-volume rename: the source
                // path is gone because the verified file already sits at the
                // destination. Let process_pending_file confirm and finish it
                // instead of flagging the job as needs_review here.
                if same_volume_rename_already_at_destination(file).await {
                    continue;
                }
                return Some(format!(
                    "فایل منبع پیدا نشد یا در دسترس نیست (هارد قطع شده یا فایل جابه‌جا/حذف شده)؛ این کار نیازمند بررسی است و به‌صورت خودکار دوباره تلاش نمی‌شود: {}",
                    source.display()
                ));
            }
        }
    }
    None
}

/// True only when the destination already holds the exact verified content of a
/// same-volume move whose source path is gone (the pre-rename digest is stored).
async fn same_volume_rename_already_at_destination(file: &FileRow) -> bool {
    if file.sha256.is_empty() {
        return false;
    }
    let destination = PathBuf::from(&file.destination_path);
    let Ok(dest_meta) = tokio::fs::metadata(&destination).await else {
        return false;
    };
    if !dest_meta.is_file() || dest_meta.len() != file.size_bytes {
        return false;
    }
    match sha256_file(&destination).await {
        Ok((hash, len)) => len == file.size_bytes && hash == file.sha256,
        Err(_) => false,
    }
}

async fn execute_job(inner: &Arc<Inner>, job_id: &str, ctl: &Arc<JobCtl>) -> Result<(), String> {
    let job = load_job(&inner.pool, job_id).await?;
    let files: Vec<FileRow> = sqlx::query("SELECT * FROM transfer_files WHERE job_id=? ORDER BY id ASC")
        .bind(job_id)
        .fetch_all(&inner.pool)
        .await
        .map_err(db_err)?
        .iter()
        .map(file_from_row)
        .collect();

    if let Some(reason) = source_check_before_start(&files).await {
        sqlx::query(
            "UPDATE transfer_jobs SET state='needs_review', error=?, message=?, updated_at=?, finished_at=? WHERE id=?",
        )
        .bind(&reason)
        .bind(&reason)
        .bind(now_millis())
        .bind(now_millis())
        .bind(job_id)
        .execute(&inner.pool)
        .await
        .map_err(db_err)?;
        let _ = release_reservation(&inner.pool, job_id).await;
        emit_progress(inner, job_id).await;
        return Ok(());
    }

    let mut done_bytes: u64 = 0;
    for file in files.iter() {
        if file.state == "done" {
            done_bytes += file.size_bytes;
        }
    }
    let mut live = LiveState::new(done_bytes);

    for file in files.iter() {
        if let Some(request) = controls_requested(ctl) {
            return pause_or_stop(inner, &job, request).await;
        }
        match file.state.as_str() {
            "done" => {
                // فایل تأییدشده قبلی دوباره منتقل نمی‌شود؛ فقط سلامت مقصد بررسی می‌شود.
                match verify_done_file(file).await {
                    Ok(true) => {
                        inner
                            .stats
                            .lock()
                            .map(|mut s| s.files_reused_verified += 1)
                            .ok();
                    }
                    Ok(false) | Err(_) => {
                        let reason = "فایل تأییدشده قبلی در مقصد پیدا نشد یا تغییر کرده؛ دوباره در صف قرار گرفت";
                        sqlx::query(
                            "UPDATE transfer_files SET state='pending', sha256='', copied_bytes=0, temp_path='', error=?, updated_at=? WHERE id=?",
                        )
                        .bind(reason)
                        .bind(now_millis())
                        .bind(file.id)
                        .execute(&inner.pool)
                        .await
                        .map_err(db_err)?;
                        live.done_bytes = live.done_bytes.saturating_sub(file.size_bytes);
                        live.copied_bytes = live.copied_bytes.saturating_sub(file.size_bytes);
                        // ادامه پردازش همین فایل به‌عنوان pending
                        let step = process_pending_file(inner, &job, file, &mut live, ctl).await;
                        if let Flow::Stop =
                            apply_step(inner, job_id, file, step, &mut live).await?
                        {
                            return Ok(());
                        }
                    }
                }
            }
            "failed" | "skipped" => {
                // در انتظار Retry Failed Files / Retry Job
            }
            "pending" | "copying" | "verifying" => {
                let step = process_pending_file(inner, &job, file, &mut live, ctl).await;
                match apply_step(inner, job_id, file, step, &mut live).await? {
                    Flow::Continue => {}
                    Flow::Stop => return Ok(()),
                }
            }
            _ => {}
        }
    }

    if let Some(request) = controls_requested(ctl) {
        return pause_or_stop(inner, &job, request).await;
    }

    let counts = load_counts(&inner.pool, job_id).await?;
    if counts.failed > 0 || counts.pending > 0 {
        let first_error: String = sqlx::query_scalar(
            "SELECT error FROM transfer_files WHERE job_id=? AND state='failed' ORDER BY id ASC LIMIT 1",
        )
        .bind(job_id)
        .fetch_optional(&inner.pool)
        .await
        .map_err(db_err)?
        .unwrap_or_default();
        let message = format!(
            "{} فایل ناموفق و {} فایل در انتظار؛ {}",
            counts.failed,
            counts.pending,
            if first_error.is_empty() {
                "برای تلاش مجدد از Retry Failed Files استفاده کنید".to_string()
            } else {
                first_error
            }
        );
        sqlx::query(
            "UPDATE transfer_jobs SET state='failed', error=?, message=?, copied_bytes=?, files_done=?, files_failed=?,
             updated_at=?, finished_at=? WHERE id=?",
        )
        .bind(&message)
        .bind(&message)
        .bind(live.copied_bytes.min(job.total_bytes) as i64)
        .bind(counts.done as i64)
        .bind(counts.failed as i64)
        .bind(now_millis())
        .bind(now_millis())
        .bind(job_id)
        .execute(&inner.pool)
        .await
        .map_err(db_err)?;
        let _ = release_reservation(&inner.pool, job_id).await;
        emit_progress(inner, job_id).await;
        return Ok(());
    }

    // فهرست تازه فایل‌ها پس از کپی (وضعیت done همین اجرا هم باید دیده شود).
    let files_after: Vec<FileRow> =
        sqlx::query("SELECT * FROM transfer_files WHERE job_id=? ORDER BY id ASC")
            .bind(job_id)
            .fetch_all(&inner.pool)
            .await
            .map_err(db_err)?
            .iter()
            .map(file_from_row)
            .collect();

    // ثبت نهایی (فقط یک بار؛ در تلاش مجدد پس از شکست ثبت، دوباره اجرا می‌شود).
    let mut finalized_now = job.finalized;
    let mut warnings: Vec<String> = Vec::new();
    if !job.finalized {
        sqlx::query(
            "UPDATE transfer_jobs SET state='finalizing', message='ثبت نهایی و تأیید مقصد...', updated_at=? WHERE id=?",
        )
        .bind(now_millis())
        .bind(job_id)
        .execute(&inner.pool)
        .await
        .map_err(db_err)?;
        emit_progress(inner, job_id).await;

        let relative_files: Vec<String> = files_after
            .iter()
            .filter(|f| f.state == "done")
            .map(|f| f.relative_path.clone())
            .collect();
        let finalizer = inner
            .finalizer
            .read()
            .ok()
            .and_then(|g| g.clone());
        let result = match finalizer {
            Some(func) => {
                let ctx = FinalizeContext {
                    job_id: job.id.clone(),
                    media_id: job.media_id.clone(),
                    title: job.title.clone(),
                    drive_id: job.drive_id.clone(),
                    mode: job.mode.clone(),
                    kind: job.kind.clone(),
                    payload: job.payload.clone(),
                    source_path: job.source_path.clone(),
                    destination_root: job.destination_root.clone(),
                    relative_files,
                    already_finalized: false,
                };
                func(ctx).await
            }
            None => Ok(FinalizeResult {
                message: "انتقال کامل شد؛ ثبت‌کننده اختصاصی تنظیم نشده بود".to_string(),
                warnings: Vec::new(),
            }),
        };
        match result {
            Ok(ok) => {
                warnings = ok.warnings;
                finalized_now = true;
                sqlx::query(
                    "UPDATE transfer_jobs SET finalized=1, message=?, updated_at=? WHERE id=?",
                )
                .bind(&ok.message)
                .bind(now_millis())
                .bind(job_id)
                .execute(&inner.pool)
                .await
                .map_err(db_err)?;
            }
            Err(error) => {
                let message = format!("ثبت نهایی ناموفق بود (فایل‌ها در مقصد تأیید شده‌اند): {error}");
                sqlx::query(
                    "UPDATE transfer_jobs SET state='failed', error=?, message=?, finalized=0, updated_at=?, finished_at=? WHERE id=?",
                )
                .bind(&message)
                .bind(&message)
                .bind(now_millis())
                .bind(now_millis())
                .bind(job_id)
                .execute(&inner.pool)
                .await
                .map_err(db_err)?;
                let _ = release_reservation(&inner.pool, job_id).await;
                emit_progress(inner, job_id).await;
                return Ok(());
            }
        }
    }

    // حذف فایل‌های مبدأ فقط در حالت move، فقط پس از تأیید مقصد و ثبت نهایی موفق.
    if job.mode == "move" && finalized_now {
        for file in files_after.iter().filter(|f| f.state == "done") {
            if let Some(request) = controls_requested(ctl) {
                // در مرحله حذف مبدأ، Cancel/Skip هم باید فوراً جلوی حذف بیشتر را بگیرد.
                return pause_or_stop(inner, &job, request).await;
            }
            if let Err(error) = move_verified_source_to_trash(inner, &job, file).await {
                let message = format!("ثبت نهایی انجام شد اما انتقال مبدأ به سطل بازیافت کامل نشد: {error}");
                sqlx::query(
                    "UPDATE transfer_jobs SET state='failed', error=?, message=?, updated_at=?, finished_at=? WHERE id=?",
                )
                .bind(&message)
                .bind(&message)
                .bind(now_millis())
                .bind(now_millis())
                .bind(job_id)
                .execute(&inner.pool)
                .await
                .map_err(db_err)?;
                let _ = release_reservation(&inner.pool, job_id).await;
                emit_progress(inner, job_id).await;
                return Ok(());
            }
        }
        remove_empty_source_dirs(Path::new(&job.source_path));
    }

    let counts = load_counts(&inner.pool, job_id).await?;
    let skipped_note = if counts.skipped > 0 {
        format!(" ({} فایل رد شد)", counts.skipped)
    } else {
        String::new()
    };
    let warn_note = if warnings.is_empty() {
        String::new()
    } else {
        format!(" هشدار: {}", warnings.join(" | "))
    };
    let final_message = format!(
        "انتقال کامل و تأیید شد{s}{w}",
        s = skipped_note,
        w = warn_note
    );
    sqlx::query(
        "UPDATE transfer_jobs SET state='completed', message=?, error='', current_file='',
         copied_bytes=total_bytes, files_done=?, files_failed=0, speed_bps=?,
         updated_at=?, finished_at=? WHERE id=?",
    )
    .bind(&final_message)
    .bind(counts.done as i64)
    .bind(live.speed_bps)
    .bind(now_millis())
    .bind(now_millis())
    .bind(job_id)
    .execute(&inner.pool)
    .await
    .map_err(db_err)?;
    if !job.volume_key.is_empty() {
        let _ = sqlx::query(
            "UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=?",
        )
        .bind(now_millis())
        .bind(job_id)
        .execute(&inner.pool)
        .await;
    }
    emit_progress(inner, job_id).await;
    Ok(())
}

enum Flow {
    Continue,
    Stop,
}

async fn pause_or_stop(inner: &Arc<Inner>, job: &JobRow, request: &str) -> Result<(), String> {
    let now = now_millis();
    match request {
        "pause" => {
            sqlx::query(
                "UPDATE transfer_jobs SET state='paused', message='توقف موقت؛ ادامه از همان نقطه', current_file='', updated_at=? WHERE id=? AND state IN ('running','finalizing')",
            )
            .bind(now)
            .bind(&job.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            emit_progress(inner, &job.id).await;
        }
        "cancel" => {
            sqlx::query(
                "UPDATE transfer_jobs SET state='cancelled', message='لغو کار توسط کاربر', error='لغو توسط کاربر',
                 current_file='', updated_at=?, finished_at=? WHERE id=?",
            )
            .bind(now)
            .bind(now)
            .bind(&job.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            let _ = sqlx::query(
                "UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=?",
            )
            .bind(now)
            .bind(&job.id)
            .execute(&inner.pool)
            .await;
            emit_progress(inner, &job.id).await;
        }
        "skip_job" => {
            sqlx::query(
                "UPDATE transfer_jobs SET state='skipped', message='رد شدن کار توسط کاربر', current_file='', updated_at=?, finished_at=? WHERE id=?",
            )
            .bind(now)
            .bind(now)
            .bind(&job.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            sqlx::query(
                "UPDATE transfer_files SET state='skipped', updated_at=? WHERE job_id=? AND state IN ('pending','copying','verifying')",
            )
            .bind(now)
            .bind(&job.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            let _ = sqlx::query(
                "UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=?",
            )
            .bind(now)
            .bind(&job.id)
            .execute(&inner.pool)
            .await;
            emit_progress(inner, &job.id).await;
        }
        _ => {}
    }
    Ok(())
}

async fn apply_step(
    inner: &Arc<Inner>,
    job_id: &str,
    file: &FileRow,
    step: StepResult,
    live: &mut LiveState,
) -> Result<Flow, String> {
    let now = now_millis();
    match step {
        StepResult::Done { sha, already } => {
            live.copied_bytes = live.done_bytes + file.size_bytes;
            live.done_bytes += file.size_bytes;
            sqlx::query(
                "UPDATE transfer_files SET state='done', sha256=?, copied_bytes=?, temp_path='', error='', updated_at=? WHERE id=?",
            )
            .bind(&sha)
            .bind(file.size_bytes as i64)
            .bind(now)
            .bind(file.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            if let Ok(mut stats) = inner.stats.lock() {
                if already {
                    stats.files_reused_verified += 1;
                } else {
                    stats.files_copied += 1;
                    stats.bytes_copied += file.size_bytes;
                }
            }
            update_job_progress(inner, job_id, live, &file.relative_path, true).await?;
            Ok(Flow::Continue)
        }
        StepResult::Skipped => {
            sqlx::query(
                "UPDATE transfer_files SET state='skipped', error='رد شدن فایل توسط کاربر', temp_path='', copied_bytes=0, updated_at=? WHERE id=?",
            )
            .bind(now)
            .bind(file.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            inner
                .stats
                .lock()
                .map(|mut s| s.files_skipped += 1)
                .ok();
            update_job_progress(inner, job_id, live, &file.relative_path, true).await?;
            Ok(Flow::Continue)
        }
        StepResult::Paused { copied, temp } => {
            live.copied_bytes = live.done_bytes + copied;
            persist_file_partial(inner, file, copied, &temp).await?;
            sqlx::query(
                "UPDATE transfer_jobs SET state='paused', message='توقف موقت؛ ادامه از همان نقطه', current_file=?, copied_bytes=?, updated_at=? WHERE id=? AND state NOT IN ('cancelled','skipped')",
            )
            .bind(&file.relative_path)
            .bind(live.copied_bytes.min(1 << 62) as i64)
            .bind(now)
            .bind(job_id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            emit_progress(inner, job_id).await;
            Ok(Flow::Stop)
        }
        StepResult::Cancelled => {
            sqlx::query(
                "UPDATE transfer_files SET state='pending', copied_bytes=0, temp_path='', error='لغو توسط کاربر', updated_at=? WHERE id=?",
            )
            .bind(now)
            .bind(file.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            pause_or_stop(inner, &load_job(&inner.pool, job_id).await?, "cancel").await?;
            Ok(Flow::Stop)
        }
        StepResult::SkipJob => {
            sqlx::query(
                "UPDATE transfer_files SET state='pending', copied_bytes=0, temp_path='', updated_at=? WHERE id=?",
            )
            .bind(now)
            .bind(file.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            pause_or_stop(inner, &load_job(&inner.pool, job_id).await?, "skip_job").await?;
            Ok(Flow::Stop)
        }
        StepResult::Failed { error, copied, temp } => {
            live.copied_bytes = live.done_bytes + copied;
            persist_file_partial(inner, file, copied, &temp).await?;
            sqlx::query(
                "UPDATE transfer_files SET state='failed', error=?, updated_at=? WHERE id=?",
            )
            .bind(&error)
            .bind(now)
            .bind(file.id)
            .execute(&inner.pool)
            .await
            .map_err(db_err)?;
            inner
                .stats
                .lock()
                .map(|mut s| s.files_failed += 1)
                .ok();
            update_job_progress(inner, job_id, live, &file.relative_path, true).await?;
            Ok(Flow::Continue)
        }
    }
}

async fn persist_file_partial(
    inner: &Arc<Inner>,
    file: &FileRow,
    copied: u64,
    temp: &str,
) -> Result<(), String> {
    sqlx::query("UPDATE transfer_files SET copied_bytes=?, temp_path=?, updated_at=? WHERE id=?")
        .bind(copied as i64)
        .bind(temp)
        .bind(now_millis())
        .bind(file.id)
        .execute(&inner.pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

async fn update_job_progress(
    inner: &Arc<Inner>,
    job_id: &str,
    live: &mut LiveState,
    current_file: &str,
    force: bool,
) -> Result<(), String> {
    live.update_speed();
    let db_elapsed = live.last_db.elapsed() >= Duration::from_millis(inner.config.progress_db_interval_ms);
    let event_elapsed =
        live.last_event.elapsed() >= Duration::from_millis(inner.config.progress_event_interval_ms);
    if !force && !db_elapsed && !event_elapsed {
        return Ok(());
    }
    if force || db_elapsed {
        let job = load_job(&inner.pool, job_id).await?;
        let remaining = job.total_bytes.saturating_sub(live.copied_bytes.min(job.total_bytes));
        let eta = if live.speed_bps > 1.0 {
            (remaining as f64 / live.speed_bps).ceil() as i64
        } else {
            0
        };
        let counts = load_counts(&inner.pool, job_id).await?;
        sqlx::query(
            "UPDATE transfer_jobs SET copied_bytes=?, current_file=?, speed_bps=?, eta_seconds=?,
             files_done=?, files_failed=?, updated_at=? WHERE id=?",
        )
        .bind(live.copied_bytes.min(job.total_bytes) as i64)
        .bind(current_file)
        .bind(live.speed_bps)
        .bind(eta)
        .bind(counts.done as i64)
        .bind(counts.failed as i64)
        .bind(now_millis())
        .bind(job_id)
        .execute(&inner.pool)
        .await
        .map_err(db_err)?;
        live.last_db = Instant::now();
    }
    if force || event_elapsed {
        emit_progress(inner, job_id).await;
        live.last_event = Instant::now();
    }
    Ok(())
}

async fn emit_progress(inner: &Arc<Inner>, job_id: &str) {
    if let Ok(job) = load_job(&inner.pool, job_id).await {
        let skipped = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM transfer_files WHERE job_id=? AND state='skipped'",
        )
        .bind(job_id)
        .fetch_one(&inner.pool)
        .await
        .unwrap_or(0)
        .max(0) as u64;
        let _ = inner.events.send(TransferEvent {
            kind: "job-updated".to_string(),
            job: job_view(&job, skipped),
        });
    }
}

async fn process_pending_file(
    inner: &Arc<Inner>,
    job: &JobRow,
    file: &FileRow,
    live: &mut LiveState,
    ctl: &Arc<JobCtl>,
) -> StepResult {
    let source = PathBuf::from(&file.source_path);
    let destination = PathBuf::from(&file.destination_path);
    // اگر مقصد از قبل وجود دارد: فقط وقتی محتوای آن دقیقاً با مبدأ یکی است
    // (پس از تأیید کامل هش) به‌عنوان «تأییدشده» پذیرفته می‌شود؛ وگرنه بازنویسی ممنوع.
    if destination.exists() {
        if let Ok((dst_hash, dst_len)) = sha256_file(&destination).await {
            if let Ok((src_hash, src_len)) = sha256_file(&source).await {
                if src_len == file.size_bytes && dst_len == src_len && src_hash == dst_hash {
                    return StepResult::Done {
                        sha: dst_hash,
                        already: true,
                    };
                }
            } else if job.mode == "move"
                && job.same_volume
                && !source.exists()
                && dst_len == file.size_bytes
                && !file.sha256.is_empty() && file.sha256 == dst_hash
            {
                // Crash recovery after an atomic same-volume rename: the file
                // already sits at the destination and the old path is gone.
                return StepResult::Done {
                    sha: dst_hash,
                    already: true,
                };
            }
        }
        return StepResult::Failed {
            error: format!(
                "فایل مقصد از قبل وجود دارد و برای جلوگیری از بازنویسی متوقف شد: {}",
                destination.display()
            ),
            copied: 0,
            temp: String::new(),
        };
    }

    let source_meta = match tokio::fs::metadata(&source).await {
        Ok(meta) => meta,
        Err(error) => {
            return StepResult::Failed {
                error: format!(
                    "مسیر مبدأ در دسترس نیست (هارد قطع شده یا فایل حذف شده): {} ({error})",
                    source.display()
                ),
                copied: 0,
                temp: String::new(),
            }
        }
    };
    if source_meta.len() != file.size_bytes {
        return StepResult::Failed {
            error: format!(
                "اندازه فایل مبدأ پس از صف‌بندی تغییر کرد ({} در برابر {}).",
                source_meta.len(),
                file.size_bytes
            ),
            copied: 0,
            temp: String::new(),
        };
    }

    if let Some(parent) = destination.parent() {
        if let Err(error) = tokio::fs::create_dir_all(parent).await {
            return StepResult::Failed {
                error: format!("ساخت پوشه مقصد ناموفق بود: {error}"),
                copied: 0,
                temp: String::new(),
            };
        }
    }

    // Move on the same volume (confirmed by the host's stable volume identity):
    // rename atomically. No second copy, no extra space, no Trash entry needed.
    // On any failure the source stays untouched and the verified copy path
    // below is used as the safe fallback.
    if job.mode == "move" && job.same_volume {
        if destination.exists() {
            return StepResult::Failed {
                error: format!(
                    "فایل مقصد هنگام جابجایی همان‌والیوم از طرف برنامه دیگری ساخته شد: {}",
                    destination.display()
                ),
                copied: 0,
                temp: String::new(),
            };
        }
        // Commit content evidence *before* moving. A same-size file after
        // a crash is not sufficient proof that we moved this source.
        let digest=match sha256_file(&source).await {
            Ok((sha,n)) if n==file.size_bytes && (file.sha256.is_empty() || file.sha256==sha)=>sha,
            _=>return StepResult::Failed{error:"تأیید مبدأ پیش از جابه‌جایی ناموفق بود.".into(),copied:0,temp:String::new()}
        };
        let persisted=sqlx::query("UPDATE transfer_files SET sha256=? WHERE id=? AND job_id=?")
            .bind(&digest).bind(file.id).bind(&job.id).execute(&inner.pool).await;
        if !matches!(persisted,Ok(ref r) if r.rows_affected()==1) {
            return StepResult::Failed{error:"ثبت هش پیش از انتقال ناموفق بود.".into(),copied:0,temp:String::new()};
        }
        if publish_new(&source, &destination).await.is_ok() {
            // Same-volume publish_new is an atomic rename: content is identical
            // and we only need a cheap size confirmation (no second full read).
            let destination_size = std::fs::metadata(&destination).map(|meta| meta.len()).ok();
            if destination_size == Some(file.size_bytes) {
                cleanup_empty_source_ancestors(&source);
                return StepResult::Done {
                    sha: digest,
                    already: false,
                };
            }
            let rollback = publish_new(&destination, &source).await;
            return StepResult::Failed {
                error: if rollback.is_ok() {
                    "اندازه فایل پس از جابجایی همان‌والیوم با مبدأ یکسان نیست؛ فایل به مبدأ برگشت.".to_string()
                } else {
                    format!(
                        "اندازه فایل پس از جابجایی همان‌والیوم با مبدأ یکسان نیست و بازگردانی ناموفق بود؛ فایل در مقصد است: {}",
                        destination.display()
                    )
                },
                copied: 0,
                temp: String::new(),
            };
        }
        // Rename refused (for example the OS treated it as cross-volume or the
        // file is locked). The source is untouched; continue with the verified
        // copy path and move the source to Trash after finalization.
    }

    // ادامه از فایل موقت موجود (پس از توقف یا قطع برنامه).
    let mut temp = if !file.temp_path.is_empty() {
        PathBuf::from(&file.temp_path)
    } else {
        new_temp_path(&destination)
    };
    let mut offset: u64 = 0;
    if temp.exists() {
        match tokio::fs::metadata(&temp).await {
            Ok(meta) if meta.len() <= file.size_bytes => offset = meta.len(),
            Ok(meta) => {
                return StepResult::Failed {
                    error: format!(
                        "فایل موقت ({}) بزرگ‌تر از فایل مبدأ است؛ برای بازبینی نگه داشته شد و حذف نشد.",
                        meta.len()
                    ),
                    copied: 0,
                    temp: temp.to_string_lossy().to_string(),
                }
            }
            Err(error) => {
                return StepResult::Failed {
                    error: format!("خواندن فایل موقت ناموفق بود: {error}"),
                    copied: 0,
                    temp: temp.to_string_lossy().to_string(),
                }
            }
        }
    } else if !file.temp_path.is_empty() {
        // فایل موقتِ ثبت‌شده پیدا نشد؛ از صفر با فایل موقت تازه شروع می‌شود.
        temp = new_temp_path(&destination);
        offset = 0;
    }
    // اعتبارسنجی فایل موقت پیش از ادامه: اگر پیشوند فایل موقت با پیشوند
    // فایل مبدأ فعلی یکسان نباشد (تغییر محتوای مبدأ)، هرگز به آن افزوده
    // نمی‌شود؛ فایل موقت قبلی برای بازبینی حفظ و از فایل موقت تازه شروع می‌شود.
    if offset > 0 {
        match prefix_matches(&source, &temp, offset).await {
            Ok(true) => {}
            _ => {
                temp = new_temp_path(&destination);
                offset = 0;
            }
        }
    }
    let temp_text = temp.to_string_lossy().to_string();

    // ثبت فایل موقت و وضعیت در حال کپی برای بازیابی آینده.
    let _ = sqlx::query(
        "UPDATE transfer_files SET state='copying', temp_path=?, copied_bytes=?, error='', updated_at=? WHERE id=?",
    )
    .bind(&temp_text)
    .bind(offset as i64)
    .bind(now_millis())
    .bind(file.id)
    .execute(&inner.pool)
    .await;
    live.current_file = file.relative_path.clone();
    live.copied_bytes = live.done_bytes + offset;
    let _ = update_job_progress(inner, &job.id, live, &file.relative_path, true).await;

    let mut reader_file = match tokio::fs::File::open(&source).await {
        Ok(f) => f,
        Err(error) => {
            return StepResult::Failed {
                error: format!("باز کردن فایل مبدأ ناموفق بود: {error}"),
                copied: offset,
                temp: temp_text,
            }
        }
    };
    if offset > 0 {
        if let Err(error) = reader_file.seek(std::io::SeekFrom::Start(offset)).await {
            return StepResult::Failed {
                error: format!("جست‌وجو در فایل مبدأ برای ادامه ناموفق بود: {error}"),
                copied: offset,
                temp: temp_text,
            };
        }
    }
    let mut writer_file = match tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .append(true)
        .open(&temp)
        .await
    {
        Ok(f) => f,
        Err(error) => {
            return StepResult::Failed {
                error: format!("ساخت/باز کردن فایل موقت در مقصد ناموفق بود: {error}"),
                copied: offset,
                temp: temp_text,
            }
        }
    };

    let buffer_len = inner.config.buffer_bytes.clamp(64 * 1024, 8 * 1024 * 1024);
    let mut buffer = vec![0u8; buffer_len];
    let mut copied = offset;
    let throttle = inner.throttle.load(Ordering::SeqCst);

    loop {
        if ctl.cancel.load(Ordering::SeqCst) {
            drop(writer_file);
            let _ = tokio::fs::remove_file(&temp).await;
            return StepResult::Cancelled;
        }
        if ctl.skip_job.load(Ordering::SeqCst) {
            drop(writer_file);
            let _ = tokio::fs::remove_file(&temp).await;
            return StepResult::SkipJob;
        }
        if ctl.pause.load(Ordering::SeqCst) {
            drop(writer_file);
            return StepResult::Paused {
                copied,
                temp: temp_text,
            };
        }
        if ctl.skip_file.swap(false, Ordering::SeqCst) {
            drop(writer_file);
            let _ = tokio::fs::remove_file(&temp).await;
            return StepResult::Skipped;
        }

        let read = match reader_file.read(&mut buffer).await {
            Ok(0) => break,
            Ok(value) => value,
            Err(error) => {
                drop(writer_file);
                return StepResult::Failed {
                    error: format!("خواندن فایل مبدأ ناموفق بود: {error}"),
                    copied,
                    temp: temp_text,
                };
            }
        };

        if let Some(error) = write_fault(inner, copied + read as u64) {
            drop(writer_file);
            return StepResult::Failed {
                error,
                copied,
                temp: temp_text,
            };
        }

        if let Err(error) = writer_file.write_all(&buffer[..read]).await {
            drop(writer_file);
            let reason = if is_no_space(&error) {
                "فضای مقصد پر شد (No space left on device)".to_string()
            } else {
                format!("نوشتن در فایل مقصد ناموفق بود (مقصد قطع شد؟): {error}")
            };
            return StepResult::Failed {
                error: reason,
                copied,
                temp: temp_text,
            };
        }
        copied += read as u64;
        live.copied_bytes = live.done_bytes + copied;
        if let Err(error) = update_job_progress(inner, &job.id, live, &file.relative_path, false).await {
            // خطای موقت ثبت پیشرفت نباید کپی را متوقف کند؛ در پایان دوباره ثبت می‌شود.
            eprintln!("[transfer-queue] progress persist error: {error}");
        }
        if throttle > 0 {
            let delay = Duration::from_secs_f64(read as f64 / throttle as f64);
            tokio::time::sleep(delay).await;
        }
    }

    if let Err(error) = writer_file.flush().await {
        drop(writer_file);
        return StepResult::Failed {
            error: format!("تخلیه بافر فایل مقصد ناموفق بود: {error}"),
            copied,
            temp: temp_text,
        };
    }
    if let Err(error) = writer_file.sync_all().await {
        drop(writer_file);
        return StepResult::Failed {
            error: format!("همگام‌سازی با دیسک (sync_all) ناموفق بود: {error}"),
            copied,
            temp: temp_text,
        };
    }
    drop(writer_file);

    if ctl.cancel.load(Ordering::SeqCst) {
        let _ = tokio::fs::remove_file(&temp).await;
        return StepResult::Cancelled;
    }
    if ctl.skip_job.load(Ordering::SeqCst) {
        let _ = tokio::fs::remove_file(&temp).await;
        return StepResult::SkipJob;
    }
    if ctl.skip_file.swap(false, Ordering::SeqCst) {
        let _ = tokio::fs::remove_file(&temp).await;
        return StepResult::Skipped;
    }

    let _ = sqlx::query("UPDATE transfer_files SET state='verifying', updated_at=? WHERE id=?")
        .bind(now_millis())
        .bind(file.id)
        .execute(&inner.pool)
        .await;
    live.current_file = file.relative_path.clone();
    if let Some(request) = controls_requested(ctl) {
        if request == "pause" {
            return StepResult::Paused {
                copied,
                temp: temp_text,
            };
        }
    }

    let temp_len = match tokio::fs::metadata(&temp).await {
        Ok(meta) => meta.len(),
        Err(error) => {
            return StepResult::Failed {
                error: format!("خواندن حجم فایل مقصد ناموفق بود: {error}"),
                copied,
                temp: temp_text,
            }
        }
    };
    if temp_len != file.size_bytes {
        return StepResult::Failed {
            error: format!(
                "اندازه فایل مقصد با مبدأ یکسان نیست ({} در برابر {}). فایل ناقص برای بازبینی نگه داشته شد.",
                temp_len, file.size_bytes
            ),
            copied,
            temp: temp_text,
        };
    }

    let source_hash = match sha256_file(&source).await {
        Ok((hash, _)) => hash,
        Err(error) => {
            return StepResult::Failed {
                error: format!("محاسبه SHA-256 مبدأ ناموفق بود: {error}"),
                copied,
                temp: temp_text,
            }
        }
    };
    let destination_hash = match sha256_file(&temp).await {
        Ok((hash, _)) => hash,
        Err(error) => {
            return StepResult::Failed {
                error: format!("محاسبه SHA-256 مقصد ناموفق بود: {error}"),
                copied,
                temp: temp_text,
            }
        }
    };
    if source_hash != destination_hash {
        return StepResult::Failed {
            error: "checksum فایل مقصد با مبدأ یکسان نیست؛ فایل موقت برای بازبینی نگه داشته شد".to_string(),
            copied,
            temp: temp_text,
        };
    }

    if destination.exists() {
        return StepResult::Failed {
            error: format!(
                "فایل مقصد هنگام انتقال از طرف برنامه دیگری ساخته شد: {}",
                destination.display()
            ),
            copied,
            temp: temp_text,
        };
    }
    if let Err(error) = publish_new(&temp, &destination).await {
        return StepResult::Failed {
            error: format!("تغییر نام فایل موقت به نام نهایی ناموفق بود: {error}"),
            copied,
            temp: temp_text,
        };
    }

    StepResult::Done {
        sha: destination_hash,
        already: false,
    }
}

fn write_fault(inner: &Arc<Inner>, next_total: u64) -> Option<String> {
    let fault = inner.config.fault.as_ref()?;
    if inner.fault_fired.load(Ordering::SeqCst) {
        return None;
    }
    if next_total >= fault.after_bytes {
        inner.fault_fired.store(true, Ordering::SeqCst);
        return Some(fault.message.clone());
    }
    None
}

fn is_no_space(error: &std::io::Error) -> bool {
    matches!(error.raw_os_error(), Some(28) | Some(112))
        || error.to_string().to_lowercase().contains("no space")
}

fn new_temp_path(destination: &Path) -> PathBuf {
    let name = destination
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    destination.with_file_name(format!(".{}.{}.part", name, uuid::Uuid::new_v4()))
}

async fn verify_done_file(file: &FileRow) -> Result<bool, String> {
    let destination = Path::new(&file.destination_path);
    if !destination.is_file() {
        return Ok(false);
    }
    let meta = tokio::fs::metadata(destination)
        .await
        .map_err(|e| e.to_string())?;
    if meta.len() != file.size_bytes {
        return Ok(false);
    }
    if file.sha256.is_empty() {
        return Ok(false);
    }
    let (hash, _) = sha256_file(destination).await?;
    Ok(hash == file.sha256)
}

async fn move_verified_source_to_trash(
    inner: &Arc<Inner>,
    job: &JobRow,
    file: &FileRow,
) -> Result<(), String> {
    let source = Path::new(&file.source_path);
    let destination = Path::new(&file.destination_path);
    if !source.exists() {
        // Already moved to Trash or removed by a previous pass.
        return Ok(());
    }
    let dest_meta = tokio::fs::metadata(destination)
        .await
        .map_err(|e| format!("فایل مقصد پیش از انتقال مبدأ به سطل پیدا نشد: {} ({e})", destination.display()))?;
    if dest_meta.len() != file.size_bytes {
        return Err(format!(
            "اندازه مقصد پیش از انتقال مبدأ به سطل تغییر کرد: {}",
            destination.display()
        ));
    }
    let (dest_hash, _) = sha256_file(destination).await?;
    if !file.sha256.is_empty() && dest_hash != file.sha256 {
        return Err(format!(
            "هش مقصد پیش از انتقال مبدأ به سطل تغییر کرد: {}",
            destination.display()
        ));
    }
    let (source_hash, source_len) = sha256_file(source).await?;
    if source_len != file.size_bytes || source_hash != dest_hash {
        return Err(format!(
            "محتوای فایل مبدأ پس از تأیید تغییر کرد؛ انتقال به سطل متوقف شد: {}",
            source.display()
        ));
    }
    let handler = inner.trash.read().ok().and_then(|guard| guard.clone());
    match handler {
        Some(handler) => {
            let ctx = TrashContext {
                job_id: job.id.clone(),
                media_id: job.media_id.clone(),
                title: job.title.clone(),
                drive_id: job.drive_id.clone(),
                kind: job.kind.clone(),
                source_path: file.source_path.clone(),
                destination_path: file.destination_path.clone(),
                relative_path: file.relative_path.clone(),
                size_bytes: file.size_bytes,
                sha256: dest_hash,
            };
            handler(ctx).await.map(|_| ())
        }
        None => {
            // Backward compatibility for standalone engine users and tests that
            // do not register a Trash handler. The EXOBOX application always
            // registers one (see src-tauri/src/lib.rs).
            tokio::fs::remove_file(source)
                .await
                .map_err(|e| format!("حذف فایل مبدأ «{}» ناموفق بود: {e}", source.display()))?;
            inner
                .stats
                .lock()
                .map(|mut s| s.bytes_copied += 0)
                .ok();
            Ok(())
        }
    }
}

fn remove_empty_source_dirs(source_root: &Path) {
    if source_root.is_dir() {
        let mut dirs: Vec<PathBuf> = Vec::new();
        collect_dirs(source_root, &mut dirs);
        dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        for dir in dirs {
            let _ = std::fs::remove_dir(&dir);
        }
        let _ = std::fs::remove_dir(source_root);
        cleanup_empty_source_ancestors(source_root);
    } else {
        cleanup_empty_source_ancestors(source_root);
    }
}

/// Remove empty ancestor folders after a file moved away, until the first
/// non-empty folder or drive root. Never deletes non-empty folders.
fn cleanup_empty_source_ancestors(path: &Path) {
    let mut current = if path.is_dir() {
        path.to_path_buf()
    } else {
        match path.parent() {
            Some(parent) => parent.to_path_buf(),
            None => return,
        }
    };
    for _ in 0..12 {
        let Some(parent) = current.parent().map(|value| value.to_path_buf()) else {
            break;
        };
        // Stop before drive root (C:\) or filesystem root.
        if parent.parent().is_none() || parent == current {
            break;
        }
        if std::fs::remove_dir(&current).is_err() {
            break;
        }
        current = parent;
    }
}

fn collect_dirs(root: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_dirs(&path, out);
                out.push(path);
            }
        }
    }
}

fn find_temp_for(destination: &str) -> Option<String> {
    let dest = Path::new(destination);
    let parent = dest.parent()?;
    let name = dest.file_name()?.to_string_lossy().to_string();
    let prefix = format!(".{name}.");
    let entries = std::fs::read_dir(parent).ok()?;
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with(&prefix) && file_name.ends_with(".part") {
            return Some(entry.path().to_string_lossy().to_string());
        }
    }
    None
}

fn collect_orphan_parts(root: &Path, out: &mut Vec<String>) {
    if !root.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_orphan_parts(&path, out);
        } else if path
            .file_name()
            .map(|n| n.to_string_lossy().ends_with(".part"))
            .unwrap_or(false)
        {
            out.push(path.to_string_lossy().to_string());
        }
    }
}

async fn sha256_file(path: &Path) -> Result<(String, u64), String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|e| format!("باز کردن فایل برای بررسی checksum ناموفق بود: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; READ_CHUNK];
    let mut total: u64 = 0;
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|e| format!("خواندن فایل برای checksum ناموفق بود: {e}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

// ---------------------------------------------------------------------------
// کمک‌تابع‌های پایگاه‌داده
// ---------------------------------------------------------------------------

async fn release_reservation(pool: &SqlitePool, job_id: &str) -> Result<(), String> {
    sqlx::query("UPDATE storage_reservations SET state='released', updated_at=? WHERE job_id=? AND state='reserved'")
        .bind(now_millis())
        .bind(job_id)
        .execute(pool)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// رزرو کارهای تمام‌شده را آزاد و رزرو کارهای فعال را دوباره فعال می‌کند.
async fn release_terminal_reservations(pool: &SqlitePool, now: i64) -> Result<(), String> {
    sqlx::query(
        "UPDATE storage_reservations SET state='released', updated_at=?
         WHERE state='reserved' AND job_id IN (
             SELECT id FROM transfer_jobs WHERE state IN ('completed','failed','cancelled','skipped')
         )",
    )
    .bind(now)
    .execute(pool)
    .await
    .map_err(db_err)?;
    sqlx::query(
        "UPDATE storage_reservations
         SET state='reserved', updated_at=?,
             reserved_bytes=(SELECT CASE WHEN same_volume=1 THEN 0 ELSE total_bytes END FROM transfer_jobs WHERE id=storage_reservations.job_id)
         WHERE state <> 'reserved' AND job_id IN (
             SELECT id FROM transfer_jobs WHERE state IN ('queued','running','paused','finalizing')
         )",
    )
    .bind(now)
    .execute(pool)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// مقایسه پیشوند `len` بایت از دو فایل با مقایسه جریانی (بدون بارگذاری کامل).
async fn prefix_matches(first: &Path, second: &Path, len: u64) -> Result<bool, String> {
    let mut a = tokio::fs::File::open(first)
        .await
        .map_err(|e| format!("باز کردن فایل مبدأ برای بررسی پیشوند ناموفق بود: {e}"))?;
    let mut b = tokio::fs::File::open(second)
        .await
        .map_err(|e| format!("باز کردن فایل موقت برای بررسی پیشوند ناموفق بود: {e}"))?;
    let mut left = len;
    let mut buf_a = vec![0u8; READ_CHUNK];
    let mut buf_b = vec![0u8; READ_CHUNK];
    while left > 0 {
        let want = left.min(READ_CHUNK as u64) as usize;
        let read_a = a
            .read(&mut buf_a[..want])
            .await
            .map_err(|e| format!("خواندن پیشوند مبدأ ناموفق بود: {e}"))?;
        let read_b = b
            .read(&mut buf_b[..want])
            .await
            .map_err(|e| format!("خواندن پیشوند فایل موقت ناموفق بود: {e}"))?;
        if read_a != read_b || read_a == 0 || buf_a[..read_a] != buf_b[..read_b] {
            return Ok(false);
        }
        left -= read_a as u64;
    }
    Ok(true)
}

fn db_err(error: sqlx::Error) -> String {
    format!("خطای پایگاه‌داده: {error}")
}

async fn load_job(pool: &SqlitePool, job_id: &str) -> Result<JobRow, String> {
    let row = sqlx::query("SELECT * FROM transfer_jobs WHERE id=?")
        .bind(job_id)
        .fetch_optional(pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| format!("کار انتقال «{job_id}» پیدا نشد."))?;
    Ok(job_from_row(&row))
}

#[derive(Default)]
struct Counts {
    done: u64,
    failed: u64,
    pending: u64,
    skipped: u64,
}

async fn load_counts(pool: &SqlitePool, job_id: &str) -> Result<Counts, String> {
    let rows = sqlx::query(
        "SELECT state, COUNT(*) AS total FROM transfer_files WHERE job_id=? GROUP BY state",
    )
    .bind(job_id)
    .fetch_all(pool)
    .await
    .map_err(db_err)?;
    let mut counts = Counts::default();
    for row in rows.iter() {
        let state: String = row.try_get("state").unwrap_or_default();
        let total: i64 = row.try_get("total").unwrap_or(0);
        let total = total.max(0) as u64;
        match state.as_str() {
            "done" => counts.done = total,
            "failed" => counts.failed = total,
            "skipped" => counts.skipped = total,
            _ => counts.pending += total,
        }
    }
    Ok(counts)
}

// ---------------------------------------------------------------------------
// فهرست فایل‌های مبدأ و اعتبارسنجی مقصد
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SourceEntry {
    pub source: PathBuf,
    pub relative: String,
    pub size: u64,
}

/// One directory pass. Only exact stems plus a closed list of language
/// and accessibility labels qualify. An ambiguous stem has no owner.
pub fn subtitle_index(dir: &Path) -> Result<HashMap<String, Vec<String>>, String> {
    let mut videos=HashMap::<String,Vec<String>>::new();
    let mut subs=Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e|e.to_string())? {
        let entry=entry.map_err(|e|e.to_string())?;
        if !entry.file_type().map_err(|e|e.to_string())?.is_file(){continue;}
        let Ok(name)=entry.file_name().into_string() else {continue};
        let Some((stem,ext))=name.rsplit_once('.') else {continue};
        match ext.to_ascii_lowercase().as_str() {
            "mp4"|"mkv"|"avi"|"mov"|"webm"|"m4v"|"ts"|"wmv"|"flv"|"mpg"|"mpeg"|"m2ts"|
            "mts"|"3gp"|"ogv"|"rmvb"|"divx"|"vob"|"m2v"|"asf" =>videos.entry(stem.to_lowercase()).or_default().push(name),
            "srt"|"ass"|"ssa"|"vtt"|"sub"|"idx"|"sup"=>subs.push((stem.to_lowercase(),name)),
            _=>{}
        }
    }
    let mut index=HashMap::<String,Vec<String>>::new();
    for (stem,name) in subs {
        let mut key=stem.as_str();
        loop {
            if let Some(matches)=videos.get(key) {
                if let [owner]=matches.as_slice() {index.entry(owner.clone()).or_default().push(name);}
                break;
            }
            let Some((prefix,label))=key.rsplit_once('.') else {break};
            if !matches!(label, "fa"|"fas"|"per"|"farsi"|"فارسی"|"en"|"eng"|"english"|"ar"|"ara"|
                "es"|"spa"|"fr"|"fre"|"fra"|"de"|"ger"|"deu"|"ja"|"jpn"|"ko"|"kor"|"zh"|"chi"|
                "ru"|"rus"|"it"|"ita"|"tr"|"tur"|"pt"|"pt-br"|"en-us"|"fa-ir"|"forced"|"sdh"|
                "hi"|"cc"|"hearing-impaired"|"default"|"full") {break;}
            key=prefix;
        }
    }
    for list in index.values_mut() {list.sort();}
    Ok(index)
}

pub fn preview_entries(source:&Path, expected:Option<&[String]>)->Result<Vec<SourceEntry>,String>{
    let mut entries=scan_source_entries(source)?;
    if let Some(expected)=expected {
        if !source.is_file() {return Err("پیش‌نمایش زیرنویس به یک فایل نیاز دارد.".into());}
        let dir=source.parent().ok_or("مسیر پوشه موجود نیست.")?;
        let actual=subtitle_index(dir)?.remove(&entries[0].relative).unwrap_or_default();
        if actual!=expected {return Err("فهرست زیرنویس‌ها تغییر کرده است. پیش‌نمایش را تازه کنید.".into());}
        for relative in actual {
            let path=dir.join(&relative);
            let meta=std::fs::symlink_metadata(&path).map_err(|e|e.to_string())?;
            if !meta.is_file() {return Err("مسیر زیرنویس معتبر نیست.".into());}
            entries.push(SourceEntry{source:path,relative,size:meta.len()});
        }
    }
    Ok(entries)
}

/// Windows rename normally replaces a destination created between the
/// existence check and publication. MoveFileW never replaces that file.
#[cfg(windows)]
pub async fn publish_new(from:&Path,to:&Path)->std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name="kernel32")]
    extern "system" { fn MoveFileW(from:*const u16,to:*const u16)->i32; }
    fn wide(p:&Path)->std::io::Result<Vec<u16>> {
        let p=std::path::absolute(p)?;
        let mut v:Vec<u16>=p.as_os_str().encode_wide().collect();
        if v.contains(&0){return Err(std::io::ErrorKind::InvalidInput.into());}
        if v.len() >= 248 && !p.starts_with(r"\\?\") {
            let s=p.to_str().ok_or(std::io::ErrorKind::InvalidInput)?;
            if !s.starts_with(r"\\?\") {
                let long=match s.strip_prefix(r"\\") {
                    Some(unc)=>format!(r"\\?\UNC\{unc}"),
                    None=>format!(r"\\?\{s}"),
                };
                v=long.encode_utf16().collect();
            }
        }
        v.push(0);
        Ok(v)
    }
    let a=wide(from)?;
    let b=wide(to)?;
    tokio::task::spawn_blocking(move || {
        // SAFETY: both owned buffers are NUL-terminated and live through the call.
        if unsafe {MoveFileW(a.as_ptr(),b.as_ptr())}==0 {Err(std::io::Error::last_os_error())} else {Ok(())}
    }).await?
}

#[cfg(not(windows))]
pub async fn publish_new(from:&Path,to:&Path)->std::io::Result<()> {
    tokio::fs::hard_link(from,to).await?;
    tokio::fs::remove_file(from).await
}

/// فهرست قطعی فایل‌های یک فایل یا پوشه مبدأ (بدون `.part`).
pub fn scan_source_entries(source: &Path) -> Result<Vec<SourceEntry>, String> {
    let metadata = std::fs::metadata(source)
        .map_err(|e| format!("دسترسی به مسیر مبدأ ناموفق بود: {} ({e})", source.display()))?;
    if metadata.is_file() {
        let name = source
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string());
        return Ok(vec![SourceEntry {
            source: source.to_path_buf(),
            relative: name,
            size: metadata.len(),
        }]);
    }
    if !metadata.is_dir() {
        return Err("مسیر مبدأ نه فایل است و نه پوشه.".to_string());
    }
    let mut entries = Vec::new();
    walk_source(source, source, &mut entries)?;
    entries.sort_by(|a, b| a.relative.to_lowercase().cmp(&b.relative.to_lowercase()));
    if entries.is_empty() {
        return Err("در مسیر مبدأ هیچ فایلی برای انتقال پیدا نشد.".to_string());
    }
    Ok(entries)
}

fn walk_source(root: &Path, dir: &Path, out: &mut Vec<SourceEntry>) -> Result<(), String> {
    let read = std::fs::read_dir(dir)
        .map_err(|e| format!("پیمایش پوشه مبدأ ناموفق بود: {} ({e})", dir.display()))?;
    for entry in read {
        let entry = entry.map_err(|e| format!("پیمایش پوشه مبدأ ناموفق بود: {e}"))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("خواندن نوع فایل ناموفق بود: {e}"))?;
        if file_type.is_dir() {
            walk_source(root, &path, out)?;
        } else if file_type.is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.to_lowercase().ends_with(".part") {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .unwrap_or(path.as_path())
                .to_string_lossy()
                .replace('\\', "/");
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(SourceEntry {
                source: path,
                relative,
                size,
            });
        }
    }
    Ok(())
}

fn norm_path(path: &Path) -> String {
    let text = path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_string();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

fn is_within(child: &Path, parent: &Path) -> bool {
    let child = norm_path(child);
    let parent = norm_path(parent);
    !parent.is_empty() && (child == parent || child.starts_with(&format!("{parent}/")))
}

/// مقصد باید داخل ریشه مجاز باشد و با مبدأ یا داخل آن یکی نباشد.
pub fn validate_destination(
    source_root: &Path,
    destination_root: &Path,
    allowed_root: &Path,
) -> Result<(), String> {
    if norm_path(allowed_root).is_empty() {
        return Err("ریشه هارد مقصد نامعتبر است.".to_string());
    }
    if !is_within(destination_root, allowed_root) {
        return Err(format!(
            "مسیر مقصد «{}» خارج از ریشه مجاز هارد «{}» است.",
            destination_root.display(),
            allowed_root.display()
        ));
    }
    let src = norm_path(source_root);
    let dst = norm_path(destination_root);
    if src == dst || dst.starts_with(&format!("{src}/")) {
        return Err("مسیر مقصد با مبدأ یکی است یا داخل مبدأ قرار دارد؛ انتقال امن نیست.".to_string());
    }
    if src.starts_with(&format!("{dst}/")) {
        return Err("مسیر مبدأ داخل مقصد قرار دارد؛ انتقال امن نیست.".to_string());
    }
    Ok(())
}

/// کلید دیسک فیزیکی برای هم‌زمانی.
///
/// روی ویندوز از شماره Disk فیزیکی (PowerShell/Get-Partition، با کش) استفاده
/// می‌شود و در صورت خطا به حرف درایو برمی‌گردد. روی لینوکس شماره دستگاه فایل
/// (major:minor) و در صورت امکان نام دیسک والد از `/sys` خوانده می‌شود.
pub fn physical_disk_key(path: &Path) -> String {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy().to_string();
        if let Some(letter) = drive_letter(&text) {
            if let Some(disk) = windows_disk_number(letter) {
                return format!("disk-{disk}");
            }
            return format!("drive-{}", letter.to_lowercase());
        }
        return format!("path-{}", text.to_lowercase());
    }
    #[cfg(not(windows))]
    {
        if let Some(key) = unix_device_key(path) {
            return key;
        }
        // مسیر هنوز ساخته نشده: نزدیک‌ترین والد موجود بررسی می‌شود.
        let mut current = path.to_path_buf();
        while !current.exists() {
            if !current.pop() {
                break;
            }
        }
        if let Some(key) = unix_device_key(&current) {
            return key;
        }
        format!("path-{}", path.to_string_lossy())
    }
}

#[cfg(windows)]
fn drive_letter(text: &str) -> Option<char> {
    let bytes: Vec<char> = text.chars().collect();
    if bytes.len() >= 2 && bytes[1] == ':' && bytes[0].is_ascii_alphabetic() {
        return Some(bytes[0].to_ascii_uppercase());
    }
    None
}

#[cfg(windows)]
fn windows_disk_number(letter: char) -> Option<u32> {
    use std::collections::HashMap;
    use std::process::Command;
    use std::sync::OnceLock;
    static CACHE: OnceLock<Mutex<HashMap<char, Option<u32>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(found) = guard.get(&letter) {
            return *found;
        }
    }
    let script = format!(
        "(Get-Partition -DriveLetter '{letter}' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty DiskNumber)"
    );
    let result = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .ok()
        .and_then(|out| String::from_utf8_lossy(&out.stdout).trim().parse::<u32>().ok());
    if let Ok(mut guard) = cache.lock() {
        guard.insert(letter, result);
    }
    result
}

#[cfg(unix)]
fn unix_device_key(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let mut current = path.to_path_buf();
    let mut meta = None;
    for _ in 0..64 {
        if let Ok(m) = std::fs::metadata(&current) {
            meta = Some(m);
            break;
        }
        if !current.pop() {
            break;
        }
    }
    let meta = meta?;
    let major = (meta.dev() >> 8) & 0xfff;
    let minor = meta.dev() & 0xff;
    let dev = format!("{major}:{minor}");
    // تلاش برای یافتن دیسک فیزیکی والد از sysfs (پارتیشن‌های یک دیسک یک کلید می‌گیرند).
    if let Ok(link) = std::fs::read_link(format!("/sys/dev/block/{dev}")) {
        let name = link
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        // پارتیشن‌ها معمولاً نامی مثل sda1 یا nvme0n1p1 دارند؛ والد در مسیر .. است.
        let parent = link.parent();
        if let Some(parent) = parent {
            let parent_name = parent
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let is_partition = name
                .chars()
                .last()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
                && (name.starts_with("sd")
                    || name.starts_with("vd")
                    || name.starts_with("hd")
                    || name.starts_with("nvme")
                    || name.starts_with("mmcblk"));
            if is_partition && !parent_name.is_empty() && parent_name != "block" {
                return Some(format!("disk-{parent_name}"));
            }
        }
        if !name.is_empty() {
            return Some(format!("disk-{name}"));
        }
    }
    Some(format!("dev-{dev}"))
}

#[cfg(not(unix))]
fn unix_device_key(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn publish_never_replaces_existing_file() {
        let dir=std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let a=dir.join("الف");
        let b=dir.join("ب");
        std::fs::write(&a,b"first").unwrap();
        std::fs::write(&b,b"second").unwrap();
        assert!(publish_new(&a,&b).await.is_err());
        assert_eq!(std::fs::read(&a).unwrap(),b"first");
        assert_eq!(std::fs::read(&b).unwrap(),b"second");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn destination_validation_rules() {
        let root = PathBuf::from("/archive");
        let source = PathBuf::from("/archive/Movie (2020)");
        assert!(validate_destination(&source, &source, &root).is_err());
        assert!(validate_destination(&source, &source.join("sub"), &root).is_err());
        assert!(validate_destination(&source, &PathBuf::from("/other/Movie"), &root).is_err());
        assert!(validate_destination(&source, &PathBuf::from("/archive/New"), &root).is_ok());
    }

    #[test]
    fn subtitles_follow_only_the_unambiguous_physical_variant() {
        let dir = std::env::temp_dir().join(format!("te-subs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let video = dir.join("سریال.S01E01.720p.mkv");
        std::fs::write(&video,b"a").unwrap();
        for suffix in ["fa.forced.srt","en.sdh.ass","ssa","vtt","sub","idx","sup"] {
            std::fs::write(video.with_extension(suffix),b"sub").unwrap();
        }
        for name in ["سریال.S01E01.1080p.mkv","سریال.S01E01.1080p.srt","سریال.S01E01.srt",
            "سریال.S01E01.720p.1080p.ass","سریال.S01E02.720p.srt","سریال.S01E01.720p.srt.part"] {
            std::fs::write(dir.join(name),b"other").unwrap();
        }
        let expected=subtitle_index(&dir).unwrap().remove("سریال.S01E01.720p.mkv").unwrap();
        let files = preview_entries(&video,Some(&expected)).unwrap();
        assert_eq!(files.len(),8);
        assert!(files.iter().any(|e|e.relative.ends_with("fa.forced.srt")));
        assert!(files.iter().all(|e|e.relative.starts_with("سریال.S01E01.720p.") && !e.relative.contains("1080p")));
        std::fs::write(video.with_extension("mp4"),b"second").unwrap();
        assert!(preview_entries(&video,Some(&expected)).is_err());
        assert_eq!(preview_entries(&video,Some(&[])).unwrap().len(),1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scan_entries_skips_part_files() {
        let dir = std::env::temp_dir().join(format!("te-scan-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("Season 01")).unwrap();
        std::fs::write(dir.join("Season 01/01.mp4"), b"ep1").unwrap();
        std::fs::write(dir.join("Season 01/.01.mp4.abc.part"), b"tmp").unwrap();
        let entries = scan_source_entries(&dir).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].relative, "Season 01/01.mp4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn physical_disk_key_is_stable_for_existing_path() {
        let dir = std::env::temp_dir();
        let first = physical_disk_key(&dir);
        let second = physical_disk_key(&dir);
        assert_eq!(first, second);
        assert!(!first.is_empty());
    }
}
