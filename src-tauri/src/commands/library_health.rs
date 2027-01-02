//! EXOBOX 1.2.0 — Library Health Check — Phase 1: read-only file verification
//! and library-to-scanner reconciliation.
//!
//! Rules:
//! * Verification is read-only for media files: no move, no rename, no delete.
//! * Verification never deletes a database record and never inserts a new media
//!   record. The only library write is a safe path update when a uniquely
//!   matched relocated file reconnects to its existing media record.
//! * Health state lives in separate additive tables; existing library metadata
//!   and `save_library` payloads cannot overwrite it.
//! * A volume that is offline, replaced or not confidently identified is never
//!   reported as `missing`.
//! * Every associated physical file is verified independently. A record with
//!   different file states is reported as `unknown` with per-file details; it
//!   is never marked missing as a whole.
//! * Existing scanner (`library_scan_files`), `disk_identity` and
//!   `data_manager` identity checks are reused. No new scanner or transfer
//!   engine is built here.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tauri::Emitter;

use super::disk_identity::{self, VolumeSnapshot};
use crate::state::{db_error, AppState};

pub const STATUS_HEALTHY: &str = "healthy";
pub const STATUS_MISSING: &str = "missing";
pub const STATUS_OFFLINE: &str = "offline";
pub const STATUS_PERMISSION_DENIED: &str = "permission_denied";
pub const STATUS_PATH_CHANGED: &str = "path_changed";
pub const STATUS_CORRUPT: &str = "corrupt";
pub const STATUS_UNKNOWN: &str = "unknown";
pub const STATUS_PENDING: &str = "pending_verification";

const ALL_STATUSES: [&str; 8] = [
    STATUS_HEALTHY,
    STATUS_MISSING,
    STATUS_OFFLINE,
    STATUS_PERMISSION_DENIED,
    STATUS_PATH_CHANGED,
    STATUS_CORRUPT,
    STATUS_UNKNOWN,
    STATUS_PENDING,
];

/// Cancel flag for a running verification (same pattern as the library scanner).
pub static HEALTH_CANCEL: AtomicBool = AtomicBool::new(false);
static HEALTH_ACTIVE: AtomicBool = AtomicBool::new(false);

// ---------------------------------------------------------------------------
// Schema (additive only)
// ---------------------------------------------------------------------------

/// Additive health tables. Only `CREATE TABLE/INDEX IF NOT EXISTS`; existing
/// tables and rows are not changed. The database backup before migration is
/// handled by `db::init_with_options` when `SCHEMA_VERSION` increases.
pub async fn ensure_schema(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS library_health_runs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            scope TEXT NOT NULL,
            target TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL,
            incremental INTEGER NOT NULL DEFAULT 1,
            started_at INTEGER NOT NULL,
            finished_at INTEGER,
            records_total INTEGER NOT NULL DEFAULT 0,
            records_checked INTEGER NOT NULL DEFAULT 0,
            records_unchanged INTEGER NOT NULL DEFAULT 0,
            files_total INTEGER NOT NULL DEFAULT 0,
            healthy INTEGER NOT NULL DEFAULT 0,
            missing INTEGER NOT NULL DEFAULT 0,
            offline INTEGER NOT NULL DEFAULT 0,
            permission_denied INTEGER NOT NULL DEFAULT 0,
            path_changed INTEGER NOT NULL DEFAULT 0,
            corrupt INTEGER NOT NULL DEFAULT 0,
            unknown INTEGER NOT NULL DEFAULT 0,
            pending INTEGER NOT NULL DEFAULT 0,
            recovered INTEGER NOT NULL DEFAULT 0,
            current_path TEXT NOT NULL DEFAULT '',
            message TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS library_health_records (
            media_id TEXT PRIMARY KEY REFERENCES media_items(id) ON DELETE CASCADE,
            status TEXT NOT NULL,
            files_total INTEGER NOT NULL DEFAULT 0,
            files_healthy INTEGER NOT NULL DEFAULT 0,
            files_missing INTEGER NOT NULL DEFAULT 0,
            files_offline INTEGER NOT NULL DEFAULT 0,
            files_permission_denied INTEGER NOT NULL DEFAULT 0,
            files_path_changed INTEGER NOT NULL DEFAULT 0,
            files_corrupt INTEGER NOT NULL DEFAULT 0,
            files_unknown INTEGER NOT NULL DEFAULT 0,
            files_pending INTEGER NOT NULL DEFAULT 0,
            active_in_library INTEGER NOT NULL DEFAULT 1,
            message TEXT NOT NULL DEFAULT '',
            last_run_id INTEGER,
            first_verified_at INTEGER,
            last_verified_at INTEGER
        );
        CREATE TABLE IF NOT EXISTS library_health_files (
            id TEXT PRIMARY KEY,
            media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
            expected_path TEXT NOT NULL,
            normalized_path TEXT NOT NULL,
            resolved_path TEXT,
            file_name TEXT NOT NULL,
            volume_id TEXT NOT NULL DEFAULT '',
            volume_root TEXT NOT NULL DEFAULT '',
            expected_size_bytes INTEGER,
            actual_size_bytes INTEGER,
            modified_ms INTEGER,
            status TEXT NOT NULL,
            message TEXT NOT NULL DEFAULT '',
            recovery_state TEXT NOT NULL DEFAULT 'none',
            recovered_from TEXT NOT NULL DEFAULT '',
            candidates_json TEXT NOT NULL DEFAULT '[]',
            readable INTEGER NOT NULL DEFAULT 0,
            size_matches INTEGER,
            container_signature TEXT NOT NULL DEFAULT '',
            stream_decodable TEXT NOT NULL DEFAULT 'not_checked',
            last_run_id INTEGER,
            first_seen_at INTEGER NOT NULL,
            last_verified_at INTEGER NOT NULL,
            UNIQUE(media_id, normalized_path)
        );
        CREATE TABLE IF NOT EXISTS library_health_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            media_id TEXT NOT NULL,
            file_id TEXT NOT NULL DEFAULT '',
            run_id INTEGER,
            from_status TEXT NOT NULL DEFAULT '',
            to_status TEXT NOT NULL,
            path TEXT NOT NULL DEFAULT '',
            message TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_lh_records_status ON library_health_records(status);
        CREATE INDEX IF NOT EXISTS idx_lh_files_status ON library_health_files(status);
        CREATE INDEX IF NOT EXISTS idx_lh_files_media ON library_health_files(media_id);
        CREATE INDEX IF NOT EXISTS idx_lh_events_media ON library_health_events(media_id, created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_lh_runs_started ON library_health_runs(started_at DESC);",
    )
    .execute(pool)
    .await
    .map_err(db_error)?;
    // Additive columns for existing build-33 databases (no table rebuild).
    let columns = sqlx::query("PRAGMA table_info(library_health_files)")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    let existing_columns: Vec<String> = columns
        .iter()
        .map(|row| text_of(row, "name"))
        .collect();
    let additions = [
        ("readable", "readable INTEGER NOT NULL DEFAULT 0"),
        ("size_matches", "size_matches INTEGER"),
        (
            "container_signature",
            "container_signature TEXT NOT NULL DEFAULT ''",
        ),
        (
            "stream_decodable",
            "stream_decodable TEXT NOT NULL DEFAULT 'not_checked'",
        ),
    ];
    for (name, ddl) in additions {
        if !existing_columns.iter().any(|column| column == name) {
            sqlx::raw_sql(&format!("ALTER TABLE library_health_files ADD COLUMN {ddl}"))
                .execute(pool)
                .await
                .map_err(db_error)?;
        }
    }
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn normalize_path_text(value: &str) -> String {
    value
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn normalize_name(value: &str) -> String {
    value.trim().to_lowercase()
}

fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn text_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> String {
    row.try_get::<String, _>(column).unwrap_or_default()
}

fn opt_text_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<String> {
    row.try_get::<Option<String>, _>(column)
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn int_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> i64 {
    row.try_get::<i64, _>(column).unwrap_or(0)
}

fn opt_int_of(row: &sqlx::sqlite::SqliteRow, column: &str) -> Option<i64> {
    row.try_get::<Option<i64>, _>(column).ok().flatten()
}

// ---------------------------------------------------------------------------
// Public data types (camelCase JSON for the UI)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthStartRequest {
    /// `all` | `drive` | `folder`
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub drive_id: Option<String>,
    #[serde(default)]
    pub folder_path: Option<String>,
    /// Default true: unchanged healthy files (same size + mtime) are not
    /// re-evaluated beyond existence check.
    #[serde(default)]
    pub incremental: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthRun {
    pub id: i64,
    pub scope: String,
    pub target: String,
    /// running | completed | cancelled | interrupted | failed
    pub status: String,
    pub incremental: bool,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub records_total: i64,
    pub records_checked: i64,
    pub records_unchanged: i64,
    pub files_total: i64,
    pub healthy: i64,
    pub missing: i64,
    pub offline: i64,
    pub permission_denied: i64,
    pub path_changed: i64,
    pub corrupt: i64,
    pub unknown: i64,
    pub pending: i64,
    pub recovered: i64,
    pub current_path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthSummary {
    pub records_total: i64,
    pub records_verified: i64,
    pub records_with_issues: i64,
    pub files_total: i64,
    pub healthy_files: i64,
    pub missing_files: i64,
    pub offline_files: i64,
    pub permission_denied_files: i64,
    pub path_changed_files: i64,
    pub corrupt_files: i64,
    pub unknown_files: i64,
    pub pending_files: i64,
    pub last_verified_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthStatus {
    pub active: bool,
    pub run: Option<HealthRun>,
    pub summary: HealthSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthFileView {
    pub id: String,
    pub media_id: String,
    pub expected_path: String,
    pub resolved_path: Option<String>,
    pub file_name: String,
    pub volume_id: String,
    pub volume_root: String,
    pub expected_size_bytes: Option<i64>,
    pub actual_size_bytes: Option<i64>,
    pub modified_ms: Option<i64>,
    pub status: String,
    pub message: String,
    /// File exists and could be opened (bounded check, not full validation).
    pub readable: bool,
    /// True/False when an expected size is known; None when unknown.
    pub size_matches: Option<bool>,
    /// Bounded header signature: matroska | mp4 | avi | flv | asf | mpeg_ts |
    /// mpeg_ps | directory | empty | unknown | unreadable.
    pub container_signature: String,
    /// Video stream decode is NOT checked in Phase 1 (`not_checked`).
    pub stream_decodable: String,
    /// none | reconnected | needs_review | restored | manual_confirmed
    pub recovery_state: String,
    pub recovered_from: String,
    pub candidates: Vec<String>,
    pub last_run_id: Option<i64>,
    pub first_seen_at: i64,
    pub last_verified_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthRecordView {
    pub media_id: String,
    pub title: String,
    pub media_type: String,
    pub media_role: Option<String>,
    pub series_id: Option<String>,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub status: String,
    pub files_total: i64,
    pub files_healthy: i64,
    pub files_missing: i64,
    pub files_offline: i64,
    pub files_permission_denied: i64,
    pub files_path_changed: i64,
    pub files_corrupt: i64,
    pub files_unknown: i64,
    pub files_pending: i64,
    pub active_in_library: bool,
    pub message: String,
    pub last_run_id: Option<i64>,
    pub first_verified_at: Option<i64>,
    pub last_verified_at: Option<i64>,
    pub files: Vec<HealthFileView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthEventView {
    pub id: i64,
    pub media_id: String,
    pub file_id: String,
    pub run_id: Option<i64>,
    pub from_status: String,
    pub to_status: String,
    pub path: String,
    pub message: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthRecordDetail {
    pub record: HealthRecordView,
    pub events: Vec<HealthEventView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HealthConfirmPathRequest {
    pub media_id: String,
    pub file_id: String,
    pub new_path: String,
}

// ---------------------------------------------------------------------------
// Internal models
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct MediaRow {
    id: String,
    media_type: String,
    animation_format: Option<String>,
    title: String,
    source_path: Option<String>,
    target_folder_path: Option<String>,
    primary_file_path: Option<String>,
    primary_file_name: Option<String>,
    total_size_bytes: i64,
    media_role: Option<String>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
    drive_id: Option<String>,
}

impl MediaRow {
    fn is_series_like(&self) -> bool {
        self.media_type == "series"
            || (self.media_type == "animation" && self.animation_format.as_deref() == Some("series"))
    }

    fn raw_paths(&self) -> Vec<&str> {
        [
            self.primary_file_path.as_deref(),
            self.source_path.as_deref(),
            self.target_folder_path.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect()
    }
}

#[derive(Debug, Clone, Default)]
struct SeasonRow {
    season_number: i64,
    folder_path: Option<String>,
    episode_files: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct StoredHealthFile {
    id: String,
    media_id: String,
    expected_path: String,
    normalized_path: String,
    resolved_path: Option<String>,
    file_name: String,
    volume_id: String,
    volume_root: String,
    expected_size_bytes: Option<i64>,
    actual_size_bytes: Option<i64>,
    modified_ms: Option<i64>,
    status: String,
    message: String,
    recovery_state: String,
    recovered_from: String,
    candidates_json: String,
    readable: bool,
    size_matches: Option<bool>,
    container_signature: String,
    stream_decodable: String,
    last_run_id: Option<i64>,
    first_seen_at: i64,
    last_verified_at: i64,
}

#[derive(Debug, Clone)]
struct FileSpec {
    path: String,
    normalized: String,
    file_name: String,
    is_folder: bool,
    folder_empty: bool,
    expected_size: Option<u64>,
    season: Option<i64>,
    episode: Option<i64>,
}

#[derive(Debug, Clone, Default)]
struct ScannerPresent {
    path: String,
    normalized_path: String,
    file_name: String,
    size_bytes: i64,
    volume_id: String,
}

#[derive(Debug, Clone, Default)]
struct ScannerRemoved {
    normalized_path: String,
    volume_id: String,
}

#[derive(Debug, Clone, Default)]
struct VerifyContext {
    remap_snaps: Vec<VolumeSnapshot>,
    scanner_present: Vec<ScannerPresent>,
}

#[derive(Debug, Clone, Default)]
struct FileOutcome {
    status: String,
    message: String,
    actual_size: Option<i64>,
    modified_ms: Option<i64>,
    volume_id: String,
    volume_root: String,
    resolved_path: Option<String>,
    candidates: Vec<String>,
    recovery_state: String,
    unchanged: bool,
    readable: bool,
    size_matches: Option<bool>,
    container_signature: String,
    stream_decodable: String,
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// Map an I/O error kind to a verification status contract. `NotFound` is
/// only a signal; the caller must additionally prove the volume is online and
/// confidently identified before it becomes `missing`.
pub fn io_failure_status(kind: std::io::ErrorKind) -> &'static str {
    match kind {
        std::io::ErrorKind::PermissionDenied => STATUS_PERMISSION_DENIED,
        std::io::ErrorKind::NotFound => STATUS_MISSING,
        _ => STATUS_UNKNOWN,
    }
}

fn usable_volume_identity(snap: &VolumeSnapshot) -> Option<String> {
    if !snap.connected {
        return None;
    }
    let id = snap.stable_id.trim();
    if id.is_empty() || id.starts_with("unknown:") {
        return None;
    }
    Some(id.to_string())
}

fn modified_ms_of(meta: &std::fs::Metadata) -> Option<i64> {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
}

/// Bounded container header classification. Only a few leading bytes are
/// inspected; this is informational and NEVER marks a file corrupt.
pub fn container_signature_from_bytes(bytes: &[u8]) -> &'static str {
    if bytes.is_empty() {
        return "empty";
    }
    if bytes.len() >= 4
        && bytes[0] == 0x1A
        && bytes[1] == 0x45
        && bytes[2] == 0xDF
        && bytes[3] == 0xA3
    {
        return "matroska";
    }
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        return "mp4";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"AVI " {
        return "avi";
    }
    if bytes.len() >= 3 && &bytes[0..3] == b"FLV" {
        return "flv";
    }
    if bytes.len() >= 4
        && bytes[0] == 0x30
        && bytes[1] == 0x26
        && bytes[2] == 0xB2
        && bytes[3] == 0x75
    {
        return "asf";
    }
    if bytes[0] == 0x47 {
        return "mpeg_ts";
    }
    if bytes.len() >= 4
        && bytes[0] == 0x00
        && bytes[1] == 0x00
        && bytes[2] == 0x01
        && (bytes[3] == 0xBA || bytes[3] == 0xB3)
    {
        return "mpeg_ps";
    }
    "unknown"
}

fn sniff_container(path: &Path) -> String {
    let Ok(mut file) = std::fs::File::open(path) else {
        return "unreadable".to_string();
    };
    let mut buffer = [0u8; 64];
    let read = match file.read(&mut buffer) {
        Ok(0) => 0,
        Ok(count) => count.min(buffer.len()),
        Err(_) => return "unknown".to_string(),
    };
    container_signature_from_bytes(&buffer[..read]).to_string()
}

/// Remap an expected path from an old mount root to a new mount root.
pub fn remap_path_text(expected: &str, old_root: &str, new_root: &str) -> Option<String> {
    let exp = expected.trim();
    let old = old_root.trim().trim_end_matches(['\\', '/']);
    if old.is_empty() || exp.len() <= old.len() {
        return None;
    }
    let exp_bytes = exp.as_bytes();
    let old_bytes = old.as_bytes();
    if !exp_bytes[..old_bytes.len()].eq_ignore_ascii_case(old_bytes) {
        return None;
    }
    let next = exp_bytes.get(old_bytes.len()).copied()?;
    if next != b'\\' && next != b'/' {
        return None;
    }
    let tail = &exp[old_bytes.len()..];
    let base = new_root.trim().trim_end_matches(['\\', '/']);
    if base.is_empty() {
        return None;
    }
    Some(format!("{}{}", base, tail))
}

/// Aggregate record-level status from per-file status counts.
/// * zero files -> `unknown` (no recorded media path)
/// * one distinct file status -> that status
/// * mixed file statuses -> `unknown` (never marks a whole multi-file record
///   missing while some of its files are healthy or on another state)
pub fn record_status_from_counts(counts: &HashMap<String, i64>, total: i64) -> (String, String) {
    if total <= 0 {
        return (
            STATUS_UNKNOWN.to_string(),
            "مسیر فایل رسانه‌ای برای این رکورد ثبت نشده است.".to_string(),
        );
    }
    let distinct: Vec<&String> = counts
        .iter()
        .filter(|(_, count)| **count > 0)
        .map(|(status, _)| status)
        .collect();
    if distinct.len() == 1 {
        return (distinct[0].clone(), String::new());
    }
    let mut summary = String::from("وضعیت فایل‌های این رکورد متفاوت است:");
    for status in ALL_STATUSES {
        if let Some(count) = counts.get(status).filter(|count| **count > 0) {
            summary.push_str(&format!(" {}={}", status, count));
        }
    }
    (STATUS_UNKNOWN.to_string(), summary)
}

fn push_unique_spec(specs: &mut Vec<FileSpec>, spec: FileSpec) {
    if spec.normalized.is_empty() {
        return;
    }
    if let Some(existing) = specs
        .iter_mut()
        .find(|item| item.normalized == spec.normalized)
    {
        if existing.expected_size.is_none() {
            existing.expected_size = spec.expected_size;
        }
        return;
    }
    specs.push(spec);
}

fn make_spec(
    raw: &str,
    force_folder: bool,
    expected_size: Option<u64>,
    season: Option<i64>,
    episode: Option<i64>,
) -> Option<FileSpec> {
    let path = raw.trim();
    if path.is_empty() {
        return None;
    }
    let normalized = normalize_path_text(path);
    if normalized.is_empty() {
        return None;
    }
    let file_name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let looks_like_file = !force_folder && crate::fsutil::is_video_file(&file_name);
    Some(FileSpec {
        path: path.to_string(),
        normalized,
        file_name,
        is_folder: !looks_like_file,
        folder_empty: false,
        expected_size,
        season,
        episode,
    })
}

/// Build the list of expected physical files for one media record.
/// Seasons with explicit `episode_files` produce one entry per file; a folder
/// without a file list is expanded read-only at verification time (in
/// `expand_specs`). A record may contain files in different folders/volumes.
fn collect_file_specs(item: &MediaRow, seasons: &[SeasonRow]) -> Vec<FileSpec> {
    let mut specs: Vec<FileSpec> = Vec::new();

    if let Some(primary) = item.primary_file_path.as_deref() {
        if let Some(spec) = make_spec(primary, false, None, item.season_number, item.episode_number) {
            push_unique_spec(&mut specs, spec);
        }
    }

    for season in seasons.iter() {
        let base = season
            .folder_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or_else(|| {
                item.target_folder_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            })
            .or_else(|| {
                item.source_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            });
        if season.episode_files.is_empty() {
            if let Some(base) = base {
                if let Some(spec) = make_spec(base, true, None, Some(season.season_number), None) {
                    push_unique_spec(&mut specs, spec);
                }
            }
            continue;
        }
        for name in season.episode_files.iter() {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let joined = match base {
                Some(base) if !Path::new(name).is_absolute() => {
                    Path::new(base).join(name).to_string_lossy().to_string()
                }
                _ => name.to_string(),
            };
            if let Some(spec) = make_spec(
                &joined,
                false,
                None,
                Some(season.season_number),
                None,
            ) {
                push_unique_spec(&mut specs, spec);
            }
        }
    }

    if specs.is_empty() {
        let has_primary = item
            .primary_file_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some();
        if !has_primary {
            if let Some(source) = item
                .source_path
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                if let Some(spec) = make_spec(source, false, None, item.season_number, item.episode_number)
                {
                    push_unique_spec(&mut specs, spec);
                }
            }
            if let Some(target) = item
                .target_folder_path
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let file_joined = if !item.is_series_like() {
                    item.primary_file_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(|name| {
                            Path::new(target)
                                .join(name)
                                .to_string_lossy()
                                .to_string()
                        })
                } else {
                    None
                };
                match file_joined {
                    Some(joined) => {
                        if let Some(spec) =
                            make_spec(&joined, false, None, item.season_number, item.episode_number)
                        {
                            push_unique_spec(&mut specs, spec);
                        }
                    }
                    None => {
                        if let Some(spec) = make_spec(
                            target,
                            true,
                            None,
                            item.season_number,
                            item.episode_number,
                        ) {
                            push_unique_spec(&mut specs, spec);
                        }
                    }
                }
            }
        }
    }

    // Expected total size is meaningful evidence only for a single-file record.
    if specs.len() == 1 && specs[0].expected_size.is_none() && item.total_size_bytes > 0 {
        specs[0].expected_size = Some(item.total_size_bytes as u64);
    }
    specs
}

fn list_video_files_in_folder(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in jwalk::WalkDir::new(folder).into_iter() {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        if !crate::fsutil::is_video_file(&name)
            || name.to_lowercase().ends_with(".part")
            || super::video_role::has_sample_marker(&name)
            || super::video_role::has_trailer_marker(&name)
        {
            continue;
        }
        files.push(path);
    }
    files.sort_by(|a, b| crate::fsutil::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    files
}

/// Expand folder specs into their video files (read-only directory walk).
/// A folder that exists but has no video files stays as an explicit anchor
/// with `folder_empty = true`.
fn expand_specs(raw: Vec<FileSpec>) -> Vec<FileSpec> {
    let mut expanded: Vec<FileSpec> = Vec::new();
    for spec in raw {
        if !spec.is_folder {
            push_unique_spec(&mut expanded, spec);
            continue;
        }
        let folder = Path::new(&spec.path);
        match std::fs::read_dir(folder) {
            Ok(_) => {
                let files = list_video_files_in_folder(folder);
                if files.is_empty() {
                    let mut anchor = spec.clone();
                    anchor.folder_empty = true;
                    push_unique_spec(&mut expanded, anchor);
                } else {
                    for file in files {
                        let text = file.to_string_lossy().to_string();
                        let Some(mut file_spec) =
                            make_spec(&text, false, None, spec.season, spec.episode)
                        else {
                            continue;
                        };
                        if file_spec.normalized.is_empty() {
                            continue;
                        }
                        file_spec.file_name = file
                            .file_name()
                            .map(|value| value.to_string_lossy().to_string())
                            .unwrap_or_default();
                        push_unique_spec(&mut expanded, file_spec);
                    }
                }
            }
            Err(_) => {
                // Folder cannot be listed now (offline/missing/permission): keep
                // the folder anchor so the volume logic classifies it.
                push_unique_spec(&mut expanded, spec);
            }
        }
    }
    expanded
}

fn relocation_candidates(
    file_name: &str,
    expected_normalized: &str,
    expected_size: Option<i64>,
    volume_id: &str,
    ctx: &VerifyContext,
) -> Vec<ScannerPresent> {
    if file_name.trim().is_empty() || volume_id.trim().is_empty() {
        return Vec::new();
    }
    let wanted_name = normalize_name(file_name);
    let mut out: Vec<ScannerPresent> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for row in ctx.scanner_present.iter() {
        if row.normalized_path == expected_normalized || !seen.insert(row.normalized_path.clone())
        {
            continue;
        }
        if !row.volume_id.trim().is_empty() && !eq_ignore_case(&row.volume_id, volume_id) {
            continue;
        }
        if normalize_name(&row.file_name) != wanted_name {
            continue;
        }
        if let Some(size) = expected_size {
            if row.size_bytes != size {
                continue;
            }
        }
        out.push(row.clone());
    }
    out
}

fn ancestor_matching_folder(row_path: &str, folder_name: &str) -> Option<String> {
    let wanted = normalize_name(folder_name);
    if wanted.is_empty() {
        return None;
    }
    let sep = if row_path.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = row_path.split(sep).collect();
    if parts.len() < 2 {
        return None;
    }
    for index in (0..parts.len() - 1).rev() {
        if normalize_name(parts[index]) == wanted {
            let prefix = parts[..=index].join(&sep.to_string());
            if !prefix.trim().is_empty() {
                return Some(prefix);
            }
        }
    }
    None
}

/// Scanner-based candidates for legacy records that have no recorded volume
/// identity (for example folder-only anchors). These are proposals for manual
/// review only; the caller never auto-accepts them.
fn legacy_anchor_candidates(spec: &FileSpec, recorded_id: &str, ctx: &VerifyContext) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if spec.is_folder {
        for row in ctx.scanner_present.iter() {
            if !recorded_id.trim().is_empty()
                && !row.volume_id.trim().is_empty()
                && !eq_ignore_case(&row.volume_id, recorded_id)
            {
                continue;
            }
            if let Some(folder) = ancestor_matching_folder(&row.path, &spec.file_name) {
                let normalized = normalize_path_text(&folder);
                if normalized == spec.normalized {
                    continue;
                }
                if seen.insert(normalized) {
                    out.push(folder);
                }
                if out.len() >= 20 {
                    break;
                }
            }
        }
    } else {
        let wanted = normalize_name(&spec.file_name);
        if wanted.is_empty() {
            return out;
        }
        for row in ctx.scanner_present.iter() {
            if row.normalized_path == spec.normalized {
                continue;
            }
            if !recorded_id.trim().is_empty()
                && !row.volume_id.trim().is_empty()
                && !eq_ignore_case(&row.volume_id, recorded_id)
            {
                continue;
            }
            if normalize_name(&row.file_name) != wanted {
                continue;
            }
            if seen.insert(row.normalized_path.clone()) {
                out.push(row.path.clone());
            }
            if out.len() >= 20 {
                break;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Verification core (synchronous per file; no awaits inside)
// ---------------------------------------------------------------------------

fn unknown_outcome(message: &str, volume_id: &str, volume_root: &str) -> FileOutcome {
    FileOutcome {
        status: STATUS_UNKNOWN.to_string(),
        message: message.to_string(),
        volume_id: volume_id.to_string(),
        volume_root: volume_root.to_string(),
        ..Default::default()
    }
}

fn status_outcome(
    status: &str,
    message: &str,
    volume_id: &str,
    volume_root: &str,
) -> FileOutcome {
    FileOutcome {
        status: status.to_string(),
        message: message.to_string(),
        volume_id: volume_id.to_string(),
        volume_root: volume_root.to_string(),
        ..Default::default()
    }
}

fn find_remapped_root(recorded_id: &str, ctx: &VerifyContext) -> Option<(String, VolumeSnapshot)> {
    for snap in ctx.remap_snaps.iter() {
        let Some(id) = usable_volume_identity(snap) else {
            continue;
        };
        if !eq_ignore_case(&id, recorded_id) {
            continue;
        }
        let root = snap
            .mount_paths
            .iter()
            .map(|value| value.trim().to_string())
            .find(|value| !value.is_empty())?;
        if !Path::new(&root).exists() {
            continue;
        }
        return Some((root, snap.clone()));
    }
    None
}

fn classify_missing(
    spec: &FileSpec,
    probe: &VolumeSnapshot,
    current_id: Option<&str>,
    recorded_id: &str,
    recorded_root: &str,
    ctx: &VerifyContext,
) -> FileOutcome {
    let mount_root = disk_identity::mount_root_for(Path::new(&spec.path));
    let root_exists = mount_root.exists();

    if !recorded_id.trim().is_empty() {
        // 1) Same verified volume is online at the expected mount.
        if let Some(current) = current_id {
            if eq_ignore_case(current, recorded_id) {
                return resolve_on_verified_volume(spec, recorded_id, ctx);
            }
        }
        // 2) Same volume is connected at another mount root (drive-letter change).
        if let Some((new_root, _snap)) = find_remapped_root(recorded_id, ctx) {
            if let Some(new_path) = remap_path_text(&spec.path, recorded_root, &new_root) {
                let candidate_path = Path::new(&new_path);
                if candidate_path.exists() {
                    let meta = std::fs::metadata(candidate_path).ok();
                    if let Some(meta) = meta {
                        let kind_ok = if spec.is_folder {
                            meta.is_dir()
                        } else {
                            meta.is_file()
                        };
                        if kind_ok {
                            let readable = if spec.is_folder {
                                std::fs::read_dir(candidate_path).is_ok()
                            } else {
                                std::fs::File::open(candidate_path).is_ok()
                            };
                            if readable {
                                let mut out = status_outcome(
                                    STATUS_PATH_CHANGED,
                                    "فایل روی همان Volume با مسیر جدید پیدا شد.",
                                    recorded_id,
                                    &new_root,
                                );
                                let signature = if spec.is_folder {
                                    "directory".to_string()
                                } else {
                                    sniff_container(candidate_path)
                                };
                                out.resolved_path = Some(new_path);
                                out.recovery_state = "reconnected".to_string();
                                out.actual_size = meta.is_file().then(|| meta.len() as i64);
                                out.modified_ms = modified_ms_of(&meta);
                                out.readable = true;
                                out.size_matches = meta.is_file().then(|| {
                                    spec.expected_size.map(|expected| expected == meta.len())
                                }).flatten();
                                out.container_signature = signature;
                                out.stream_decodable = if spec.is_folder {
                                    "not_applicable".to_string()
                                } else {
                                    "not_checked".to_string()
                                };
                                return out;
                            }
                            return status_outcome(
                                STATUS_PERMISSION_DENIED,
                                "فایل در مسیر جابه‌جاشده پیدا شد اما قابل خواندن نیست.",
                                recorded_id,
                                &new_root,
                            );
                        }
                    }
                }
            }
            // The verified volume is online at a new mount but the file is not
            // there: genuinely missing on an identified, online volume.
            let base = status_outcome(
                STATUS_MISSING,
                "حجم تأییدشده آنلاین است اما فایل در مسیر مورد انتظار یا مسیر جابه‌جاشده نیست.",
                recorded_id,
                &new_root,
            );
            return apply_relocation_candidates(spec, recorded_id, base, ctx);
        }
        // 3) Recorded volume not found among connected volumes.
        if !root_exists || !probe.connected {
            return status_outcome(
                STATUS_OFFLINE,
                "هارد یا حجم مربوط به این فایل متصل نیست (آفلاین)؛ مفقود اعلام نشد.",
                recorded_id,
                recorded_root,
            );
        }
        if current_id.is_some() {
            return status_outcome(
                STATUS_UNKNOWN,
                &format!(
                    "روی مسیر فعلی حجم دیگری با هویت متفاوت است (ثبت‌شده: {}).",
                    recorded_id
                ),
                recorded_id,
                recorded_root,
            );
        }
        return status_outcome(
            STATUS_UNKNOWN,
            "هویت حجم فعلی قابل تأیید نیست؛ مفقود اعلام نشد.",
            recorded_id,
            recorded_root,
        );
    }

    // No recorded volume identity: never missing without additional evidence.
    if !probe.connected || !root_exists {
        return status_outcome(
            STATUS_OFFLINE,
            "مسیر یا درایو در دسترس نیست (آفلاین).",
            "",
            &mount_root.to_string_lossy(),
        );
    }
    // Legacy record (folder anchor or no volume identity): use existing scanner
    // evidence only as manual-review candidates; never auto-accept.
    let candidates = legacy_anchor_candidates(spec, "", ctx);
    if !candidates.is_empty() {
        let mut out = status_outcome(
            STATUS_UNKNOWN,
            "هویت تاریخی حجم نامشخص است؛ کاندیدها از شواهد اسکنر برای بازبینی دستی پیشنهاد شدند و به‌صورت خودکار پذیرفته نشدند.",
            "",
            &mount_root.to_string_lossy(),
        );
        out.recovery_state = "needs_review".to_string();
        out.candidates = candidates;
        return out;
    }
    status_outcome(
        STATUS_UNKNOWN,
        "هویت تاریخی حجم نامشخص است؛ برای جلوگیری از اشتباه، مفقود اعلام نشد.",
        "",
        &mount_root.to_string_lossy(),
    )
}

fn resolve_on_verified_volume(
    spec: &FileSpec,
    recorded_id: &str,
    ctx: &VerifyContext,
) -> FileOutcome {
    let mount_root = disk_identity::mount_root_for(Path::new(&spec.path));
    let base = status_outcome(
        STATUS_MISSING,
        "فایل در مسیر مورد انتظار روی حجم تأییدشده و آنلاین پیدا نشد.",
        recorded_id,
        &mount_root.to_string_lossy(),
    );
    apply_relocation_candidates(spec, recorded_id, base, ctx)
}

/// Try scanner-based relocation. Automatic reconnection requires strong
/// evidence: exactly one candidate, same verified volume, same file name,
/// known expected size AND equal size. Otherwise the file stays `missing`
/// and the candidate is marked for manual review.
fn apply_relocation_candidates(
    spec: &FileSpec,
    recorded_id: &str,
    mut base: FileOutcome,
    ctx: &VerifyContext,
) -> FileOutcome {
    if spec.is_folder {
        let candidates = legacy_anchor_candidates(spec, recorded_id, ctx);
        if !candidates.is_empty() {
            base.recovery_state = "needs_review".to_string();
            base.candidates = candidates;
            base.message = "پوشه در مسیر مورد انتظار نیست؛ مسیرهای کاندید از شواهد اسکنر برای تأیید دستی پیشنهاد شدند و خودکار پذیرفته نشدند.".to_string();
        }
        return base;
    }
    if recorded_id.trim().is_empty() {
        let candidates = legacy_anchor_candidates(spec, recorded_id, ctx);
        if !candidates.is_empty() {
            base.recovery_state = "needs_review".to_string();
            base.candidates = candidates;
            base.message = "هویت حجم نامشخص است؛ کاندیدها برای تأیید دستی پیشنهاد شدند و خودکار پذیرفته نشدند.".to_string();
        }
        return base;
    }
    let candidates = relocation_candidates(
        &spec.file_name,
        &spec.normalized,
        spec.expected_size.map(|value| value as i64),
        recorded_id,
        ctx,
    );
    if candidates.is_empty() {
        return base;
    }
    if candidates.len() == 1 && spec.expected_size.is_some() {
        let candidate = &candidates[0];
        let candidate_path = Path::new(&candidate.path);
        if let Ok(meta) = std::fs::metadata(candidate_path) {
            let size_ok = meta.len() == spec.expected_size.unwrap_or(0);
            let readable = std::fs::File::open(candidate_path).is_ok();
            if meta.is_file() && size_ok && readable {
                base.status = STATUS_PATH_CHANGED.to_string();
                base.message = "فایل جابه‌جاشده با نام، اندازه و هویت حجم یکسان به‌صورت یکتا پیدا شد.".to_string();
                base.resolved_path = Some(candidate.path.clone());
                base.recovery_state = "reconnected".to_string();
                base.actual_size = Some(meta.len() as i64);
                base.modified_ms = modified_ms_of(&meta);
                base.readable = true;
                base.size_matches = Some(true);
                base.container_signature = sniff_container(candidate_path);
                base.stream_decodable = "not_checked".to_string();
                return base;
            }
        }
        base.recovery_state = "needs_review".to_string();
        base.candidates = vec![candidate.path.clone()];
        base.message = "کاندید جابه‌جایی پیدا شد اما اندازه یا خوانایی آن تأیید نشد؛ نیاز به بازبینی دستی دارد.".to_string();
        return base;
    }
    base.recovery_state = "needs_review".to_string();
    base.candidates = candidates.iter().map(|row| row.path.clone()).collect();
    base.message =
        "فایل در مسیر مورد انتظار نیست و کاندیدهای جابه‌جایی نامطمئن نیاز به بازبینی دستی دارند."
            .to_string();
    base
}

fn evaluate_spec(
    spec: &FileSpec,
    recorded: Option<&StoredHealthFile>,
    ctx: &VerifyContext,
    incremental: bool,
    fallback_volume_id: &str,
) -> FileOutcome {
    let path = Path::new(&spec.path);
    let mount_root = disk_identity::mount_root_for(path);
    let mount_root_text = mount_root.to_string_lossy().to_string();
    let probe = disk_identity::probe_root(path);
    let current_id = usable_volume_identity(&probe);
    let recorded_id = recorded
        .map(|row| row.volume_id.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let fallback = fallback_volume_id.trim();
            if fallback.is_empty() {
                None
            } else {
                Some(fallback.to_string())
            }
        })
        .unwrap_or_default();
    let recorded_root = recorded
        .map(|row| row.volume_root.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| mount_root_text.clone());
    let prev_status = recorded.map(|row| row.status.clone()).unwrap_or_default();

    match std::fs::metadata(path) {
        Ok(meta) => {
            if spec.is_folder {
                if !meta.is_dir() {
                    return unknown_outcome(
                        "مسیر مورد انتظار یک پوشه است اما فایل پیدا شد.",
                        &recorded_id,
                        &recorded_root,
                    );
                }
                if !recorded_id.is_empty() {
                    match current_id.as_deref() {
                        Some(current) if eq_ignore_case(current, &recorded_id) => {}
                        Some(current) => {
                            return unknown_outcome(
                                &format!(
                                    "هویت حجم با مقدار ثبت‌شده یکسان نیست (ثبت‌شده: {}، فعلی: {}).",
                                    recorded_id, current
                                ),
                                &recorded_id,
                                &recorded_root,
                            );
                        }
                        None => {
                            return unknown_outcome(
                                "هویت حجم فعلی قابل تأیید نیست؛ فایل سالم اعلام نشد.",
                                &recorded_id,
                                &recorded_root,
                            );
                        }
                    }
                }
                if let Err(error) = std::fs::read_dir(path) {
                    let status = io_failure_status(error.kind());
                    if status == STATUS_MISSING {
                        return classify_missing(
                            spec,
                            &probe,
                            current_id.as_deref(),
                            &recorded_id,
                            &recorded_root,
                            ctx,
                        );
                    }
                    return status_outcome(status, &format!("خواندن پوشه ناموفق بود: {error}"), &recorded_id, &recorded_root);
                }
                let mtime = modified_ms_of(&meta);
                let volume_id = current_id.clone().unwrap_or_else(|| recorded_id.clone());
                let volume_root = if current_id.is_some() {
                    mount_root_text.clone()
                } else {
                    recorded_root.clone()
                };
                if spec.folder_empty {
                    return FileOutcome {
                        status: STATUS_UNKNOWN.to_string(),
                        message: "پوشه در دسترس است اما هیچ فایل ویدیویی در آن پیدا نشد.".to_string(),
                        modified_ms: mtime,
                        volume_id,
                        volume_root,
                        readable: true,
                        container_signature: "directory".to_string(),
                        stream_decodable: "not_applicable".to_string(),
                        ..Default::default()
                    };
                }
                let unchanged = incremental
                    && prev_status == STATUS_HEALTHY
                    && recorded.and_then(|row| row.modified_ms) == mtime;
                return FileOutcome {
                    status: STATUS_HEALTHY.to_string(),
                    message: String::new(),
                    modified_ms: mtime,
                    volume_id,
                    volume_root,
                    unchanged,
                    readable: true,
                    container_signature: "directory".to_string(),
                    stream_decodable: "not_applicable".to_string(),
                    ..Default::default()
                };
            }

            if !meta.is_file() {
                return unknown_outcome(
                    "مسیر مورد انتظار یک فایل است اما پوشه پیدا شد.",
                    &recorded_id,
                    &recorded_root,
                );
            }
            if !recorded_id.is_empty() {
                match current_id.as_deref() {
                    Some(current) if eq_ignore_case(current, &recorded_id) => {}
                    Some(current) => {
                        return unknown_outcome(
                            &format!(
                                "فایل روی حجم دیگری پیدا شد (ثبت‌شده: {}، فعلی: {}).",
                                recorded_id, current
                            ),
                            &recorded_id,
                            &recorded_root,
                        );
                    }
                    None => {
                        return unknown_outcome(
                            "هویت حجم فعلی قابل تأیید نیست؛ فایل سالم اعلام نشد.",
                            &recorded_id,
                            &recorded_root,
                        );
                    }
                }
            }
            // Read accessibility check: open only, never read whole files.
            if let Err(error) = std::fs::File::open(path) {
                if error.kind() == std::io::ErrorKind::NotFound {
                    return classify_missing(
                        spec,
                        &probe,
                        current_id.as_deref(),
                        &recorded_id,
                        &recorded_root,
                        ctx,
                    );
                }
                let status = io_failure_status(error.kind());
                return status_outcome(
                    status,
                    &format!("خواندن فایل ناموفق بود: {error}"),
                    &recorded_id,
                    &recorded_root,
                );
            }
            let container_signature = sniff_container(path);
            let size = meta.len();
            let mtime = modified_ms_of(&meta);
            let volume_id = current_id.clone().unwrap_or_else(|| recorded_id.clone());
            let volume_root = if current_id.is_some() {
                mount_root_text.clone()
            } else {
                recorded_root.clone()
            };
            let same_cache = prev_status == STATUS_HEALTHY
                && recorded.and_then(|row| row.actual_size_bytes) == Some(size as i64)
                && recorded.and_then(|row| row.modified_ms) == mtime
                && recorded
                    .map(|row| current_id.as_deref().map(|cur| eq_ignore_case(cur, &row.volume_id) || row.volume_id.is_empty()).unwrap_or(true))
                    .unwrap_or(true);
            let mut outcome = FileOutcome {
                status: STATUS_HEALTHY.to_string(),
                message: String::new(),
                actual_size: Some(size as i64),
                modified_ms: mtime,
                volume_id,
                volume_root,
                unchanged: incremental && same_cache,
                readable: true,
                size_matches: spec.expected_size.map(|expected| expected == size),
                container_signature,
                stream_decodable: "not_checked".to_string(),
                ..Default::default()
            };
            if size == 0 && spec.expected_size.unwrap_or(0) > 0 {
                outcome.status = STATUS_CORRUPT.to_string();
                outcome.message = "فایل صفر بایت است در حالی که حجم غیرصفر ثبت شده بود.".to_string();
                outcome.unchanged = false;
            } else if let Some(expected) = spec.expected_size {
                if expected != size {
                    outcome.status = STATUS_UNKNOWN.to_string();
                    outcome.recovery_state = "needs_review".into();
                    outcome.unchanged = false;
                    outcome.message = format!(
                        "اندازه فایل با مقدار ثبت‌شده متفاوت است ({} در برابر {} بایت).",
                        size, expected
                    );
                }
            }
            outcome
        }
        Err(error) => {
            if error.kind() == std::io::ErrorKind::PermissionDenied {
                return status_outcome(
                    STATUS_PERMISSION_DENIED,
                    &format!("دسترسی به مسیر مجاز نیست: {error}"),
                    &recorded_id,
                    &recorded_root,
                );
            }
            if error.kind() != std::io::ErrorKind::NotFound {
                return unknown_outcome(
                    &format!("بررسی مسیر ناموفق بود: {error}"),
                    &recorded_id,
                    &recorded_root,
                );
            }
            classify_missing(
                spec,
                &probe,
                current_id.as_deref(),
                &recorded_id,
                &recorded_root,
                ctx,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Context loading
// ---------------------------------------------------------------------------

async fn build_context(pool: &SqlitePool) -> Result<VerifyContext, String> {
    let mut roots: Vec<PathBuf> = disk_identity::connected_volume_roots();
    if let Ok(rows) = sqlx::query("SELECT mount_paths_json FROM storage_volumes")
        .fetch_all(pool)
        .await
    {
        for row in rows.iter() {
            let raw = text_of(row, "mount_paths_json");
            if let Ok(values) = serde_json::from_str::<Vec<String>>(&raw) {
                for value in values {
                    let trimmed = value.trim();
                    if !trimmed.is_empty() {
                        roots.push(PathBuf::from(trimmed));
                    }
                }
            }
        }
    }
    if let Ok(rows) = sqlx::query("SELECT root_path FROM storage_drives")
        .fetch_all(pool)
        .await
    {
        for row in rows.iter() {
            let value = text_of(row, "root_path");
            if !value.trim().is_empty() {
                roots.push(PathBuf::from(value.trim()));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut remap_snaps: Vec<VolumeSnapshot> = Vec::new();
    for root in roots {
        let key = root.to_string_lossy().to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        if !root.exists() {
            continue;
        }
        let snap = disk_identity::probe_root(&root);
        if snap.connected {
            remap_snaps.push(snap);
        }
    }

    let mut scanner_present: Vec<ScannerPresent> = Vec::new();
    if let Ok(rows) = sqlx::query(
        "SELECT path, normalized_path, file_name, size_bytes, volume_id
         FROM library_scan_files WHERE status = 'present'",
    )
    .fetch_all(pool)
    .await
    {
        for row in rows.iter() {
            scanner_present.push(ScannerPresent {
                path: text_of(row, "path"),
                normalized_path: text_of(row, "normalized_path"),
                file_name: text_of(row, "file_name"),
                size_bytes: int_of(row, "size_bytes"),
                volume_id: text_of(row, "volume_id"),
            });
        }
    }

    Ok(VerifyContext {
        remap_snaps,
        scanner_present,
    })
}

async fn load_media_rows(pool: &SqlitePool) -> Result<Vec<MediaRow>, String> {
    let rows = sqlx::query(
        "SELECT id, media_type, animation_format, title, source_path, target_folder_path,
                primary_file_path, primary_file_name, total_size_bytes, media_role,
                season_number, episode_number, drive_id
         FROM media_items ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    Ok(rows
        .iter()
        .map(|row| MediaRow {
            id: text_of(row, "id"),
            media_type: text_of(row, "media_type"),
            animation_format: opt_text_of(row, "animation_format"),
            title: text_of(row, "title"),
            source_path: opt_text_of(row, "source_path"),
            target_folder_path: opt_text_of(row, "target_folder_path"),
            primary_file_path: opt_text_of(row, "primary_file_path"),
            primary_file_name: opt_text_of(row, "primary_file_name"),
            total_size_bytes: int_of(row, "total_size_bytes"),
            media_role: opt_text_of(row, "media_role"),
            season_number: opt_int_of(row, "season_number"),
            episode_number: opt_int_of(row, "episode_number"),
            drive_id: opt_text_of(row, "drive_id"),
        })
        .collect())
}

async fn load_season_rows(pool: &SqlitePool) -> Result<HashMap<String, Vec<SeasonRow>>, String> {
    let rows = sqlx::query(
        "SELECT media_id, season_number, folder_path, episode_files_json
         FROM seasons ORDER BY media_id ASC, season_number ASC",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let mut map: HashMap<String, Vec<SeasonRow>> = HashMap::new();
    for row in rows.iter() {
        let media_id = text_of(row, "media_id");
        let files_raw = text_of(row, "episode_files_json");
        let episode_files: Vec<String> = serde_json::from_str(&files_raw).unwrap_or_default();
        map.entry(media_id).or_default().push(SeasonRow {
            season_number: int_of(row, "season_number"),
            folder_path: opt_text_of(row, "folder_path"),
            episode_files,
        });
    }
    Ok(map)
}

async fn load_drive_volumes(pool: &SqlitePool) -> Result<HashMap<String, String>, String> {
    let rows = sqlx::query("SELECT id, volume_guid, volume_serial FROM storage_drives")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    let mut map: HashMap<String, String> = HashMap::new();
    for row in rows.iter() {
        let id = text_of(row, "id");
        if let Some(guid) = opt_text_of(row, "volume_guid") {
            let clean = guid
                .trim()
                .trim_end_matches('\\')
                .trim_start_matches(r"\\?\")
                .trim_start_matches("vol:")
                .to_lowercase();
            if !clean.is_empty() {
                map.insert(id, format!("vol:{clean}"));
                continue;
            }
        }
        if let Some(serial) = opt_text_of(row, "volume_serial") {
            let clean = serial
                .trim()
                .trim_start_matches("serial:")
                .to_lowercase();
            if !clean.is_empty() {
                map.insert(id, format!("serial:{clean}"));
            }
        }
    }
    Ok(map)
}

async fn load_existing_files(
    pool: &SqlitePool,
    media_id: &str,
) -> Result<Vec<StoredHealthFile>, String> {
    let rows = sqlx::query(
        "SELECT * FROM library_health_files WHERE media_id = ? ORDER BY expected_path",
    )
    .bind(media_id)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    Ok(rows.iter().map(stored_file_from_row).collect())
}

fn stored_file_from_row(row: &sqlx::sqlite::SqliteRow) -> StoredHealthFile {
    StoredHealthFile {
        id: text_of(row, "id"),
        media_id: text_of(row, "media_id"),
        expected_path: text_of(row, "expected_path"),
        normalized_path: text_of(row, "normalized_path"),
        resolved_path: opt_text_of(row, "resolved_path"),
        file_name: text_of(row, "file_name"),
        volume_id: text_of(row, "volume_id"),
        volume_root: text_of(row, "volume_root"),
        expected_size_bytes: opt_int_of(row, "expected_size_bytes"),
        actual_size_bytes: opt_int_of(row, "actual_size_bytes"),
        modified_ms: opt_int_of(row, "modified_ms"),
        status: text_of(row, "status"),
        message: text_of(row, "message"),
        recovery_state: text_of(row, "recovery_state"),
        recovered_from: text_of(row, "recovered_from"),
        candidates_json: text_of(row, "candidates_json"),
        readable: int_of(row, "readable") != 0,
        size_matches: opt_int_of(row, "size_matches").map(|value| value != 0),
        container_signature: text_of(row, "container_signature"),
        stream_decodable: text_of(row, "stream_decodable"),
        last_run_id: opt_int_of(row, "last_run_id"),
        first_seen_at: int_of(row, "first_seen_at"),
        last_verified_at: int_of(row, "last_verified_at"),
    }
}

fn path_under(path: &str, root_normalized: &str) -> bool {
    if root_normalized.is_empty() {
        return false;
    }
    let normalized = normalize_path_text(path);
    normalized == root_normalized || normalized.starts_with(&format!("{root_normalized}/"))
}

// ---------------------------------------------------------------------------
// Runs (persistence + queries)
// ---------------------------------------------------------------------------

fn run_from_row(row: &sqlx::sqlite::SqliteRow) -> HealthRun {
    HealthRun {
        id: int_of(row, "id"),
        scope: text_of(row, "scope"),
        target: text_of(row, "target"),
        status: text_of(row, "status"),
        incremental: int_of(row, "incremental") != 0,
        started_at: int_of(row, "started_at"),
        finished_at: opt_int_of(row, "finished_at"),
        records_total: int_of(row, "records_total"),
        records_checked: int_of(row, "records_checked"),
        records_unchanged: int_of(row, "records_unchanged"),
        files_total: int_of(row, "files_total"),
        healthy: int_of(row, "healthy"),
        missing: int_of(row, "missing"),
        offline: int_of(row, "offline"),
        permission_denied: int_of(row, "permission_denied"),
        path_changed: int_of(row, "path_changed"),
        corrupt: int_of(row, "corrupt"),
        unknown: int_of(row, "unknown"),
        pending: int_of(row, "pending"),
        recovered: int_of(row, "recovered"),
        current_path: text_of(row, "current_path"),
        message: text_of(row, "message"),
    }
}

async fn load_run(pool: &SqlitePool, id: i64) -> Result<HealthRun, String> {
    let row = sqlx::query("SELECT * FROM library_health_runs WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
    Ok(run_from_row(&row))
}

async fn create_run(
    pool: &SqlitePool,
    scope: &str,
    target: &str,
    incremental: bool,
    records_total: i64,
) -> Result<i64, String> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO library_health_runs
            (scope, target, status, incremental, started_at, records_total)
         VALUES (?, ?, 'running', ?, ?, ?) RETURNING id",
    )
    .bind(scope)
    .bind(target)
    .bind(if incremental { 1i64 } else { 0i64 })
    .bind(now_ms())
    .bind(records_total)
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    Ok(id)
}

async fn save_run(pool: &SqlitePool, run: &HealthRun) -> Result<(), String> {
    sqlx::query(
        "UPDATE library_health_runs SET
            status = ?, finished_at = ?, records_total = ?, records_checked = ?,
            records_unchanged = ?, files_total = ?, healthy = ?, missing = ?, offline = ?,
            permission_denied = ?, path_changed = ?, corrupt = ?, unknown = ?, pending = ?,
            recovered = ?, current_path = ?, message = ?
         WHERE id = ?",
    )
    .bind(&run.status)
    .bind(run.finished_at)
    .bind(run.records_total)
    .bind(run.records_checked)
    .bind(run.records_unchanged)
    .bind(run.files_total)
    .bind(run.healthy)
    .bind(run.missing)
    .bind(run.offline)
    .bind(run.permission_denied)
    .bind(run.path_changed)
    .bind(run.corrupt)
    .bind(run.unknown)
    .bind(run.pending)
    .bind(run.recovered)
    .bind(&run.current_path)
    .bind(&run.message)
    .bind(run.id)
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(())
}

fn bump_run_status(run: &mut HealthRun, status: &str) {
    match status {
        STATUS_HEALTHY => run.healthy += 1,
        STATUS_MISSING => run.missing += 1,
        STATUS_OFFLINE => run.offline += 1,
        STATUS_PERMISSION_DENIED => run.permission_denied += 1,
        STATUS_PATH_CHANGED => run.path_changed += 1,
        STATUS_CORRUPT => run.corrupt += 1,
        STATUS_PENDING => run.pending += 1,
        _ => run.unknown += 1,
    }
}

/// Mark scan runs left in `running` by a previous process as interrupted.
/// File and record states are untouched, so the next scan resumes safely.
pub async fn recover_interrupted_runs(pool: &SqlitePool) -> Result<u64, String> {
    ensure_schema(pool).await?;
    let result = sqlx::query(
        "UPDATE library_health_runs
         SET status = 'interrupted', finished_at = ?, message = ?
         WHERE status = 'running'",
    )
    .bind(now_ms())
    .bind("اجرای برنامه قطع شد؛ وضعیت قبلی رکوردها حفظ شد و بررسی بعدی ادامه می‌دهد.")
    .execute(pool)
    .await
    .map_err(db_error)?;
    Ok(result.rows_affected())
}

// ---------------------------------------------------------------------------
// Record persistence
// ---------------------------------------------------------------------------

fn candidates_to_json(candidates: &[String]) -> String {
    serde_json::to_string(candidates).unwrap_or_else(|_| "[]".to_string())
}

fn candidates_from_json(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

async fn previous_record_status(pool: &SqlitePool, media_id: &str) -> Option<String> {
    sqlx::query_scalar::<_, String>("SELECT status FROM library_health_records WHERE media_id = ?")
        .bind(media_id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
}

#[allow(clippy::too_many_arguments)]
async fn insert_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    media_id: &str,
    file_id: &str,
    run_id: i64,
    from_status: &str,
    to_status: &str,
    path: &str,
    message: &str,
    now: i64,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO library_health_events
            (media_id, file_id, run_id, from_status, to_status, path, message, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(media_id)
    .bind(file_id)
    .bind(run_id)
    .bind(from_status)
    .bind(to_status)
    .bind(path)
    .bind(message)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(db_error)?;
    Ok(())
}

struct RecordPersistence {
    status: String,
    unchanged: bool,
    outcomes: Vec<(String, FileOutcome)>,
}

#[allow(clippy::too_many_arguments)]
async fn persist_record_evaluation(
    pool: &SqlitePool,
    item: &MediaRow,
    evaluated: Vec<(FileSpec, FileOutcome, Option<StoredHealthFile>)>,
    run_id: i64,
    now: i64,
) -> Result<RecordPersistence, String> {
    // Prevent UNIQUE(media_id, normalized_path) conflicts before the transaction.
    let existing = load_existing_files(pool, &item.id).await?;
    let mut by_norm: HashMap<String, String> = existing
        .iter()
        .map(|row| (row.normalized_path.clone(), row.id.clone()))
        .collect();
    let mut kept_ids: HashSet<String> = HashSet::new();
    let previous_status = previous_record_status(pool, &item.id)
        .await
        .unwrap_or_else(|| STATUS_PENDING.to_string());

    let mut counts: HashMap<String, i64> = HashMap::new();
    let mut outcome_pairs: Vec<(String, FileOutcome)> = Vec::new();
    let mut unchanged_all = !evaluated.is_empty();
    let mut files_missing: i64 = 0;
    let total = evaluated.len() as i64;

    let mut tx = pool.begin().await.map_err(db_error)?;
    for (spec, outcome, previous) in evaluated.into_iter() {
        let prev_status = previous
            .as_ref()
            .map(|row| row.status.clone())
            .unwrap_or_default();
        let mut recovery_state = outcome.recovery_state.clone();
        let previous_recovery = previous
            .as_ref()
            .map(|row| row.recovery_state.clone())
            .unwrap_or_default();
        let mut recovered_from = previous
            .as_ref()
            .map(|row| row.recovered_from.clone())
            .unwrap_or_default();
        if outcome.status == STATUS_HEALTHY && prev_status == STATUS_MISSING {
            recovery_state = "restored".to_string();
            recovered_from = previous
                .as_ref()
                .map(|row| row.expected_path.clone())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| spec.path.clone());
        } else if outcome.status == STATUS_HEALTHY
            && recovery_state.is_empty()
            && (previous_recovery == "manual_confirmed" || previous_recovery == "reconnected")
        {
            recovery_state = previous_recovery.clone();
        }
        if outcome.status != STATUS_MISSING
            && outcome.status != STATUS_UNKNOWN
            && recovery_state == "needs_review"
        {
            recovery_state = "none".to_string();
        }

        let file_id = previous
            .as_ref()
            .map(|row| row.id.clone())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        let mut expected_path = spec.path.clone();
        let mut normalized_path = spec.normalized.clone();
        let mut resolved_path = outcome.resolved_path.clone();
        let recovery_final = recovery_state.clone();
        let mut recovered_final = recovered_from.clone();

        if outcome.status == STATUS_PATH_CHANGED && outcome.recovery_state == "reconnected" {
            if let Some(new_path) = outcome.resolved_path.clone() {
                let new_norm = normalize_path_text(&new_path);
                recovered_final = spec.path.clone();
                // If another health row already owns the new path, keep this row
                // anchored on its historical path and only store the resolved path.
                let conflict = by_norm
                    .get(&new_norm)
                    .map(|owner| owner != &file_id)
                    .unwrap_or(false);
                if !conflict {
                    expected_path = new_path.clone();
                    normalized_path = new_norm.clone();
                    resolved_path = Some(new_path);
                }
            }
        } else if outcome.status != STATUS_PATH_CHANGED {
            resolved_path = None;
        }
        if outcome.status == STATUS_HEALTHY {
            resolved_path = None;
        }

        let first_seen_at = previous
            .as_ref()
            .map(|row| row.first_seen_at)
            .filter(|value| *value > 0)
            .unwrap_or(now);
        let expected_size = spec
            .expected_size
            .map(|value| value as i64)
            .or_else(|| previous.as_ref().and_then(|row| row.expected_size_bytes));

        // A reconnected row may move to a normalized path that another row
        // owns; in that case keep the historical path on this row.
        if let Some(owner) = by_norm.get(&normalized_path) {
            if owner != &file_id {
                expected_path = spec.path.clone();
                normalized_path = spec.normalized.clone();
                resolved_path = outcome.resolved_path.clone();
            }
        }
        *counts.entry(outcome.status.clone()).or_insert(0) += 1;
        if outcome.status == STATUS_MISSING {
            files_missing += 1;
        }
        if !outcome.unchanged || outcome.status != STATUS_HEALTHY {
            unchanged_all = false;
        }
        by_norm.insert(normalized_path.clone(), file_id.clone());
        kept_ids.insert(file_id.clone());

        sqlx::query(
            "INSERT INTO library_health_files
                (id, media_id, expected_path, normalized_path, resolved_path, file_name,
                 volume_id, volume_root, expected_size_bytes, actual_size_bytes, modified_ms,
                 status, message, recovery_state, recovered_from, candidates_json,
                 readable, size_matches, container_signature, stream_decodable,
                 last_run_id, first_seen_at, last_verified_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                expected_path = excluded.expected_path,
                normalized_path = excluded.normalized_path,
                resolved_path = excluded.resolved_path,
                file_name = excluded.file_name,
                volume_id = excluded.volume_id,
                volume_root = excluded.volume_root,
                expected_size_bytes = excluded.expected_size_bytes,
                actual_size_bytes = excluded.actual_size_bytes,
                modified_ms = excluded.modified_ms,
                status = excluded.status,
                message = excluded.message,
                recovery_state = excluded.recovery_state,
                recovered_from = excluded.recovered_from,
                candidates_json = excluded.candidates_json,
                readable = excluded.readable,
                size_matches = excluded.size_matches,
                container_signature = excluded.container_signature,
                stream_decodable = excluded.stream_decodable,
                last_run_id = excluded.last_run_id,
                last_verified_at = excluded.last_verified_at",
        )
        .bind(&file_id)
        .bind(&item.id)
        .bind(&expected_path)
        .bind(&normalized_path)
        .bind(resolved_path.as_deref())
        .bind(&spec.file_name)
        .bind(&outcome.volume_id)
        .bind(&outcome.volume_root)
        .bind(expected_size)
        .bind(outcome.actual_size)
        .bind(outcome.modified_ms)
        .bind(&outcome.status)
        .bind(&outcome.message)
        .bind(&recovery_final)
        .bind(&recovered_final)
        .bind(candidates_to_json(&outcome.candidates))
        .bind(if outcome.readable { 1i64 } else { 0i64 })
        .bind(outcome.size_matches.map(|value| if value { 1i64 } else { 0i64 }))
        .bind(&outcome.container_signature)
        .bind(&outcome.stream_decodable)
        .bind(run_id)
        .bind(first_seen_at)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;

        if prev_status != outcome.status {
            insert_event(
                &mut tx,
                &item.id,
                &file_id,
                run_id,
                &prev_status,
                &outcome.status,
                &expected_path,
                &outcome.message,
                now,
            )
            .await?;
        }
        outcome_pairs.push((file_id, outcome));
    }

    // Delete stale health rows for paths no longer associated with the record.
    for row in existing.iter() {
        if kept_ids.contains(&row.id) {
            continue;
        }
        sqlx::query("DELETE FROM library_health_files WHERE id = ? AND media_id = ?")
            .bind(&row.id)
            .bind(&item.id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
    }

    let (status, message) = record_status_from_counts(&counts, total);
    let active_in_library = !(status == STATUS_MISSING && files_missing == total && total > 0);
    let files_healthy = *counts.get(STATUS_HEALTHY).unwrap_or(&0);
    let files_offline = *counts.get(STATUS_OFFLINE).unwrap_or(&0);
    let files_permission = *counts.get(STATUS_PERMISSION_DENIED).unwrap_or(&0);
    let files_path_changed = *counts.get(STATUS_PATH_CHANGED).unwrap_or(&0);
    let files_corrupt = *counts.get(STATUS_CORRUPT).unwrap_or(&0);
    let files_unknown = *counts.get(STATUS_UNKNOWN).unwrap_or(&0);
    let files_pending = *counts.get(STATUS_PENDING).unwrap_or(&0);

    sqlx::query(
        "INSERT INTO library_health_records
            (media_id, status, files_total, files_healthy, files_missing, files_offline,
             files_permission_denied, files_path_changed, files_corrupt, files_unknown,
             files_pending, active_in_library, message, last_run_id, first_verified_at,
             last_verified_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(media_id) DO UPDATE SET
            status = excluded.status,
            files_total = excluded.files_total,
            files_healthy = excluded.files_healthy,
            files_missing = excluded.files_missing,
            files_offline = excluded.files_offline,
            files_permission_denied = excluded.files_permission_denied,
            files_path_changed = excluded.files_path_changed,
            files_corrupt = excluded.files_corrupt,
            files_unknown = excluded.files_unknown,
            files_pending = excluded.files_pending,
            active_in_library = excluded.active_in_library,
            message = excluded.message,
            last_run_id = excluded.last_run_id,
            first_verified_at = COALESCE(library_health_records.first_verified_at, excluded.first_verified_at),
            last_verified_at = excluded.last_verified_at",
    )
    .bind(&item.id)
    .bind(&status)
    .bind(total)
    .bind(files_healthy)
    .bind(files_missing)
    .bind(files_offline)
    .bind(files_permission)
    .bind(files_path_changed)
    .bind(files_corrupt)
    .bind(files_unknown)
    .bind(files_pending)
    .bind(if active_in_library { 1i64 } else { 0i64 })
    .bind(&message)
    .bind(run_id)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;

    if previous_status != status {
        insert_event(
            &mut tx,
            &item.id,
            "",
            run_id,
            &previous_status,
            &status,
            "",
            &message,
            now,
        )
        .await?;
    }

    tx.commit().await.map_err(db_error)?;

    Ok(RecordPersistence {
        status,
        unchanged: unchanged_all,
        outcomes: outcome_pairs,
    })
}

/// Update the media record path when a relocated file reconnects.
/// Only exact historical path fields are updated. No row is inserted, no
/// identity/catalog field changes, no file is moved.
async fn update_media_path_after_reconnect(
    pool: &SqlitePool,
    media_id: &str,
    old_path: &str,
    new_path: &str,
) -> Result<bool, String> {
    let old_norm = normalize_path_text(old_path);
    let row = sqlx::query("SELECT primary_file_path, source_path FROM media_items WHERE id = ?")
        .bind(media_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?;
    let Some(row) = row else {
        return Ok(false);
    };
    let mut updated = false;
    let primary = opt_text_of(&row, "primary_file_path");
    if let Some(primary) = primary {
        if normalize_path_text(&primary) == old_norm {
            sqlx::query("UPDATE media_items SET primary_file_path = ? WHERE id = ?")
                .bind(new_path)
                .bind(media_id)
                .execute(pool)
                .await
                .map_err(db_error)?;
            updated = true;
        }
    }
    let source = opt_text_of(&row, "source_path");
    if let Some(source) = source {
        if normalize_path_text(&source) == old_norm {
            sqlx::query("UPDATE media_items SET source_path = ? WHERE id = ?")
                .bind(new_path)
                .bind(media_id)
                .execute(pool)
                .await
                .map_err(db_error)?;
            updated = true;
        }
    }
    Ok(updated)
}

/// Recompute one record aggregate from its current health file rows.
async fn refresh_record_aggregate(
    pool: &SqlitePool,
    media_id: &str,
    run_id: i64,
    now: i64,
) -> Result<String, String> {
    let files = load_existing_files(pool, media_id).await?;
    let mut counts: HashMap<String, i64> = HashMap::new();
    for file in files.iter() {
        *counts.entry(file.status.clone()).or_insert(0) += 1;
    }
    let total = files.len() as i64;
    let (status, message) = record_status_from_counts(&counts, total);
    let files_missing = *counts.get(STATUS_MISSING).unwrap_or(&0);
    let active_in_library = !(status == STATUS_MISSING && files_missing == total && total > 0);
    let previous = previous_record_status(pool, media_id)
        .await
        .unwrap_or_else(|| STATUS_PENDING.to_string());

    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query(
        "INSERT INTO library_health_records
            (media_id, status, files_total, files_healthy, files_missing, files_offline,
             files_permission_denied, files_path_changed, files_corrupt, files_unknown,
             files_pending, active_in_library, message, last_run_id, first_verified_at,
             last_verified_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(media_id) DO UPDATE SET
            status = excluded.status,
            files_total = excluded.files_total,
            files_healthy = excluded.files_healthy,
            files_missing = excluded.files_missing,
            files_offline = excluded.files_offline,
            files_permission_denied = excluded.files_permission_denied,
            files_path_changed = excluded.files_path_changed,
            files_corrupt = excluded.files_corrupt,
            files_unknown = excluded.files_unknown,
            files_pending = excluded.files_pending,
            active_in_library = excluded.active_in_library,
            message = excluded.message,
            last_run_id = excluded.last_run_id,
            first_verified_at = COALESCE(library_health_records.first_verified_at, excluded.first_verified_at),
            last_verified_at = excluded.last_verified_at",
    )
    .bind(media_id)
    .bind(&status)
    .bind(total)
    .bind(*counts.get(STATUS_HEALTHY).unwrap_or(&0))
    .bind(files_missing)
    .bind(*counts.get(STATUS_OFFLINE).unwrap_or(&0))
    .bind(*counts.get(STATUS_PERMISSION_DENIED).unwrap_or(&0))
    .bind(*counts.get(STATUS_PATH_CHANGED).unwrap_or(&0))
    .bind(*counts.get(STATUS_CORRUPT).unwrap_or(&0))
    .bind(*counts.get(STATUS_UNKNOWN).unwrap_or(&0))
    .bind(*counts.get(STATUS_PENDING).unwrap_or(&0))
    .bind(if active_in_library { 1i64 } else { 0i64 })
    .bind(&message)
    .bind(run_id)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    if previous != status {
        insert_event(
            &mut tx,
            media_id,
            "",
            run_id,
            &previous,
            &status,
            "",
            &message,
            now,
        )
        .await?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(status)
}

/// Reconcile `missing` file rows against the incremental scanner's present
/// files. Only one uniquely matched candidate with equal file name, equal
/// known size and the same verified volume identity reconnects automatically.
async fn reconcile_missing_rows(
    pool: &SqlitePool,
    ctx: &VerifyContext,
    run_id: i64,
) -> Result<i64, String> {
    let rows = sqlx::query("SELECT * FROM library_health_files WHERE status = 'missing' AND last_run_id = ?")
        .bind(run_id)
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    let mut recovered: i64 = 0;
    for row in rows.iter() {
        let file = stored_file_from_row(row);
        let is_folder = !crate::fsutil::is_video_file(&file.file_name);
        let spec = FileSpec {
            path: file.expected_path.clone(),
            normalized: file.normalized_path.clone(),
            file_name: file.file_name.clone(),
            is_folder,
            folder_empty: false,
            expected_size: file.expected_size_bytes.map(|value| value as u64),
            season: None,
            episode: None,
        };
        let mut base = FileOutcome::default();
        base.volume_id = file.volume_id.clone();
        base.volume_root = file.volume_root.clone();
        let result = apply_relocation_candidates(&spec, &file.volume_id, base, ctx);
        let now = now_ms();
        if result.status == STATUS_PATH_CHANGED
            && result.recovery_state == "reconnected"
            && result.resolved_path.is_some()
        {
            let new_path = result.resolved_path.clone().unwrap_or_default();
            let new_norm = normalize_path_text(&new_path);
            let existing_for_media = load_existing_files(pool, &file.media_id).await?;
            let conflict = existing_for_media
                .iter()
                .any(|other| other.id != file.id && other.normalized_path == new_norm);
            let mut tx = pool.begin().await.map_err(db_error)?;
            if conflict {
                sqlx::query(
                    "UPDATE library_health_files SET status = ?, message = ?, resolved_path = ?,
                        recovery_state = 'reconnected', recovered_from = ?, actual_size_bytes = ?,
                        modified_ms = ?, last_run_id = ?, last_verified_at = ?
                     WHERE id = ?",
                )
                .bind(STATUS_PATH_CHANGED)
                .bind(&result.message)
                .bind(&new_path)
                .bind(&file.expected_path)
                .bind(result.actual_size)
                .bind(result.modified_ms)
                .bind(run_id)
                .bind(now)
                .bind(&file.id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            } else {
                sqlx::query(
                    "UPDATE library_health_files SET expected_path = ?, normalized_path = ?,
                        resolved_path = ?, status = ?, message = ?, recovery_state = 'reconnected',
                        recovered_from = ?, actual_size_bytes = ?, modified_ms = ?,
                        last_run_id = ?, last_verified_at = ?
                     WHERE id = ?",
                )
                .bind(&new_path)
                .bind(&new_norm)
                .bind(&new_path)
                .bind(STATUS_PATH_CHANGED)
                .bind(&result.message)
                .bind(&file.expected_path)
                .bind(result.actual_size)
                .bind(result.modified_ms)
                .bind(run_id)
                .bind(now)
                .bind(&file.id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
            }
            insert_event(
                &mut tx,
                &file.media_id,
                &file.id,
                run_id,
                STATUS_MISSING,
                STATUS_PATH_CHANGED,
                &new_path,
                &result.message,
                now,
            )
            .await?;
            tx.commit().await.map_err(db_error)?;
            update_media_path_after_reconnect(pool, &file.media_id, &file.expected_path, &new_path)
                .await?;
            refresh_record_aggregate(pool, &file.media_id, run_id, now).await?;
            recovered += 1;
        } else if result.recovery_state == "needs_review" {
            sqlx::query(
                "UPDATE library_health_files SET recovery_state = 'needs_review',
                    candidates_json = ?, message = ?, last_verified_at = ?
                 WHERE id = ?",
            )
            .bind(candidates_to_json(&result.candidates))
            .bind(&result.message)
            .bind(now)
            .bind(&file.id)
            .execute(pool)
            .await
            .map_err(db_error)?;
        }
    }
    Ok(recovered)
}

// ---------------------------------------------------------------------------
// Verification run
// ---------------------------------------------------------------------------

fn validate_scope(request: &HealthStartRequest) -> Result<(String, String), String> {
    let scope = request.scope.trim().to_lowercase();
    let scope = if scope.is_empty() { "all".to_string() } else { scope };
    match scope.as_str() {
        "all" => Ok((scope, String::new())),
        "drive" => {
            let drive_id = request
                .drive_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "هاردی برای بررسی سلامت انتخاب نشده است.".to_string())?;
            Ok((scope, drive_id.to_string()))
        }
        "folder" => {
            let folder = request
                .folder_path
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "پوشه‌ای برای بررسی سلامت انتخاب نشده است.".to_string())?;
            Ok((scope, folder.to_string()))
        }
        _ => Err("محدوده بررسی سلامت نامعتبر است (all | drive | folder).".to_string()),
    }
}

/// Run verification for the requested scope. Read-only for media files and
/// `media_items` (except safe path reconnect updates).
pub async fn verify_at<F>(
    pool: &SqlitePool,
    request: &HealthStartRequest,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<HealthRun, String>
where
    F: FnMut(&HealthRun),
{
    ensure_schema(pool).await?;
    recover_interrupted_runs(pool).await?;

    let (scope, target) = validate_scope(request)?;
    let incremental = request.incremental.unwrap_or(true);
    let drive_id = request
        .drive_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut drive_root_norm: Option<String> = None;
    if scope == "drive" {
        let root: Option<String> =
            sqlx::query_scalar("SELECT root_path FROM storage_drives WHERE id = ?")
                .bind(&target)
                .fetch_optional(pool)
                .await
                .map_err(db_error)?;
        let root = root.ok_or_else(|| format!("هارد با شناسه «{}» پیدا نشد.", target))?;
        drive_root_norm = Some(normalize_path_text(&root));
    }
    let folder_norm = if scope == "folder" {
        Some(normalize_path_text(&target))
    } else {
        None
    };

    let all_media = load_media_rows(pool).await?;
    let seasons_map = load_season_rows(pool).await?;
    let drive_volumes = load_drive_volumes(pool).await?;
    let ctx = build_context(pool).await?;

    let select_in_scope = |item: &MediaRow| -> bool {
        match scope.as_str() {
            "all" => true,
            "drive" => {
                if let Some(id) = drive_id {
                    if item.drive_id.as_deref() == Some(id) {
                        return true;
                    }
                }
                match drive_root_norm.as_deref() {
                    Some(root) => item.raw_paths().iter().any(|path| path_under(path, root)),
                    None => false,
                }
            }
            "folder" => match folder_norm.as_deref() {
                Some(folder) => item.raw_paths().iter().any(|path| path_under(path, folder)),
                None => false,
            },
            _ => true,
        }
    };
    let selected: Vec<MediaRow> = all_media
        .iter()
        .filter(|item| select_in_scope(item))
        .cloned()
        .collect();

    let run_id = create_run(pool, &scope, &target, incremental, selected.len() as i64).await?;
    // First-time records become pending; existing states are never reset.
    for item in selected.iter() {
        sqlx::query(
            "INSERT INTO library_health_records
                (media_id, status, active_in_library, first_verified_at, last_verified_at)
             VALUES (?, 'pending_verification', 1, NULL, NULL)
             ON CONFLICT(media_id) DO NOTHING",
        )
        .bind(&item.id)
        .execute(pool)
        .await
        .map_err(db_error)?;
    }
    let mut run = load_run(pool, run_id).await?;
    run.records_total = selected.len() as i64;
    run.pending = selected.len() as i64;
    save_run(pool, &run).await?;
    on_progress(&run);

    let started = Instant::now();
    let mut last_emit = Instant::now();
    let mut cancelled = false;

    for item in selected.iter() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let seasons = seasons_map
            .get(&item.id)
            .map(|rows| rows.as_slice())
            .unwrap_or(&[]);
        let specs = collect_file_specs(item, seasons);
        let mut expanded = expand_specs(specs);
        let existing = load_existing_files(pool, &item.id).await?;
        // Keep manual/reconnected paths authoritative even when a legacy media
        // row could not store the new path (for example one episode of a season).
        let mut superseded: HashSet<String> = HashSet::new();
        for row in existing.iter() {
            if (row.recovery_state == "manual_confirmed" || row.recovery_state == "reconnected")
                && !row.recovered_from.trim().is_empty()
            {
                superseded.insert(normalize_path_text(&row.recovered_from));
            }
        }
        if !superseded.is_empty() {
            expanded.retain(|spec| !superseded.contains(&spec.normalized));
        }
        for row in existing.iter() {
            if row.recovery_state != "manual_confirmed" && row.recovery_state != "reconnected" {
                continue;
            }
            if expanded.iter().any(|spec| spec.normalized == row.normalized_path) {
                continue;
            }
            let is_folder = !crate::fsutil::is_video_file(&row.file_name);
            let preserved = FileSpec {
                path: row.expected_path.clone(),
                normalized: row.normalized_path.clone(),
                file_name: row.file_name.clone(),
                is_folder,
                folder_empty: false,
                expected_size: row.expected_size_bytes.map(|value| value as u64),
                season: None,
                episode: None,
            };
            for extra in expand_specs(vec![preserved]) {
                if !expanded.iter().any(|spec| spec.normalized == extra.normalized) {
                    expanded.push(extra);
                }
            }
        }
        let existing_by_norm: HashMap<String, StoredHealthFile> = existing
            .into_iter()
            .map(|row| (row.normalized_path.clone(), row))
            .collect();
        let fallback_volume_id = item
            .drive_id
            .as_deref()
            .and_then(|id| drive_volumes.get(id))
            .cloned()
            .unwrap_or_default();

        let mut evaluated: Vec<(FileSpec, FileOutcome, Option<StoredHealthFile>)> = Vec::new();
        for spec in expanded {
            let recorded = existing_by_norm.get(&spec.normalized).cloned();
            let outcome = evaluate_spec(&spec, recorded.as_ref(), &ctx, incremental, &fallback_volume_id);
            evaluated.push((spec, outcome, recorded));
        }
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }

        // Capture path changes before persist (persist may rename the health row).
        // A reconnect is only applied to media metadata when the health row can
        // adopt the new path without colliding with another health row.
        let mut reconnects: Vec<(String, String)> = Vec::new();
        for (spec, outcome, previous) in evaluated.iter() {
            if outcome.status == STATUS_PATH_CHANGED
                && outcome.recovery_state == "reconnected"
            {
                if let Some(new_path) = outcome.resolved_path.as_deref() {
                    let new_norm = normalize_path_text(new_path);
                    let own_id = previous.as_ref().map(|row| row.id.as_str());
                    let conflict = existing_by_norm
                        .get(&new_norm)
                        .map(|owner| Some(owner.id.as_str()) != own_id)
                        .unwrap_or(false);
                    if !conflict {
                        reconnects.push((spec.path.clone(), new_path.to_string()));
                    }
                }
            }
        }

        let now = now_ms();
        run.current_path = evaluated
            .first()
            .map(|(spec, _, _)| spec.path.clone())
            .unwrap_or_default();
        let persisted =
            persist_record_evaluation(pool, item, evaluated, run_id, now).await?;

        for (old_path, new_path) in reconnects.iter() {
            update_media_path_after_reconnect(pool, &item.id, old_path, new_path).await?;
        }

        run.records_checked += 1;
        run.pending = (run.records_total - run.records_checked).max(0);
        if persisted.unchanged {
            run.records_unchanged += 1;
        }
        for (_, outcome) in persisted.outcomes.iter() {
            run.files_total += 1;
            bump_run_status(&mut run, &outcome.status);
        }
        run.recovered += reconnects.len() as i64;
        save_run(pool, &run).await?;
        if last_emit.elapsed() >= Duration::from_millis(120) || run.records_checked == run.records_total
        {
            last_emit = Instant::now();
            on_progress(&run);
        }
    }

    let mut recovered_extra = 0i64;
    if !cancelled && scope == "all" {
        recovered_extra = reconcile_missing_rows(pool, &ctx, run_id).await?;
    }

    let finished_at = now_ms();
    run.finished_at = Some(finished_at);
    run.recovered += recovered_extra;
    run.status = if cancelled {
        "cancelled".to_string()
    } else {
        "completed".to_string()
    };
    run.pending = if cancelled {
        (run.records_total - run.records_checked).max(0)
    } else {
        0
    };
    run.message = if cancelled {
        "بررسی سلامت به درخواست کاربر متوقف شد؛ وضعیت قبلی رکوردهای بررسی‌نشده حفظ شد و بررسی بعدی ادامه می‌دهد.".to_string()
    } else {
        format!(
            "بررسی سلامت کامل شد: {} رکورد، {} فایل؛ {} سالم، {} مفقود، {} آفلاین، {} بدون دسترسی، {} جابه‌جاشده، {} ناسالم، {} نامشخص، {} بازیابی‌شده ({} ثانیه).",
            run.records_checked,
            run.files_total,
            run.healthy,
            run.missing,
            run.offline,
            run.permission_denied,
            run.path_changed,
            run.corrupt,
            run.unknown,
            run.recovered,
            started.elapsed().as_secs_f64().max(0.001)
        )
    };
    save_run(pool, &run).await?;
    let final_run = load_run(pool, run_id).await?;
    on_progress(&final_run);
    Ok(final_run)
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

pub async fn summary_at(pool: &SqlitePool) -> Result<HealthSummary, String> {
    ensure_schema(pool).await?;
    let records_total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items")
        .fetch_one(pool)
        .await
        .map_err(db_error)?;
    let records_verified: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM library_health_records WHERE last_verified_at IS NOT NULL",
    )
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    let records_with_issues: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM library_health_records
         WHERE status NOT IN ('healthy', 'pending_verification')",
    )
    .fetch_one(pool)
    .await
    .map_err(db_error)?;
    let last_verified_at: Option<i64> =
        sqlx::query_scalar("SELECT MAX(last_verified_at) FROM library_health_records")
            .fetch_one(pool)
            .await
            .map_err(db_error)?;
    let rows = sqlx::query(
        "SELECT status, COUNT(*) AS total FROM library_health_files GROUP BY status",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let mut counts: HashMap<String, i64> = HashMap::new();
    for row in rows.iter() {
        counts.insert(text_of(row, "status"), int_of(row, "total"));
    }
    let get = |status: &str| *counts.get(status).unwrap_or(&0);
    Ok(HealthSummary {
        records_total,
        records_verified,
        records_with_issues,
        files_total: counts.values().sum(),
        healthy_files: get(STATUS_HEALTHY),
        missing_files: get(STATUS_MISSING),
        offline_files: get(STATUS_OFFLINE),
        permission_denied_files: get(STATUS_PERMISSION_DENIED),
        path_changed_files: get(STATUS_PATH_CHANGED),
        corrupt_files: get(STATUS_CORRUPT),
        unknown_files: get(STATUS_UNKNOWN),
        pending_files: get(STATUS_PENDING),
        last_verified_at,
    })
}

pub async fn status_at(pool: &SqlitePool, run_id: Option<i64>) -> Result<HealthStatus, String> {
    ensure_schema(pool).await?;
    let run = match run_id {
        Some(id) => Some(load_run(pool, id).await?),
        None => {
            let row = sqlx::query("SELECT * FROM library_health_runs ORDER BY id DESC LIMIT 1")
                .fetch_optional(pool)
                .await
                .map_err(db_error)?;
            row.as_ref().map(run_from_row)
        }
    };
    Ok(HealthStatus {
        active: HEALTH_ACTIVE.load(Ordering::SeqCst),
        run,
        summary: summary_at(pool).await?,
    })
}

pub async fn history_at(pool: &SqlitePool, limit: i64) -> Result<Vec<HealthRun>, String> {
    ensure_schema(pool).await?;
    let rows = sqlx::query("SELECT * FROM library_health_runs ORDER BY id DESC LIMIT ?")
        .bind(limit.clamp(1, 200))
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(run_from_row).collect())
}

fn file_view_from_row(row: &sqlx::sqlite::SqliteRow) -> HealthFileView {
    HealthFileView {
        id: text_of(row, "id"),
        media_id: text_of(row, "media_id"),
        expected_path: text_of(row, "expected_path"),
        resolved_path: opt_text_of(row, "resolved_path"),
        file_name: text_of(row, "file_name"),
        volume_id: text_of(row, "volume_id"),
        volume_root: text_of(row, "volume_root"),
        expected_size_bytes: opt_int_of(row, "expected_size_bytes"),
        actual_size_bytes: opt_int_of(row, "actual_size_bytes"),
        modified_ms: opt_int_of(row, "modified_ms"),
        status: text_of(row, "status"),
        message: text_of(row, "message"),
        readable: int_of(row, "readable") != 0,
        size_matches: opt_int_of(row, "size_matches").map(|value| value != 0),
        container_signature: text_of(row, "container_signature"),
        stream_decodable: text_of(row, "stream_decodable"),
        recovery_state: text_of(row, "recovery_state"),
        recovered_from: text_of(row, "recovered_from"),
        candidates: candidates_from_json(&text_of(row, "candidates_json")),
        last_run_id: opt_int_of(row, "last_run_id"),
        first_seen_at: int_of(row, "first_seen_at"),
        last_verified_at: int_of(row, "last_verified_at"),
    }
}

fn record_view_from_row(row: &sqlx::sqlite::SqliteRow) -> HealthRecordView {
    HealthRecordView {
        media_id: text_of(row, "media_id"),
        title: text_of(row, "title"),
        media_type: text_of(row, "media_type"),
        media_role: opt_text_of(row, "media_role"),
        series_id: opt_text_of(row, "series_id"),
        season_number: opt_int_of(row, "season_number"),
        episode_number: opt_int_of(row, "episode_number"),
        status: text_of(row, "status"),
        files_total: int_of(row, "files_total"),
        files_healthy: int_of(row, "files_healthy"),
        files_missing: int_of(row, "files_missing"),
        files_offline: int_of(row, "files_offline"),
        files_permission_denied: int_of(row, "files_permission_denied"),
        files_path_changed: int_of(row, "files_path_changed"),
        files_corrupt: int_of(row, "files_corrupt"),
        files_unknown: int_of(row, "files_unknown"),
        files_pending: int_of(row, "files_pending"),
        active_in_library: int_of(row, "active_in_library") != 0,
        message: text_of(row, "message"),
        last_run_id: opt_int_of(row, "last_run_id"),
        first_verified_at: opt_int_of(row, "first_verified_at"),
        last_verified_at: opt_int_of(row, "last_verified_at"),
        files: Vec::new(),
    }
}

const RECORD_SELECT: &str = "SELECT r.media_id, r.status, r.files_total, r.files_healthy,
        r.files_missing, r.files_offline, r.files_permission_denied, r.files_path_changed,
        r.files_corrupt, r.files_unknown, r.files_pending, r.active_in_library, r.message,
        r.last_run_id, r.first_verified_at, r.last_verified_at,
        m.title AS title, m.media_type AS media_type, m.media_role AS media_role,
        m.series_id AS series_id, m.season_number AS season_number,
        m.episode_number AS episode_number
     FROM library_health_records r
     JOIN media_items m ON m.id = r.media_id";

async fn files_for_media(pool: &SqlitePool, media_id: &str) -> Result<Vec<HealthFileView>, String> {
    let rows = sqlx::query(
        "SELECT * FROM library_health_files WHERE media_id = ? ORDER BY expected_path",
    )
    .bind(media_id)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    Ok(rows.iter().map(file_view_from_row).collect())
}

pub async fn records_at(
    pool: &SqlitePool,
    status: Option<&str>,
    search: Option<&str>,
    limit: i64,
) -> Result<Vec<HealthRecordView>, String> {
    ensure_schema(pool).await?;
    let status_filter = status
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let search_pattern = search
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("%{}%", value.to_lowercase()));
    let sql = format!(
        "{RECORD_SELECT}
         WHERE (? IS NULL OR (? = 'issues' AND r.status NOT IN ('healthy', 'pending_verification')) OR r.status = ?)
           AND (? IS NULL OR lower(m.title) LIKE ? OR lower(r.media_id) LIKE ?
                OR EXISTS (SELECT 1 FROM library_health_files f WHERE f.media_id = r.media_id
                           AND lower(f.expected_path) LIKE ?))
         ORDER BY CASE WHEN r.status IN ('healthy', 'pending_verification') THEN 1 ELSE 0 END,
                  r.last_verified_at DESC, m.title ASC
         LIMIT ?"
    );
    let rows = sqlx::query(&sql)
        .bind(status_filter.as_deref())
        .bind(status_filter.as_deref())
        .bind(status_filter.as_deref())
        .bind(search_pattern.as_deref())
        .bind(search_pattern.as_deref())
        .bind(search_pattern.as_deref())
        .bind(search_pattern.as_deref())
        .bind(limit.clamp(1, 500))
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    let mut out: Vec<HealthRecordView> = Vec::new();
    for row in rows.iter() {
        let mut view = record_view_from_row(row);
        view.files = files_for_media(pool, &view.media_id).await?;
        out.push(view);
    }
    Ok(out)
}

pub async fn record_detail_at(
    pool: &SqlitePool,
    media_id: &str,
) -> Result<HealthRecordDetail, String> {
    ensure_schema(pool).await?;
    let sql = format!("{RECORD_SELECT} WHERE r.media_id = ?");
    let row = sqlx::query(&sql)
        .bind(media_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?
        .ok_or_else(|| format!("رکورد سلامت برای «{}» پیدا نشد.", media_id))?;
    let mut record = record_view_from_row(&row);
    record.files = files_for_media(pool, media_id).await?;
    let event_rows = sqlx::query(
        "SELECT * FROM library_health_events WHERE media_id = ?
         ORDER BY created_at DESC, id DESC LIMIT 100",
    )
    .bind(media_id)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    let events: Vec<HealthEventView> = event_rows
        .iter()
        .map(|row| HealthEventView {
            id: int_of(row, "id"),
            media_id: text_of(row, "media_id"),
            file_id: text_of(row, "file_id"),
            run_id: opt_int_of(row, "run_id"),
            from_status: text_of(row, "from_status"),
            to_status: text_of(row, "to_status"),
            path: text_of(row, "path"),
            message: text_of(row, "message"),
            created_at: int_of(row, "created_at"),
        })
        .collect();
    Ok(HealthRecordDetail { record, events })
}

/// Update folder anchors (record target folder and season folder) when a
/// manual confirmation points to a new folder. Only exact old path matches
/// are changed; other files/volumes of the record stay untouched.
async fn update_media_folder_paths_after_confirm(
    pool: &SqlitePool,
    media_id: &str,
    old_norm: &str,
    new_path: &str,
) -> Result<bool, String> {
    let mut updated = false;
    let rows = sqlx::query("SELECT id, target_folder_path FROM media_items WHERE id = ?")
        .bind(media_id)
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    for row in rows.iter() {
        if let Some(target) = opt_text_of(row, "target_folder_path") {
            if normalize_path_text(&target) == old_norm {
                sqlx::query("UPDATE media_items SET target_folder_path = ? WHERE id = ?")
                    .bind(new_path)
                    .bind(media_id)
                    .execute(pool)
                    .await
                    .map_err(db_error)?;
                updated = true;
            }
        }
    }
    let season_rows = sqlx::query(
        "SELECT season_number, folder_path FROM seasons WHERE media_id = ?",
    )
    .bind(media_id)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    for row in season_rows.iter() {
        if let Some(folder) = opt_text_of(row, "folder_path") {
            if normalize_path_text(&folder) == old_norm {
                let season_number = int_of(row, "season_number");
                sqlx::query(
                    "UPDATE seasons SET folder_path = ? WHERE media_id = ? AND season_number = ?",
                )
                .bind(new_path)
                .bind(media_id)
                .bind(season_number)
                .execute(pool)
                .await
                .map_err(db_error)?;
                updated = true;
            }
        }
    }
    Ok(updated)
}

/// Manual path confirmation for one verified health file row. This never
/// inserts a media record, never deletes a row, and never moves a file. It
/// updates only the matching health file row and exact historical path fields
/// of the existing record, then refreshes the aggregate and records history.
pub async fn confirm_path_at(
    pool: &SqlitePool,
    request: &HealthConfirmPathRequest,
) -> Result<HealthRecordDetail, String> {
    ensure_schema(pool).await?;
    let media_id = request.media_id.trim();
    let file_id = request.file_id.trim();
    let new_path = request.new_path.trim();
    if media_id.is_empty() || file_id.is_empty() {
        return Err("شناسه رکورد یا فایل برای تأیید مسیر مشخص نیست.".to_string());
    }
    if new_path.is_empty() {
        return Err("مسیر تأییدشده خالی است.".to_string());
    }
    let row = sqlx::query("SELECT * FROM library_health_files WHERE id = ? AND media_id = ?")
        .bind(file_id)
        .bind(media_id)
        .fetch_optional(pool)
        .await
        .map_err(db_error)?
        .ok_or_else(|| "فایل سلامت با این شناسه پیدا نشد.".to_string())?;
    let file = stored_file_from_row(&row);
    let old_norm = file.normalized_path.clone();
    let new_norm = normalize_path_text(new_path);
    if new_norm.is_empty() {
        return Err("مسیر تأییدشده نامعتبر است.".to_string());
    }
    let target = Path::new(new_path);
    let metadata = std::fs::metadata(target)
        .map_err(|error| format!("مسیر تأییدشده در دسترس نیست: {error}"))?;
    let is_folder = !crate::fsutil::is_video_file(&file.file_name);
    let now = now_ms();
    let (status, message, actual_size, modified_ms, container_signature, stream_decodable) =
        if is_folder {
            if !metadata.is_dir() {
                return Err("مسیر تأییدشده باید یک پوشه باشد.".to_string());
            }
            let mut has_video = false;
            match std::fs::read_dir(target) {
                Ok(entries) => {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_file() {
                            let name = path
                                .file_name()
                                .map(|value| value.to_string_lossy().to_string())
                                .unwrap_or_default();
                            if crate::fsutil::is_video_file(&name) {
                                has_video = true;
                                break;
                            }
                        }
                    }
                }
                Err(error) => {
                    return Err(format!("خواندن پوشه تأییدشده ناموفق بود: {error}"));
                }
            }
            let mtime = modified_ms_of(&metadata);
            if has_video {
                (
                    STATUS_HEALTHY.to_string(),
                    "مسیر پوشه با تأیید دستی کاربر ثبت شد.".to_string(),
                    None,
                    mtime,
                    "directory".to_string(),
                    "not_applicable".to_string(),
                )
            } else {
                (
                    STATUS_UNKNOWN.to_string(),
                    "پوشه با تأیید دستی ثبت شد اما هیچ فایل ویدیویی در آن پیدا نشد.".to_string(),
                    None,
                    mtime,
                    "directory".to_string(),
                    "not_applicable".to_string(),
                )
            }
        } else {
            if !metadata.is_file() {
                return Err("مسیر تأییدشده باید یک فایل باشد.".to_string());
            }
            if let Err(error) = std::fs::File::open(target) {
                return Err(format!("فایل تأییدشده قابل خواندن نیست: {error}"));
            }
            let size = metadata.len();
            let signature = sniff_container(target);
            let mtime = modified_ms_of(&metadata);
            if size == 0 && file.expected_size_bytes.unwrap_or(0) > 0 {
                (
                    STATUS_CORRUPT.to_string(),
                    "فایل تأییدشده صفر بایت است در حالی که حجم غیرصفر ثبت شده بود.".to_string(),
                    Some(size as i64),
                    mtime,
                    signature,
                    "not_checked".to_string(),
                )
            } else {
                (
                    STATUS_HEALTHY.to_string(),
                    "مسیر فایل با تأیید دستی کاربر ثبت شد.".to_string(),
                    Some(size as i64),
                    mtime,
                    signature,
                    "not_checked".to_string(),
                )
            }
        };
    let size_matches_bind = file
        .expected_size_bytes
        .zip(actual_size)
        .map(|(expected, actual)| if expected == actual { 1i64 } else { 0i64 });
    let from_status = file.status.clone();
    let previous_run: i64 = sqlx::query_scalar(
        "SELECT COALESCE(last_run_id, 0) FROM library_health_records WHERE media_id = ?",
    )
    .bind(media_id)
    .fetch_optional(pool)
    .await
    .map_err(db_error)?
    .unwrap_or(0);

    // Never steal a path that already belongs to another health row or record.
    let conflict_health: Option<String> = sqlx::query_scalar(
        "SELECT media_id FROM library_health_files WHERE normalized_path = ? AND id <> ? LIMIT 1",
    )
    .bind(&new_norm)
    .bind(file_id)
    .fetch_optional(pool)
    .await
    .map_err(db_error)?;
    if conflict_health.is_some() {
        return Err("این مسیر قبلاً برای فایل یا رکورد دیگری ثبت شده است.".to_string());
    }
    let other_rows = sqlx::query(
        "SELECT id, primary_file_path, source_path, target_folder_path FROM media_items WHERE id <> ?",
    )
    .bind(media_id)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;
    for other in other_rows.iter() {
        let mut paths: Vec<String> = Vec::new();
        for column in ["primary_file_path", "source_path", "target_folder_path"] {
            if let Some(value) = opt_text_of(other, column) {
                paths.push(normalize_path_text(&value));
            }
        }
        if paths.iter().any(|path| path == &new_norm) {
            let other_id = text_of(other, "id");
            return Err(format!(
                "این مسیر قبلاً به رکورد دیگری («{other_id}») متصل است."
            ));
        }
    }

    let mut tx = pool.begin().await.map_err(db_error)?;
    sqlx::query(
        "UPDATE library_health_files SET
            expected_path = ?, normalized_path = ?, resolved_path = ?, status = ?, message = ?,
            recovery_state = 'manual_confirmed', recovered_from = ?, candidates_json = '[]',
            readable = 1, size_matches = ?, container_signature = ?, stream_decodable = ?,
            actual_size_bytes = ?, modified_ms = ?, last_verified_at = ?
         WHERE id = ? AND media_id = ?",
    )
    .bind(new_path)
    .bind(&new_norm)
    .bind(new_path)
    .bind(&status)
    .bind(&message)
    .bind(&file.expected_path)
    .bind(size_matches_bind)
    .bind(&container_signature)
    .bind(&stream_decodable)
    .bind(actual_size)
    .bind(modified_ms)
    .bind(now)
    .bind(file_id)
    .bind(media_id)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    insert_event(
        &mut tx,
        media_id,
        file_id,
        previous_run,
        &from_status,
        &status,
        new_path,
        &message,
        now,
    )
    .await?;
    tx.commit().await.map_err(db_error)?;

    update_media_path_after_reconnect(pool, media_id, &file.expected_path, new_path).await?;
    update_media_folder_paths_after_confirm(pool, media_id, &old_norm, new_path).await?;
    refresh_record_aggregate(pool, media_id, previous_run, now).await?;
    record_detail_at(pool, media_id).await
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn library_health_start(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    request: HealthStartRequest,
) -> Result<HealthStatus, String> {
    validate_scope(&request)?;
    if HEALTH_ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("یک بررسی سلامت کتابخانه از قبل در حال اجراست.".to_string());
    }
    HEALTH_CANCEL.store(false, Ordering::SeqCst);
    let pool = state.pool.clone();
    let req = request.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_emit = Instant::now();
        let result = verify_at(&pool, &req, &HEALTH_CANCEL, |run| {
            if last_emit.elapsed() >= Duration::from_millis(150) {
                last_emit = Instant::now();
                let _ = app.emit("library-health-progress", run.clone());
            }
        })
        .await;
        match result {
            Ok(run) => {
                let _ = app.emit("library-health-progress", run);
            }
            Err(error) => {
                let _ = app.emit(
                    "library-health-progress",
                    serde_json::json!({ "status": "failed", "message": error }),
                );
            }
        }
        HEALTH_ACTIVE.store(false, Ordering::SeqCst);
    });
    let mut status = status_at(&state.pool, None).await?;
    status.active = true;
    Ok(status)
}

#[tauri::command]
pub fn library_health_cancel() -> bool {
    HEALTH_CANCEL.store(true, Ordering::SeqCst);
    true
}

#[tauri::command]
pub async fn library_health_status(
    state: tauri::State<'_, AppState>,
    run_id: Option<i64>,
) -> Result<HealthStatus, String> {
    status_at(&state.pool, run_id).await
}

#[tauri::command]
pub async fn library_health_history(
    state: tauri::State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<HealthRun>, String> {
    history_at(&state.pool, limit.unwrap_or(20)).await
}

#[tauri::command]
pub async fn library_health_records(
    state: tauri::State<'_, AppState>,
    status: Option<String>,
    search: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<HealthRecordView>, String> {
    records_at(
        &state.pool,
        status.as_deref(),
        search.as_deref(),
        limit.unwrap_or(200),
    )
    .await
}

#[tauri::command]
pub async fn library_health_record_detail(
    state: tauri::State<'_, AppState>,
    media_id: String,
) -> Result<HealthRecordDetail, String> {
    record_detail_at(&state.pool, &media_id).await
}

#[tauri::command]
pub async fn library_health_confirm_path(
    state: tauri::State<'_, AppState>,
    request: HealthConfirmPathRequest,
) -> Result<HealthRecordDetail, String> {
    confirm_path_at(&state.pool, &request).await
}

// ---------------------------------------------------------------------------
// Synthetic tests (temporary directories only; never the real archive)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "exo-health-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn test_pool() -> (PathBuf, SqlitePool) {
        let dir = temp_root("db");
        let pool = crate::db::init(&dir).await.unwrap();
        (dir, pool)
    }

    fn write_file(path: &Path, bytes: usize) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, vec![7u8; bytes]).unwrap();
    }

    fn text(path: &Path) -> String {
        path.to_string_lossy().to_string()
    }

    async fn insert_movie(
        pool: &SqlitePool,
        id: &str,
        title: &str,
        source: &str,
        primary: Option<&str>,
        total: i64,
    ) {
        let name = Path::new(source)
            .file_name()
            .map(|value| value.to_string_lossy().to_string());
        sqlx::query(
            "INSERT INTO media_items
                (id, media_type, title, source_path, primary_file_path, primary_file_name,
                 total_size_bytes, created_at)
             VALUES (?, 'movie', ?, ?, ?, ?, ?, 1)",
        )
        .bind(id)
        .bind(title)
        .bind(source)
        .bind(primary)
        .bind(name)
        .bind(total)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_series(
        pool: &SqlitePool,
        id: &str,
        title: &str,
        season_number: i64,
        folder_path: &str,
        episode_files: &[&str],
    ) {
        sqlx::query(
            "INSERT INTO media_items (id, media_type, title, target_folder_path, created_at)
             VALUES (?, 'series', ?, ?, 1)",
        )
        .bind(id)
        .bind(title)
        .bind(folder_path)
        .execute(pool)
        .await
        .unwrap();
        let files_json = serde_json::to_string(episode_files).unwrap();
        sqlx::query(
            "INSERT INTO seasons
                (media_id, season_number, episode_count, folder_name, episode_files_json, folder_path)
             VALUES (?, ?, ?, 'Season 01', ?, ?)",
        )
        .bind(id)
        .bind(season_number)
        .bind(episode_files.len() as i64)
        .bind(&files_json)
        .bind(folder_path)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn run_verify(
        pool: &SqlitePool,
        scope: &str,
        drive_id: Option<&str>,
        folder: Option<&str>,
    ) -> HealthRun {
        let request = HealthStartRequest {
            scope: scope.to_string(),
            drive_id: drive_id.map(str::to_string),
            folder_path: folder.map(str::to_string),
            incremental: Some(true),
        };
        verify_at(pool, &request, &AtomicBool::new(false), |_| {})
            .await
            .unwrap()
    }

    async fn record_view(pool: &SqlitePool, media_id: &str) -> HealthRecordView {
        records_at(pool, None, None, 500)
            .await
            .unwrap()
            .into_iter()
            .find(|row| row.media_id == media_id)
            .unwrap_or_else(|| panic!("health record not found: {media_id}"))
    }

    async fn media_count(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM media_items")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn intelligence_nonzero_size_mismatch_requires_review() {
        let root = temp_root("wrong-size");
        disk_identity::test_register_volume_id(&root, "vol:wrong-size", true);
        let file = root.join("Movie.mkv");
        write_file(&file, 128);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m", "Movie", &text(&file), Some(&text(&file)), 256).await;
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.healthy, 0);
        let row = record_view(&pool, "m").await;
        assert_ne!(row.status, "healthy");
        assert_eq!(row.files[0].size_matches, Some(false));
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn intelligence_scoped_run_cannot_reconnect_outside_missing_file() {
        let root = temp_root("scoped-missing");
        disk_identity::test_register_volume_id(&root, "vol:scoped-missing", true);
        let file = root.join("B").join("Film.mkv");
        write_file(&file, 128);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "b", "B", &text(&file), Some(&text(&file)), 128).await;
        run_verify(&pool, "all", None, None).await;
        std::fs::remove_file(&file).unwrap();
        run_verify(&pool, "all", None, None).await;
        assert_eq!(record_view(&pool,"b").await.status,"missing");
        let relocated = root.join("Elsewhere").join("Film.mkv");
        write_file(&relocated,128);
        crate::commands::library_scanner::scan_root_at(
            &pool, &text(&root), &[], &AtomicBool::new(false), |_| {}
        ).await.unwrap();
        let a = root.join("A");
        std::fs::create_dir_all(&a).unwrap();
        let scoped = run_verify(&pool,"folder",None,Some(&text(&a))).await;
        assert_eq!(scoped.recovered,0);
        assert_eq!(record_view(&pool,"b").await.status,"missing");
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn healthy_movie_is_verified_with_volume_identity() {
        let root = temp_root("healthy");
        disk_identity::test_register_volume_id(&root, "vol:health-movie", true);
        let file = root.join("Movies").join("Verity.2026.mkv");
        write_file(&file, 128);
        let (db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m1", "Verity", &text(&file), Some(&text(&file)), 128).await;

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.status, "completed");
        assert_eq!(run.records_checked, 1);
        assert_eq!(run.healthy, 1);

        let record = record_view(&pool, "m1").await;
        assert_eq!(record.status, "healthy");
        assert_eq!(record.files_total, 1);
        assert_eq!(record.files_healthy, 1);
        assert!(record.active_in_library);
        assert_eq!(record.files.len(), 1);
        let file_row = &record.files[0];
        assert_eq!(file_row.status, "healthy");
        assert_eq!(file_row.volume_id, "vol:health-movie");
        assert!(file_row.last_verified_at > 0);
        assert!(file_row.readable, "opened file must be readable");
        assert_eq!(file_row.size_matches, Some(true));
        assert_eq!(file_row.container_signature, "unknown");
        assert_eq!(file_row.stream_decodable, "not_checked");

        // Incremental second run marks the unchanged healthy file.
        let second = run_verify(&pool, "all", None, None).await;
        assert_eq!(second.status, "completed");
        assert_eq!(second.records_unchanged, 1);
        assert_eq!(second.healthy, 1);
        assert_eq!(media_count(&pool).await, 1);

        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&db_dir);
    }

    #[tokio::test]
    async fn missing_movie_on_online_volume_is_missing() {
        let root = temp_root("missing-online");
        disk_identity::test_register_volume_id(&root, "vol:health-missing", true);
        let file = root.join("Movies").join("Gone.mkv");
        write_file(&file, 64);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-miss", "Gone", &text(&file), Some(&text(&file)), 64).await;
        let first = run_verify(&pool, "all", None, None).await;
        assert_eq!(first.healthy, 1);

        std::fs::remove_file(&file).unwrap();
        let second = run_verify(&pool, "all", None, None).await;
        assert_eq!(second.missing, 1);
        assert_eq!(second.offline, 0);
        let record = record_view(&pool, "m-miss").await;
        assert_eq!(record.status, "missing");
        assert_eq!(record.files_missing, 1);
        assert!(!record.active_in_library);
        assert_eq!(record.files[0].status, "missing");
        assert_eq!(record.files[0].volume_id, "vol:health-missing");
        assert_eq!(media_count(&pool).await, 1);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn offline_volume_is_never_missing() {
        let root = temp_root("offline");
        disk_identity::test_register_volume_id(&root, "vol:health-offline", true);
        let file = root.join("Movies").join("Offline.mkv");
        write_file(&file, 80);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-off", "Offline", &text(&file), Some(&text(&file)), 80).await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);

        // Simulate the whole volume being unplugged: the mount root is gone
        // and the volume identity probe reports the volume as offline.
        let moved = root.with_extension("unplugged");
        std::fs::rename(&root, &moved).unwrap();
        disk_identity::test_register_offline_root(&root);

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.offline, 1);
        assert_eq!(run.missing, 0);
        let record = record_view(&pool, "m-off").await;
        assert_eq!(record.status, "offline");
        assert_eq!(record.files_missing, 0);
        assert!(record.active_in_library, "offline volume must not hide the record");
        assert_eq!(record.files[0].status, "offline");
        assert_eq!(media_count(&pool).await, 1);
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.iter().any(|item| item.id == "m-off"), "offline record must remain visible in the active library");
        let filter = crate::models::MediaFilter::default();
        assert!(!crate::commands::media::search(&pool, &filter).await.unwrap().is_empty());

        std::fs::rename(&moved, &root).unwrap();
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn drive_letter_change_with_stable_volume_identity_is_path_changed() {
        let root_a = temp_root("drive-a");
        disk_identity::test_register_volume_id(&root_a, "vol:health-drive", true);
        let old_file = root_a.join("Movies").join("Moved.mkv");
        write_file(&old_file, 90);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-drive", "Moved", &text(&old_file), Some(&text(&old_file)), 90)
            .await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);

        // Same stable volume identity appears under a new mount root.
        let root_b = std::env::temp_dir().join(format!(
            "exo-health-drive-b-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::rename(&root_a, &root_b).unwrap();
        disk_identity::test_unregister_volume_id(&root_a);
        disk_identity::test_register_volume_id(&root_b, "vol:health-drive", true);

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.path_changed, 1);
        assert_eq!(run.missing, 0);
        let new_file = root_b.join("Movies").join("Moved.mkv");
        let record = record_view(&pool, "m-drive").await;
        assert_eq!(record.status, "path_changed");
        assert!(record.active_in_library);
        let file_row = &record.files[0];
        assert_eq!(file_row.status, "path_changed");
        assert_eq!(file_row.recovery_state, "reconnected");
        let resolved = file_row.resolved_path.clone().unwrap_or_default();
        assert!(resolved.eq_ignore_ascii_case(&text(&new_file)), "resolved path mismatch: {resolved}");
        assert!(Path::new(&resolved).is_file(), "verification must not move files");

        let stored: Option<String> =
            sqlx::query_scalar("SELECT primary_file_path FROM media_items WHERE id = 'm-drive'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let stored = stored.unwrap_or_default();
        assert!(stored.eq_ignore_ascii_case(&text(&new_file)), "stored path mismatch: {stored}");
        assert_eq!(media_count(&pool).await, 1);

        disk_identity::test_unregister_volume_id(&root_b);
        let _ = std::fs::remove_dir_all(&root_b);
    }

    #[tokio::test]
    async fn permission_denied_and_type_errors_are_not_missing() {
        assert_eq!(
            io_failure_status(std::io::ErrorKind::PermissionDenied),
            STATUS_PERMISSION_DENIED
        );
        assert_eq!(
            io_failure_status(std::io::ErrorKind::NotFound),
            STATUS_MISSING
        );
        assert_eq!(io_failure_status(std::io::ErrorKind::Other), STATUS_UNKNOWN);

        // A path that exists as a directory where a file is expected is not
        // reported as missing or corrupt.
        let root = temp_root("perm");
        disk_identity::test_register_volume_id(&root, "vol:health-perm", true);
        let path = root.join("Movies").join("Wrong.mkv");
        std::fs::create_dir_all(&path).unwrap();
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-type", "Wrong", &text(&path), Some(&text(&path)), 10).await;
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.missing, 0);
        assert_eq!(run.unknown, 1);
        let record = record_view(&pool, "m-type").await;
        assert_eq!(record.status, "unknown");
        assert!(record.active_in_library);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn file_moved_to_another_folder_is_path_changed_via_scanner() {
        let root = temp_root("moved");
        disk_identity::test_register_volume_id(&root, "vol:health-moved", true);
        let old_file = root.join("Inbox").join("Moved.mkv");
        write_file(&old_file, 100);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-moved", "Moved", &text(&old_file), Some(&text(&old_file)), 100)
            .await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);

        let new_file = root.join("Archive").join("Moved.mkv");
        std::fs::create_dir_all(new_file.parent().unwrap()).unwrap();
        std::fs::rename(&old_file, &new_file).unwrap();

        // Existing incremental scanner records the new location.
        let scan = crate::commands::library_scanner::scan_root_at(
            &pool,
            &text(&root),
            &[],
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(scan.status, "completed");

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.path_changed, 1);
        assert_eq!(run.missing, 0);
        let record = record_view(&pool, "m-moved").await;
        assert_eq!(record.status, "path_changed");
        assert_eq!(record.files[0].status, "path_changed");
        assert_eq!(record.files[0].recovery_state, "reconnected");
                let resolved = record.files[0].resolved_path.clone().unwrap_or_default();
        assert!(resolved.eq_ignore_ascii_case(&text(&new_file)), "resolved path mismatch: {resolved}");
        assert_eq!(media_count(&pool).await, 1);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn multiple_episodes_in_one_series_are_verified() {
        let root = temp_root("series");
        disk_identity::test_register_volume_id(&root, "vol:health-series", true);
        let season_dir = root.join("Series").join("S01");
        write_file(&season_dir.join("E01.mkv"), 60);
        write_file(&season_dir.join("E02.mkv"), 70);
        let (_db_dir, pool) = test_pool().await;
        insert_series(
            &pool,
            "s-series",
            "Series",
            1,
            &text(&season_dir),
            &["E01.mkv", "E02.mkv"],
        )
        .await;

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.files_total, 2);
        assert_eq!(run.healthy, 2);
        let record = record_view(&pool, "s-series").await;
        assert_eq!(record.status, "healthy");
        assert_eq!(record.files_total, 2);
        assert_eq!(record.files_healthy, 2);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn multiple_versions_of_one_episode_stay_independent() {
        let root = temp_root("versions");
        disk_identity::test_register_volume_id(&root, "vol:health-versions", true);
        let season_dir = root.join("Series").join("S01");
        write_file(&season_dir.join("E01.1080p.mkv"), 90);
        write_file(&season_dir.join("E01.720p.mkv"), 40);
        let (_db_dir, pool) = test_pool().await;
        insert_series(&pool, "org-ver-a", "Series", 1, &text(&season_dir), &["E01.1080p.mkv"])
            .await;
        insert_series(&pool, "org-ver-b", "Series", 1, &text(&season_dir), &["E01.720p.mkv"])
            .await;
        sqlx::query("UPDATE media_items SET series_id = 't-series', media_role = 'episode', season_number = 1, episode_number = 1 WHERE id IN ('org-ver-a','org-ver-b')")
            .execute(&pool)
            .await
            .unwrap();

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.healthy, 2);
        let a = record_view(&pool, "org-ver-a").await;
        let b = record_view(&pool, "org-ver-b").await;
        assert_eq!(a.status, "healthy");
        assert_eq!(b.status, "healthy");
        assert_ne!(a.files[0].id, b.files[0].id);

        std::fs::remove_file(season_dir.join("E01.720p.mkv")).unwrap();
        run_verify(&pool, "all", None, None).await;
        let a = record_view(&pool, "org-ver-a").await;
        let b = record_view(&pool, "org-ver-b").await;
        assert_eq!(a.status, "healthy");
        assert_eq!(b.status, "missing");
        assert_eq!(media_count(&pool).await, 2);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn one_missing_episode_does_not_mark_whole_series_missing() {
        let root = temp_root("partial");
        disk_identity::test_register_volume_id(&root, "vol:health-partial", true);
        let season_dir = root.join("Series").join("S01");
        write_file(&season_dir.join("E01.mkv"), 60);
        write_file(&season_dir.join("E02.mkv"), 70);
        let (_db_dir, pool) = test_pool().await;
        insert_series(
            &pool,
            "s-partial",
            "Series",
            1,
            &text(&season_dir),
            &["E01.mkv", "E02.mkv"],
        )
        .await;
        assert_eq!(run_verify(&pool, "all", None, None).await.files_total, 2);

        std::fs::remove_file(season_dir.join("E02.mkv")).unwrap();
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.healthy, 1);
        assert_eq!(run.missing, 1);
        let record = record_view(&pool, "s-partial").await;
        assert_ne!(record.status, "missing", "a whole series must not be marked missing");
        assert_eq!(record.status, "unknown");
        assert_eq!(record.files_healthy, 1);
        assert_eq!(record.files_missing, 1);
        assert!(record.active_in_library);
        let healthy = record.files.iter().find(|file| file.file_name == "E01.mkv").unwrap();
        let missing = record.files.iter().find(|file| file.file_name == "E02.mkv").unwrap();
        assert_eq!(healthy.status, "healthy");
        assert_eq!(missing.status, "missing");
        assert_eq!(media_count(&pool).await, 1);
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.iter().any(|item| item.id == "s-partial"), "partially missing series must stay in the active library");
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn multiple_movie_versions_are_verified_independently() {
        let root = temp_root("movie-versions");
        disk_identity::test_register_volume_id(&root, "vol:health-mver", true);
        let high = root.join("Movies").join("Movie.1080p.mkv");
        let low = root.join("Movies").join("Movie.720p.mkv");
        write_file(&high, 120);
        write_file(&low, 80);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-high", "Movie", &text(&high), Some(&text(&high)), 120).await;
        insert_movie(&pool, "m-low", "Movie", &text(&low), Some(&text(&low)), 80).await;
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.healthy, 2);

        std::fs::remove_file(&low).unwrap();
        run_verify(&pool, "all", None, None).await;
        let m_high = record_view(&pool, "m-high").await;
        let m_low = record_view(&pool, "m-low").await;
        assert_eq!(m_high.status, "healthy");
        assert_eq!(m_low.status, "missing");
        assert!(m_high.active_in_library);
        assert!(!m_low.active_in_library);
        assert_eq!(media_count(&pool).await, 2);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn unknown_historical_volume_identity_is_not_missing() {
        let root = temp_root("unknown-volume");
        disk_identity::test_register_volume_id(&root, "vol:health-unknown", true);
        let missing_path = root.join("Movies").join("Unknown.mkv");
        let (_db_dir, pool) = test_pool().await;
        insert_movie(
            &pool,
            "m-unknown",
            "Unknown",
            &text(&missing_path),
            Some(&text(&missing_path)),
            50,
        )
        .await;
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.missing, 0);
        assert_eq!(run.unknown, 1);
        let record = record_view(&pool, "m-unknown").await;
        assert_eq!(record.status, "unknown");
        assert_eq!(record.files[0].status, "unknown");
        assert!(record.files[0].message.contains("نامشخص"));
        assert!(record.active_in_library);
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.iter().any(|item| item.id == "m-unknown"), "unknown state must not hide the record");
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn interrupted_scan_recovers_without_touching_previous_states() {
        let root = temp_root("interrupted");
        disk_identity::test_register_volume_id(&root, "vol:health-int", true);
        let file = root.join("Movies").join("Keep.mkv");
        write_file(&file, 70);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-int", "Keep", &text(&file), Some(&text(&file)), 70).await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);

        let stale_id: i64 = sqlx::query_scalar(
            "INSERT INTO library_health_runs (scope, target, status, incremental, started_at)
             VALUES ('all', '', 'running', 1, 1) RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let recovered = recover_interrupted_runs(&pool).await.unwrap();
        assert_eq!(recovered, 1);
        let stale = load_run(&pool, stale_id).await.unwrap();
        assert_eq!(stale.status, "interrupted");

        let record = record_view(&pool, "m-int").await;
        assert_eq!(record.status, "healthy", "interrupted recovery must keep verified state");
        let resumed = run_verify(&pool, "all", None, None).await;
        assert_eq!(resumed.status, "completed");
        assert_eq!(record_view(&pool, "m-int").await.status, "healthy");
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn cancelled_scan_keeps_previous_states_and_rescan_after_recovery_restores() {
        let root = temp_root("rescan");
        disk_identity::test_register_volume_id(&root, "vol:health-rescan", true);
        let file = root.join("Movies").join("Back.mkv");
        write_file(&file, 55);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-back", "Back", &text(&file), Some(&text(&file)), 55).await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);

        // Failed/cancelled scan must not overwrite healthy with missing.
        std::fs::remove_file(&file).unwrap();
        let cancel = AtomicBool::new(true);
        let request = HealthStartRequest {
            scope: "all".to_string(),
            ..Default::default()
        };
        let cancelled = verify_at(&pool, &request, &cancel, |_| {}).await.unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert_eq!(record_view(&pool, "m-back").await.status, "healthy");

        // Real rescan classifies the missing file.
        let missing_run = run_verify(&pool, "all", None, None).await;
        assert_eq!(missing_run.missing, 1);
        assert_eq!(record_view(&pool, "m-back").await.status, "missing");

        // File returns: rescan restores healthy + active state.
        write_file(&file, 55);
        let restored_run = run_verify(&pool, "all", None, None).await;
        assert_eq!(restored_run.healthy, 1);
        let record = record_view(&pool, "m-back").await;
        assert_eq!(record.status, "healthy");
        assert!(record.active_in_library);
        assert_eq!(record.files[0].recovery_state, "restored");
        let detail = record_detail_at(&pool, "m-back").await.unwrap();
        assert!(detail
            .events
            .iter()
            .any(|event| event.from_status == "missing" && event.to_status == "healthy"));
        assert_eq!(media_count(&pool).await, 1);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn recovered_file_reconnects_to_original_record_without_duplicates() {
        let root = temp_root("recover");
        disk_identity::test_register_volume_id(&root, "vol:health-recover", true);
        let old_file = root.join("Inbox").join("Recover.mkv");
        write_file(&old_file, 110);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-recover", "Recover", &text(&old_file), Some(&text(&old_file)), 110)
            .await;
        sqlx::query("UPDATE media_items SET tmdb_id = 4242 WHERE id = 'm-recover'")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);
        assert_eq!(media_count(&pool).await, 1);

        let new_file = root.join("Archive").join("Recover.mkv");
        std::fs::create_dir_all(new_file.parent().unwrap()).unwrap();
        std::fs::rename(&old_file, &new_file).unwrap();
        crate::commands::library_scanner::scan_root_at(
            &pool,
            &text(&root),
            &[],
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.recovered, 1);
        assert_eq!(media_count(&pool).await, 1, "no duplicate media record after recovery");
        let record = record_view(&pool, "m-recover").await;
        assert_eq!(record.media_id, "m-recover");
        assert_eq!(record.files[0].recovery_state, "reconnected");
        let resolved = record.files[0].resolved_path.clone().unwrap_or_default();
        assert!(resolved.eq_ignore_ascii_case(&text(&new_file)), "resolved path mismatch: {resolved}");
        let row = sqlx::query("SELECT title, tmdb_id, primary_file_path FROM media_items WHERE id = 'm-recover'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(text_of(&row, "title"), "Recover");
        assert_eq!(int_of(&row, "tmdb_id"), 4242);
        let stored = opt_text_of(&row, "primary_file_path").unwrap_or_default();
        assert!(stored.eq_ignore_ascii_case(&text(&new_file)), "stored path mismatch: {stored}");

        // A later rescan follows the updated path and stays healthy.
        let later = run_verify(&pool, "all", None, None).await;
        assert_eq!(later.healthy, 1);
        assert_eq!(record_view(&pool, "m-recover").await.status, "healthy");
        assert_eq!(media_count(&pool).await, 1);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn series_files_on_two_volumes_verify_independently() {
        let root_a = temp_root("two-vol-a");
        let root_b = temp_root("two-vol-b");
        disk_identity::test_register_volume_id(&root_a, "vol:health-two-a", true);
        disk_identity::test_register_volume_id(&root_b, "vol:health-two-b", true);
        let season_a = root_a.join("Series").join("S01");
        let season_b = root_b.join("Series").join("S02");
        write_file(&season_a.join("E01.mkv"), 40);
        write_file(&season_b.join("E01.mkv"), 45);
        let (_db_dir, pool) = test_pool().await;
        sqlx::query("INSERT INTO media_items (id, media_type, title, created_at) VALUES ('s-two', 'series', 'Two Volumes', 1)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO seasons (media_id, season_number, episode_count, episode_files_json, folder_path) VALUES ('s-two', 1, 1, '[\"E01.mkv\"]', ?)")
            .bind(text(&season_a))
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO seasons (media_id, season_number, episode_count, episode_files_json, folder_path) VALUES ('s-two', 2, 1, '[\"E01.mkv\"]', ?)")
            .bind(text(&season_b))
            .execute(&pool)
            .await
            .unwrap();

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.files_total, 2);
        assert_eq!(run.healthy, 2);
        let record = record_view(&pool, "s-two").await;
        assert_eq!(record.status, "healthy");
        let volumes: HashSet<String> = record.files.iter().map(|file| file.volume_id.clone()).collect();
        assert!(volumes.contains("vol:health-two-a"));
        assert!(volumes.contains("vol:health-two-b"));

        std::fs::remove_file(season_b.join("E01.mkv")).unwrap();
        run_verify(&pool, "all", None, None).await;
        let record = record_view(&pool, "s-two").await;
        assert_ne!(record.status, "missing");
        assert_eq!(record.files_healthy, 1);
        assert_eq!(record.files_missing, 1);
        assert!(record.active_in_library);
        disk_identity::test_unregister_volume_id(&root_a);
        disk_identity::test_unregister_volume_id(&root_b);
        let _ = std::fs::remove_dir_all(&root_a);
        let _ = std::fs::remove_dir_all(&root_b);
    }

    #[tokio::test]
    async fn drive_and_folder_scopes_limit_verified_records() {
        let root_a = temp_root("scope-a");
        let root_b = temp_root("scope-b");
        disk_identity::test_register_volume_id(&root_a, "vol:health-scope-a", true);
        disk_identity::test_register_volume_id(&root_b, "vol:health-scope-b", true);
        let file_a = root_a.join("Movies").join("A.mkv");
        let file_b = root_b.join("Movies").join("B.mkv");
        write_file(&file_a, 20);
        write_file(&file_b, 30);
        let (_db_dir, pool) = test_pool().await;
        sqlx::query("INSERT INTO storage_drives (id, name, root_path, capacity_bytes, used_bytes, created_at) VALUES ('drv-a', 'Drive A', ?, 100, 10, 1)")
            .bind(text(&root_a))
            .execute(&pool)
            .await
            .unwrap();
        insert_movie(&pool, "m-a", "A", &text(&file_a), Some(&text(&file_a)), 20).await;
        insert_movie(&pool, "m-b", "B", &text(&file_b), Some(&text(&file_b)), 30).await;
        sqlx::query("UPDATE media_items SET drive_id = 'drv-a' WHERE id = 'm-a'")
            .execute(&pool)
            .await
            .unwrap();

        let drive_run = run_verify(&pool, "drive", Some("drv-a"), None).await;
        assert_eq!(drive_run.records_total, 1);
        assert_eq!(drive_run.records_checked, 1);
        let a = record_view(&pool, "m-a").await;
        assert_eq!(a.status, "healthy");
        let b_pending: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM library_health_records WHERE media_id = 'm-b'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(b_pending, 0, "out-of-scope record must stay unverified");

        let folder_run = run_verify(&pool, "folder", None, Some(&text(&root_b))).await;
        assert_eq!(folder_run.records_total, 1);
        assert_eq!(record_view(&pool, "m-b").await.status, "healthy");
        assert_eq!(record_view(&pool, "m-a").await.status, "healthy", "folder scope must not reset other records");
        disk_identity::test_unregister_volume_id(&root_a);
        disk_identity::test_unregister_volume_id(&root_b);
        let _ = std::fs::remove_dir_all(&root_a);
        let _ = std::fs::remove_dir_all(&root_b);
    }

    #[tokio::test]
    async fn zero_byte_file_is_corrupt_not_missing() {
        let root = temp_root("corrupt");
        disk_identity::test_register_volume_id(&root, "vol:health-corrupt", true);
        let file = root.join("Movies").join("Empty.mkv");
        write_file(&file, 0);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-empty", "Empty", &text(&file), Some(&text(&file)), 500).await;
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.corrupt, 1);
        assert_eq!(run.missing, 0);
        let record = record_view(&pool, "m-empty").await;
        assert_eq!(record.status, "corrupt");
        assert_eq!(record.files[0].status, "corrupt");
        assert!(record.active_in_library);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn hidden_missing_record_leaves_active_library_but_stays_in_archive() {
        let root = temp_root("active-lib");
        disk_identity::test_register_volume_id(&root, "vol:health-active", true);
        let file = root.join("Movies").join("Hidden.mkv");
        write_file(&file, 64);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-active", "Hidden", &text(&file), Some(&text(&file)), 64).await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);
        assert_eq!(
            crate::commands::media::fetch_library(&pool).await.unwrap().len(),
            1
        );

        std::fs::remove_file(&file).unwrap();
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.missing, 1);
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.is_empty(), "all-missing record must be hidden from the active library");
        let archive = crate::commands::media::fetch_library_including_inactive(&pool)
            .await
            .unwrap();
        assert_eq!(archive.len(), 1, "export archive must keep inactive records");
        assert_eq!(archive[0].id, "m-active");
        let filter = crate::models::MediaFilter {
            query: Some("Hidden".to_string()),
            ..Default::default()
        };
        assert!(
            crate::commands::media::search(&pool, &filter).await.unwrap().is_empty(),
            "search must respect health state"
        );
        let all_filter = crate::models::MediaFilter::default();
        assert!(crate::commands::media::search(&pool, &all_filter)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(media_count(&pool).await, 1, "original media row must remain intact");

        write_file(&file, 64);
        run_verify(&pool, "all", None, None).await;
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, "m-active", "restored record must keep its original ID");
        assert!(!crate::commands::media::search(&pool, &filter).await.unwrap().is_empty());
        assert_eq!(media_count(&pool).await, 1);
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn save_library_does_not_erase_health_state() {
        let root = temp_root("save-health");
        disk_identity::test_register_volume_id(&root, "vol:health-save", true);
        let file = root.join("Movies").join("KeepState.mkv");
        write_file(&file, 48);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-save", "Keep State", &text(&file), Some(&text(&file)), 48).await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 1);
        std::fs::remove_file(&file).unwrap();
        run_verify(&pool, "all", None, None).await;
        assert!(!record_view(&pool, "m-save").await.active_in_library);

        let mut item = crate::commands::media::load_item(&pool, "m-save").await.unwrap();
        item.title = "Edited Title".to_string();
        crate::commands::media::persist_library(&pool, &[item.clone()])
            .await
            .unwrap();

        let record = record_view(&pool, "m-save").await;
        assert_eq!(record.status, "missing", "save_library must not erase health state");
        assert!(!record.active_in_library);
        assert_eq!(record.files_total, 1);
        assert_eq!(record.files[0].status, "missing");
        let title: String = sqlx::query_scalar("SELECT title FROM media_items WHERE id = 'm-save'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(title, "Edited Title");
        assert_eq!(media_count(&pool).await, 1);

        write_file(&file, 48);
        run_verify(&pool, "all", None, None).await;
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.iter().any(|row| row.id == "m-save"));
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn legacy_folder_anchor_needs_manual_confirmation_and_keeps_identity() {
        let old_root = temp_root("legacy-old");
        let new_root = temp_root("legacy-new");
        disk_identity::test_register_volume_id(&old_root, "vol:health-legacy-old", true);
        disk_identity::test_register_volume_id(&new_root, "vol:health-legacy-new", true);
        let old_folder = old_root.join("Show").join("Season 01");
        let new_folder = new_root.join("Library").join("Show").join("Season 01");
        write_file(&new_folder.join("E01.mkv"), 50);
        let (_db_dir, pool) = test_pool().await;
        sqlx::query(
            "INSERT INTO media_items (id, media_type, title, target_folder_path, created_at)
             VALUES ('s-legacy', 'series', 'Legacy Show', ?, 1)",
        )
        .bind(text(&old_folder))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO seasons (media_id, season_number, episode_count, folder_name, episode_files_json, folder_path)
             VALUES ('s-legacy', 1, 1, 'Season 01', '[]', ?)",
        )
        .bind(text(&old_folder))
        .execute(&pool)
        .await
        .unwrap();
        crate::commands::library_scanner::scan_root_at(
            &pool,
            &text(&new_root),
            &[],
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();

        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.missing, 0, "legacy record without volume identity must not be missing");
        let record = record_view(&pool, "s-legacy").await;
        assert_eq!(record.status, "unknown");
        assert!(record.active_in_library);
        let file = record.files[0].clone();
        assert_eq!(file.recovery_state, "needs_review");
        assert!(
            file.candidates
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(&text(&new_folder))),
            "scanner folder candidate expected, got {:?}",
            file.candidates
        );
        assert_eq!(media_count(&pool).await, 1);

        let detail = confirm_path_at(
            &pool,
            &HealthConfirmPathRequest {
                media_id: "s-legacy".to_string(),
                file_id: file.id.clone(),
                new_path: text(&new_folder),
            },
        )
        .await
        .unwrap();
        assert_eq!(detail.record.status, "healthy");
        assert!(detail.record.active_in_library);
        assert_eq!(detail.record.files[0].recovery_state, "manual_confirmed");
        assert!(detail
            .events
            .iter()
            .any(|event| event.to_status == "healthy" && event.message.contains("تأیید دستی")));
        assert_eq!(media_count(&pool).await, 1, "manual recovery must not create duplicates");
        let stored_id: String = sqlx::query_scalar("SELECT id FROM media_items WHERE id = 's-legacy'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored_id, "s-legacy");
        let season_folder: String = sqlx::query_scalar(
            "SELECT folder_path FROM seasons WHERE media_id = 's-legacy' AND season_number = 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(season_folder.eq_ignore_ascii_case(&text(&new_folder)));
        let target: String = sqlx::query_scalar(
            "SELECT target_folder_path FROM media_items WHERE id = 's-legacy'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(target.eq_ignore_ascii_case(&text(&new_folder)));
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.iter().any(|item| item.id == "s-legacy"));

        let later = run_verify(&pool, "all", None, None).await;
        assert_eq!(later.healthy, 1);
        assert_eq!(media_count(&pool).await, 1);
        disk_identity::test_unregister_volume_id(&old_root);
        disk_identity::test_unregister_volume_id(&new_root);
        let _ = std::fs::remove_dir_all(&old_root);
        let _ = std::fs::remove_dir_all(&new_root);
    }

    #[tokio::test]
    async fn manual_confirmation_rejects_path_owned_by_another_record() {
        let root = temp_root("confirm-conflict");
        disk_identity::test_register_volume_id(&root, "vol:health-conflict", true);
        let file_a = root.join("Movies").join("A.mkv");
        let file_b = root.join("Movies").join("B.mkv");
        write_file(&file_a, 40);
        write_file(&file_b, 50);
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-a", "A", &text(&file_a), Some(&text(&file_a)), 40).await;
        insert_movie(&pool, "m-b", "B", &text(&file_b), Some(&text(&file_b)), 50).await;
        assert_eq!(run_verify(&pool, "all", None, None).await.healthy, 2);
        std::fs::remove_file(&file_a).unwrap();
        run_verify(&pool, "all", None, None).await;
        let record = record_view(&pool, "m-a").await;
        let file = record.files[0].clone();
        let error = confirm_path_at(
            &pool,
            &HealthConfirmPathRequest {
                media_id: "m-a".to_string(),
                file_id: file.id.clone(),
                new_path: text(&file_b),
            },
        )
        .await
        .unwrap_err();
        assert!(
            error.contains("رکورد دیگری") || error.contains("ثبت شده"),
            "unexpected error: {error}"
        );
        assert_eq!(media_count(&pool).await, 2);
        let after = record_view(&pool, "m-a").await;
        assert_eq!(after.status, "missing");
        assert!(!after.active_in_library);
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(!active.iter().any(|item| item.id == "m-a"));
        assert!(active.iter().any(|item| item.id == "m-b"));
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn ambiguous_legacy_match_is_not_auto_accepted() {
        let root = temp_root("legacy-ambiguous");
        disk_identity::test_register_volume_id(&root, "vol:health-ambiguous", true);
        let first = root.join("A").join("Ambiguous.mkv");
        let second = root.join("B").join("Ambiguous.mkv");
        write_file(&first, 30);
        write_file(&second, 30);
        let old_file = root.join("Movies").join("Ambiguous.mkv");
        let (_db_dir, pool) = test_pool().await;
        insert_movie(&pool, "m-ambiguous", "Ambiguous", &text(&old_file), Some(&text(&old_file)), 30)
            .await;
        crate::commands::library_scanner::scan_root_at(
            &pool,
            &text(&root),
            &[],
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        let run = run_verify(&pool, "all", None, None).await;
        assert_eq!(run.path_changed, 0, "ambiguous legacy match must not auto-reconnect");
        let record = record_view(&pool, "m-ambiguous").await;
        assert_eq!(record.status, "unknown");
        let file = record.files[0].clone();
        assert_eq!(file.recovery_state, "needs_review");
        assert_eq!(file.candidates.len(), 2);
        assert!(record.active_in_library);
        assert_eq!(media_count(&pool).await, 1);
        let active = crate::commands::media::fetch_library(&pool).await.unwrap();
        assert!(active.iter().any(|item| item.id == "m-ambiguous"));
        disk_identity::test_unregister_volume_id(&root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn container_signature_is_bounded_and_informational() {
        assert_eq!(container_signature_from_bytes(b""), "empty");
        assert_eq!(
            container_signature_from_bytes(&[0x1A, 0x45, 0xDF, 0xA3, 0, 0, 0, 0]),
            "matroska"
        );
        assert_eq!(
            container_signature_from_bytes(b"\0\0\0\x18ftypisom"),
            "mp4"
        );
        assert_eq!(
            container_signature_from_bytes(b"RIFF\0\0\0\0AVI LIST"),
            "avi"
        );
        assert_eq!(container_signature_from_bytes(&[7u8; 16]), "unknown");
    }

    #[tokio::test]
    async fn database_migration_backs_up_previous_version_and_keeps_tables() {
        assert_eq!(crate::db::SCHEMA_VERSION, 7);
        let dir = temp_root("migration");
        let pool = crate::db::init(&dir).await.unwrap();
        // Simulate a previous schema version 4 database without health tables.
        sqlx::raw_sql(
            "DROP TABLE IF EXISTS library_health_events;
             DROP TABLE IF EXISTS library_health_files;
             DROP TABLE IF EXISTS library_health_records;
             DROP TABLE IF EXISTS library_health_runs;
             PRAGMA user_version = 4;",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        let reopened = crate::db::init(&dir).await.unwrap();
        let version: i32 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&reopened)
            .await
            .unwrap();
        assert_eq!(version, crate::db::SCHEMA_VERSION);
        let backups = crate::db::backup::list_backups(&dir);
        assert!(!backups.is_empty(), "migration must create a backup first");
        assert_eq!(backups[0].from_schema_version, 4);
        assert_eq!(backups[0].to_schema_version, crate::db::SCHEMA_VERSION);
        assert!(backups[0].integrity_ok && backups[0].foreign_key_ok);
        let tables: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN
             ('library_health_runs', 'library_health_records', 'library_health_files', 'library_health_events')",
        )
        .fetch_one(&reopened)
        .await
        .unwrap();
        assert_eq!(tables, 4, "additive health tables must exist after migration");
        let file_columns = sqlx::query("PRAGMA table_info(library_health_files)")
            .fetch_all(&reopened)
            .await
            .unwrap();
        let names: Vec<String> = file_columns
            .iter()
            .map(|row| text_of(row, "name"))
            .collect();
        for required in ["readable", "size_matches", "container_signature", "stream_decodable"] {
            assert!(
                names.iter().any(|name| name == required),
                "missing additive integrity column: {required}"
            );
        }
        let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
            .fetch_one(&reopened)
            .await
            .unwrap();
        assert!(integrity.eq_ignore_ascii_case("ok"));
        reopened.close().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
