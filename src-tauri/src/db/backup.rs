//! پشتیبان‌گیری و بازیابی پایگاه‌داده.
//!
//! پیش از هر Migration روی پایگاه‌داده موجود، یک نسخه پشتیبان سازگار با WAL با
//! `VACUUM INTO` ساخته می‌شود (اسنپ‌شات تراکنشی شامل محتوای فایل `-wal`).
//! پس از ساخت، سلامت بکاپ با `PRAGMA integrity_check` و `PRAGMA foreign_key_check`
//! بررسی می‌شود. اگر بکاپ سالم نباشد، Migration ادامه پیدا نمی‌کند.
//!
//! فراداده هر بکاپ در فایل `<name>.db.json` کنار خود بکاپ نگهداری می‌شود تا
//! خود پایگاه‌داده پیش از بکاپ تغییر نکند.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

pub const BACKUP_DIR_NAME: &str = "backups";
pub const POLICY_FILE_NAME: &str = "backup-policy.json";
pub const DEFAULT_RETENTION: usize = 3;
pub const MAX_RETENTION: usize = 50;
/// سقف پیش‌فرض حجم کل بکاپ‌ها: ۲۰ GiB.
pub const DEFAULT_MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024 * 1024;

/// سیاست نگه‌داری بکاپ‌ها (قابل تنظیم با `backup-policy.json` یا API).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupPolicy {
    /// تعداد نسخه‌های نگهداری‌شده (دست‌کم ۱؛ آخرین نسخه سالم هرگز حذف نمی‌شود).
    pub retention: usize,
    /// سقف مجموع حجم بکاپ‌ها بر حسب بایت.
    pub max_total_bytes: u64,
}

impl Default for BackupPolicy {
    fn default() -> Self {
        Self {
            retention: DEFAULT_RETENTION,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
        }
    }
}

impl BackupPolicy {
    pub fn sanitized(mut self) -> Self {
        self.retention = self.retention.clamp(1, MAX_RETENTION);
        if self.max_total_bytes == 0 {
            self.max_total_bytes = DEFAULT_MAX_TOTAL_BYTES;
        }
        self
    }
}

/// مشخصات یک نسخه پشتیبان.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMeta {
    pub id: String,
    pub file_name: String,
    /// علت ساخت: `pre-migration`، `pre-restore` یا دستی.
    pub reason: String,
    pub app_version: String,
    pub from_schema_version: i32,
    pub to_schema_version: i32,
    pub size_bytes: u64,
    pub sha256: String,
    pub integrity_ok: bool,
    pub foreign_key_ok: bool,
    pub media_items: i64,
    pub created_at: u64,
    /// اثر انگشت سبک پایگاه‌داده مبدأ برای جلوگیری از بکاپ تکراری.
    #[serde(default)]
    pub source_fingerprint: String,
}

/// نتیجه بازیابی کنترل‌شده.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreReport {
    pub restored_from: String,
    pub integrity_ok: bool,
    pub foreign_key_ok: bool,
    pub media_items: i64,
    pub pre_restore_backup: Option<String>,
}

/// سیاست نگه‌داری را از `backup-policy.json` می‌خواند؛ اگر نبود پیش‌فرض است.
pub fn load_policy(app_data_dir: &Path) -> BackupPolicy {
    let path = app_data_dir.join(POLICY_FILE_NAME);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<BackupPolicy>(&raw).ok())
        .unwrap_or_default()
        .sanitized()
}

pub fn save_policy(app_data_dir: &Path, policy: BackupPolicy) -> Result<BackupPolicy, String> {
    let policy = policy.sanitized();
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("ساخت پوشه داده برنامه ناموفق بود: {e}"))?;
    let raw = serde_json::to_string_pretty(&policy)
        .map_err(|e| format!("ساخت JSON سیاست بکاپ ناموفق بود: {e}"))?;
    std::fs::write(app_data_dir.join(POLICY_FILE_NAME), raw)
        .map_err(|e| format!("ذخیره سیاست بکاپ ناموفق بود: {e}"))?;
    Ok(policy)
}

pub fn backup_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(BACKUP_DIR_NAME)
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// هش SHA-256 یک فایل با خواندن تکه‌تکه (بدون بارگذاری کامل در RAM).
pub fn sha256_file(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("بازکردن فایل برای هش ناموفق بود ({}): {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("خواندن فایل برای هش ناموفق بود: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// سلامت یک فایل SQLite را بررسی می‌کند: `integrity_check` و `foreign_key_check`.
/// خروجی: (سالم بودن یکپارچگی، سالم بودن کلیدهای خارجی، تعداد عنوان‌ها).
pub async fn verify_db_file(path: &Path) -> Result<(bool, bool, i64), String> {
    if !path.exists() {
        return Err(format!("فایل پایگاه‌داده وجود ندارد: {}", path.display()));
    }
    // ابتدا تلاش خواندنی تا فایل بکاپ تغییر نکند (حالت journal عوض نشود).
    let read_only = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(false)
        .read_only(true);
    let pool = match SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(read_only)
        .await
    {
        Ok(pool) => pool,
        Err(_) => {
            let options = SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(false)
                .journal_mode(SqliteJournalMode::Wal)
                .foreign_keys(true);
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await
                .map_err(|e| format!("بازکردن بکاپ برای بررسی سلامت ناموفق بود: {e}"))?
        }
    };

    let integrity_rows = sqlx::query("PRAGMA integrity_check")
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("اجرای integrity_check ناموفق بود: {e}"))?;
    let integrity_ok = !integrity_rows.is_empty()
        && integrity_rows.iter().all(|row| {
            row.try_get::<String, _>(0)
                .map(|value| value.eq_ignore_ascii_case("ok"))
                .unwrap_or(false)
        });

    let fk_rows = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&pool)
        .await
        .map_err(|e| format!("اجرای foreign_key_check ناموفق بود: {e}"))?;
    let foreign_key_ok = fk_rows.is_empty();

    let media_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items")
        .fetch_one(&pool)
        .await
        .unwrap_or(0);

    // اتصال خواندنی ممکن است فایل‌های جانبی -wal/-shm خالی ساخته باشد؛ پاک‌سازی بی‌خطر.
    let _ = pool.close().await;
    Ok((integrity_ok, foreign_key_ok, media_count))
}

fn fingerprint(app_data_dir: &Path, db_file: &str) -> String {
    let mut parts = Vec::new();
    for suffix in ["", "-wal"] {
        let path = app_data_dir.join(format!("{db_file}{suffix}"));
        match std::fs::metadata(&path) {
            Ok(meta) => {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                parts.push(format!("{}:{mtime}", meta.len()));
            }
            Err(_) => parts.push("none".to_string()),
        }
    }
    parts.join("|")
}

fn meta_path(db_backup_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.json", db_backup_path.display()))
}

/// فهرست بکاپ‌ها به ترتیب جدیدترین.
pub fn list_backups(app_data_dir: &Path) -> Vec<BackupMeta> {
    let dir = backup_dir(app_data_dir);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(meta) = serde_json::from_str::<BackupMeta>(&raw) {
                out.push(meta);
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
    out
}

fn find_meta(app_data_dir: &Path, id: &str) -> Option<(BackupMeta, PathBuf)> {
    let dir = backup_dir(app_data_dir);
    let db_file = dir.join(format!("cinematec-backup-{id}.db"));
    let mp = meta_path(&db_file);
    let raw = std::fs::read_to_string(mp).ok()?;
    let meta: BackupMeta = serde_json::from_str(&raw).ok()?;
    if meta.id == id {
        Some((meta, db_file))
    } else {
        None
    }
}

/// سیاست نگه‌داری: نسخه‌های اضافه را حذف می‌کند؛ آخرین بکاپ سالم هرگز حذف نمی‌شود.
/// خروجی: شناسه‌های حذف‌شده.
pub fn apply_retention(app_data_dir: &Path, policy: &BackupPolicy) -> Vec<String> {
    let policy = policy.clone().sanitized();
    let dir = backup_dir(app_data_dir);
    let backups = list_backups(app_data_dir);

    let mut kept: Vec<&BackupMeta> = Vec::new();
    let mut removed = Vec::new();
    let mut kept_total_bytes: u64 = 0;
    let mut healthy_kept = false;

    for meta in &backups {
        let file = dir.join(&meta.file_name);
        let file_exists = file.exists();
        let healthy = meta.integrity_ok && file_exists;
        let within_count = kept.len() < policy.retention;
        let within_bytes = kept_total_bytes.saturating_add(meta.size_bytes) <= policy.max_total_bytes;

        // آخرین بکاپ سالم همیشه می‌ماند، حتی اگر از سیاست‌ها بزرگ‌تر باشد.
        let keep = if healthy && !healthy_kept {
            true
        } else {
            within_count && within_bytes && healthy
        };

        if keep {
            if healthy {
                healthy_kept = true;
            }
            kept.push(meta);
            kept_total_bytes = kept_total_bytes.saturating_add(meta.size_bytes);
        } else {
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_file(meta_path(&file));
            removed.push(meta.id.clone());
        }
    }
    removed
}

/// ساخت بکاپ سالم از پایگاه‌داده باز شده با `pool`.
pub async fn create_backup(
    app_data_dir: &Path,
    pool: &SqlitePool,
    db_file_name: &str,
    reason: &str,
    from_version: i32,
    to_version: i32,
) -> Result<BackupMeta, String> {
    let dir = backup_dir(app_data_dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("ساخت پوشه بکاپ ناموفق بود: {e}"))?;

    let created_at = now_millis();
    let id = format!(
        "{created_at}-v{from_version}-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let file_name = format!("cinematec-backup-{id}.db");
    let target = dir.join(&file_name);

    // VACUUM INTO یک اسنپ‌شات تراکنشی سازگار با WAL می‌سازد (شامل داده‌های -wal).
    let escaped = target.display().to_string().replace('\'', "''");
    let statement = format!("VACUUM INTO '{escaped}'");
    if let Err(error) = sqlx::raw_sql(&statement).execute(pool).await {
        let _ = std::fs::remove_file(&target);
        return Err(format!("ساخت بکاپ پایگاه‌داده ناموفق بود: {error}"));
    }

    let verified = verify_db_file(&target).await;
    let (integrity_ok, foreign_key_ok, media_items) = match verified {
        Ok(values) => values,
        Err(error) => {
            let _ = std::fs::remove_file(&target);
            return Err(format!("بررسی سلامت بکاپ ناموفق بود: {error}"));
        }
    };
    if !integrity_ok || !foreign_key_ok {
        let _ = std::fs::remove_file(&target);
        return Err(format!(
            "بکاپ ساخته‌شده سالم نیست (integrity_ok={integrity_ok}، foreign_key_ok={foreign_key_ok})؛ Migration متوقف شد"
        ));
    }

    let size_bytes = std::fs::metadata(&target)
        .map(|m| m.len())
        .map_err(|e| format!("خواندن اندازه بکاپ ناموفق بود: {e}"))?;
    let sha256 = sha256_file(&target)?;

    let meta = BackupMeta {
        id,
        file_name,
        reason: reason.to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        from_schema_version: from_version,
        to_schema_version: to_version,
        size_bytes,
        sha256,
        integrity_ok,
        foreign_key_ok,
        media_items,
        created_at,
        source_fingerprint: fingerprint(app_data_dir, db_file_name),
    };
    let raw = serde_json::to_string_pretty(&meta)
        .map_err(|e| format!("ساخت JSON فراداده بکاپ ناموفق بود: {e}"))?;
    std::fs::write(meta_path(&target), raw)
        .map_err(|e| format!("ذخیره فراداده بکاپ ناموفق بود: {e}"))?;

    let policy = load_policy(app_data_dir);
    let _ = apply_retention(app_data_dir, &policy);
    Ok(meta)
}

/// بکاپ پیش از Migration. اگر بکاپ سالم آخر با همان نسخه و همان اثر انگشت
/// پایگاه‌داده موجود باشد، بکاپ تکراری ساخته نمی‌شود.
pub async fn backup_before_migration(
    app_data_dir: &Path,
    pool: &SqlitePool,
    db_file_name: &str,
    from_version: i32,
    to_version: i32,
) -> Result<BackupMeta, String> {
    let current_fp = fingerprint(app_data_dir, db_file_name);
    if let Some(latest) = list_backups(app_data_dir).into_iter().next() {
        let file = backup_dir(app_data_dir).join(&latest.file_name);
        if latest.reason == "pre-migration"
            && latest.from_schema_version == from_version
            && latest.integrity_ok
            && latest.foreign_key_ok
            && latest.source_fingerprint == current_fp
            && file.exists()
        {
            return Ok(latest);
        }
    }
    create_backup(
        app_data_dir,
        pool,
        db_file_name,
        "pre-migration",
        from_version,
        to_version,
    )
    .await
}

/// بازیابی کنترل‌شده: پیش از جایگزینی، از وضعیت فعلی بکاپ ایمنی گرفته می‌شود؛
/// سپس فایل بکاپ سالم روی فایل پایگاه‌داده کپی و فایل‌های `-wal`/`-shm` پاک می‌شوند.
///
/// توجه: پیش از صدا زدن این تابع باید تمام اتصال‌های باز به پایگاه‌داده بسته شوند.
pub async fn restore_backup(app_data_dir: &Path, backup_id: &str) -> Result<RestoreReport, String> {
    let (meta, backup_file) = find_meta(app_data_dir, backup_id)
        .ok_or_else(|| format!("بکاپ با شناسه «{backup_id}» پیدا نشد"))?;
    if !backup_file.exists() {
        return Err("فایل بکاپ وجود ندارد".to_string());
    }
    let actual_hash = sha256_file(&backup_file)?;
    if !actual_hash.eq_ignore_ascii_case(&meta.sha256) {
        return Err("هش فایل بکاپ با فراداده آن برابر نیست؛ بازیابی متوقف شد".to_string());
    }
    let (integrity_ok, foreign_key_ok, _) = verify_db_file(&backup_file).await?;
    if !integrity_ok || !foreign_key_ok {
        return Err(format!(
            "بکاپ سالم نیست (integrity_ok={integrity_ok}، foreign_key_ok={foreign_key_ok})؛ بازیابی متوقف شد"
        ));
    }

    let db_file = app_data_dir.join(db_file_name());
    // بکاپ ایمنی از وضعیت فعلی (اگر پایگاه‌داده فعلی وجود دارد و سالم است).
    let mut pre_restore_backup = None;
    if let Ok(current) = verify_db_file_no_wal(&db_file).await {
        if current.0 {
            let options = SqliteConnectOptions::new()
                .filename(&db_file)
                .create_if_missing(false)
                .journal_mode(SqliteJournalMode::Wal)
                .foreign_keys(true);
            if let Ok(pool) = SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await
            {
                let version: i32 = sqlx::query_scalar("PRAGMA user_version")
                    .fetch_one(&pool)
                    .await
                    .unwrap_or(0);
                if let Ok(created) = create_backup(
                    app_data_dir,
                    &pool,
                    db_file_name(),
                    "pre-restore",
                    version,
                    version,
                )
                .await
                {
                    pre_restore_backup = Some(created.id);
                }
                let _ = pool.close().await;
            }
        }
    }

    let tmp = app_data_dir.join(format!(
        "restore-{}.db.tmp",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    std::fs::copy(&backup_file, &tmp)
        .map_err(|e| format!("کپی فایل بکاپ به مسیر موقت ناموفق بود: {e}"))?;
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}-{}", db_file.display(), &suffix[1..]));
        let _ = std::fs::remove_file(side);
    }
    std::fs::rename(&tmp, &db_file)
        .map_err(|e| format!("جایگزینی پایگاه‌داده با بکاپ ناموفق بود: {e}"))?;
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}-{}", db_file.display(), &suffix[1..]));
        let _ = std::fs::remove_file(side);
    }

    let (integrity_ok, foreign_key_ok, media_items) = verify_db_file(&db_file).await?;
    if !integrity_ok || !foreign_key_ok {
        return Err(format!(
            "بازیابی انجام شد اما سلامت پایگاه‌داده نهایی تأیید نشد (integrity_ok={integrity_ok}، foreign_key_ok={foreign_key_ok})"
        ));
    }
    Ok(RestoreReport {
        restored_from: meta.id,
        integrity_ok,
        foreign_key_ok,
        media_items,
        pre_restore_backup,
    })
}

async fn verify_db_file_no_wal(path: &Path) -> Result<(bool, bool, i64), String> {
    verify_db_file(path).await
}

pub fn db_file_name() -> &'static str {
    super::DB_FILE_NAME
}

/// خلاصه فهرست بکاپ‌ها برای گزارش/نمایش.
pub fn backup_summary(app_data_dir: &Path) -> Vec<serde_json::Value> {
    list_backups(app_data_dir)
        .into_iter()
        .map(|meta| {
            serde_json::json!({
                "id": meta.id,
                "createdAt": meta.created_at,
                "reason": meta.reason,
                "schemaVersion": meta.from_schema_version,
                "sizeBytes": meta.size_bytes,
                "healthy": meta.integrity_ok && meta.foreign_key_ok,
                "mediaItems": meta.media_items,
                "fileExists": backup_dir(app_data_dir).join(&meta.file_name).exists(),
            })
        })
        .collect()
}
