//! Revalidated field-level repair for selected library rows.
use super::*;
use crate::{
    commands::{media, organizer, probe_cache, tmdb},
    models::MediaItem,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::Duration;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    id: String,
    title: String,
    source: String,
    proof: String,
    changes: Vec<Delta>,
    review: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
struct Delta {
    field: String,
    before: Value,
    after: Value,
    source: String,
}
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    rows: Vec<Proposal>,
    requests: usize,
    cache_hits: usize,
    backup: Option<String>,
}

fn fingerprint(value: impl Serialize) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&value).expect("serializable fields"))
    )
}

fn image_bytes(b: &[u8]) -> bool {
    (b.len() > 32
        && b.starts_with(b"\x89PNG\r\n\x1a\n")
        && &b[12..16] == b"IHDR"
        && b.ends_with(b"IEND\xaeB\x60\x82"))
        || (b.len() > 32 && b.starts_with(&[255, 216, 255]) && b.ends_with(&[255, 217]))
        || (b.len() > 24
            && b.starts_with(b"RIFF")
            && &b[8..15] == b"WEBPVP8"
            && (u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize + 8) == b.len())
}
pub(crate) fn valid_image(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= 16 * 1024 * 1024)
        && std::fs::read(path).is_ok_and(|b| image_bytes(&b))
}
fn missing(v: &Value) -> bool {
    v.is_null()
        || v.as_str().is_some_and(|s| s.trim().is_empty())
        || v.as_array().is_some_and(Vec::is_empty)
        || v.as_f64().is_some_and(|n| n <= 0.0)
}
fn add(p: &mut Proposal, current: &Value, field: &str, after: Value, source: &str) {
    if missing(&after) || p.changes.iter().any(|d| d.field == field) {
        return;
    }
    let before = &current[field];
    if !missing(before) {
        return;
    }
    p.changes.push(Delta {
        field: field.into(),
        before: before.clone(),
        after,
        source: source.into(),
    });
}
fn snapshot(item: &MediaItem) -> Value {
    let mut v = json!(item);
    v["posterPath"] = v["mediaFiles"]["posterPath"].clone();
    v["trailerPath"] = v["mediaFiles"]["trailerPath"].clone();
    v
}
fn effective_list(p: &Proposal, field: &str, current: &[String]) -> Vec<String> {
    p.changes
        .iter()
        .rev()
        .find(|d| d.field == field)
        .and_then(|d| serde_json::from_value::<Vec<String>>(d.after.clone()).ok())
        .unwrap_or_else(|| current.to_vec())
}
fn repair_classification(p: &mut Proposal, item: &MediaItem) {
    let genres = effective_list(p, "genres", &item.genres);
    if item.classification_override.is_none() {
        let classification = media::resolve_classification(&media::ClassificationInput {
            media_type: item.media_type.as_str(),
            animation_format: item.animation_format.map(|value| value.as_str()),
            is_anime: item.is_anime,
            genres: &genres,
            override_kind: None,
            ..Default::default()
        });
        let current_type = item.media_type.as_str();
        let desired_type = classification.media_type.as_str();
        if current_type != desired_type {
            p.changes.push(Delta {
                field: "mediaType".into(),
                before: json!(current_type),
                after: json!(desired_type),
                source: "classification".into(),
            });
        }
        let current_format = item.animation_format.map(|value| value.as_str());
        let desired_format = classification.animation_format.map(|value| value.as_str());
        if current_format != desired_format {
            p.changes.push(Delta {
                field: "animationFormat".into(),
                before: json!(current_format),
                after: json!(desired_format),
                source: "classification".into(),
            });
        }
        if item.is_anime != classification.is_anime {
            p.changes.push(Delta {
                field: "isAnime".into(),
                before: json!(item.is_anime),
                after: json!(classification.is_anime),
                source: "classification".into(),
            });
        }
    }
    let countries = effective_list(p, "countries", &item.countries);
    let normalized = media::country_list_or_inferred(
        &countries,
        &item.title,
        item.original_title.as_deref(),
        &item.overview,
    );
    if normalized != countries {
        p.changes.push(Delta {
            field: "countries".into(),
            before: json!(countries),
            after: json!(normalized),
            source: "normalization".into(),
        });
    }
}
fn has(p: &Proposal, v: &Value, k: &str) -> bool {
    !missing(&v[k]) || p.changes.iter().any(|d| d.field == k)
}
fn local_file_ok(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| std::fs::metadata(raw).ok())
        .is_some_and(|meta| meta.is_file() && meta.len() > 0)
}
fn local_available(p: &Proposal, v: &Value, key: &str) -> bool {
    p.changes.iter().any(|d| d.field == key) || local_file_ok(v.get(key))
}
fn needs_provider(p: &Proposal, v: &Value) -> bool {
    [
        "overview",
        "director",
        "genres",
        "countries",
        "cast",
        "runtime",
        "year",
        "originalTitle",
        "backdropUrl",
    ]
    .iter()
    .any(|k| !has(p, v, k))
        || (!local_available(p, v, "posterPath") && !has(p, v, "posterUrl"))
        || (!local_available(p, v, "trailerPath") && !has(p, v, "trailerUrl"))
}
async fn selected(
    conn: &mut sqlx::SqliteConnection,
    ids: &[String],
) -> Result<Vec<MediaItem>, String> {
    let rows = sqlx::query(
        "SELECT * FROM media_items WHERE id IN (SELECT value FROM json_each(?)) ORDER BY id",
    )
    .bind(json!(ids).to_string())
    .fetch_all(&mut *conn)
    .await
    .map_err(db_error)?;
    let mut items: Vec<_> = rows.iter().map(media::row_to_media).collect();
    media::attach_relations_on(conn, &mut items).await?;
    if items.len() != ids.len() {
        return Err("کتابخانه تغییر کرده است. دوباره بررسی کنید.".into());
    }
    Ok(items)
}

fn row(item: &MediaItem) -> LibraryRow {
    LibraryRow {
        id: item.id.clone(),
        media_type: item.media_type.as_str().into(),
        animation_format: item.animation_format.map(|a| a.as_str().into()),
        is_anime: item.is_anime,
        has_is_anime_column: true,
        classification_override: item.classification_override,
        title: item.title.clone(),
        original_title: item.original_title.clone(),
        year: item.year,
        tmdb_id: item.tmdb_id.filter(|n| *n > 0),
        imdb_id: String::new(),
        poster_path: String::new(),
        backdrop_url: String::new(),
        trailer_path: String::new(),
        series_id: item.series_id.clone().unwrap_or_default(),
        genres: item.genres.clone(),
        countries: item.countries.clone(),
        overview: item.overview.clone(),
    }
}
fn names_match(item: &MediaItem, names: &[&str]) -> bool {
    [
        item.title.as_str(),
        item.original_title.as_deref().unwrap_or(""),
    ]
    .iter()
    .any(|a| {
        let k = media::normalize_title(a);
        !k.is_empty() && names.iter().any(|b| media::normalize_title(b) == k)
    })
}
pub(crate) async fn trailer_ok(path: &Path, root: &Path) -> bool {
    let Ok(parent) = root.join("media/trailers").canonicalize() else {
        return false;
    };
    if !path.canonicalize().is_ok_and(|p| p.starts_with(&parent))
        || !root.canonicalize().is_ok_and(|r| parent.starts_with(r))
    {
        return false;
    }
    verify_clip(path).await
}

pub(crate) async fn verify_clip(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if crate::commands::video_role::has_sample_marker(&name)
        || !crate::fsutil::is_video_file(&name)
        || organizer::normalize::parse_release_name(&name)
            .episode
            .is_some()
    {
        return false;
    }
    let Ok(meta) = path.metadata() else {
        return false;
    };
    let info = probe_cache::probe_file_full(path, meta.len()).await;
    !info.failed
        && info.has_video_stream
        && info.duration_secs.is_some_and(|s| s > 0.0 && s <= 300.0)
}
fn catalog_fields(p: &mut Proposal, v: &Value, t: &organizer::IdentifiedTitle) {
    let source = "catalog";
    for (field, val) in [
        ("title", json!(t.title_fa)),
        ("originalTitle", json!(t.title_en)),
        ("year", json!(t.year)),
        (
            "overview",
            json!(if t.synopsis_full.is_empty() {
                &t.synopsis_short
            } else {
                &t.synopsis_full
            }),
        ),
        ("director", json!(t.directors.join("، "))),
        ("countries", json!(t.countries)),
        ("genres", json!(t.genres)),
        ("rating", json!(t.imdb_rating)),
        (
            "cast",
            json!(t
                .cast
                .iter()
                .map(|name| json!({"name":name}))
                .collect::<Vec<_>>()),
        ),
        (
            "tmdbId",
            json!(t.tmdb_id.as_ref().and_then(|id| id.parse::<i64>().ok())),
        ),
    ] {
        add(p, v, field, val, source)
    }
    for (field, path) in [
        ("posterPath", &t.poster_path),
        ("backdropUrl", &t.banner_path),
        ("trailerPath", &t.trailer_path),
    ] {
        let Some(path) = path else { continue };
        if field == "trailerPath"
            && ["sourcePath", "primaryFilePath"].iter().any(|k| {
                let s = if *k == "sourcePath" {
                    &v[*k]
                } else {
                    &v["mediaFiles"][*k]
                };
                s.as_str().is_some_and(|s| {
                    s.eq_ignore_ascii_case(path)
                        || Path::new(s)
                            .canonicalize()
                            .is_ok_and(|a| Some(a) == Path::new(path).canonicalize().ok())
                })
            })
        {
            continue;
        }
        let before = &v[field];
        if let Some(raw) = before.as_str().filter(|s| !s.is_empty()) {
            let old = Path::new(raw);
            // Never replace a remote reference, a disconnected volume or an unreadable file.
            if !old.is_absolute() || old.ancestors().last().is_none_or(|root| !root.exists()) {
                continue;
            }
            let broken = match old.metadata() {
                Ok(m) => {
                    m.is_file()
                        && (m.len() == 0
                            || (field != "trailerPath"
                                && std::fs::File::open(old).is_ok()
                                && !valid_image(old)))
                }
                Err(e) => e.kind() == std::io::ErrorKind::NotFound,
            };
            if broken {
                p.changes.push(Delta {
                    field: field.into(),
                    before: before.clone(),
                    after: json!(path),
                    source: source.into(),
                });
            }
        } else {
            add(p, v, field, json!(path), source)
        }
    }
}

fn provider_fields(p: &mut Proposal, v: &Value, details: &Value, source: &str) {
    for k in [
        "originalTitle",
        "overview",
        "year",
        "director",
        "genres",
        "countries",
        "cast",
        "runtime",
        "trailerUrl",
        "seasonsCount",
        "episodesCount",
    ] {
        if k == "trailerUrl" && local_available(p, v, "trailerPath") {
            continue;
        }
        add(p, v, k, details[k].clone(), source);
    }
}
async fn publish(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = file.parent().ok_or("مسیر ذخیره نامعتبر است")?;
    tokio::fs::create_dir_all(parent)
        .await
        .map_err(|_| "ساخت حافظهٔ محلی ناموفق بود")?;
    let tmp = parent.join(format!("{}.part", uuid::Uuid::new_v4()));
    let result = async {
        tokio::fs::write(&tmp, bytes).await?;
        tokio::fs::rename(&tmp, file).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(tmp).await;
    }
    result.map_err(|_| "ذخیرهٔ محلی ناموفق بود".into())
}
async fn artwork(
    state: &AppState,
    url: &str,
    root: &Path,
    fetch: bool,
    report: &mut Report,
) -> Result<Option<String>, String> {
    if !url.starts_with("https://image.tmdb.org/t/p/") {
        return Ok(None);
    }
    let ext = match url.rsplit('.').next() {
        Some("jpg") => "jpg",
        Some("png") => "png",
        Some("webp") => "webp",
        _ => return Ok(None),
    };
    let file = root.join(format!("{}.{}", fingerprint(url), ext));
    if valid_image(&file) {
        report.cache_hits += 1;
    } else if fetch {
        report.requests += 1;
        let mut response = crate::commands::proxy::network_client(state)
            .get(url)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| "شبکه در دسترس نیست")?
            .error_for_status()
            .map_err(|_| "خطای دریافت تصویر")?;
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "دریافت تصویر قطع شد")?
        {
            if data.len() + chunk.len() > 16 * 1024 * 1024 {
                return Err("تصویر بزرگ‌تر از حد مجاز است".into());
            }
            data.extend_from_slice(&chunk);
        }
        if !image_bytes(&data) {
            return Err("تصویر معتبر نیست".into());
        }
        publish(&file, &data).await?;
    } else {
        return Ok(None);
    }
    Ok(Some(file.to_string_lossy().to_string()))
}
async fn provider(
    state: &AppState,
    key: &str,
    id: i64,
    root: &Path,
    fetch: bool,
    report: &mut Report,
) -> Result<Option<Value>, String> {
    let file = root.join(format!("{key}-{id}.json"));
    if let Some(v) = std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| v["tmdbId"] == id && v["mediaType"] == key)
    {
        report.cache_hits += 1;
        return Ok(Some(v));
    }
    if !fetch || tmdb::tmdb_key(state).is_none() {
        return Ok(None);
    }
    report.requests += 2;
    let negative = file.with_extension("missing");
    if negative
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|t| t < Duration::from_secs(600))
    {
        report.requests -= 2;
        return Ok(None);
    }
    let value = match tmdb::details_value(state, key, id).await {
        Ok(v) if v["partial"] != true => v,
        Ok(_) => return Err("TMDB_PARTIAL_FAILURE".into()),
        Err(e) if e == "TMDB_HTTP_404" => {
            publish(&negative, b"404").await?;
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    publish(
        &file,
        &serde_json::to_vec(&value).map_err(|e| e.to_string())?,
    )
    .await?;
    Ok(Some(value))
}

async fn apply(pool: &SqlitePool, items: &[MediaItem], plans: &[Proposal]) -> Result<(), String> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await.map_err(db_error)?;
    let ids: Vec<_> = items.iter().map(|m| m.id.clone()).collect();
    if fingerprint(selected(&mut tx, &ids).await?) != fingerprint(items) {
        return Err("اطلاعات هنگام بررسی تغییر کرد. دوباره بررسی کنید.".into());
    }
    for p in plans {
        for d in &p.changes {
            let column = match d.field.as_str() {
                "cast" => {
                    let cast: Vec<crate::models::CastMember> =
                        serde_json::from_value(d.after.clone()).map_err(|_| "بازیگران نامعتبر")?;
                    media::sync_cast(
                        &mut tx,
                        &p.id,
                        &cast,
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as i64,
                    )
                    .await?;
                    continue;
                }
                "posterPath" => "poster_path",
                "trailerPath" => "trailer_path",
                "backdropUrl" => "backdrop_url",
                "originalTitle" => "original_title",
                "tmdbId" => "tmdb_id",
                "trailerUrl" => "trailer_url",
                "seasonsCount" => "seasons_count",
                "episodesCount" => "episodes_count",
                "genres" => "genres_json",
                "countries" => "countries_json",
                "mediaType" => "media_type",
                "animationFormat" => "animation_format",
                "isAnime" => "is_anime",
                "title" | "runtime" | "director" | "rating" | "overview" | "year" => {
                    d.field.as_str()
                }
                _ => return Err("فیلد غیرمجاز".into()),
            };
            if d.field == "animationFormat" {
                let value = d.after.as_str().map(str::to_owned);
                sqlx::query(&format!("UPDATE media_items SET {column}=? WHERE id=?"))
                    .bind(value)
                    .bind(&p.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_error)?;
                continue;
            }
            if d.field == "isAnime" {
                let value = i64::from(d.after.as_bool().unwrap_or(false));
                sqlx::query(&format!("UPDATE media_items SET {column}=? WHERE id=?"))
                    .bind(value)
                    .bind(&p.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_error)?;
                continue;
            }
            let value = d
                .after
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| d.after.to_string());
            sqlx::query(&format!("UPDATE media_items SET {column}=? WHERE id=?"))
                .bind(value)
                .bind(&p.id)
                .execute(&mut *tx)
                .await
                .map_err(db_error)?;
        }
    }
    tx.commit().await.map_err(db_error)
}

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// A preview never writes. Optional provider preparation only fills the private
/// cache. Applying a selection regenerates the plan with networking disabled.
#[tauri::command]
pub async fn complete_metadata(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    ids: Vec<String>,
    prepare: bool,
    proofs: Option<HashMap<String, String>>,
) -> Result<Report, String> {
    execute(Some(&app), &state, ids, prepare, proofs).await
}

async fn execute(
    app: Option<&tauri::AppHandle>,
    state: &AppState,
    ids: Vec<String>,
    prepare: bool,
    proofs: Option<HashMap<String, String>>,
) -> Result<Report, String> {
    let _guard = SERIAL.lock().await;
    if ids.is_empty() || ids.len() > 10000 || (prepare && proofs.is_some()) {
        return Err("انتخاب نامعتبر است".into());
    }
    let mut report = Report::default();
    let mut remaining_uses = HashMap::<usize, usize>::new();
    let items = selected(&mut *state.pool.acquire().await.map_err(db_error)?, &ids).await?;
    let rows: Vec<_> = items.iter().map(row).collect();
    let settings = crate::commands::settings::load_settings(&state.app_dir);
    let root = organizer::resolve_catalog_dir(&state.app_dir, &settings)?;
    let pool = crate::commands::catalog::open_catalog_ro(&root.join(CATALOG_DB)).await?;
    let cols = organizer::load_title_columns(&pool).await?;
    let titles = load_catalog(&root, false).await?;
    let matches = resolve_rows(&titles, &rows);
    let by_id: HashMap<_, _> = titles
        .iter()
        .enumerate()
        .map(|(i, t)| (t.id.as_str(), i))
        .collect();
    let known: HashSet<_> = titles
        .iter()
        .filter_map(|t| Some((t.is_series, t.tmdb_id?)))
        .collect();
    let mut local = HashMap::<usize, organizer::IdentifiedTitle>::new();
    let mut remote = HashMap::new();
    let cache = state.app_dir.join("metadata-cache-v1");
    for (item, row) in items.iter().zip(&rows) {
        if let Some(i) = item
            .series_id
            .as_deref()
            .and_then(|id| by_id.get(id))
            .copied()
            .or_else(|| matches.get(&row.id).map(|p| p.0))
        {
            *remaining_uses.entry(i).or_default() += 1;
        }
    }
    let mut network_available = prepare;
    let mut artwork_hits = HashMap::<String, String>::new();
    for (item, row) in items.iter().zip(&rows) {
        let v = snapshot(item);
        let mut p = Proposal {
            id: item.id.clone(),
            title: item.title.clone(),
            changes: vec![],
            proof: String::new(),
            source: String::new(),
            review: None,
        };
        let series = series_like(&row.media_type, row.animation_format.as_deref());
        let mapped = item
            .series_id
            .as_deref()
            .and_then(|s| by_id.get(s))
            .copied();
        let matched = matches.get(&row.id).copied();
        let mut provider_id = row.tmdb_id;
        if let Some((i, reason)) = mapped.map(|i| (i, "catalog_id")).or(matched) {
            let t = &titles[i];
            let conflict = series != t.is_series
                || matched.is_some_and(|(j, _)| i != j)
                || matches!((row.tmdb_id,t.tmdb_id),(Some(a),Some(b)) if a!=b)
                || (!series && matches!((row.year,t.year),(Some(a),Some(b)) if a!=b))
                || (!t.norm_keys.is_empty()
                    && ![
                        row.title.as_str(),
                        row.original_title.as_deref().unwrap_or(""),
                    ]
                    .iter()
                    .any(|s| t.norm_keys.contains(&media::normalize_title(s))));
            if conflict {
                p.review = Some("تعارض شناسه، عنوان، نوع یا سال".into());
            } else {
                p.source = format!("{reason}/{}", t.id);
                if !local.contains_key(&i) {
                    let mut data = organizer::completion_title(&pool, &cols, &root, &t.id)
                        .await?
                        .ok_or("کاتالوگ تغییر کرد")?;
                    if data.kind != if series { "series" } else { "movie" }
                        || data
                            .tmdb_id
                            .as_ref()
                            .and_then(|s| s.parse::<i64>().ok())
                            .filter(|n| *n > 0)
                            != t.tmdb_id
                    {
                        return Err("شناسهٔ کاتالوگ تغییر کرده است".into());
                    }
                    if let Some(s) = &data.trailer_path {
                        if !trailer_ok(Path::new(s), &root).await {
                            data.trailer_path = None;
                        }
                    }
                    local.insert(i, data);
                }
                catalog_fields(&mut p, &v, &local[&i]);
                add(&mut p, &v, "runtime", json!(t.runtime), "catalog");
                provider_id = provider_id.or(t.tmdb_id);
                if let Some(n) = remaining_uses.get_mut(&i) {
                    *n -= 1;
                    if *n == 0 {
                        local.remove(&i);
                    }
                }
            }
        } else if provider_id.is_none() || known.contains(&(series, provider_id.unwrap_or(0))) {
            p.review = Some("تطبیق یکتا پیدا نشد".into());
        }
        if p.review.is_none() && needs_provider(&p, &v) {
            if let Some(id) = provider_id {
                let key = if series { "series" } else { "movie" };
                if p.source.is_empty() {
                    p.source = format!("tmdb:{key}:{id}")
                }
                if !remote.contains_key(&(key, id)) {
                    let result =
                        provider(&state, key, id, &cache, network_available, &mut report).await;
                    if result.is_err() {
                        network_available = false;
                    }
                    remote.insert((key, id), result);
                } else {
                    report.cache_hits += 1;
                }
                match &remote[&(key, id)] {
                    Ok(Some(data)) => {
                        let names = [
                            data["title"].as_str().unwrap_or(""),
                            data["originalTitle"].as_str().unwrap_or(""),
                        ];
                        if !names_match(item, &names)
                            || (!series
                                && matches!((item.year,data["year"].as_i64()),(Some(a),Some(b)) if a!=b))
                        {
                            p.review = Some("تعارض عنوان یا سال در TMDb".into());
                        } else {
                            provider_fields(&mut p, &v, data, "TMDb");
                            for (field, k) in
                                [("posterPath", "posterUrl"), ("backdropUrl", "backdropUrl")]
                            {
                                if has(&p, &v, field)
                                    || (field == "posterPath" && has(&p, &v, "posterUrl"))
                                {
                                    continue;
                                }
                                if let Some(url) = data[k].as_str() {
                                    if let Some(path) = artwork_hits.get(url) {
                                        report.cache_hits += 1;
                                        add(&mut p, &v, field, json!(path), "TMDb");
                                        continue;
                                    }
                                    match artwork(
                                        &state,
                                        url,
                                        &cache,
                                        network_available,
                                        &mut report,
                                    )
                                    .await
                                    {
                                        Ok(Some(path)) => {
                                            artwork_hits.insert(url.to_string(), path.clone());
                                            add(&mut p, &v, field, json!(path), "TMDb")
                                        }
                                        Err(_) => {
                                            network_available = false;
                                            p.review = Some("دریافت تصویر ناموفق بود".into());
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => p.review = Some("دریافت TMDb ناموفق بود. تلاش مجدد".into()),
                    _ => {}
                }
            }
        }
        repair_classification(&mut p, item);
        let stamps: Vec<_> = p
            .changes
            .iter()
            .filter(|d| {
                matches!(
                    d.field.as_str(),
                    "posterPath" | "backdropUrl" | "trailerPath"
                )
            })
            .filter_map(|d| std::fs::metadata(d.after.as_str()?).ok())
            .map(|m| (m.len(), m.modified().ok()))
            .collect();
        p.proof = fingerprint((&v, &p.source, &p.changes, &root, stamps));
        report.rows.push(p);
    }
    if let Some(proofs) = proofs {
        if report
            .rows
            .iter()
            .any(|p| proofs.get(&p.id) != Some(&p.proof) || p.changes.is_empty())
        {
            return Err("پیش‌نمایش منقضی شد. دوباره بررسی کنید.".into());
        }
        if ids.len() > 1 {
            let file = backup_path(&state.app_dir);
            backup_database(&state.pool, &file).await?;
            report.backup = Some(file.to_string_lossy().to_string());
        }
        let current = crate::commands::settings::load_settings(&state.app_dir);
        if organizer::resolve_catalog_dir(&state.app_dir, &current)? != root {
            return Err("مسیر کاتالوگ تغییر کرد".into());
        }
        apply(&state.pool, &items, &report.rows).await?;
        for d in report.rows.iter().flat_map(|p| &p.changes) {
            if matches!(d.field.as_str(), "posterPath" | "backdropUrl") {
                use tauri::Manager;
                if let Some(path) = d.after.as_str() {
                    if media::artwork_path_allowed(Path::new(path), &[root.clone(), cache.clone()])
                    {
                        if let Some(app) = app {
                            let _ = app.asset_protocol_scope().allow_file(path);
                        }
                    }
                }
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item() -> MediaItem {
        MediaItem {
            id: "old".into(),
            title: "Dark".into(),
            year: Some(2017),
            notes: Some("keep".into()),
            ..Default::default()
        }
    }
    fn proposal() -> Proposal {
        Proposal {
            id: "old".into(),
            title: "Dark".into(),
            source: "catalog".into(),
            changes: vec![],
            proof: String::new(),
            review: None,
        }
    }
    #[tokio::test]
    async fn repeated_series_uses_one_cached_work_and_no_http_and_preserves_manual_fields() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let catalog = root.join("catalog");
        std::fs::create_dir_all(&catalog).unwrap();
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(catalog.join(CATALOG_DB))
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        sqlx::raw_sql("CREATE TABLE titles(id TEXT PRIMARY KEY, type TEXT,title_en TEXT,year INTEGER,tmdb_id TEXT,synopsis_short TEXT);
        INSERT INTO titles VALUES('dark','series','Dark',2017,'123','local plot'),('other','movie','Dark',2017,'123','wrong plot');")
            .execute(&db).await.unwrap();
        db.close().await;
        let pool = crate::db::init(&root).await.unwrap();
        let state = AppState {
            transfer: std::sync::Arc::new(transfer_engine::TransferEngine::new(
                pool.clone(),
                Default::default(),
            )),
            pool: pool.clone(),
            app_dir: root.clone(),
            http: reqwest::Client::new(),
            tmdb_key: Default::default(),
            proxy: Default::default(),
            extension: Default::default(),
            enrich_cache: Default::default(),
            f2m_pid: Default::default(),
        };
        let cache = root.join("metadata-cache-v1");
        publish(&cache.join("series-123.json"),&serde_json::to_vec(&json!({"tmdbId":123,"mediaType":"series","title":"Dark","year":2017,"director":"other","runtime":48,"overview":"remote"})).unwrap()).await.unwrap();
        let mut items = Vec::new();
        for n in 1..=100 {
            let mut m = item();
            m.id = format!("dark-{n}");
            m.media_type = crate::models::MediaType::Series;
            m.series_id = Some("dark".into());
            m.episode_number = Some(n);
            m.season_number = Some(0);
            m.media_role = Some("episode".into());
            m.tmdb_id = Some(123);
            m.director = "manual".into();
            m.source_path = Some(
                root.join(format!("drive{}/E{n}.mkv", n % 2))
                    .to_string_lossy()
                    .to_string(),
            );
            items.push(m);
        }
        media::persist_library(&pool, &items).await.unwrap();
        let ids: Vec<_> = items.iter().map(|m| m.id.clone()).collect();
        let preview = execute(None, &state, ids.clone(), true, None)
            .await
            .unwrap();
        assert_eq!(preview.requests, 0);
        assert_eq!(preview.cache_hits, 100);
        assert_eq!(preview.rows.len(), 100);
        for p in &preview.rows {
            assert!(p
                .changes
                .iter()
                .any(|d| d.field == "overview" && d.after == "local plot"));
            assert!(p
                .changes
                .iter()
                .any(|d| d.field == "runtime" && d.after == 48));
            assert!(!p.changes.iter().any(|d| d.field == "director"));
        }
        let proofs: HashMap<_, _> = preview.rows.into_iter().map(|p| (p.id, p.proof)).collect();
        assert_eq!(
            media::load_item(&pool, "dark-1").await.unwrap().overview,
            ""
        );
        let applied = execute(None, &state, ids.clone(), false, Some(proofs.clone()))
            .await
            .unwrap();
        assert!(Path::new(&applied.backup.unwrap()).is_file());
        assert!(execute(None, &state, ids.clone(), false, Some(proofs))
            .await
            .is_err());
        let again = execute(None, &state, ids, false, None).await.unwrap();
        assert!(again.rows.iter().all(|p| p.changes.is_empty()));
        let saved = media::load_item(&pool, "dark-1").await.unwrap();
        assert_eq!(saved.notes.as_deref(), Some("keep"));
        assert_eq!(saved.season_number, Some(0));
        assert_eq!(saved.director, "manual");
        assert_eq!(saved.overview, "local plot");
        pool.close().await;
    }

    #[test]
    fn offline_complete_needs_no_provider_and_fills_only_missing() {
        let dir = std::env::temp_dir().join(format!("cinematec-offline-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let poster = dir.join("poster.jpg");
        let trailer = dir.join("trailer.mp4");
        std::fs::write(&poster, b"poster-bytes").unwrap();
        std::fs::write(&trailer, b"trailer-bytes").unwrap();
        let mut p = proposal();
        let v = json!({"title":"Dark","originalTitle":"Dark","director":"manual","runtime":46,"year":2017,
        "genres":["Mystery"],"countries":["DE"],"cast":[{"name":"A"}],
        "posterPath": poster.to_string_lossy(), "backdropUrl":"banner", "trailerPath": trailer.to_string_lossy()});
        let t = organizer::IdentifiedTitle {
            directors: vec!["other".into()],
            synopsis_short: "plot".into(),
            ..Default::default()
        };
        assert!(needs_provider(&p, &v));
        catalog_fields(&mut p, &v, &t);
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.changes[0].field, "overview");
        assert!(!needs_provider(&p, &v));
        provider_fields(
            &mut p,
            &v,
            &json!({"overview":"remote","rating":9.5,"director":"bad","trailerUrl":"link"}),
            "TMDb",
        );
        assert_eq!(p.changes.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn indexed_work_benchmark() {
        for count in [10000, 100000] {
            let titles: Vec<_> = (0..count)
                .map(|i| CatalogTitle {
                    id: i.to_string(),
                    is_series: false,
                    runtime: None,
                    is_animation: false,
                    animation_series: false,
                    is_anime: false,
                    year: Some(2017),
                    tmdb_id: Some(i + 1),
                    imdb_id: None,
                    norm_keys: vec![format!("dark {i}")],
                    countries: Vec::new(),
                    poster_path: None,
                    banner_path: None,
                    trailer_path: None,
                    trailer_paths: Vec::new(),
                })
                .collect();
            let rows: Vec<_> = (0..10000)
                .map(|i| {
                    let mut r = row(&item());
                    r.id = i.to_string();
                    r.title = format!("Dark {i}");
                    r
                })
                .collect();
            let start = std::time::Instant::now();
            let matched = resolve_rows(&titles, &rows);
            eprintln!(
                "lookup rows=10000 catalog={count} matches={} elapsed_ms={} network=0",
                matched.len(),
                start.elapsed().as_millis()
            );
            assert_eq!(matched.len(), 10000);
            for i in 0..10000 {
                assert_eq!(matched[&i.to_string()].0, i);
            }
        }
    }
    #[tokio::test]
    async fn stale_plan_rejected_backup_restorable_and_transaction_atomic() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&root).unwrap();
        let pool = crate::db::init(&root).await.unwrap();
        media::upsert_item(&pool, &item()).await.unwrap();
        let ids = vec!["old".to_string()];
        let items = selected(&mut *pool.acquire().await.unwrap(), &ids)
            .await
            .unwrap();
        let mut p = proposal();
        add(
            &mut p,
            &snapshot(&items[0]),
            "overview",
            json!("plot"),
            "catalog",
        );
        let file = backup_path(&root);
        backup_database(&pool, &file).await.unwrap();
        let mut invalid = p.clone();
        add(
            &mut invalid,
            &json!({}),
            "badColumn",
            json!("oops"),
            "catalog",
        );
        assert!(apply(&pool, &items, &[invalid]).await.is_err());
        assert_eq!(media::load_item(&pool, "old").await.unwrap().overview, "");
        apply(&pool, &items, &[p.clone()]).await.unwrap();
        let current = media::load_item(&pool, "old").await.unwrap();
        assert_eq!(current.overview, "plot");
        assert_eq!(current.notes.as_deref(), Some("keep"));
        let mut again = proposal();
        add(
            &mut again,
            &snapshot(&current),
            "overview",
            json!("plot"),
            "catalog",
        );
        assert!(again.changes.is_empty());
        sqlx::query("UPDATE media_items SET notes='edited',overview=''")
            .execute(&pool)
            .await
            .unwrap();
        assert!(apply(&pool, &items, &[p]).await.is_err());
        let restored = root.join("restored.db");
        std::fs::copy(&file, &restored).unwrap();
        let copy = crate::commands::catalog::open_catalog_ro(&restored)
            .await
            .unwrap();
        assert_eq!(
            media::load_item(&copy, "old")
                .await
                .unwrap()
                .notes
                .as_deref(),
            Some("keep")
        );
        copy.close().await;
        pool.close().await;
    }
    #[tokio::test]
    async fn invalid_assets_not_accepted() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let dir = root.join("media/trailers");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("آزمون 1.mp4");
        std::fs::write(&file, b"").unwrap();
        assert!(!valid_image(&file));
        assert!(!trailer_ok(&file, &root).await);
        std::fs::write(&file, b"not a movie").unwrap();
        assert!(!trailer_ok(&file, &root).await);
    }

    #[test]
    fn repair_classification_fixes_animation_and_country_names() {
        let mut media = item();
        media.media_type = crate::models::MediaType::Series;
        media.genres = vec!["انیمیشن".into()];
        media.countries = vec!["بریتانیا".into(), "South Africa".into()];
        let mut p = Proposal {
            id: media.id.clone(),
            title: media.title.clone(),
            source: String::new(),
            proof: String::new(),
            changes: vec![],
            review: None,
        };
        repair_classification(&mut p, &media);
        let fields: Vec<&str> = p.changes.iter().map(|d| d.field.as_str()).collect();
        assert!(fields.contains(&"mediaType"));
        assert!(fields.contains(&"animationFormat"));
        assert!(fields.contains(&"countries"));
        let media_type = p.changes.iter().find(|d| d.field == "mediaType").unwrap();
        assert_eq!(media_type.after, json!("animation"));
        let format = p.changes.iter().find(|d| d.field == "animationFormat").unwrap();
        assert_eq!(format.after, json!("series"));
        let countries = p.changes.iter().find(|d| d.field == "countries").unwrap();
        assert_eq!(countries.after, json!(["انگلستان", "آفریقای جنوبی"]));

        let mut plain = item();
        plain.genres = vec!["درام".into()];
        plain.countries = vec!["آمریکا".into()];
        let mut p = Proposal {
            id: plain.id.clone(),
            title: plain.title.clone(),
            source: String::new(),
            proof: String::new(),
            changes: vec![],
            review: None,
        };
        repair_classification(&mut p, &plain);
        assert!(p.changes.is_empty(), "plain rows must stay untouched");
    }

    #[test]
    fn repair_classification_sets_anime_subtype_and_respects_manual_override() {
        let mut media = item();
        media.media_type = crate::models::MediaType::Series;
        media.genres = vec!["Anime".into()];
        let mut p = proposal();
        repair_classification(&mut p, &media);
        let anime = p.changes.iter().find(|d| d.field == "isAnime").unwrap();
        assert_eq!(anime.after, json!(true));
        let format = p.changes.iter().find(|d| d.field == "animationFormat").unwrap();
        assert_eq!(format.after, json!("series"));

        let mut overridden = item();
        overridden.genres = vec!["انیمیشن".into()];
        overridden.classification_override = Some(crate::models::MediaKind::LiveActionMovie);
        let mut p = proposal();
        repair_classification(&mut p, &overridden);
        assert!(p.changes.is_empty(), "manual override must not be reclassified");

        let mut sticky = item();
        sticky.media_type = crate::models::MediaType::Animation;
        sticky.animation_format = Some(crate::models::AnimationFormat::Movie);
        sticky.is_anime = true;
        sticky.genres = Vec::new();
        let mut p = proposal();
        repair_classification(&mut p, &sticky);
        assert!(p.changes.is_empty(), "stored anime must stay sticky without genres");
    }
}

/// Reuse the same index for a scanner batch. An available catalog with no
/// unique match leaves a review item instead of sending a library inventory.
pub(crate) async fn scan_previews(
    state: &AppState,
    queries: &[(String, Option<i64>, String)],
) -> Result<Vec<crate::commands::enrichment::MediaEnrichment>, String> {
    use crate::commands::enrichment::MediaEnrichment;
    if queries.is_empty() {
        return Ok(vec![]);
    }
    let settings = crate::commands::settings::load_settings(&state.app_dir);
    let root = organizer::resolve_catalog_dir(&state.app_dir, &settings)?;
    let pool = crate::commands::catalog::open_catalog_ro(&root.join(CATALOG_DB)).await?;
    let cols = organizer::load_title_columns(&pool).await?;
    let titles = load_catalog(&root, false).await?;
    let rows: Vec<_> = queries
        .iter()
        .enumerate()
        .map(|(i, (title, year, kind))| {
            let mut r = row(&MediaItem::default());
            r.id = i.to_string();
            r.title = title.clone();
            r.year = *year;
            r.media_type = kind.clone();
            r
        })
        .collect();
    let matches = resolve_rows(&titles, &rows);
    let mut seen = HashMap::<usize, MediaEnrichment>::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let Some(&(i, _)) = matches.get(&r.id) else {
            out.push(MediaEnrichment {
                error: Some("تطبیق مطمئن محلی پیدا نشد".into()),
                ..Default::default()
            });
            continue;
        };
        if let Some(hit) = seen.get(&i) {
            out.push(hit.clone());
            continue;
        }
        let t = organizer::completion_title(&pool, &cols, &root, &titles[i].id)
            .await?
            .ok_or("کاتالوگ تغییر کرد")?;
        let data = MediaEnrichment {
            media_type: Some(r.media_type),
            tmdb_id: titles[i].tmdb_id,
            year: t.year,
            runtime: titles[i].runtime,
            rating: t.imdb_rating,
            matched_title: if t.title_fa.is_empty() {
                t.title_en
            } else {
                t.title_fa
            },
            overview: if t.synopsis_full.is_empty() {
                t.synopsis_short
            } else {
                t.synopsis_full
            },
            director: t.directors.join("، "),
            genres: t.genres,
            countries: t.countries,
            poster_cache_path: t.poster_path.filter(|s| valid_image(Path::new(s))),
            backdrop_url: t.banner_path.filter(|s| valid_image(Path::new(s))),
            ..Default::default()
        };
        seen.insert(i, data.clone());
        out.push(data);
    }
    Ok(out)
}
