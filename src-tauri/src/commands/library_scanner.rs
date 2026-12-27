//! EXOBOX 1.2.0 — Phase 2: incremental library scanner.
//!
//! The scanner reuses the existing Library database (`cinematec.db`) and the
//! existing `video_role` / `probe_cache` / `disk_identity` modules. It is
//! read-only for the media files: it never deletes, moves or modifies a source
//! file.
//!
//! Rules:
//! * Persistent scan state per root and per file (size + modification time).
//! * Stable volume identity; an offline drive is NEVER treated as deleted media.
//! * Removed files are marked only after a complete online scan of a verified
//!   volume.
//! * Bounded concurrency and batched SQLite writes.
//! * Cancellation keeps the state safe; the next scan resumes incrementally.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tauri::Emitter;

use crate::state::{db_error, AppState};

/// Maximum number of video files handled in one scan run; a truncated scan
/// never marks files as removed.
pub const SCAN_FILE_LIMIT: usize = 200_000;
/// Bounded concurrency for per-file processing.
pub const SCAN_CONCURRENCY: usize = 4;
/// Number of rows written per SQLite transaction.
pub const SCAN_BATCH_SIZE: usize = 200;

pub static SCAN_CANCEL: AtomicBool = AtomicBool::new(false);
static SCAN_ACTIVE: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------------------
// Schema
// ---------------------------------------------------------------------------

pub async fn ensure_schema(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS library_scan_roots (
            path TEXT PRIMARY KEY,
            normalized_path TEXT NOT NULL UNIQUE,
            volume_id TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'never',
            last_run_id INTEGER,
            last_scan_at INTEGER,
            last_error TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS library_scan_runs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            root_path TEXT NOT NULL,
            volume_id TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL,
            started_at INTEGER NOT NULL,
            finished_at INTEGER,
            discovered INTEGER NOT NULL DEFAULT 0,
            processed INTEGER NOT NULL DEFAULT 0,
            unchanged INTEGER NOT NULL DEFAULT 0,
            added INTEGER NOT NULL DEFAULT 0,
            modified INTEGER NOT NULL DEFAULT 0,
            removed INTEGER NOT NULL DEFAULT 0,
            skipped INTEGER NOT NULL DEFAULT 0,
            errors INTEGER NOT NULL DEFAULT 0,
            current_dir TEXT NOT NULL DEFAULT '',
            last_progress_path TEXT NOT NULL DEFAULT '',
            message TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_library_scan_runs_created ON library_scan_runs(started_at DESC);
        CREATE TABLE IF NOT EXISTS library_scan_files (
            normalized_path TEXT PRIMARY KEY,
            path TEXT NOT NULL,
            root_path TEXT NOT NULL,
            relative_path TEXT NOT NULL,
            volume_id TEXT NOT NULL DEFAULT '',
            file_name TEXT NOT NULL,
            size_bytes INTEGER NOT NULL,
            modified_ms INTEGER,
            role TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'present',
            first_seen_at INTEGER NOT NULL,
            last_seen_at INTEGER NOT NULL,
            last_run_id INTEGER NOT NULL,
            removed_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_library_scan_files_root ON library_scan_files(root_path, status);
        CREATE INDEX IF NOT EXISTS idx_library_scan_files_status ON library_scan_files(status);",
    )
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn normalize_excludes(excludes: &[String]) -> Vec<String> {
    excludes
        .iter()
        .map(|value| normalize_path(Path::new(value.trim())))
        .filter(|value| !value.is_empty())
        .collect()
}

fn is_excluded(target_norm: &str, excludes: &[String]) -> bool {
    excludes
        .iter()
        .any(|excluded| target_norm == excluded || target_norm.starts_with(&format!("{excluded}/")))
}

fn accepts_name(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    crate::fsutil::is_video_file(file_name)
        && !lower.ends_with(".part")
        && !super::video_role::has_sample_marker(file_name)
        && !super::video_role::has_trailer_marker(file_name)
}


// ---------------------------------------------------------------------------
// Public data types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanRequest {
    #[serde(default)]
    pub roots: Vec<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanRun {
    pub id: i64,
    pub root_path: String,
    pub volume_id: String,
    /// `running` | `completed` | `cancelled` | `offline` | `volume_mismatch` | `failed` | `interrupted`
    pub status: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub discovered: i64,
    pub processed: i64,
    pub remaining: i64,
    pub unchanged: i64,
    pub added: i64,
    pub modified: i64,
    pub removed: i64,
    pub skipped: i64,
    pub errors: i64,
    pub files_per_second: f64,
    pub current_dir: String,
    pub last_progress_path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanRoot {
    pub path: String,
    pub normalized_path: String,
    pub volume_id: String,
    /// `never` | `ok` | `offline` | `volume_mismatch` | `scanning`
    pub status: String,
    pub last_run_id: Option<i64>,
    pub last_scan_at: Option<i64>,
    pub last_error: String,
    pub present_files: i64,
    pub removed_files: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanStatus {
    pub active: bool,
    pub run: Option<LibraryScanRun>,
    pub roots: Vec<LibraryScanRoot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibraryScanFile {
    pub path: String,
    pub root_path: String,
    pub relative_path: String,
    pub volume_id: String,
    pub file_name: String,
    pub size_bytes: i64,
    pub modified_ms: Option<i64>,
    pub role: String,
    /// `present` | `removed`
    pub status: String,
    pub first_seen_at: i64,
    pub last_seen_at: i64,
    pub removed_at: Option<i64>,
}

fn run_from_row(row: &sqlx::sqlite::SqliteRow) -> LibraryScanRun {
    let started_at: i64 = row.try_get("started_at").unwrap_or(0);
    let finished_at: Option<i64> = row.try_get("finished_at").ok().flatten();
    let processed: i64 = row.try_get("processed").unwrap_or(0);
    let discovered: i64 = row.try_get("discovered").unwrap_or(0);
    let end = finished_at.unwrap_or_else(now_ms);
    let elapsed_ms = (end - started_at).max(1) as f64 / 1000.0;
    LibraryScanRun {
        id: row.try_get("id").unwrap_or(0),
        root_path: row.try_get("root_path").unwrap_or_default(),
        volume_id: row.try_get("volume_id").unwrap_or_default(),
        status: row.try_get("status").unwrap_or_default(),
        started_at,
        finished_at,
        discovered,
        processed,
        remaining: (discovered - processed).max(0),
        unchanged: row.try_get("unchanged").unwrap_or(0),
        added: row.try_get("added").unwrap_or(0),
        modified: row.try_get("modified").unwrap_or(0),
        removed: row.try_get("removed").unwrap_or(0),
        skipped: row.try_get("skipped").unwrap_or(0),
        errors: row.try_get("errors").unwrap_or(0),
        files_per_second: processed as f64 / elapsed_ms,
        current_dir: row.try_get("current_dir").unwrap_or_default(),
        last_progress_path: row.try_get("last_progress_path").unwrap_or_default(),
        message: row.try_get("message").unwrap_or_default(),
    }
}

async fn load_run(pool: &SqlitePool, id: i64) -> Result<LibraryScanRun, String> {
    let row = sqlx::query("SELECT * FROM library_scan_runs WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
    Ok(run_from_row(&row))
}

async fn create_run(
    pool: &SqlitePool,
    root_path: &str,
    volume_id: &str,
    status: &str,
    message: &str,
) -> Result<i64, String> {
    // `RETURNING id` on the same statement is safe with a connection pool
    // (last_insert_rowid() is per connection).
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO library_scan_runs (root_path, volume_id, status, started_at, message)
         VALUES (?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(root_path)
    .bind(volume_id)
    .bind(status)
    .bind(now_ms())
    .bind(message)
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    Ok(id)
}

async fn upsert_root(
    pool: &SqlitePool,
    root_path: &str,
    volume_id: &str,
    status: &str,
    error: &str,
    run_id: Option<i64>,
    scanned_at: Option<i64>,
) -> Result<(), String> {
    let normalized = normalize_path(Path::new(root_path));
    sqlx::query(
        "INSERT INTO library_scan_roots (path, normalized_path, volume_id, status, last_run_id, last_scan_at, last_error, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(normalized_path) DO UPDATE SET
            path = excluded.path,
            volume_id = CASE WHEN excluded.volume_id <> '' THEN excluded.volume_id ELSE library_scan_roots.volume_id END,
            status = excluded.status,
            last_run_id = COALESCE(excluded.last_run_id, library_scan_roots.last_run_id),
            last_scan_at = COALESCE(excluded.last_scan_at, library_scan_roots.last_scan_at),
            last_error = excluded.last_error",
    )
    .bind(root_path)
    .bind(&normalized)
    .bind(volume_id)
    .bind(status)
    .bind(run_id)
    .bind(scanned_at)
    .bind(error)
    .bind(now_ms())
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

async fn saved_root_volume(pool: &SqlitePool, root_path: &str) -> Option<String> {
    let normalized = normalize_path(Path::new(root_path));
    sqlx::query_scalar::<_, String>("SELECT volume_id FROM library_scan_roots WHERE normalized_path = ?")
        .bind(normalized)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn current_volume_id(root: &Path) -> String {
    let probe = super::disk_identity::probe_root(root);
    let stable = probe.stable_id.trim();
    if (probe.identity_confirmed || !stable.starts_with("unknown:")) && !stable.is_empty() {
        stable.to_string()
    } else {
        String::new()
    }
}

/// Mark scan runs left in `running` state by a previous process as interrupted.
/// Their file state is untouched, so the next scan resumes incrementally.
pub async fn recover_interrupted_runs(pool: &SqlitePool) -> Result<u64, String> {
    ensure_schema(pool).await?;
    let result = sqlx::query(
        "UPDATE library_scan_runs
         SET status = 'interrupted', finished_at = ?, message = ?
         WHERE status = 'running'",
    )
    .bind(now_ms())
    .bind("اجرای برنامه قطع شد؛ اسکن بعدی به‌صورت افزایشی ادامه می‌دهد.")
    .execute(pool)
    .await
    .map_err(db_error)?;
    // Roots left in `scanning` state return to their safe status.
    sqlx::query("UPDATE library_scan_roots SET status = 'ok' WHERE status = 'scanning'")
        .execute(pool)
        .await
        .map_err(db_error)?;
    Ok(result.rows_affected())
}

// ---------------------------------------------------------------------------
// Scan core
// ---------------------------------------------------------------------------

struct ScannedEntry {
    path: String,
    normalized: String,
    relative_path: String,
    file_name: String,
    size_bytes: i64,
    modified_ms: Option<i64>,
}

impl ScannedEntry {
    fn key(&self) -> String {
        self.normalized.clone()
    }
}

struct CachedRow {
    status: String,
    size_bytes: i64,
    modified_ms: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChangeKind {
    Unchanged,
    Modified,
    Added,
}

struct ProcessedEntry {
    entry: ScannedEntry,
    kind: ChangeKind,
    role: String,
}

fn classify_role(entry: &ScannedEntry) -> String {
    let probe = super::video_role::ProbeSummary {
        has_video_stream: true,
        ..Default::default()
    };
    let ctx = super::video_role::RoleContext {
        series_context: false,
        work_identity_known: false,
        allow_short_feature: false,
        source_confirmed_trailer: false,
        manual_role: None,
        in_extras_folder: false,
        probe_available: false,
    };
    super::video_role::classify(&entry.file_name, entry.size_bytes.max(0) as u64, &probe, &ctx)
        .role
        .as_str()
        .to_string()
}

async fn process_chunk(
    chunk: Vec<ScannedEntry>,
    cache: &HashMap<String, CachedRow>,
) -> Vec<ProcessedEntry> {
    let mut jobs = tokio::task::JoinSet::new();
    let mut results: Vec<(usize, ProcessedEntry)> = Vec::new();
    for (index, entry) in chunk.into_iter().enumerate() {
        let cached = cache
            .get(&entry.key())
            .map(|row| (row.status.clone(), row.size_bytes, row.modified_ms));
        jobs.spawn(async move {
            let kind = match &cached {
                Some((status, size, modified)) if status == "present" => {
                    if *size == entry.size_bytes && *modified == entry.modified_ms {
                        ChangeKind::Unchanged
                    } else {
                        ChangeKind::Modified
                    }
                }
                _ => ChangeKind::Added,
            };
            let role = classify_role(&entry);
            (index, ProcessedEntry { entry, kind, role })
        });
        if jobs.len() >= SCAN_CONCURRENCY {
            if let Some(Ok(value)) = jobs.join_next().await {
                results.push(value);
            }
        }
    }
    while let Some(joined) = jobs.join_next().await {
        if let Ok(value) = joined {
            results.push(value);
        }
    }
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, item)| item).collect()
}

async fn flush_batch(
    pool: &SqlitePool,
    root_path: &str,
    volume_id: &str,
    run_id: i64,
    batch: &[ProcessedEntry],
    timestamp: i64,
) -> Result<(), String> {
    if batch.is_empty() {
        return Ok(());
    }
    let mut tx = pool.begin().await.map_err(db_error)?;
    for item in batch {
        sqlx::query(
            "INSERT INTO library_scan_files
                (normalized_path, path, root_path, relative_path, volume_id, file_name,
                 size_bytes, modified_ms, role, status, first_seen_at, last_seen_at, last_run_id, removed_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'present', ?, ?, ?, NULL)
             ON CONFLICT(normalized_path) DO UPDATE SET
                path = excluded.path,
                root_path = excluded.root_path,
                relative_path = excluded.relative_path,
                volume_id = excluded.volume_id,
                file_name = excluded.file_name,
                size_bytes = excluded.size_bytes,
                modified_ms = excluded.modified_ms,
                role = excluded.role,
                status = 'present',
                last_seen_at = excluded.last_seen_at,
                last_run_id = excluded.last_run_id,
                removed_at = NULL",
        )
        .bind(&item.entry.normalized)
        .bind(&item.entry.path)
        .bind(root_path)
        .bind(&item.entry.relative_path)
        .bind(volume_id)
        .bind(&item.entry.file_name)
        .bind(item.entry.size_bytes)
        .bind(item.entry.modified_ms)
        .bind(&item.role)
        .bind(timestamp)
        .bind(timestamp)
        .bind(run_id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

async fn update_run_progress(
    pool: &SqlitePool,
    run: &LibraryScanRun,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE library_scan_runs SET
            discovered = ?, processed = ?, unchanged = ?, added = ?, modified = ?, removed = ?,
            skipped = ?, errors = ?, current_dir = ?, last_progress_path = ?
         WHERE id = ?",
    )
    .bind(run.discovered)
    .bind(run.processed)
    .bind(run.unchanged)
    .bind(run.added)
    .bind(run.modified)
    .bind(run.removed)
    .bind(run.skipped)
    .bind(run.errors)
    .bind(&run.current_dir)
    .bind(&run.last_progress_path)
    .bind(run.id)
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

/// Scan one root incrementally. Read-only for media files.
pub async fn scan_root_at<F>(
    pool: &SqlitePool,
    root_text: &str,
    excludes: &[String],
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<LibraryScanRun, String>
where
    F: FnMut(&LibraryScanRun),
{
    ensure_schema(pool).await?;
    let root_trimmed = root_text.trim();
    if root_trimmed.is_empty() {
        return Err("مسیر ریشه اسکن خالی است.".to_string());
    }
    let root_path = PathBuf::from(root_trimmed);
    let excludes_norm = normalize_excludes(excludes);
    let saved_volume = saved_root_volume(pool, root_trimmed).await;

    // 1) Offline root or drive: never treat as deleted media.
    let metadata = std::fs::metadata(&root_path);
    let online = matches!(&metadata, Ok(meta) if meta.is_dir());
    if !online {
        let run_id = create_run(
            pool,
            root_trimmed,
            saved_volume.as_deref().unwrap_or(""),
            "offline",
            "مسیر یا درایو در دسترس نیست (آفلاین). فایل‌های قبلی حذف‌شده علامت نمی‌خورند.",
        )
        .await?;
        upsert_root(
            pool,
            root_trimmed,
            saved_volume.as_deref().unwrap_or(""),
            "offline",
            "مسیر یا درایو در دسترس نیست.",
            Some(run_id),
            None,
        )
        .await?;
        let run = load_run(pool, run_id).await?;
        on_progress(&run);
        return Ok(run);
    }

    // 2) Stable volume identity check (fail closed on mismatch).
    let current_volume = current_volume_id(&root_path);
    if let Some(saved) = saved_volume.as_deref() {
        let verified = super::data_manager::check_saved_identity(
            saved,
            &super::disk_identity::probe_root(&root_path),
        );
        if verified == super::data_manager::SavedIdentityCheck::Mismatch {
            let run_id = create_run(
                pool,
                root_trimmed,
                &current_volume,
                "volume_mismatch",
                "هویت درایو فعلی با هویت ثبت‌شده یکسان نیست؛ فایل‌ها حذف‌شده علامت نمی‌خورند.",
            )
            .await?;
            upsert_root(
                pool,
                root_trimmed,
                saved,
                "volume_mismatch",
                "هویت درایو یکسان نیست.",
                Some(run_id),
                None,
            )
            .await?;
            let run = load_run(pool, run_id).await?;
            on_progress(&run);
            return Ok(run);
        }
    }

    let volume_id = if current_volume.is_empty() {
        saved_volume.as_deref().unwrap_or("").to_string()
    } else {
        current_volume
    };
    let started = Instant::now();
    let run_id = create_run(pool, root_trimmed, &volume_id, "running", "").await?;
    upsert_root(
        pool,
        root_trimmed,
        &volume_id,
        "scanning",
        "",
        Some(run_id),
        None,
    )
    .await?;

    let mut run = LibraryScanRun {
        id: run_id,
        root_path: root_trimmed.to_string(),
        volume_id: volume_id.clone(),
        status: "running".to_string(),
        started_at: now_ms(),
        ..Default::default()
    };

    // 3) Read-only directory walk.
    let mut entries: Vec<ScannedEntry> = Vec::new();
    let mut skipped: i64 = 0;
    let mut errors: i64 = 0;
    let mut truncated = false;
    let mut cancelled = false;

    let excludes_walk = excludes_norm.clone();
    let walker = jwalk::WalkDir::new(&root_path).process_read_dir(move |_depth, _path, _state, children| {
        children.retain(|child| match child {
            Ok(entry) => {
                let normalized = normalize_path(&entry.path());
                !is_excluded(&normalized, &excludes_walk)
            }
            Err(_) => true,
        });
    });
    for item in walker.into_iter() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let entry = match item {
            Ok(entry) => entry,
            Err(_) => {
                errors += 1;
                continue;
            }
        };
        if entry.read_children_error.is_some() {
            errors += 1;
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let normalized = normalize_path(&path);
        if is_excluded(&normalized, &excludes_norm) {
            skipped += 1;
            continue;
        }
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if !accepts_name(&file_name) {
            skipped += 1;
            continue;
        }
        if entries.len() >= SCAN_FILE_LIMIT {
            truncated = true;
            break;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            errors += 1;
            continue;
        };
        let size_bytes = meta.len() as i64;
        let modified_ms = meta.modified().ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64);
        let relative_path = path
            .strip_prefix(&root_path)
            .unwrap_or(path.as_path())
            .to_string_lossy()
            .replace('\\', "/");
        entries.push(ScannedEntry {
            path: path.to_string_lossy().to_string(),
            normalized,
            relative_path,
            file_name,
            size_bytes,
            modified_ms,
        });
    }

    // 4) Load the per-root cache once (no query per file).
    let cached_rows = sqlx::query(
        "SELECT normalized_path, status, size_bytes, modified_ms FROM library_scan_files WHERE root_path = ?",
    )
    .bind(root_trimmed)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let mut cache: HashMap<String, CachedRow> = HashMap::new();
    for row in &cached_rows {
        cache.insert(
            row.try_get("normalized_path").unwrap_or_default(),
            CachedRow {
                status: row.try_get("status").unwrap_or_default(),
                size_bytes: row.try_get("size_bytes").unwrap_or(0),
                modified_ms: row.try_get("modified_ms").ok().flatten(),
            },
        );
    }

    run.discovered = entries.len() as i64;
    run.skipped = skipped;
    run.errors = errors;
    let mut seen: HashSet<String> = HashSet::new();

    // 5) Bounded concurrency + batched SQLite writes.
    let mut batch: Vec<ProcessedEntry> = Vec::with_capacity(SCAN_BATCH_SIZE);
    let mut chunks = entries.chunks(SCAN_BATCH_SIZE * 2);
    'outer: while let Some(chunk) = chunks.next() {
        for sub in chunk.chunks(SCAN_BATCH_SIZE) {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break 'outer;
            }
            let handled: Vec<ScannedEntry> = sub
                .iter()
                .map(|entry| ScannedEntry {
                    path: entry.path.clone(),
                    normalized: entry.normalized.clone(),
                    relative_path: entry.relative_path.clone(),
                    file_name: entry.file_name.clone(),
                    size_bytes: entry.size_bytes,
                    modified_ms: entry.modified_ms,
                })
                .collect();
            let processed = process_chunk(handled, &cache).await;
            for item in processed {
                seen.insert(item.entry.key());
                match item.kind {
                    ChangeKind::Unchanged => run.unchanged += 1,
                    ChangeKind::Modified => run.modified += 1,
                    ChangeKind::Added => run.added += 1,
                }
                run.processed += 1;
                run.last_progress_path = item.entry.path.clone();
                run.current_dir = Path::new(&item.entry.path)
                    .parent()
                    .map(|parent| parent.to_string_lossy().to_string())
                    .unwrap_or_default();
                batch.push(item);
            }
            run.remaining = (run.discovered - run.processed).max(0);
            run.files_per_second =
                run.processed as f64 / started.elapsed().as_secs_f64().max(0.001);
            let timestamp = now_ms();
            // Note: `batch` is moved into the flush helper and returned empty.
            let to_write = std::mem::take(&mut batch);
            flush_batch(pool, root_trimmed, &volume_id, run_id, &to_write, timestamp).await?;
            update_run_progress(pool, &run).await?;
            on_progress(&run);
        }
    }

    // 6) Removed files are marked only after a complete online scan of a
    // verified volume. Offline, cancelled and truncated scans never remove.
    cancelled |= cancel.load(Ordering::Relaxed);
    let verified = !volume_id.is_empty() && root_path.is_dir()
        && current_volume_id(&root_path) == volume_id;
    if !cancelled && !truncated && errors == 0 && verified {
        let mut removed_keys: Vec<String> = cache
            .iter()
            .filter(|(key, row)| row.status == "present" && !seen.contains(*key)
                && !is_excluded(key, &excludes_norm))
            .map(|(key, _)| key.clone())
            .collect();
        removed_keys.sort();
        let mut tx = pool.begin().await.map_err(db_error)?;
        for chunk in removed_keys.chunks(SCAN_BATCH_SIZE) {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            for key in chunk {
                sqlx::query(
                    "UPDATE library_scan_files SET status = 'removed', removed_at = ?, last_run_id = ?
                     WHERE normalized_path = ? AND root_path = ? AND status = 'present'",
                )
                .bind(now_ms())
                .bind(run_id)
                .bind(key)
                .bind(root_trimmed)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
                run.removed += 1;
            }
        }
        if cancelled || !root_path.is_dir() || current_volume_id(&root_path) != volume_id {
            tx.rollback().await.map_err(db_error)?;
            run.removed = 0;
            if !cancelled { run.errors += 1; }
        } else {
            tx.commit().await.map_err(db_error)?;
        }
    }

    let finished_at = now_ms();
    run.finished_at = Some(finished_at);
    run.files_per_second = run.processed as f64 / started.elapsed().as_secs_f64().max(0.001);
    run.remaining = if cancelled || truncated {
        (run.discovered - run.processed).max(0)
    } else {
        0
    };
    run.status = if cancelled {
        "cancelled".to_string()
    } else if run.errors > 0 || truncated {
        "failed".to_string()
    } else {
        "completed".to_string()
    };
    run.message = if cancelled {
        "اسکن به درخواست کاربر متوقف شد؛ هیچ فایلی حذف‌شده علامت نخورد و اسکن بعدی افزایشی ادامه می‌دهد.".to_string()
    } else if run.errors > 0 {
        format!("اسکن ناقص بود. {} خطا رخ داد و هیچ مسیر قبلی حذف‌شده علامت نخورد.",run.errors)
    } else if truncated {
        format!(
            "سقف {} فایل رسید؛ اسکن ناقص است و هیچ فایلی حذف‌شده علامت نخورد.",
            SCAN_FILE_LIMIT
        )
    } else {
        format!(
            "اسکن کامل شد: {} فایل، {} جدید، {} تغییرکرده، {} بدون تغییر، {} حذف‌شده، {} ردشده، {} خطا.",
            run.processed, run.added, run.modified, run.unchanged, run.removed, run.skipped, run.errors
        )
    };
    sqlx::query(
        "UPDATE library_scan_runs SET
            volume_id = ?, status = ?, finished_at = ?, discovered = ?, processed = ?,
            unchanged = ?, added = ?, modified = ?, removed = ?, skipped = ?, errors = ?,
            current_dir = ?, last_progress_path = ?, message = ?
         WHERE id = ?",
    )
    .bind(&volume_id)
    .bind(&run.status)
    .bind(finished_at)
    .bind(run.discovered)
    .bind(run.processed)
    .bind(run.unchanged)
    .bind(run.added)
    .bind(run.modified)
    .bind(run.removed)
    .bind(run.skipped)
    .bind(run.errors)
    .bind(&run.current_dir)
    .bind(&run.last_progress_path)
    .bind(&run.message)
    .bind(run_id)
    .execute(pool)
    .await
    .map_err(db_error)?;
    upsert_root(
        pool,
        root_trimmed,
        &volume_id,
        if run.status == "completed" { "ok" } else { &run.status },
        if run.status == "completed" { "" } else { &run.message },
        Some(run_id),
        Some(finished_at),
    )
    .await?;
    let final_run = load_run(pool, run_id).await?;
    on_progress(&final_run);
    Ok(final_run)
}

/// Scan a list of roots with the same cancel flag. Each root gets its own run
/// row (scan history).
pub async fn scan_roots_at<F>(
    pool: &SqlitePool,
    roots: &[String],
    excludes: &[String],
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<Vec<LibraryScanRun>, String>
where
    F: FnMut(&LibraryScanRun),
{
    ensure_schema(pool).await?;
    recover_interrupted_runs(pool).await?;
    let mut runs = Vec::new();
    let mut errors = Vec::new();
    for root in roots {
        let root_text = root.trim();
        if root_text.is_empty() {
            continue;
        }
        match scan_root_at(pool, root_text, excludes, cancel, &mut on_progress).await {
            Ok(run) => runs.push(run),
            Err(error) => errors.push(format!("{root_text}: {error}")),
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
    }
    if !errors.is_empty() && runs.is_empty() {
        return Err(errors.join("؛ "));
    }
    if runs.is_empty() && !roots.iter().all(|root| root.trim().is_empty()) {
        return Err("هیچ ریشه اسکن معتبری پردازش نشد.".to_string());
    }
    Ok(runs)
}

/// Load the latest run (or one run by id) plus roots summary.
pub async fn status_at(pool: &SqlitePool, run_id: Option<i64>) -> Result<LibraryScanStatus, String> {
    ensure_schema(pool).await?;
    let run = match run_id {
        Some(id) => Some(load_run(pool, id).await?),
        None => {
            let row = sqlx::query("SELECT * FROM library_scan_runs ORDER BY id DESC LIMIT 1")
                .fetch_optional(pool)
                .await
                .map_err(db_error)?;
            row.as_ref().map(run_from_row)
        }
    };
    let root_rows = sqlx::query(
        "SELECT r.path, r.normalized_path, r.volume_id, r.status, r.last_run_id, r.last_scan_at, r.last_error,
            (SELECT COUNT(*) FROM library_scan_files f WHERE f.root_path = r.path AND f.status = 'present') AS present_files,
            (SELECT COUNT(*) FROM library_scan_files f WHERE f.root_path = r.path AND f.status = 'removed') AS removed_files
         FROM library_scan_roots r ORDER BY r.path",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let roots = root_rows
        .iter()
        .map(|row| LibraryScanRoot {
            path: row.try_get("path").unwrap_or_default(),
            normalized_path: row.try_get("normalized_path").unwrap_or_default(),
            volume_id: row.try_get("volume_id").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
            last_run_id: row.try_get("last_run_id").ok().flatten(),
            last_scan_at: row.try_get("last_scan_at").ok().flatten(),
            last_error: row.try_get("last_error").unwrap_or_default(),
            present_files: row.try_get("present_files").unwrap_or(0),
            removed_files: row.try_get("removed_files").unwrap_or(0),
        })
        .collect();
    Ok(LibraryScanStatus {
        active: SCAN_ACTIVE.load(Ordering::SeqCst),
        run,
        roots,
    })
}

pub async fn history_at(pool: &SqlitePool, limit: i64) -> Result<Vec<LibraryScanRun>, String> {
    ensure_schema(pool).await?;
    let rows = sqlx::query("SELECT * FROM library_scan_runs ORDER BY id DESC LIMIT ?")
        .bind(limit.clamp(1, 200))
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(run_from_row).collect())
}

pub async fn files_at(
    pool: &SqlitePool,
    root_path: Option<&str>,
    status: Option<&str>,
    limit: i64,
) -> Result<Vec<LibraryScanFile>, String> {
    ensure_schema(pool).await?;
    let rows = sqlx::query(
        "SELECT * FROM library_scan_files
         WHERE (?1 IS NULL OR root_path = ?1)
           AND (?2 IS NULL OR status = ?2)
         ORDER BY path LIMIT ?3",
    )
    .bind(root_path)
    .bind(status)
    .bind(limit.clamp(1, 5000))
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|row| LibraryScanFile {
            path: row.try_get("path").unwrap_or_default(),
            root_path: row.try_get("root_path").unwrap_or_default(),
            relative_path: row.try_get("relative_path").unwrap_or_default(),
            volume_id: row.try_get("volume_id").unwrap_or_default(),
            file_name: row.try_get("file_name").unwrap_or_default(),
            size_bytes: row.try_get("size_bytes").unwrap_or(0),
            modified_ms: row.try_get("modified_ms").ok().flatten(),
            role: row.try_get("role").unwrap_or_default(),
            status: row.try_get("status").unwrap_or_default(),
            first_seen_at: row.try_get("first_seen_at").unwrap_or(0),
            last_seen_at: row.try_get("last_seen_at").unwrap_or(0),
            removed_at: row.try_get("removed_at").ok().flatten(),
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn library_scan_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: LibraryScanRequest,
) -> Result<LibraryScanStatus, String> {
    if request.roots.iter().all(|root| root.trim().is_empty()) {
        return Err("هیچ پوشه‌ای برای اسکن انتخاب نشده است.".to_string());
    }
    if SCAN_ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("یک اسکن کتابخانه از قبل در حال اجراست.".to_string());
    }
    SCAN_CANCEL.store(false, Ordering::SeqCst);
    let pool = state.pool.clone();
    let roots = request.roots.clone();
    let excludes = request.excludes.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_emit = Instant::now();
        let result = scan_roots_at(&pool, &roots, &excludes, &SCAN_CANCEL, |run| {
            if last_emit.elapsed() >= Duration::from_millis(150) {
                last_emit = Instant::now();
                let _ = app.emit("library-scan-progress", run.clone());
            }
        })
        .await;
        match result {
            Ok(runs) => {
                if let Some(last) = runs.last() {
                    let _ = app.emit("library-scan-progress", last.clone());
                }
            }
            Err(error) => {
                let _ = app.emit(
                    "library-scan-progress",
                    serde_json::json!({"status": "failed", "message": error}),
                );
            }
        }
        SCAN_ACTIVE.store(false, Ordering::SeqCst);
    });
    status_at(&state.pool, None).await
}

#[tauri::command]
pub fn library_scan_cancel() -> bool {
    SCAN_CANCEL.store(true, Ordering::SeqCst);
    true
}

#[tauri::command]
pub async fn library_scan_status(
    state: tauri::State<'_, AppState>,
    run_id: Option<i64>,
) -> Result<LibraryScanStatus, String> {
    status_at(&state.pool, run_id).await
}

#[tauri::command]
pub async fn library_scan_history(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<LibraryScanRun>, String> {
    history_at(&state.pool, limit.unwrap_or(20)).await
}

#[tauri::command]
pub async fn library_scan_files(
    state: tauri::State<'_, AppState>,
    root_path: Option<String>,
    status: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<LibraryScanFile>, String> {
    files_at(
        &state.pool,
        root_path.as_deref(),
        status.as_deref(),
        limit.unwrap_or(500),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "exo-libscan-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path, size: usize) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, vec![0u8; size]).unwrap();
    }

    async fn test_pool() -> SqlitePool {
        let dir = temp_dir("db");
        crate::db::init(&dir).await.unwrap()
    }

    async fn run_scan(root: &Path) -> LibraryScanRun {
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        scan_root_at(
            &pool,
            &root.to_string_lossy(),
            &[],
            &cancel,
            |_| {},
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn intelligence_new_exclusions_are_not_deletions() {
        let root = temp_dir("excluded-later");
        let sub = root.join("skip");
        std::fs::create_dir_all(&sub).unwrap();
        touch(&sub.join("keep.mkv"), 100);
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        let first = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {}).await.unwrap();
        assert_eq!(first.added, 1);
        let next = scan_root_at(&pool, &root.to_string_lossy(), &[sub.to_string_lossy().into_owned()], &cancel, |_| {}).await.unwrap();
        assert_eq!(next.removed, 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn first_full_scan_records_all_files() {
        let root = temp_dir("first");
        touch(&root.join("Movie.2020.mkv"), 100);
        touch(&root.join("Season 01").join("S01E01.mp4"), 50);
        touch(&root.join("Season 01").join("S01E02.mp4"), 50);
        touch(&root.join("poster.jpg"), 10);
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        let run = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(run.status, "completed");
        assert_eq!(run.discovered, 3);
        assert_eq!(run.processed, 3);
        assert_eq!(run.added, 3);
        assert_eq!(run.modified, 0);
        assert_eq!(run.unchanged, 0);
        assert_eq!(run.removed, 0);
        assert_eq!(run.remaining, 0);
        assert!(run.skipped >= 1);
        assert!(run.files_per_second > 0.0);
        let files = files_at(&pool, Some(&root.to_string_lossy()), Some("present"), 100)
            .await
            .unwrap();
        assert_eq!(files.len(), 3);
        assert!(!files.iter().any(|file| file.file_name == "poster.jpg"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn incremental_second_scan_detects_unchanged_modified_new_and_removed() {
        let root = temp_dir("incremental");
        touch(&root.join("keep.mkv"), 100);
        touch(&root.join("change.mp4"), 100);
        touch(&root.join("remove.avi"), 100);
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        let first = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(first.added, 3);
        assert_eq!(first.discovered, 3);

        // Second scan: nothing changed.
        let second = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.modified, 0);
        assert_eq!(second.removed, 0);
        assert_eq!(second.unchanged, 3);

        // Change one file size, add one new file, remove one file.
        touch(&root.join("change.mp4"), 200);
        touch(&root.join("new.mkv"), 300);
        std::fs::remove_file(root.join("remove.avi")).unwrap();
        let third = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(third.status, "completed");
        assert_eq!(third.added, 1);
        assert_eq!(third.modified, 1);
        assert_eq!(third.unchanged, 1);
        assert_eq!(third.removed, 1);
        let files = files_at(&pool, Some(&root.to_string_lossy()), None, 100)
            .await
            .unwrap();
        let removed = files
            .iter()
            .find(|file| file.file_name == "remove.avi")
            .unwrap();
        assert_eq!(removed.status, "removed");
        assert!(removed.removed_at.is_some());
        assert_eq!(
            files
                .iter()
                .filter(|file| file.status == "present")
                .count(),
            3
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn offline_drive_does_not_mark_files_removed_and_reconnect_keeps_them() {
        let root = temp_dir("offline");
        touch(&root.join("episode1.mkv"), 100);
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        let first = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(first.added, 1);

        // Simulate offline: directory is not available.
        let moved = root.with_extension("offline-moved");
        std::fs::rename(&root, &moved).unwrap();
        let offline = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(offline.status, "offline");
        assert_eq!(offline.removed, 0);
        let files = files_at(&pool, Some(&root.to_string_lossy()), Some("present"), 100)
            .await
            .unwrap();
        assert_eq!(files.len(), 1, "offline drive must not remove media");

        // Reconnect: same files, unchanged, nothing removed.
        std::fs::rename(&moved, &root).unwrap();
        let reconnected = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(reconnected.status, "completed");
        assert_eq!(reconnected.unchanged, 1);
        assert_eq!(reconnected.added, 0);
        assert_eq!(reconnected.removed, 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn cancellation_stops_safely_and_keeps_state() {
        let root = temp_dir("cancel");
        for index in 0..20 {
            touch(&root.join(format!("ep{index:02}.mkv")), 50);
        }
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        // Pre-cancelled scan stops before processing any file.
        cancel.store(true, Ordering::SeqCst);
        let run = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(run.status, "cancelled");
        assert_eq!(run.processed, 0);
        assert_eq!(run.removed, 0);

        // Next scan (resume) processes all files; nothing was lost.
        cancel.store(false, Ordering::SeqCst);
        let resumed = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(resumed.status, "completed");
        assert_eq!(resumed.added, 20);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn recovery_after_restart_marks_interrupted_and_resumes() {
        let root = temp_dir("recover");
        touch(&root.join("one.mkv"), 100);
        touch(&root.join("two.mkv"), 100);
        let pool = test_pool().await;
        // Simulate a previous process that died mid-scan.
        let stale_id = create_run(&pool, &root.to_string_lossy(), "", "running", "")
            .await
            .unwrap();
        upsert_root(
            &pool,
            &root.to_string_lossy(),
            "",
            "scanning",
            "",
            Some(stale_id),
            None,
        )
        .await
        .unwrap();
        let recovered = recover_interrupted_runs(&pool).await.unwrap();
        assert_eq!(recovered, 1);
        let stale = load_run(&pool, stale_id).await.unwrap();
        assert_eq!(stale.status, "interrupted");
        // The next scan completes and caches the files.
        let cancel = AtomicBool::new(false);
        let run = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(run.status, "completed");
        assert_eq!(run.processed, 2);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[tokio::test]
    async fn multiple_volumes_are_tracked_separately() {
        let root_a = temp_dir("vol-a");
        let root_b = temp_dir("vol-b");
        touch(&root_a.join("a.mkv"), 100);
        touch(&root_b.join("b1.mkv"), 100);
        touch(&root_b.join("b2.mkv"), 100);
        super::super::disk_identity::test_register_volume_id(&root_a, "vol:test-a", true);
        super::super::disk_identity::test_register_volume_id(&root_b, "vol:test-b", true);
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        let runs = scan_roots_at(
            &pool,
            &[
                root_a.to_string_lossy().to_string(),
                root_b.to_string_lossy().to_string(),
            ],
            &[],
            &cancel,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].volume_id, "vol:test-a");
        assert_eq!(runs[1].volume_id, "vol:test-b");
        let status = status_at(&pool, None).await.unwrap();
        assert_eq!(status.roots.len(), 2);
        let files_a = files_at(&pool, Some(&root_a.to_string_lossy()), None, 100)
            .await
            .unwrap();
        assert_eq!(files_a.len(), 1);
        assert_eq!(files_a[0].volume_id, "vol:test-a");
        let files_b = files_at(&pool, Some(&root_b.to_string_lossy()), None, 100)
            .await
            .unwrap();
        assert_eq!(files_b.len(), 2);
        assert_eq!(files_b[0].volume_id, "vol:test-b");

        // Different volume on the same root path is rejected (fail closed).
        super::super::disk_identity::test_register_volume_id(&root_a, "vol:other", true);
        let mismatch = scan_root_at(&pool, &root_a.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(mismatch.status, "volume_mismatch");
        assert_eq!(mismatch.removed, 0);
        let again = scan_root_at(&pool, &root_a.to_string_lossy(), &[], &cancel, |_| {}).await.unwrap();
        assert_eq!(again.status, "volume_mismatch", "a mismatch must not rebind the root");
        std::fs::remove_dir_all(&root_a).unwrap();
        std::fs::remove_dir_all(&root_b).unwrap();
    }

    #[tokio::test]
    async fn large_directory_tree_is_scanned_completely() {
        let root = temp_dir("large");
        for season in 1..=5 {
            for episode in 1..=20 {
                touch(
                    &root
                        .join(format!("Season {season:02}"))
                        .join(format!("S{season:02}E{episode:02}.mkv")),
                    32,
                );
            }
        }
        let pool = test_pool().await;
        let cancel = AtomicBool::new(false);
        let first = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(first.status, "completed");
        assert_eq!(first.processed, 100);
        assert_eq!(first.added, 100);
        let second = scan_root_at(&pool, &root.to_string_lossy(), &[], &cancel, |_| {})
            .await
            .unwrap();
        assert_eq!(second.unchanged, 100);
        assert_eq!(second.added, 0);
        let history = history_at(&pool, 10).await.unwrap();
        assert!(history.len() >= 2);
        let status = status_at(&pool, None).await.unwrap();
        assert_eq!(status.roots[0].present_files, 100);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
