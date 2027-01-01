//! Deleting real duplicate movie versions: same work, existing files with
//! identical size and content fingerprint. The redundant file is moved to the
//! internal recoverable Trash before its library row is removed.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

use crate::state::{db_error, AppState};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateRow {
    pub id: String,
    pub title: String,
    pub year: Option<i64>,
    pub file_path: String,
    pub file_name: String,
    pub size: u64,
    pub keep: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateReport {
    pub dry_run: bool,
    pub groups: Vec<DuplicateRow>,
    pub trashed: Vec<String>,
    pub failed: Vec<String>,
}

fn fingerprint(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let len = meta.len();
    let mut hasher = Sha256::new();
    hasher.update(len.to_le_bytes());
    let mut head = vec![0u8; len.min(1024 * 1024) as usize];
    let read_head = file.read(&mut head).ok()?;
    hasher.update(&head[..read_head]);
    if len > 1024 * 1024 {
        let tail_len = (len - 1024 * 1024).min(1024 * 1024);
        file.seek(SeekFrom::Start(len - tail_len)).ok()?;
        let mut tail = vec![0u8; tail_len as usize];
        let read_tail = file.read(&mut tail).ok()?;
        hasher.update(&tail[..read_tail]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

fn normalized_title(value: &str) -> String {
    value
        .replace(['ي', 'ى'], "ی")
        .replace('ك', "ک")
        .replace(['_', '.', '-', '\u{200c}'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn series_like(media_type: &str, animation_format: Option<&str>) -> bool {
    media_type == "series" || (media_type == "animation" && animation_format == Some("series"))
}

/// Find exact duplicate movie files (same work, same size, same quick
/// content fingerprint). `keep` marks the row that will stay.
pub async fn find_duplicates(pool: &SqlitePool) -> Result<Vec<DuplicateRow>, String> {
    let rows = sqlx::query(
        "SELECT id, title, original_title, year, media_type, animation_format, tmdb_id, primary_file_path \
         FROM media_items WHERE primary_file_path IS NOT NULL AND trim(primary_file_path) <> ''",
    )
    .fetch_all(pool)
    .await
    .map_err(db_error)?;

    let mut candidates: Vec<(String, DuplicateRow, String)> = Vec::new();
    for row in rows {
        let id: String = row.try_get("id").unwrap_or_default();
        let title: String = row.try_get("title").unwrap_or_default();
        let original: Option<String> = row.try_get("original_title").ok().flatten();
        let year: Option<i64> = row.try_get("year").ok().flatten();
        let media_type: String = row.try_get("media_type").unwrap_or_default();
        let animation_format: Option<String> = row.try_get("animation_format").ok().flatten();
        if series_like(&media_type, animation_format.as_deref()) {
            continue;
        }
        let tmdb_id: Option<i64> = row.try_get("tmdb_id").ok().flatten();
        let raw_path: String = row.try_get("primary_file_path").unwrap_or_default();
        let path = PathBuf::from(raw_path.trim());
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 {
            continue;
        }
        let key = if let Some(tmdb) = tmdb_id.filter(|value| *value > 0) {
            format!("tmdb:{tmdb}")
        } else {
            format!(
                "title:{}|{}",
                normalized_title(original.as_deref().unwrap_or(&title).trim()),
                year.map(|value| value.to_string()).unwrap_or_default()
            )
        };
        let Some(signature) = fingerprint(&path) else {
            continue;
        };
        let file_name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        candidates.push((
            format!("{key}|{}|{signature}", meta.len()),
            DuplicateRow {
                id,
                title,
                year,
                file_path: raw_path,
                file_name,
                size: meta.len(),
                keep: false,
            },
            key,
        ));
    }

    let mut grouped: std::collections::HashMap<String, Vec<DuplicateRow>> =
        std::collections::HashMap::new();
    for (signature_key, row, _) in candidates {
        grouped.entry(signature_key).or_default().push(row);
    }
    let mut result: Vec<DuplicateRow> = Vec::new();
    for (_, mut rows) in grouped {
        // Also require distinct paths; two rows pointing to the same file are
        // not physical duplicates (they are the same file).
        let mut seen_paths = std::collections::HashSet::new();
        rows.retain(|row| seen_paths.insert(row.file_path.to_lowercase()));
        if rows.len() < 2 {
            continue;
        }
        rows.sort_by(|a, b| a.id.cmp(&b.id));
        rows[0].keep = true;
        result.extend(rows);
    }
    Ok(result)
}

#[tauri::command]
pub async fn cleanup_duplicate_versions(
    state: tauri::State<'_, AppState>,
    dry_run: bool,
) -> Result<DuplicateReport, String> {
    let rows = find_duplicates(&state.pool).await?;
    if dry_run {
        return Ok(DuplicateReport {
            dry_run: true,
            groups: rows,
            trashed: Vec::new(),
            failed: Vec::new(),
        });
    }
    let mut trashed = Vec::new();
    let mut failed = Vec::new();
    for row in rows.iter().filter(|row| !row.keep) {
        let path = PathBuf::from(&row.file_path);
        let request = crate::commands::trash::TransferTrashRequest {
            source_path: row.file_path.clone(),
            size_bytes: row.size,
            reason: "duplicate_version".to_string(),
            media_id: row.id.clone(),
            operation: "remove_duplicate".to_string(),
            title: row.title.clone(),
            ..Default::default()
        };
        match crate::commands::trash::trash_transfer_source(&state.pool, &state.app_dir, &request)
            .await
        {
            Ok(_) => {
                let _ = sqlx::query("DELETE FROM media_items WHERE id = ?")
                    .bind(&row.id)
                    .execute(&state.pool)
                    .await;
                trashed.push(path.to_string_lossy().to_string());
            }
            Err(error) => failed.push(format!("{}: {error}", row.file_name)),
        }
    }
    Ok(DuplicateReport {
        dry_run: false,
        groups: rows,
        trashed,
        failed,
    })
}
