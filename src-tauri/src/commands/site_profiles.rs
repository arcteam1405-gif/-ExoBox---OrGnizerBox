//! الگوهای سایت (CSS Selectorهای آموزش‌داده‌شده) برای استخراج داده از HTML ذخیره‌شده.

use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use crate::commands::drives::now_millis;
use crate::models::*;
use crate::state::{db_error, AppState};

fn row_to_profile(row: &SqliteRow) -> SiteProfile {
    let selectors: SiteProfileSelectors = row
        .try_get::<Option<String>, _>("selectors_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    let type_keywords: SiteTypeKeywords = row
        .try_get::<Option<String>, _>("type_keywords_json")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    SiteProfile {
        id: row.try_get::<String, _>("id").unwrap_or_default(),
        name: row.try_get::<String, _>("name").unwrap_or_default(),
        url_signature: row.try_get::<String, _>("url_signature").unwrap_or_default(),
        selectors,
        poster_file_pattern: row
            .try_get::<String, _>("poster_file_pattern")
            .unwrap_or_default(),
        type_keywords,
        updated_at: row.try_get::<i64, _>("updated_at").unwrap_or(0),
    }
}

pub async fn list_site_profiles_inner(
    pool: &sqlx::SqlitePool,
) -> Result<Vec<SiteProfile>, String> {
    let rows = sqlx::query("SELECT * FROM site_profiles ORDER BY updated_at DESC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(row_to_profile).collect())
}

#[tauri::command]
pub async fn list_site_profiles(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<SiteProfile>, String> {
    list_site_profiles_inner(&state.pool).await
}

#[tauri::command]
pub async fn save_site_profiles(
    state: tauri::State<'_, AppState>,
    profiles: Vec<SiteProfile>,
) -> Result<usize, String> {
    let mut tx = state.pool.begin().await.map_err(db_error)?;
    sqlx::query("DELETE FROM site_profiles")
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;

    for profile in profiles.iter() {
        if profile.id.trim().is_empty() {
            continue;
        }
        let selectors = serde_json::to_string(&profile.selectors).unwrap_or_else(|_| "{}".to_string());
        let keywords = serde_json::to_string(&profile.type_keywords).unwrap_or_else(|_| "{}".to_string());
        let updated_at = if profile.updated_at > 0 {
            profile.updated_at
        } else {
            now_millis()
        };

        sqlx::query(
            "INSERT OR REPLACE INTO site_profiles
                (id, name, url_signature, selectors_json, poster_file_pattern,
                 type_keywords_json, updated_at)
             VALUES (?,?,?,?,?,?,?)",
        )
        .bind(&profile.id)
        .bind(&profile.name)
        .bind(&profile.url_signature)
        .bind(selectors)
        .bind(&profile.poster_file_pattern)
        .bind(keywords)
        .bind(updated_at)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    }

    tx.commit().await.map_err(db_error)?;
    Ok(profiles.len())
}

#[tauri::command]
pub async fn delete_site_profile(
    state: tauri::State<'_, AppState>,
    profile_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM site_profiles WHERE id = ?")
        .bind(&profile_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}
