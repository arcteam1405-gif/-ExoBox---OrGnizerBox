//! جدول‌های افزایشی موتور صف انتقال.

use sqlx::SqlitePool;

pub const DDL: &str = "
CREATE TABLE IF NOT EXISTS transfer_jobs (
    id TEXT PRIMARY KEY,
    media_id TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '',
    drive_id TEXT NOT NULL,
    source_path TEXT NOT NULL,
    destination_root TEXT NOT NULL,
    allowed_root TEXT NOT NULL,
    volume_key TEXT NOT NULL DEFAULT '',
    disk_key TEXT NOT NULL DEFAULT '',
    source_disk_key TEXT NOT NULL DEFAULT '',
    mode TEXT NOT NULL DEFAULT 'move',
    same_volume INTEGER NOT NULL DEFAULT 0,
    kind TEXT NOT NULL DEFAULT 'media',
    payload TEXT NOT NULL DEFAULT '',
    priority INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'queued',
    message TEXT NOT NULL DEFAULT '',
    error TEXT NOT NULL DEFAULT '',
    current_file TEXT NOT NULL DEFAULT '',
    total_bytes INTEGER NOT NULL DEFAULT 0,
    copied_bytes INTEGER NOT NULL DEFAULT 0,
    files_total INTEGER NOT NULL DEFAULT 0,
    files_done INTEGER NOT NULL DEFAULT 0,
    files_failed INTEGER NOT NULL DEFAULT 0,
    finalized INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    speed_bps REAL NOT NULL DEFAULT 0,
    eta_seconds INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    started_at INTEGER,
    finished_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_transfer_jobs_state ON transfer_jobs(state, priority DESC, created_at ASC);

CREATE TABLE IF NOT EXISTS transfer_files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id TEXT NOT NULL REFERENCES transfer_jobs(id) ON DELETE CASCADE,
    relative_path TEXT NOT NULL,
    source_path TEXT NOT NULL,
    destination_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'pending',
    copied_bytes INTEGER NOT NULL DEFAULT 0,
    temp_path TEXT NOT NULL DEFAULT '',
    attempts INTEGER NOT NULL DEFAULT 0,
    error TEXT NOT NULL DEFAULT '',
    updated_at INTEGER NOT NULL,
    UNIQUE(job_id, relative_path)
);
CREATE INDEX IF NOT EXISTS idx_transfer_files_job ON transfer_files(job_id, state);

CREATE TABLE IF NOT EXISTS transfer_queue_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    paused INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
INSERT OR IGNORE INTO transfer_queue_state (id, paused, updated_at) VALUES (1, 0, 0);

CREATE TABLE IF NOT EXISTS storage_reservations (
    job_id TEXT PRIMARY KEY,
    volume_key TEXT NOT NULL,
    drive_id TEXT NOT NULL,
    media_id TEXT NOT NULL,
    reserved_bytes INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'reserved',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_reservations_volume ON storage_reservations(volume_key, state);
";

async fn ensure_column(
    pool: &SqlitePool,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), String> {
    use sqlx::Row;
    let rows = sqlx::query(&format!("PRAGMA table_info({table})"))
        .fetch_all(pool)
        .await
        .map_err(|e| format!("خواندن ساختار جدول {table} ناموفق بود: {e}"))?;
    let exists = rows.iter().any(|row| {
        row.try_get::<String, _>("name")
            .map(|name| name == column)
            .unwrap_or(false)
    });
    if !exists {
        sqlx::query(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"))
            .execute(pool)
            .await
            .map_err(|e| format!("افزودن ستون {column} به {table} ناموفق بود: {e}"))?;
    }
    Ok(())
}

/// ساخت جدول‌ها (تکرارپذیر؛ روی پایگاه‌داده‌های قبلی فقط ستون‌های تازه اضافه می‌شود).
pub async fn ensure(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(DDL)
        .execute(pool)
        .await
        .map_err(|e| format!("ساخت جدول‌های صف انتقال ناموفق بود: {e}"))?;
    ensure_column(pool, "transfer_jobs", "kind", "TEXT NOT NULL DEFAULT 'media'").await?;
    ensure_column(pool, "transfer_jobs", "payload", "TEXT NOT NULL DEFAULT ''").await?;
    ensure_column(pool, "transfer_jobs", "same_volume", "INTEGER NOT NULL DEFAULT 0").await?;
    Ok(())
}
