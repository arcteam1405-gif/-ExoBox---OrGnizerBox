//! کپی واقعی فایل‌های یک اثر به پوشهٔ انتخابی کاربر (فیلم یا قسمت‌های سریال).

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyReport {
    pub folder: Option<String>,
    pub copied: Vec<String>,
    pub skipped: Vec<String>,
}

fn is_video(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| {
                matches!(
                    ext.to_lowercase().as_str(),
                    "mp4" | "mkv" | "avi" | "mov" | "webm" | "m4v" | "ts" | "wmv" | "flv"
                )
            })
            .unwrap_or(false)
}

fn collect_videos(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut items: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    items.sort();
    for path in items {
        if path.is_dir() {
            collect_videos(&path, out);
        } else if is_video(&path) {
            out.push(path);
        }
    }
}

fn source_files(item: &crate::models::MediaItem) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    if let Some(meta) = item.media_files.as_ref() {
        if let Some(primary) = meta.primary_file_path.as_deref() {
            let path = PathBuf::from(primary.trim());
            if is_video(&path) {
                files.push(path);
            }
        }
    }
    let series = item.media_type == crate::models::MediaType::Series
        || item.animation_format == Some(crate::models::AnimationFormat::Series);
    if files.is_empty() {
        for folder in [item.target_folder_path.as_deref(), item.source_path.as_deref()] {
            if let Some(folder) = folder.map(str::trim).filter(|value| !value.is_empty()) {
                let path = PathBuf::from(folder);
                if path.is_dir() {
                    let mut found = Vec::new();
                    if series {
                        collect_videos(&path, &mut found);
                    } else {
                        // Movie: only direct video files in the folder.
                        if let Ok(entries) = std::fs::read_dir(&path) {
                            found = entries
                                .flatten()
                                .map(|entry| entry.path())
                                .filter(|candidate| is_video(candidate))
                                .collect();
                        }
                    }
                    files.extend(found);
                } else if is_video(&path) {
                    files.push(path);
                }
            }
            if !files.is_empty() {
                break;
            }
        }
    }
    files
}

fn unique_destination(folder: &Path, file_name: &str) -> PathBuf {
    let candidate = folder.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string());
    let ext = path
        .extension()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    for index in 2..=9999 {
        let name = if ext.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{ext}")
        };
        let next = folder.join(name);
        if !next.exists() {
            return next;
        }
    }
    folder.join(format!("{stem} (copy).{ext}"))
}

/// انتخاب پوشهٔ مقصد؛ اگر کاربر لغو کند None برمی‌گردد.
#[tauri::command]
pub async fn copy_media_to_folder(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    media_id: String,
    source_paths: Option<Vec<String>>,
) -> Result<CopyReport, String> {
    let _ = &app;
    let item = crate::commands::media::load_item(&state.pool, &media_id).await?;
    let picked = app
        .dialog()
        .file()
        .set_title("انتخاب پوشهٔ مقصد برای کپی")
        .blocking_pick_folder();
    let Some(picked) = picked else {
        return Ok(CopyReport {
            folder: None,
            copied: Vec::new(),
            skipped: Vec::new(),
        });
    };
    let destination = picked
        .into_path()
        .map_err(|error| format!("پوشهٔ انتخابی نامعتبر است: {error}"))?;
    if !destination.is_dir() {
        return Err("پوشهٔ مقصد در دسترس نیست.".to_string());
    }
    let selected: Vec<PathBuf> = source_paths
        .unwrap_or_default()
        .into_iter()
        .map(|value| PathBuf::from(value.trim()))
        .filter(|path| is_video(path))
        .collect();
    let sources = if selected.is_empty() {
        source_files(&item)
    } else {
        selected
    };
    if sources.is_empty() {
        return Err("فایل ویدیویی قابل کپی برای این اثر پیدا نشد.".to_string());
    }
    let destination_for_task = destination.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let mut copied = Vec::new();
        let mut skipped = Vec::new();
        for source in sources {
            let name = source
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".to_string());
            let target = unique_destination(&destination_for_task, &name);
            match std::fs::copy(&source, &target) {
                Ok(_) => copied.push(target.to_string_lossy().to_string()),
                Err(_) => skipped.push(source.to_string_lossy().to_string()),
            }
        }
        CopyReport {
            folder: Some(destination_for_task.to_string_lossy().to_string()),
            copied,
            skipped,
        }
    })
    .await
    .map_err(|error| format!("کپی فایل ناموفق بود: {error}"))?;
    Ok(report)
}
