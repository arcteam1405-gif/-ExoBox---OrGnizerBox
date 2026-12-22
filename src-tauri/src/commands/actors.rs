//! مدیریت پروفایل بازیگران، ترتیب دلخواه و فیلتر فیلموگرافی.

use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::commands::drives::now_millis;
use crate::commands::media::{attach_relations, fetch_library, row_to_media};
use crate::models::*;
use crate::state::{db_error, AppState};

fn row_to_actor(row: &SqliteRow) -> ActorProfile {
    ActorProfile {
        id: row.try_get::<String, _>("id").unwrap_or_default(),
        name: row.try_get::<String, _>("name").unwrap_or_default(),
        original_name: row
            .try_get::<Option<String>, _>("original_name")
            .ok()
            .flatten(),
        photo_url: row
            .try_get::<String, _>("photo_path_or_url")
            .unwrap_or_default(),
        bio: row.try_get::<String, _>("bio").unwrap_or_default(),
        nationality: row
            .try_get::<Option<String>, _>("nationality")
            .ok()
            .flatten(),
        tmdb_person_id: row
            .try_get::<Option<i64>, _>("tmdb_person_id")
            .ok()
            .flatten(),
        custom_order: row.try_get::<i64, _>("custom_order").unwrap_or(0),
        created_at: row.try_get::<i64, _>("created_at").unwrap_or(0),
    }
}

pub async fn list_actors_inner(pool: &SqlitePool) -> Result<Vec<ActorProfile>, String> {
    let rows = sqlx::query("SELECT * FROM actors ORDER BY custom_order ASC, created_at ASC")
        .fetch_all(pool)
        .await
        .map_err(db_error)?;
    Ok(rows.iter().map(row_to_actor).collect())
}

pub async fn filter_works_by_actor_inner(
    pool: &SqlitePool,
    actor_id: &str,
) -> Result<Vec<MediaItem>, String> {
    let rows = sqlx::query(
        "SELECT m.* FROM media_items m
         JOIN media_cast mc ON mc.media_id = m.id
         WHERE mc.actor_id = ?
         ORDER BY m.custom_order ASC, m.created_at ASC",
    )
    .bind(actor_id)
    .fetch_all(pool)
    .await
    .map_err(db_error)?;

    let mut items: Vec<MediaItem> = rows.iter().map(row_to_media).collect();
    attach_relations(pool, &mut items).await?;
    Ok(items)
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_actors(state: tauri::State<'_, AppState>) -> Result<Vec<ActorProfile>, String> {
    list_actors_inner(&state.pool).await
}

#[tauri::command]
pub async fn upsert_actor(
    state: tauri::State<'_, AppState>,
    actor: ActorProfile,
) -> Result<ActorProfile, String> {
    let name = actor.name.trim().to_string();
    if name.is_empty() {
        return Err("نام بازیگر نمی‌تواند خالی باشد.".to_string());
    }

    let id = if actor.id.trim().is_empty() {
        format!("actor-{}", Uuid::new_v4())
    } else {
        actor.id.clone()
    };
    let created_at = if actor.created_at > 0 {
        actor.created_at
    } else {
        now_millis()
    };
    let custom_order = if actor.custom_order > 0 {
        actor.custom_order
    } else {
        sqlx::query_scalar::<_, i64>("SELECT COALESCE(MAX(custom_order), 0) + 1 FROM actors")
            .fetch_one(&state.pool)
            .await
            .map_err(db_error)?
    };

    sqlx::query(
        "INSERT INTO actors
            (id, name, original_name, photo_path_or_url, bio, nationality,
             tmdb_person_id, custom_order, created_at)
         VALUES (?,?,?,?,?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            original_name = excluded.original_name,
            photo_path_or_url = excluded.photo_path_or_url,
            bio = excluded.bio,
            nationality = excluded.nationality,
            tmdb_person_id = excluded.tmdb_person_id,
            custom_order = excluded.custom_order",
    )
    .bind(&id)
    .bind(&name)
    .bind(actor.original_name.as_deref())
    .bind(&actor.photo_url)
    .bind(&actor.bio)
    .bind(actor.nationality.as_deref())
    .bind(actor.tmdb_person_id)
    .bind(custom_order)
    .bind(created_at)
    .execute(&state.pool)
    .await
    .map_err(|error| format!("ذخیره بازیگر ناموفق بود: {error}"))?;

    let row = sqlx::query("SELECT * FROM actors WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(row_to_actor(&row))
}

#[tauri::command]
pub async fn delete_actor(
    state: tauri::State<'_, AppState>,
    actor_id: String,
) -> Result<(), String> {
    sqlx::query("DELETE FROM actors WHERE id = ?")
        .bind(&actor_id)
        .execute(&state.pool)
        .await
        .map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn reorder_actors(
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), String> {
    let mut tx = state.pool.begin().await.map_err(db_error)?;
    for (index, id) in ids.iter().enumerate() {
        sqlx::query("UPDATE actors SET custom_order = ? WHERE id = ?")
            .bind((index + 1) as i64)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(())
}

#[tauri::command]
pub async fn filter_works_by_actor(
    state: tauri::State<'_, AppState>,
    actor_id: String,
) -> Result<Vec<MediaItem>, String> {
    filter_works_by_actor_inner(&state.pool, &actor_id).await
}

/// ساخت پروفایل بازیگر برای تمام نام‌های موجود در آرشیو که هنوز پروفایل ندارند.
#[tauri::command]
pub async fn sync_actors_from_library(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ActorProfile>, String> {
    let library = fetch_library(&state.pool).await?;
    let existing = list_actors_inner(&state.pool).await?;
    let mut known: std::collections::HashSet<String> = existing
        .iter()
        .map(|actor| actor.name.trim().to_lowercase())
        .collect();
    let mut next_order = existing
        .iter()
        .map(|actor| actor.custom_order)
        .max()
        .unwrap_or(0);

    for item in library.iter() {
        for member in item.cast.iter() {
            let name = member.name.trim();
            if name.is_empty() {
                continue;
            }
            let key = name.to_lowercase();
            if known.contains(&key) {
                continue;
            }
            next_order += 1;
            sqlx::query(
                "INSERT INTO actors
                    (id, name, original_name, photo_path_or_url, bio, nationality,
                     tmdb_person_id, custom_order, created_at)
                 VALUES (?,?,?,?,?,?,?,?,?)",
            )
            .bind(format!("actor-{}", Uuid::new_v4()))
            .bind(name)
            .bind(Option::<String>::None)
            .bind("")
            .bind("")
            .bind(Option::<String>::None)
            .bind(Option::<i64>::None)
            .bind(next_order)
            .bind(now_millis())
            .execute(&state.pool)
            .await
            .map_err(db_error)?;
            known.insert(key);
        }
    }

    list_actors_inner(&state.pool).await
}
