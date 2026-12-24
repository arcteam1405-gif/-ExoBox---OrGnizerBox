//! Internal Trash / Quarantine for EXOBOX media files (additive, recoverable).
//!
//! Rules:
//! * A file is moved to the Trash folder and verified before its database
//!   record is written. A record never claims "recoverable" before the file is
//!   physically present in the Trash folder.
//! * Restore verifies the Trash file integrity, the original drive identity,
//!   the availability of the original path and refuses to overwrite a file.
//! * Permanent deletion requires an explicit confirmation.
//! * There is no automatic cleanup or expiration.
//! * No existing table is changed; only the additive `trash_items` table is
//!   created with `CREATE TABLE IF NOT EXISTS`.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use tokio::io::AsyncReadExt;

const TRASH_DIR_NAME: &str = "trash";
const ITEMS_DIR_NAME: &str = "items";
const TRASH_COPY_BUFFER: usize = 1024 * 1024;

/// Additive Trash schema (idempotent; safe on existing databases).
pub async fn ensure_schema(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS trash_items (
            id TEXT PRIMARY KEY,
            file_name TEXT NOT NULL,
            original_path TEXT NOT NULL,
            original_volume_id TEXT NOT NULL DEFAULT '',
            original_drive TEXT NOT NULL DEFAULT '',
            trashed_path TEXT NOT NULL,
            size_bytes INTEGER NOT NULL,
            sha256 TEXT NOT NULL DEFAULT '',
            deleted_at INTEGER NOT NULL,
            reason TEXT NOT NULL DEFAULT '',
            job_id TEXT NOT NULL DEFAULT '',
            media_id TEXT NOT NULL DEFAULT '',
            operation TEXT NOT NULL DEFAULT '',
            state TEXT NOT NULL DEFAULT 'recoverable',
            restored_at INTEGER,
            purged_at INTEGER,
            last_error TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_trash_items_state ON trash_items(state, deleted_at DESC);
        CREATE INDEX IF NOT EXISTS idx_trash_items_job ON trash_items(job_id);
        CREATE INDEX IF NOT EXISTS idx_trash_items_media ON trash_items(media_id);",
    )
    .execute(pool)
    .await
    .map_err(|e| format!("ساخت جدول سطل بازیافت ناموفق بود: {e}"))?;
    Ok(())
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Public view of one Trash record for the UI.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    pub id: String,
    pub file_name: String,
    pub original_path: String,
    pub original_volume_id: String,
    pub original_drive: String,
    pub trashed_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub deleted_at: i64,
    pub reason: String,
    pub job_id: String,
    pub media_id: String,
    pub operation: String,
    /// `recoverable` | `restored` | `purged`
    pub state: String,
    pub restored_at: Option<i64>,
    pub purged_at: Option<i64>,
    pub last_error: String,
    pub created_at: i64,
    /// Physical Trash file exists right now.
    pub file_present: bool,
    /// `recoverable` | `missing` | `restored` | `purged`
    pub recovery_status: String,
}

/// Request from the TransferEngine when a verified source file is replaced by
/// the copy in the destination.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferTrashRequest {
    #[serde(default)]
    pub job_id: String,
    #[serde(default)]
    pub media_id: String,
    #[serde(default)]
    pub title: String,
    pub source_path: String,
    #[serde(default)]
    pub destination_path: String,
    #[serde(default)]
    pub relative_path: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub drive_id: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub operation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrashResult {
    pub trash_item_id: String,
    pub trashed_path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrashBulkFailure {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrashBulkResult {
    pub purged: Vec<String>,
    pub failed: Vec<TrashBulkFailure>,
}

fn item_from_row(row: &sqlx::sqlite::SqliteRow) -> TrashItem {
    let id = row.try_get::<String, _>("id").unwrap_or_default();
    let state = row
        .try_get::<String, _>("state")
        .unwrap_or_else(|_| "recoverable".to_string());
    let trashed_path = row.try_get::<String, _>("trashed_path").unwrap_or_default();
    let file_present = state == "recoverable" && Path::new(&trashed_path).is_file();
    let recovery_status = match state.as_str() {
        "recoverable" => {
            if file_present {
                "recoverable".to_string()
            } else {
                "missing".to_string()
            }
        }
        other => other.to_string(),
    };
    TrashItem {
        id,
        file_name: row.try_get::<String, _>("file_name").unwrap_or_default(),
        original_path: row
            .try_get::<String, _>("original_path")
            .unwrap_or_default(),
        original_volume_id: row
            .try_get::<String, _>("original_volume_id")
            .unwrap_or_default(),
        original_drive: row
            .try_get::<String, _>("original_drive")
            .unwrap_or_default(),
        trashed_path,
        size_bytes: row.try_get::<i64, _>("size_bytes").unwrap_or(0).max(0) as u64,
        sha256: row.try_get::<String, _>("sha256").unwrap_or_default(),
        deleted_at: row.try_get::<i64, _>("deleted_at").unwrap_or(0),
        reason: row.try_get::<String, _>("reason").unwrap_or_default(),
        job_id: row.try_get::<String, _>("job_id").unwrap_or_default(),
        media_id: row.try_get::<String, _>("media_id").unwrap_or_default(),
        operation: row.try_get::<String, _>("operation").unwrap_or_default(),
        state,
        restored_at: row.try_get::<Option<i64>, _>("restored_at").ok().flatten(),
        purged_at: row.try_get::<Option<i64>, _>("purged_at").ok().flatten(),
        last_error: row.try_get::<String, _>("last_error").unwrap_or_default(),
        created_at: row.try_get::<i64, _>("created_at").unwrap_or(0),
        file_present,
        recovery_status,
    }
}

/// Trash root for the application data folder.
pub fn trash_dir(app_dir: &Path) -> PathBuf {
    app_dir.join(TRASH_DIR_NAME)
}

fn items_dir(app_dir: &Path) -> PathBuf {
    trash_dir(app_dir).join(ITEMS_DIR_NAME)
}

async fn sha256_file(path: &Path) -> Result<(String, u64), String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|e| format!("باز کردن فایل برای محاسبه SHA-256 ناموفق بود: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; TRASH_COPY_BUFFER];
    let mut total: u64 = 0;
    loop {
        let read = file
            .read(&mut buffer)
            .await
            .map_err(|e| format!("خواندن فایل برای محاسبه SHA-256 ناموفق بود: {e}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

fn normalize_for_match(value: &Path) -> String {
    value
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn path_has_prefix(path: &str, prefix: &str) -> bool {
    prefix.is_empty() || path == prefix || path.starts_with(&format!("{prefix}/"))
}

#[cfg(test)]
static TEST_TRASH_VOLUMES: std::sync::Mutex<Vec<(String, String, bool)>> =
    std::sync::Mutex::new(Vec::new());

/// Test-only: register a simulated stable volume identity for a path prefix.
#[cfg(test)]
pub fn test_register_trash_volume(path_prefix: &Path, stable_id: &str, confirmed: bool) {
    let text = normalize_for_match(path_prefix);
    let mut entries = TEST_TRASH_VOLUMES.lock().unwrap();
    entries.retain(|(registered, _, _)| registered != &text);
    entries.push((text, stable_id.to_string(), confirmed));
}

#[cfg(test)]
fn test_clear_trash_volumes() {
    if let Ok(mut entries) = TEST_TRASH_VOLUMES.lock() {
        entries.clear();
    }
}

/// Stable identity of the volume that contains `path`.
fn probe_identity(path: &Path) -> (String, bool) {
    #[cfg(test)]
    {
        if let Ok(entries) = TEST_TRASH_VOLUMES.lock() {
            let text = normalize_for_match(path);
            // Longest matching prefix wins.
            let mut best: Option<&(String, String, bool)> = None;
            for entry in entries.iter() {
                if path_has_prefix(&text, &entry.0)
                    && best
                        .map(|current| entry.0.len() > current.0.len())
                        .unwrap_or(true)
                {
                    best = Some(entry);
                }
            }
            if let Some((_, stable_id, confirmed)) = best {
                return (stable_id.clone(), *confirmed);
            }
        }
    }
    let root = super::data_manager::volume_root_of(path);
    let snap = super::disk_identity::probe_root(&root);
    let stable = snap.stable_id.trim().to_string();
    let usable = !stable.is_empty() && !stable.starts_with("unknown:");
    (stable, snap.identity_confirmed || usable)
}

fn usable_volume_id(stable_id: &str, confirmed: bool) -> String {
    let trimmed = stable_id.trim();
    if confirmed && !trimmed.is_empty() && !trimmed.starts_with("unknown:") {
        trimmed.to_string()
    } else {
        String::new()
    }
}

/// Move a file without overwriting and verify content on a cross-volume copy.
///
/// Same-volume `rename` is atomic and cheap; for any other case a temporary
/// copy is written in the destination folder, synced, size/SHA-256 verified,
/// renamed to the final name, and only then the source is removed. If the
/// source removal fails, the new destination copy is rolled back and the
/// source stays untouched.
async fn move_file_verified(
    source: &Path,
    destination: &Path,
    expected_size: u64,
    expected_sha: &str,
) -> Result<(), String> {
    if !source.is_file() {
        return Err(format!("فایل مبدأ پیدا نشد: {}", source.display()));
    }
    if destination.exists() {
        return Err(format!(
            "فایل مقصد از قبل وجود دارد؛ بازنویسی ممنوع است: {}",
            destination.display()
        ));
    }
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("ساخت پوشه مقصد ناموفق بود: {e}"))?;
    }

    match tokio::fs::rename(source, destination).await {
        Ok(()) => {
            let meta = tokio::fs::metadata(destination)
                .await
                .map_err(|e| format!("بررسی فایل منتقل‌شده ناموفق بود: {e}"))?;
            if meta.len() != expected_size {
                // Try to roll back the rename so the source stays intact.
                let _ = tokio::fs::rename(destination, source).await;
                return Err(format!(
                    "اندازه فایل پس از جابجایی با اندازه ثبت‌شده یکسان نیست ({} در برابر {}).",
                    meta.len(),
                    expected_size
                ));
            }
            return Ok(());
        }
        Err(rename_error) => {
            if destination.exists() {
                return Err(format!(
                    "فایل مقصد هنگام انتقال ساخته شد؛ بازنویسی ممنوع است: {}",
                    destination.display()
                ));
            }
            if !source.is_file() {
                return Err(format!(
                    "جابجایی مستقیم ناموفق بود ({rename_error}) و فایل مبدأ در دسترس نیست: {}",
                    source.display()
                ));
            }
        }
    }

    let name = destination
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let parent = destination
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let temporary = parent.join(format!(".{name}.{}.trashpart", uuid::Uuid::new_v4()));

    let copied = tokio::fs::copy(source, &temporary).await;
    let copied = match copied {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(format!("کپی فایل به سطل/مقصد ناموفق بود: {error}"));
        }
    };
    if copied != expected_size {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "اندازه کپی با اندازه فایل اصلی یکسان نیست ({} در برابر {}).",
            copied, expected_size
        ));
    }
    let sync_result = match tokio::fs::OpenOptions::new()
        .write(true)
        .open(&temporary)
        .await
    {
        Ok(file) => file.sync_all().await,
        Err(error) => Err(error),
    };
    if let Err(error) = sync_result {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("همگام‌سازی کپی با دیسک ناموفق بود: {error}"));
    }
    let (temp_hash, temp_len) = match sha256_file(&temporary).await {
        Ok(value) => value,
        Err(error) => {
            let _ = tokio::fs::remove_file(&temporary).await;
            return Err(error);
        }
    };
    if temp_len != expected_size {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "اندازه کپی تأییدنشده است ({} در برابر {}).",
            temp_len, expected_size
        ));
    }
    if !expected_sha.trim().is_empty() && !temp_hash.eq_ignore_ascii_case(expected_sha.trim()) {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(
            "SHA-256 کپی با مقدار ثبت‌شده یکسان نیست؛ فایل مقصد ساخته نشد و مبدأ دست‌نخورده ماند."
                .to_string(),
        );
    }
    if destination.exists() {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!(
            "فایل مقصد از قبل وجود دارد؛ بازنویسی ممنوع است: {}",
            destination.display()
        ));
    }
    if let Err(error) = tokio::fs::rename(&temporary, destination).await {
        let _ = tokio::fs::remove_file(&temporary).await;
        return Err(format!("نهایی‌کردن کپی ناموفق بود: {error}"));
    }
    if let Err(error) = tokio::fs::remove_file(source).await {
        // Roll back the copy we just wrote; the source is still intact.
        let _ = tokio::fs::remove_file(destination).await;
        return Err(format!(
            "کپی تأیید شد اما حذف مبدأ ناموفق بود؛ عملیات برگردانده شد: {error}"
        ));
    }
    Ok(())
}

async fn insert_item(pool: &SqlitePool, item: &TrashItem) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO trash_items
            (id, file_name, original_path, original_volume_id, original_drive,
             trashed_path, size_bytes, sha256, deleted_at, reason, job_id, media_id,
             operation, state, restored_at, purged_at, last_error, created_at)
         VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,NULL,NULL,'',?)",
    )
    .bind(&item.id)
    .bind(&item.file_name)
    .bind(&item.original_path)
    .bind(&item.original_volume_id)
    .bind(&item.original_drive)
    .bind(&item.trashed_path)
    .bind(item.size_bytes as i64)
    .bind(&item.sha256)
    .bind(item.deleted_at)
    .bind(&item.reason)
    .bind(&item.job_id)
    .bind(&item.media_id)
    .bind(&item.operation)
    .bind(&item.state)
    .bind(item.created_at)
    .execute(pool)
    .await
    .map_err(|e| format!("ثبت رکورد سطل بازیافت ناموفق بود: {e}"))?;
    Ok(())
}

async fn load_item(pool: &SqlitePool, item_id: &str) -> Result<TrashItem, String> {
    let row = sqlx::query("SELECT * FROM trash_items WHERE id = ? LIMIT 1")
        .bind(item_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("خواندن رکورد سطل بازیافت ناموفق بود: {e}"))?;
    match row {
        Some(row) => Ok(item_from_row(&row)),
        None => Err("رکورد سطل بازیافت پیدا نشد.".to_string()),
    }
}

async fn set_last_error(pool: &SqlitePool, item_id: &str, message: &str) {
    let _ = sqlx::query("UPDATE trash_items SET last_error = ? WHERE id = ?")
        .bind(message)
        .bind(item_id)
        .execute(pool)
        .await;
}

/// Move a verified source file to the Trash folder and record it.
///
/// This is called by the TransferEngine only after the destination copy has
/// been verified and the database finalizer succeeded. On any failure the
/// record is not created and the source stays in its original path.
pub async fn trash_transfer_source(
    pool: &SqlitePool,
    app_dir: &Path,
    request: &TransferTrashRequest,
) -> Result<TrashResult, String> {
    ensure_schema(pool).await?;
    let source = PathBuf::from(request.source_path.trim());
    if request.source_path.trim().is_empty() {
        return Err("مسیر مبدأ برای انتقال به سطل بازیافت خالی است.".to_string());
    }
    if !source.is_file() {
        return Err(format!(
            "فایل مبدأ برای انتقال به سطل بازیافت پیدا نشد: {}",
            source.display()
        ));
    }
    let meta = tokio::fs::metadata(&source)
        .await
        .map_err(|e| format!("خواندن اطلاعات فایل مبدأ ناموفق بود: {e}"))?;
    let actual_size = meta.len();
    let expected_size = if request.size_bytes > 0 {
        request.size_bytes
    } else {
        actual_size
    };
    if actual_size != expected_size {
        return Err(format!(
            "اندازه فایل مبدأ با اندازه تأییدشده یکسان نیست ({} در برابر {})؛ انتقال به سطل متوقف شد.",
            actual_size, expected_size
        ));
    }

    let sha = if request.sha256.trim().is_empty() {
        sha256_file(&source).await?.0
    } else {
        request.sha256.trim().to_ascii_lowercase()
    };

    let file_name = source
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "نام فایل مبدأ قابل استفاده نیست.".to_string())?;
    let drive_root = super::data_manager::volume_root_of(&source);
    let (stable_id, confirmed) = probe_identity(&source);
    let original_volume_id = usable_volume_id(&stable_id, confirmed);

    let id = uuid::Uuid::new_v4().to_string();
    let item_dir = items_dir(app_dir).join(&id);
    let destination = item_dir.join(&file_name);
    tokio::fs::create_dir_all(&item_dir)
        .await
        .map_err(|e| format!("ساخت پوشه سطل بازیافت ناموفق بود: {e}"))?;

    if let Err(error) = move_file_verified(&source, &destination, expected_size, &sha).await {
        let _ = tokio::fs::remove_dir(&item_dir).await;
        return Err(error);
    }

    let now = now_millis();
    let item = TrashItem {
        id: id.clone(),
        file_name,
        original_path: source.to_string_lossy().to_string(),
        original_volume_id,
        original_drive: drive_root.to_string_lossy().to_string(),
        trashed_path: destination.to_string_lossy().to_string(),
        size_bytes: expected_size,
        sha256: sha.clone(),
        deleted_at: now,
        reason: if request.reason.trim().is_empty() {
            "transfer_move".to_string()
        } else {
            request.reason.trim().to_string()
        },
        job_id: request.job_id.clone(),
        media_id: request.media_id.clone(),
        operation: if request.operation.trim().is_empty() {
            "move_source".to_string()
        } else {
            request.operation.trim().to_string()
        },
        state: "recoverable".to_string(),
        restored_at: None,
        purged_at: None,
        last_error: String::new(),
        created_at: now,
        file_present: true,
        recovery_status: "recoverable".to_string(),
    };

    if let Err(error) = insert_item(pool, &item).await {
        // The physical file is already in Trash. Try to move it back so the
        // database and the disk stay consistent.
        match move_file_verified(&destination, &source, expected_size, &sha).await {
            Ok(()) => {
                let _ = tokio::fs::remove_dir(&item_dir).await;
                return Err(format!(
                    "ثبت رکورد سطل بازیافت ناموفق بود؛ فایل به مسیر اصلی برگشت: {error}"
                ));
            }
            Err(rollback) => {
                return Err(format!(
                    "ثبت رکورد سطل بازیافت ناموفق بود ({error}) و برگرداندن خودکار ناموفق بود ({rollback}). فایل در «{}» محفوظ است.",
                    destination.display()
                ));
            }
        }
    }

    Ok(TrashResult {
        trash_item_id: id,
        trashed_path: destination.to_string_lossy().to_string(),
        sha256: sha,
    })
}

pub async fn list_trash_items_at(pool: &SqlitePool) -> Result<Vec<TrashItem>, String> {
    ensure_schema(pool).await?;
    let rows = sqlx::query("SELECT * FROM trash_items ORDER BY deleted_at DESC, created_at DESC")
        .fetch_all(pool)
        .await
        .map_err(|e| format!("خواندن فهرست سطل بازیافت ناموفق بود: {e}"))?;
    Ok(rows.iter().map(item_from_row).collect())
}

/// Restore one Trash item to its original path.
///
/// Never overwrites. Fails closed when the original drive identity cannot be
/// verified, the original drive is offline, the original path is occupied, or
/// the Trash file fails the size/SHA-256 integrity check. In all failure cases
/// the Trash item and its physical file are preserved.
pub async fn restore_trash_item_at(
    pool: &SqlitePool,
    _app_dir: &Path,
    item_id: &str,
) -> Result<TrashItem, String> {
    ensure_schema(pool).await?;
    let mut item = load_item(pool, item_id).await?;
    if item.state == "restored" {
        return Err("این مورد قبلاً بازیابی شده است.".to_string());
    }
    if item.state == "purged" {
        return Err("این مورد به‌صورت دائمی حذف شده و قابل بازیابی نیست.".to_string());
    }
    if item.state != "recoverable" {
        return Err(format!(
            "وضعیت این مورد برای بازیابی مجاز نیست: {}",
            item.state
        ));
    }

    let trashed = PathBuf::from(&item.trashed_path);
    let original = PathBuf::from(&item.original_path);
    if item.original_path.trim().is_empty() {
        let message = "مسیر اصلی این مورد ثبت نشده است؛ بازیابی متوقف شد.".to_string();
        set_last_error(pool, item_id, &message).await;
        return Err(message);
    }
    if !trashed.is_file() {
        let message = format!(
            "فایل این مورد در سطل بازیافت پیدا نشد؛ بازیابی متوقف شد: {}",
            trashed.display()
        );
        set_last_error(pool, item_id, &message).await;
        return Err(message);
    }

    // Integrity check before touching the original location.
    let meta = tokio::fs::metadata(&trashed)
        .await
        .map_err(|e| format!("خواندن اطلاعات فایل سطل بازیافت ناموفق بود: {e}"))?;
    if meta.len() != item.size_bytes {
        let message = format!(
            "اندازه فایل سطل بازیافت با مقدار ثبت‌شده یکسان نیست ({} در برابر {}).",
            meta.len(),
            item.size_bytes
        );
        set_last_error(pool, item_id, &message).await;
        return Err(message);
    }
    if !item.sha256.trim().is_empty() {
        let (hash, _) = sha256_file(&trashed).await?;
        if !hash.eq_ignore_ascii_case(item.sha256.trim()) {
            let message =
                "SHA-256 فایل سطل بازیافت با مقدار ثبت‌شده یکسان نیست؛ بازیابی متوقف شد و فایل حفظ شد."
                    .to_string();
            set_last_error(pool, item_id, &message).await;
            return Err(message);
        }
    }

    // Verify the original drive identity and availability.
    let original_root = if item.original_drive.trim().is_empty() {
        super::data_manager::volume_root_of(&original)
    } else {
        PathBuf::from(item.original_drive.trim())
    };
    if !original_root.exists() {
        let message = format!(
            "درایو اصلی در دسترس نیست (آفلاین)؛ مورد در سطل بازیافت حفظ شد: {}",
            original_root.display()
        );
        set_last_error(pool, item_id, &message).await;
        return Err(message);
    }
    if !item.original_volume_id.trim().is_empty() {
        let (current_id, confirmed) = probe_identity(&original);
        let current = usable_volume_id(&current_id, confirmed);
        if current.is_empty() {
            let message =
                "هویت درایو اصلی قابل تأیید نیست؛ بازیابی متوقف شد و مورد حفظ شد.".to_string();
            set_last_error(pool, item_id, &message).await;
            return Err(message);
        }
        if !current.eq_ignore_ascii_case(item.original_volume_id.trim()) {
            let message = format!(
                "هویت درایو اصلی تغییر کرده است (ثبت‌شده «{}»، فعلی «{}»)؛ بازیابی متوقف شد و مورد حفظ شد.",
                item.original_volume_id, current
            );
            set_last_error(pool, item_id, &message).await;
            return Err(message);
        }
    }

    // Never overwrite an existing file.
    if original.exists() {
        let message = format!(
            "فایل هم‌نام در مسیر اصلی وجود دارد؛ بازنویسی ممنوع است و مورد در سطل حفظ شد: {}",
            original.display()
        );
        set_last_error(pool, item_id, &message).await;
        return Err(message);
    }
    if let Some(parent) = original.parent() {
        if parent.exists() && !parent.is_dir() {
            let message = format!(
                "مسیر والد فایل اصلی یک پوشه نیست؛ بازیابی متوقف شد: {}",
                parent.display()
            );
            set_last_error(pool, item_id, &message).await;
            return Err(message);
        }
    }

    match move_file_verified(&trashed, &original, item.size_bytes, &item.sha256).await {
        Ok(()) => {}
        Err(error) => {
            set_last_error(pool, item_id, &error).await;
            return Err(error);
        }
    }

    let now = now_millis();
    let updated = sqlx::query(
        "UPDATE trash_items SET state = 'restored', restored_at = ?, last_error = '' WHERE id = ?",
    )
    .bind(now)
    .bind(item_id)
    .execute(pool)
    .await;
    if let Err(error) = updated {
        // Try to put the file back in Trash so the record stays truthful.
        let rollback = move_file_verified(&original, &trashed, item.size_bytes, &item.sha256).await;
        let message = match rollback {
            Ok(()) => format!(
                "ثبت وضعیت بازیابی در پایگاه‌داده ناموفق بود؛ فایل به سطل بازیافت برگشت: {error}"
            ),
            Err(rollback_error) => format!(
                "ثبت وضعیت بازیابی ناموفق بود ({error}) و برگرداندن به سطل ناموفق بود ({rollback_error}). فایل در مسیر اصلی «{}» است.",
                original.display()
            ),
        };
        set_last_error(pool, item_id, &message).await;
        return Err(message);
    }

    // Remove the now-empty item folder (never recursive).
    if let Some(item_dir) = trashed.parent() {
        let _ = tokio::fs::remove_dir(item_dir).await;
    }
    item = load_item(pool, item_id).await?;
    Ok(item)
}

/// Permanently delete one Trash item. Requires explicit confirmation.
pub async fn purge_trash_item_at(
    pool: &SqlitePool,
    _app_dir: &Path,
    item_id: &str,
    confirm: bool,
) -> Result<TrashItem, String> {
    ensure_schema(pool).await?;
    if !confirm {
        return Err("حذف دائمی نیازمند تأیید صریح کاربر است.".to_string());
    }
    let item = load_item(pool, item_id).await?;
    if item.state == "purged" {
        return Ok(item);
    }
    if item.state == "restored" {
        return Err(
            "این مورد قبلاً بازیابی شده و فایل آن در مسیر اصلی است؛ حذف دائمی از سطل مجاز نیست."
                .to_string(),
        );
    }

    let trashed = PathBuf::from(&item.trashed_path);
    if trashed.exists() {
        if !trashed.is_file() {
            let message = format!(
                "مسیر سطل بازیافت یک فایل نیست؛ حذف دائمی متوقف شد: {}",
                trashed.display()
            );
            set_last_error(pool, item_id, &message).await;
            return Err(message);
        }
        if let Err(error) = tokio::fs::remove_file(&trashed).await {
            let message = format!("حذف دائمی فایل سطل بازیافت ناموفق بود؛ رکورد حفظ شد: {error}");
            set_last_error(pool, item_id, &message).await;
            return Err(message);
        }
    }

    let now = now_millis();
    sqlx::query(
        "UPDATE trash_items SET state = 'purged', purged_at = ?, last_error = '' WHERE id = ?",
    )
    .bind(now)
    .bind(item_id)
    .execute(pool)
    .await
    .map_err(|e| format!("به‌روزرسانی رکورد سطل بازیافت پس از حذف دائمی ناموفق بود: {e}"))?;

    if let Some(item_dir) = trashed.parent() {
        let _ = tokio::fs::remove_dir(item_dir).await;
    }
    load_item(pool, item_id).await
}

/// Bulk permanent deletion. Requires a separate explicit confirmation.
pub async fn purge_trash_items_at(
    pool: &SqlitePool,
    app_dir: &Path,
    item_ids: &[String],
    confirm: bool,
) -> Result<TrashBulkResult, String> {
    if !confirm {
        return Err("حذف دائمی گروهی نیازمند تأیید صریح جداگانه است.".to_string());
    }
    let mut unique: Vec<String> = Vec::new();
    for id in item_ids {
        let trimmed = id.trim();
        if !trimmed.is_empty() && !unique.iter().any(|item| item == trimmed) {
            unique.push(trimmed.to_string());
        }
    }
    if unique.is_empty() {
        return Err("هیچ موردی برای حذف دائمی انتخاب نشده است.".to_string());
    }
    let mut result = TrashBulkResult::default();
    for id in unique {
        match purge_trash_item_at(pool, app_dir, &id, true).await {
            Ok(_) => result.purged.push(id),
            Err(error) => result.failed.push(TrashBulkFailure { id, error }),
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn trash_list_items(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Vec<TrashItem>, String> {
    list_trash_items_at(&state.pool).await
}

#[tauri::command]
pub async fn trash_restore_item(
    state: tauri::State<'_, crate::state::AppState>,
    item_id: String,
) -> Result<TrashItem, String> {
    restore_trash_item_at(&state.pool, &state.app_dir, item_id.trim()).await
}

#[tauri::command]
pub async fn trash_purge_item(
    state: tauri::State<'_, crate::state::AppState>,
    item_id: String,
    confirm: bool,
) -> Result<TrashItem, String> {
    purge_trash_item_at(&state.pool, &state.app_dir, item_id.trim(), confirm).await
}

#[tauri::command]
pub async fn trash_purge_items(
    state: tauri::State<'_, crate::state::AppState>,
    item_ids: Vec<String>,
    confirm: bool,
) -> Result<TrashBulkResult, String> {
    purge_trash_items_at(&state.pool, &state.app_dir, &item_ids, confirm).await
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("exobox-trash-{tag}-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn test_pool(app_dir: &Path) -> SqlitePool {
        let pool = crate::db::init(app_dir).await.unwrap();
        ensure_schema(&pool).await.unwrap();
        pool
    }

    fn request(source: &Path, media_id: &str, job_id: &str) -> TransferTrashRequest {
        TransferTrashRequest {
            job_id: job_id.to_string(),
            media_id: media_id.to_string(),
            title: "Test".to_string(),
            source_path: source.to_string_lossy().to_string(),
            destination_path: "D:/archive/Test/x.mkv".to_string(),
            relative_path: "x.mkv".to_string(),
            size_bytes: 0,
            sha256: String::new(),
            drive_id: "d1".to_string(),
            reason: "transfer_move".to_string(),
            operation: "move_source".to_string(),
        }
    }

    #[tokio::test]
    async fn trash_moves_records_metadata_and_restores() {
        test_clear_trash_volumes();
        let root = TempRoot::new("roundtrip");
        let app_dir = root.path().join("app");
        let archive = root.path().join("archive");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:test-roundtrip", true);
        let source = archive.join("Episode 01.mkv");
        let content = b"original media bytes";
        std::fs::write(&source, content).unwrap();
        let expected_hash = format!("{:x}", Sha256::digest(content));
        let pool = test_pool(&app_dir).await;

        let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m1", "j1"))
            .await
            .unwrap();
        assert!(!source.exists(), "source must move out of original path");
        assert!(Path::new(&result.trashed_path).is_file());
        assert_eq!(std::fs::read(&result.trashed_path).unwrap(), content);

        let items = list_trash_items_at(&pool).await.unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.original_path, source.to_string_lossy());
        assert_eq!(item.original_volume_id, "vol:test-roundtrip");
        assert!(!item.original_drive.is_empty());
        assert_eq!(item.size_bytes, content.len() as u64);
        assert_eq!(item.sha256, expected_hash);
        assert_eq!(item.job_id, "j1");
        assert_eq!(item.media_id, "m1");
        assert_eq!(item.reason, "transfer_move");
        assert_eq!(item.state, "recoverable");
        assert_eq!(item.recovery_status, "recoverable");
        assert!(item.file_present);
        assert!(item.deleted_at > 0);

        let restored = restore_trash_item_at(&pool, &app_dir, &item.id)
            .await
            .unwrap();
        assert_eq!(restored.state, "restored");
        assert_eq!(restored.recovery_status, "restored");
        assert!(restored.restored_at.is_some());
        assert_eq!(std::fs::read(&source).unwrap(), content);
        assert!(!Path::new(&result.trashed_path).exists());
        assert!(restore_trash_item_at(&pool, &app_dir, &item.id)
            .await
            .is_err());
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn restore_detects_conflict_and_never_overwrites() {
        test_clear_trash_volumes();
        let root = TempRoot::new("conflict");
        let app_dir = root.path().join("app");
        let archive = root.path().join("archive");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:test-conflict", true);
        let source = archive.join("Movie.mkv");
        std::fs::write(&source, b"old archived content").unwrap();
        let pool = test_pool(&app_dir).await;
        let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m", "j"))
            .await
            .unwrap();

        std::fs::write(&source, b"new file must stay").unwrap();
        let error = restore_trash_item_at(&pool, &app_dir, &result.trash_item_id)
            .await
            .unwrap_err();
        assert!(
            error.contains("هم‌نام") || error.contains("بازنویسی"),
            "{error}"
        );
        assert_eq!(std::fs::read(&source).unwrap(), b"new file must stay");
        assert!(Path::new(&result.trashed_path).is_file());
        let item = load_item(&pool, &result.trash_item_id).await.unwrap();
        assert_eq!(item.state, "recoverable");
        assert!(!item.last_error.is_empty());

        std::fs::remove_file(&source).unwrap();
        let restored = restore_trash_item_at(&pool, &app_dir, &result.trash_item_id)
            .await
            .unwrap();
        assert_eq!(restored.state, "restored");
        assert_eq!(std::fs::read(&source).unwrap(), b"old archived content");
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn restore_fails_on_volume_mismatch_and_keeps_trash_item() {
        test_clear_trash_volumes();
        let root = TempRoot::new("volume");
        let app_dir = root.path().join("app");
        let archive = root.path().join("archive");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:original-drive", true);
        let source = archive.join("Episode.mkv");
        std::fs::write(&source, b"volume payload").unwrap();
        let pool = test_pool(&app_dir).await;
        let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m", "j"))
            .await
            .unwrap();

        // A different physical drive now sits on the original path.
        test_register_trash_volume(&archive, "vol:other-drive", true);
        let error = restore_trash_item_at(&pool, &app_dir, &result.trash_item_id)
            .await
            .unwrap_err();
        assert!(error.contains("هویت"), "{error}");
        assert!(!source.exists());
        assert!(Path::new(&result.trashed_path).is_file());
        let item = load_item(&pool, &result.trash_item_id).await.unwrap();
        assert_eq!(item.state, "recoverable");
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn restore_rejects_corrupted_trash_file() {
        test_clear_trash_volumes();
        let root = TempRoot::new("corrupt");
        let app_dir = root.path().join("app");
        let archive = root.path().join("archive");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:test-corrupt", true);
        let source = archive.join("Episode.mkv");
        std::fs::write(&source, b"good content").unwrap();
        let pool = test_pool(&app_dir).await;
        let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m", "j"))
            .await
            .unwrap();
        std::fs::write(&result.trashed_path, b"evil content").unwrap();
        let error = restore_trash_item_at(&pool, &app_dir, &result.trash_item_id)
            .await
            .unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        assert!(!source.exists());
        assert!(Path::new(&result.trashed_path).is_file());
        let item = load_item(&pool, &result.trash_item_id).await.unwrap();
        assert_eq!(item.state, "recoverable");
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn purge_requires_explicit_confirmation_and_keeps_history_record() {
        test_clear_trash_volumes();
        let root = TempRoot::new("purge");
        let app_dir = root.path().join("app");
        let archive = root.path().join("archive");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:test-purge", true);
        let source = archive.join("Episode.mkv");
        std::fs::write(&source, b"purge payload").unwrap();
        let pool = test_pool(&app_dir).await;
        let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m", "j"))
            .await
            .unwrap();

        assert!(
            purge_trash_item_at(&pool, &app_dir, &result.trash_item_id, false)
                .await
                .is_err()
        );
        assert!(Path::new(&result.trashed_path).is_file());

        let purged = purge_trash_item_at(&pool, &app_dir, &result.trash_item_id, true)
            .await
            .unwrap();
        assert_eq!(purged.state, "purged");
        assert_eq!(purged.recovery_status, "purged");
        assert!(!purged.file_present);
        assert!(purged.purged_at.is_some());
        assert!(!Path::new(&result.trashed_path).exists());
        assert!(
            restore_trash_item_at(&pool, &app_dir, &result.trash_item_id)
                .await
                .is_err()
        );
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn bulk_purge_requires_confirmation_and_reports_failures() {
        test_clear_trash_volumes();
        let root = TempRoot::new("bulk");
        let app_dir = root.path().join("app");
        let archive = root.path().join("archive");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:test-bulk", true);
        let pool = test_pool(&app_dir).await;
        let mut ids = Vec::new();
        for name in ["one.mkv", "two.mkv"] {
            let source = archive.join(name);
            std::fs::write(&source, name.as_bytes()).unwrap();
            let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m", "j"))
                .await
                .unwrap();
            ids.push(result.trash_item_id);
        }
        assert!(purge_trash_items_at(&pool, &app_dir, &ids, false)
            .await
            .is_err());

        let mut with_missing = ids.clone();
        with_missing.push("does-not-exist".to_string());
        let outcome = purge_trash_items_at(&pool, &app_dir, &with_missing, true)
            .await
            .unwrap();
        assert_eq!(outcome.purged.len(), 2);
        assert_eq!(outcome.failed.len(), 1);
        assert_eq!(outcome.failed[0].id, "does-not-exist");
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn failed_trash_move_leaves_source_and_creates_no_record() {
        test_clear_trash_volumes();
        let root = TempRoot::new("failed");
        let app_dir = root.path().join("app");
        let pool = test_pool(&app_dir).await;
        let missing = root.path().join("missing.mkv");
        assert!(
            trash_transfer_source(&pool, &app_dir, &request(&missing, "m", "j"))
                .await
                .is_err()
        );
        assert!(list_trash_items_at(&pool).await.unwrap().is_empty());

        let folder = root.path().join("folder.mkv");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(
            trash_transfer_source(&pool, &app_dir, &request(&folder, "m", "j"))
                .await
                .is_err()
        );
        assert!(list_trash_items_at(&pool).await.unwrap().is_empty());
        assert!(folder.is_dir());
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn persian_folder_and_filename_roundtrip() {
        test_clear_trash_volumes();
        let root = TempRoot::new("persian");
        let app_dir = root.path().join("app");
        let archive = root.path().join("آرشیو").join("سریال").join("فصل اول");
        std::fs::create_dir_all(&archive).unwrap();
        test_register_trash_volume(&archive, "vol:test-persian", true);
        let source = archive.join("قسمت اول.mkv");
        let content = "محتوای آزمایشی".as_bytes();
        std::fs::write(&source, content).unwrap();
        let pool = test_pool(&app_dir).await;

        let result = trash_transfer_source(&pool, &app_dir, &request(&source, "m", "j"))
            .await
            .unwrap();
        assert!(!source.exists());
        assert!(Path::new(&result.trashed_path).is_file());
        let restored = restore_trash_item_at(&pool, &app_dir, &result.trash_item_id)
            .await
            .unwrap();
        assert_eq!(restored.state, "restored");
        assert_eq!(std::fs::read(&source).unwrap(), content);
        test_clear_trash_volumes();
    }

    #[tokio::test]
    async fn existing_database_gets_additive_trash_table_with_backup() {
        let root = TempRoot::new("migration");
        let app_dir = root.path().join("app");
        let pool = test_pool(&app_dir).await;
        pool.close().await;
        // Simulate an older database at schema version 3.
        let db_path = app_dir.join(crate::db::DB_FILE_NAME);
        {
            let options = sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&db_path)
                .create_if_missing(false);
            let old = SqlitePool::connect_with(options).await.unwrap();
            sqlx::raw_sql("DROP TABLE IF EXISTS trash_items; PRAGMA user_version = 3")
                .execute(&old)
                .await
                .unwrap();
            old.close().await;
        }
        let migrated = crate::db::init(&app_dir).await.unwrap();
        let version: i32 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&migrated)
            .await
            .unwrap();
        assert_eq!(version, crate::db::SCHEMA_VERSION);
        assert!(list_trash_items_at(&migrated).await.unwrap().is_empty());
        // Existing data survives.
        let drives: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM storage_drives")
            .fetch_one(&migrated)
            .await
            .unwrap();
        assert_eq!(drives, 0);
        // A backup was created before the migration.
        let backups = app_dir.join("backups");
        assert!(backups.is_dir(), "backup directory must exist");
        let count = std::fs::read_dir(&backups).unwrap().count();
        assert!(count >= 1, "database backup before migration must exist");
        migrated.close().await;
    }
}
