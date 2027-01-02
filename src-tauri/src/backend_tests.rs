//! تست‌های یکپارچه بک‌اند (بدون نیاز به پنجره Tauri).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sqlx::{Row, SqlitePool};

use crate::commands::{
    actors, drives, enrichment, extension_bridge, files, html_parser, local_assets, media, mover,
    scanner, settings,
};
use crate::db;
use crate::fsutil;
use crate::models::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "cinematec-test-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&path).expect("ساخت پوشه موقت");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn pool_for(dir: &TempDir) -> SqlitePool {
    db::init(dir.path()).await.expect("راه‌اندازی پایگاه‌داده")
}

fn sample_item(id: &str, title: &str) -> MediaItem {
    MediaItem {
        id: id.to_string(),
        media_type: MediaType::Movie,
        title: title.to_string(),
        year: Some(2024),
        rating: 7.5,
        director: "Denis Villeneuve".to_string(),
        genres: vec!["علمی-تخیلی".to_string()],
        countries: vec!["آمریکا".to_string()],
        overview: "خلاصه داستان".to_string(),
        poster_url: "https://example.com/poster.jpg".to_string(),
        backdrop_url: None,
        trailer_url: String::new(),
        organization_status: Some("ready".to_string()),
        custom_order: 1,
        created_at: 1_700_000_000_000,
        media_files: Some(MediaFileMeta {
            primary_file_name: Some("movie.mkv".to_string()),
            total_size_bytes: Some(1024),
            format: Some("MKV".to_string()),
            source_path_hint: Some(r"D:\Incoming\movie.mkv".to_string()),
            season_folders_count: None,
            imported_at: None,
            ..Default::default()
        }),
        seasons: vec![SeasonInfo {
            season_number: 1,
            episode_count: 2,
            folder_name: Some("Season 1".to_string()),
            episode_files: Some(vec!["e1.mkv".to_string(), "e2.mkv".to_string()]),
            ..Default::default()
        }],
        cast: vec![CastMember {
            name: "Timothée Chalamet".to_string(),
            character: Some("Paul".to_string()),
        }],
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// پایگاه‌داده
// ---------------------------------------------------------------------------

#[tokio::test]
async fn db_init_is_idempotent_and_uses_wal() {
    let dir = TempDir::new("db");
    let first = db::init(dir.path()).await.expect("init اول");
    drop(first);

    let pool = db::init(dir.path()).await.expect("init دوم نباید خطا بدهد");
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .expect("خواندن journal_mode");
    assert_eq!(mode.to_lowercase(), "wal");
    assert!(media::fetch_library(&pool).await.unwrap().is_empty());
}

#[tokio::test]
async fn library_roundtrip_preserves_relations() {
    let dir = TempDir::new("roundtrip");
    let pool = pool_for(&dir).await;

    media::persist_library(&pool, &[sample_item("m1", "Dune")])
        .await
        .expect("ذخیره آرشیو");

    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.title, "Dune");
    assert_eq!(item.year, Some(2024));
    assert_eq!(item.backdrop_url, None, "ستون nullable باید None بماند");
    assert_eq!(item.seasons.len(), 1);
    assert_eq!(item.seasons[0].episode_count, 2);
    assert_eq!(item.cast.len(), 1);
    assert_eq!(item.cast[0].name, "Timothée Chalamet");
    assert_eq!(item.genres, vec!["علمی-تخیلی".to_string()]);
    assert_eq!(item.countries, vec!["آمریکا".to_string()]);
    assert_eq!(
        item.media_files
            .as_ref()
            .and_then(|files| files.source_path_hint.as_deref()),
        Some(r"D:\Incoming\movie.mkv")
    );
    assert_eq!(item.organization_status.as_deref(), Some("ready"));
    assert_eq!(item.custom_order, 1);
}

#[tokio::test]
async fn library_roundtrip_keeps_source_path_without_media_files() {
    let dir = TempDir::new("sourcepath");
    let pool = pool_for(&dir).await;

    let mut item = sample_item("m1", "Only Path");
    item.media_files = None;
    item.source_path = Some(r"D:\Incoming\only.mkv".to_string());

    media::persist_library(&pool, &[item]).await.unwrap();
    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(
        items[0].source_path.as_deref(),
        Some(r"D:\Incoming\only.mkv"),
        "مسیر مبدأ نباید گم شود"
    );
    assert_eq!(
        items[0]
            .media_files
            .as_ref()
            .and_then(|files| files.source_path_hint.as_deref()),
        Some(r"D:\Incoming\only.mkv")
    );
}

#[tokio::test]
async fn persist_replaces_rows_and_cascades() {
    let dir = TempDir::new("replace");
    let pool = pool_for(&dir).await;

    media::persist_library(&pool, &[sample_item("m1", "First")])
        .await
        .unwrap();
    media::persist_library(&pool, &[sample_item("m1", "Updated")])
        .await
        .unwrap();

    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(items.len(), 1, "ذخیره دوباره نباید رکورد تکراری بسازد");
    assert_eq!(items[0].title, "Updated");
    assert_eq!(actors::list_actors_inner(&pool).await.unwrap().len(), 1);

    // ذخیره لیست خالی نباید آرشیو را کوچک کند؛ حذف باید صریح باشد.
    media::persist_library(&pool, &[]).await.unwrap();
    assert_eq!(
        media::fetch_library(&pool).await.unwrap().len(),
        1,
        "ورودی خالی نباید رکورد را حذف کند"
    );

    // حذف صریح با شناسه معلوم، روابط فرزند را با CASCADE پاک می‌کند.
    let removed = media::remove_media_items(&pool, &["m1".to_string()])
        .await
        .unwrap();
    assert_eq!(removed, 1);
    assert!(media::fetch_library(&pool).await.unwrap().is_empty());

    let seasons: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM seasons")
        .fetch_one(&pool)
        .await
        .unwrap();
    let cast: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_cast")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(seasons, 0, "فصل‌ها باید با حذف اثر پاک شوند");
    assert_eq!(cast, 0, "بازیگران اثر باید پاک شوند");
}

#[tokio::test]
async fn storing_unknown_drive_is_sanitized_not_fatal() {
    let dir = TempDir::new("drivefk");
    let pool = pool_for(&dir).await;

    let mut item = sample_item("m1", "Stale Drive");
    item.drive_id = Some("drive-does-not-exist".to_string());

    media::persist_library(&pool, &[item])
        .await
        .expect("شناسه هارد نامعتبر نباید ذخیره را بشکند");
    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(items[0].drive_id, None);
}

#[tokio::test]
async fn search_filters_by_query_and_type() {
    let dir = TempDir::new("search");
    let pool = pool_for(&dir).await;

    let mut series = sample_item("m2", "Dark");
    series.media_type = MediaType::Series;
    series.cast.clear();
    series.seasons.clear();
    media::persist_library(&pool, &[sample_item("m1", "Dune"), series])
        .await
        .unwrap();

    let by_query = media::search(
        &pool,
        &MediaFilter {
            query: Some("dune".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(by_query.len(), 1);
    assert_eq!(by_query[0].title, "Dune");

    let by_type = media::search(
        &pool,
        &MediaFilter {
            media_type: Some(MediaType::Series),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(by_type.len(), 1);
    assert_eq!(by_type[0].title, "Dark");

    let by_actor = media::search(
        &pool,
        &MediaFilter {
            actor_name: Some("chalamet".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(by_actor.len(), 1);
    assert_eq!(by_actor[0].title, "Dune");
}

#[tokio::test]
async fn actors_are_unique_and_filterable() {
    let dir = TempDir::new("actors");
    let pool = pool_for(&dir).await;

    media::persist_library(&pool, &[sample_item("m1", "Dune")])
        .await
        .unwrap();
    media::persist_library(&pool, &[sample_item("m1", "Dune")])
        .await
        .unwrap();

    let actors = actors::list_actors_inner(&pool).await.unwrap();
    assert_eq!(actors.len(), 1, "بازیگر تکراری نباید ساخته شود");

    let works = actors::filter_works_by_actor_inner(&pool, &actors[0].id)
        .await
        .unwrap();
    assert_eq!(works.len(), 1);
    assert_eq!(works[0].title, "Dune");
}

// ---------------------------------------------------------------------------
// مسیریابی هارد
// ---------------------------------------------------------------------------

fn drive(id: &str, root: &Path, categories: Vec<DriveCategoryKey>) -> StorageDrive {
    StorageDrive {
        id: id.to_string(),
        name: id.to_string(),
        root_label: root.to_string_lossy().to_string(),
        capacity_gb: 1000.0,
        used_gb: 100.0,
        allowed_categories: categories,
        preferred_countries: Vec::new(),
        path_template: "{type}/{subtype}/{country}/{title}".to_string(),
        is_default: Some(false),
        created_at: 1,
    }
}

#[test]
fn storage_drive_json_uses_frontend_gb_field_names() {
    // فرانت‌اند به `capacityGB` و `usedGB` وابسته است؛ camelCase خودکار
    // این‌ها را به `capacityGb` / `usedGb` تبدیل می‌کرد و صفحه هاردها می‌شکست.
    let d = drive("d", Path::new("D:\\Archive"), vec![DriveCategoryKey::Movie]);
    let value = serde_json::to_value(&d).unwrap();
    assert!(value.get("capacityGB").is_some(), "value={value}");
    assert!(value.get("usedGB").is_some(), "value={value}");
    assert!(value.get("capacityGb").is_none(), "value={value}");

    let round_trip: StorageDrive = serde_json::from_value(value).unwrap();
    assert_eq!(round_trip.capacity_gb, 1000.0);
    assert_eq!(round_trip.used_gb, 100.0);
}

#[test]
fn relative_path_follows_template_and_sanitizes() {
    let mut item = sample_item("m1", "Dune: Part/Two");
    item.media_type = MediaType::Animation;
    item.animation_format = Some(AnimationFormat::Series);
    item.countries = vec!["آمریکا".to_string()];
    item.year = Some(2024);

    let path = drives::build_relative_path(&item, "{type}/{subtype}/{country}/{title}");
    assert!(path.starts_with("انیمیشن/انیمیشن سریالی/"), "path={path}");
    assert!(path.ends_with("Dune Part Two (2024)"), "path={path}");
    assert!(!path.contains(':'));
    assert_eq!(path.matches('/').count(), 3, "path={path}");
}

#[test]
fn full_display_path_uses_root_separator() {
    assert_eq!(
        drives::full_display_path("D:\\Archive\\", "فیلم/2024/x"),
        "D:\\Archive\\فیلم\\2024\\x"
    );
    assert_eq!(
        drives::full_display_path("/mnt/archive/", "a/b"),
        "/mnt/archive/a/b"
    );
    assert_eq!(drives::full_display_path("D:\\Archive", ""), "D:\\Archive");
}

#[tokio::test]
async fn routing_prefers_country_and_category_match() {
    let dir_a = TempDir::new("drive-a");
    let dir_b = TempDir::new("drive-b");

    drives::test_disk_identity_archive_root(dir_a.path());
    drives::test_disk_identity_archive_root(dir_b.path());
    let plain = drive("plain", dir_a.path(), vec![]);
    let mut tuned = drive("tuned", dir_b.path(), vec![DriveCategoryKey::Movie]);
    tuned.preferred_countries = vec!["آمریکا".to_string()];

    let plan = drives::compute_plan_for(
        &sample_item("m1", "Dune"),
        &[plain.clone(), tuned.clone()],
    );
    let picked = plan.drive.expect("باید یک هارد انتخاب شود");
    assert_eq!(picked.id, "tuned");
    assert!(plan.reason.contains("کشور"), "reason={}", plan.reason);
}

#[tokio::test]
async fn routing_blocks_when_space_is_not_enough() {
    let dir = TempDir::new("drive-full");
    drives::test_disk_identity_archive_root(dir.path());
    let mut item = sample_item("m1", "Huge");
    item.media_files = Some(MediaFileMeta {
        total_size_bytes: Some(u64::MAX),
        ..Default::default()
    });

    let plan = drives::compute_plan_for(&item, &[drive("d", dir.path(), vec![])]);
    assert!(plan.drive.is_none());
    assert!(plan.reason.contains("فضا"), "reason={}", plan.reason);
}

#[tokio::test]
async fn routing_blocks_when_category_is_not_allowed() {
    let dir = TempDir::new("drive-cat");
    drives::test_disk_identity_archive_root(dir.path());
    let plan = drives::compute_plan_for(
        &sample_item("m1", "Dune"),
        &[drive("d", dir.path(), vec![DriveCategoryKey::Series])],
    );
    assert!(plan.drive.is_none());
    assert!(plan.reason.contains("دسته"), "reason={}", plan.reason);
}

#[test]
fn plan_for_drive_is_always_selected() {
    let dir = TempDir::new("plan");
    let target = drive("d", dir.path(), vec![DriveCategoryKey::Movie]);
    let plan = drives::build_plan_for_drive(&sample_item("m1", "Dune"), &target);
    assert_eq!(plan.drive.as_ref().map(|d| d.id.as_str()), Some("d"));
    assert!(!plan.relative_folder_path.is_empty());
    assert!(plan.full_display_path.contains("Dune (2024)"));
}

// ---------------------------------------------------------------------------
// اسکنر
// ---------------------------------------------------------------------------

#[test]
fn cleans_release_tags_and_years() {
    let cases = [
        ("Dune.Part.Two.2024.1080p.WEB-DL.x265.Farsi.mkv", 2024),
        ("Inception (2010) BluRay 720p.mkv", 2010),
        ("دانلود فیلم Oppenheimer 2023 دوبله فارسی.mkv", 2023),
    ];
    for (raw, expected_year) in cases {
        let (title, year) = scanner::clean_media_title(raw);
        assert_eq!(year, Some(expected_year), "raw={raw}");
        assert!(!title.is_empty(), "raw={raw}");
        assert!(!title.contains("1080p"), "raw={raw} title={title}");
        assert!(!title.contains("BluRay"), "raw={raw} title={title}");
    }
}

#[test]
fn detects_animation_series_folder() {
    let dir = TempDir::new("animation");
    let folder = dir.path().join("Arcane Anime Series 2021");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Episode 01.mkv"), b"x").unwrap();
    std::fs::write(folder.join("Episode 02.mkv"), b"x").unwrap();

    let result = scanner::scan_folder_impl(&folder).unwrap();
    assert_eq!(result.kind, "series_folder");
    assert_eq!(result.suggested_media_type, MediaType::Animation);
    assert_eq!(
        result.suggested_animation_format,
        Some(AnimationFormat::Series)
    );
}

#[test]
fn single_file_folder_is_treated_as_movie() {
    let dir = TempDir::new("single");
    let folder = dir.path().join("Some Movie 2019");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Some.Movie.2019.mkv"), b"x").unwrap();

    let result = scanner::scan_folder_impl(&folder).unwrap();
    assert_eq!(result.kind, "movie_file");
    assert_eq!(result.year, Some(2019));
}

#[test]
fn scans_movie_file() {
    let dir = TempDir::new("movie");
    let file = dir.path().join("Dune.Part.Two.2024.1080p.mkv");
    std::fs::write(&file, b"0123456789").unwrap();

    let result = scanner::scan_movie_impl(&file).unwrap();
    assert_eq!(result.kind, "movie_file");
    assert_eq!(result.year, Some(2024));
    assert!(result.title.starts_with("Dune Part Two"));
    assert_eq!(result.total_size_bytes, 10);
    assert_eq!(result.files_count, 1);
}

#[test]
fn scans_series_folders_with_natural_sort() {
    let dir = TempDir::new("series");
    let show = dir.path().join("Breaking Bad");
    let season_one = show.join("Season 01");
    let season_two = show.join("Season 02");
    std::fs::create_dir_all(&season_one).unwrap();
    std::fs::create_dir_all(&season_two).unwrap();
    std::fs::write(season_one.join("Show.S01E10.mkv"), b"a").unwrap();
    std::fs::write(season_one.join("Show.S01E2.mkv"), b"b").unwrap();
    std::fs::write(season_two.join("Show.S02E01.mkv"), b"c").unwrap();

    let result = scanner::scan_folder_impl(&show).unwrap();
    assert_eq!(result.kind, "series_folder");
    assert_eq!(result.seasons_count, Some(2));
    assert_eq!(result.episodes_count, Some(3));
    let first = &result.seasons[0];
    assert_eq!(first.season_number, 1);
    let files = first.episode_files.clone().unwrap_or_default();
    assert_eq!(files.first().map(String::as_str), Some("Show.S01E2.mkv"));
    assert_eq!(files.last().map(String::as_str), Some("Show.S01E10.mkv"));
}

#[test]
fn rejects_folder_without_video() {
    let dir = TempDir::new("empty");
    let folder = dir.path().join("Empty");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("readme.txt"), b"x").unwrap();

    assert!(scanner::scan_folder_impl(&folder).is_err());
}

// ---------------------------------------------------------------------------
// پارسر HTML
// ---------------------------------------------------------------------------

#[test]
fn parses_json_ld_movie() {
    let html = r#"
    <html><head>
      <title>Dune</title>
      <script type="application/ld+json">
      {
        "@type": "Movie",
        "name": "Dune",
        "datePublished": "2021-09-15",
        "aggregateRating": { "ratingValue": "8.1" },
        "genre": ["Science Fiction", "Adventure"],
        "director": { "name": "Denis Villeneuve" },
        "actor": [{ "name": "Timothée Chalamet" }, { "name": "Rebecca Ferguson" }],
        "description": "Paul Atreides",
        "image": "https://example.com/dune.jpg"
      }
      </script>
    </head><body></body></html>"#;

    let payload = html_parser::parse_html_impl(html, "Dune.html", "Dune", None);
    assert!(payload.title.contains("Dune"), "title={}", payload.title);
    assert_eq!(payload.year, Some(2021));
    assert!((payload.rating - 8.1).abs() < 0.01, "rating={}", payload.rating);
    assert!(payload.cast.iter().any(|m| m.name == "Timothée Chalamet"));
    assert!(payload.genres.iter().any(|g| g.contains("Science")));
    assert!(payload.overview.contains("Paul"));
}

#[test]
fn parses_opengraph_fallback() {
    let html = r#"
    <html><head>
      <meta property="og:title" content="Oppenheimer" />
      <meta property="og:description" content="The story of the bomb" />
      <meta property="og:image" content="https://example.com/opp.jpg" />
      <meta property="article:published_time" content="2023-07-19" />
    </head><body><h1>Oppenheimer</h1></body></html>"#;

    let payload = html_parser::parse_html_impl(html, "Opp.html", "Oppenheimer", None);
    assert!(payload.title.contains("Oppenheimer"), "title={}", payload.title);
    assert!(payload.poster_url.contains("opp.jpg"), "poster={}", payload.poster_url);
    assert!(payload.overview.contains("bomb"));
}

// ---------------------------------------------------------------------------
// تنظیمات و کمکی‌ها
// ---------------------------------------------------------------------------

#[test]
fn settings_roundtrip() {
    let dir = TempDir::new("settings");
    let mut settings_file = settings::load_settings(dir.path());
    assert!(settings_file.tmdb_api_key.is_none());

    settings_file.tmdb_api_key = Some("test-key".to_string());
    settings::save_settings(dir.path(), &settings_file).unwrap();

    let loaded = settings::load_settings(dir.path());
    assert_eq!(loaded.tmdb_api_key.as_deref(), Some("test-key"));
}

#[test]
fn sanitizes_path_parts() {
    let raw = "A/B\\C:D*E?\"F<G>H|I";
    let clean = fsutil::sanitize_path_part(raw);
    for invalid in ['/', '\\', ':', '*', '?', '"', '<', '>', '|'] {
        assert!(!clean.contains(invalid), "clean={clean}");
    }
    assert!(!clean.is_empty());
    // نام‌های طولانی برای ویندوز باید کوتاه شوند
    let long = fsutil::sanitize_path_part(&"x".repeat(500));
    assert!(long.chars().count() <= 120, "len={}", long.chars().count());
}

#[test]
fn formats_human_bytes() {
    let text = fsutil::human_bytes(1_073_741_824);
    assert!(text.contains("GB"), "text={text}");
}

#[test]
fn detects_video_extensions_and_formats() {
    assert!(fsutil::is_video_file("Movie.MKV"));
    assert!(!fsutil::is_video_file("poster.jpg"));
    assert!(!fsutil::is_video_file("archive.mkv.part"));
    assert_eq!(fsutil::guessed_format("Movie.2160p.mkv"), "MKV");
}

#[test]
fn compares_naturally() {
    assert_eq!(
        fsutil::natural_cmp("Ep2", "Ep10"),
        std::cmp::Ordering::Less
    );
    assert_eq!(
        fsutil::natural_cmp("Episode 10", "Episode 2"),
        std::cmp::Ordering::Greater
    );
}

// ---------------------------------------------------------------------------
// مسیرهای دقیق، بسته پوشه فیلم و توزیع فضای هاردها
// ---------------------------------------------------------------------------

#[tokio::test]
async fn db_adds_exact_path_columns_and_indexes() {
    let dir = TempDir::new("exact-columns");
    let pool = pool_for(&dir).await;

    for (table, column) in [
        ("media_items", "primary_file_path"),
        ("media_items", "poster_path"),
        ("media_items", "trailer_path"),
        ("media_items", "metadata_path"),
        ("media_items", "age_rating"),
        ("media_items", "is_kids"),
        ("media_items", "needs_review"),
        ("seasons", "folder_path"),
    ] {
        let pragma = format!("PRAGMA table_info('{table}')");
        let rows = sqlx::query(&pragma).fetch_all(&pool).await.unwrap();
        let found = rows.iter().any(|row| {
            row.try_get::<String, _>("name")
                .map(|name| name == column)
                .unwrap_or(false)
        });
        assert!(found, "ستون {table}.{column} باید وجود داشته باشد");
    }

    let indexes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN (
            'idx_media_target_folder',
            'idx_media_primary_path',
            'idx_seasons_folder_path'
        )",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(indexes, 3, "ایندکس‌های جستجوی سریع مسیر باید ساخته شوند");
}

#[tokio::test]
async fn db_init_migrates_legacy_database_without_path_columns() {
    let dir = TempDir::new("legacy-db");
    let legacy_path = dir.path().join(db::DB_FILE_NAME);
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&legacy_path)
        .create_if_missing(true);
    let legacy = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("ساخت پایگاه‌داده قدیمی");

    // اسکیمای قبل از Feature 1: بدون ستون‌های مسیر و بدون ایندکس‌های آن‌ها.
    sqlx::raw_sql(
        r#"
        CREATE TABLE storage_drives (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            root_path TEXT NOT NULL,
            capacity_bytes INTEGER NOT NULL,
            used_bytes INTEGER NOT NULL,
            allowed_categories_json TEXT NOT NULL DEFAULT '[]',
            preferred_countries_json TEXT NOT NULL DEFAULT '[]',
            path_template TEXT NOT NULL DEFAULT '',
            is_default INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE media_items (
            id TEXT PRIMARY KEY,
            media_type TEXT NOT NULL,
            animation_format TEXT,
            title TEXT NOT NULL,
            original_title TEXT,
            year INTEGER,
            rating REAL NOT NULL DEFAULT 0,
            runtime INTEGER,
            director TEXT NOT NULL DEFAULT '',
            genres_json TEXT NOT NULL DEFAULT '[]',
            countries_json TEXT NOT NULL DEFAULT '[]',
            overview TEXT NOT NULL DEFAULT '',
            poster_url TEXT NOT NULL DEFAULT '',
            backdrop_url TEXT,
            trailer_url TEXT NOT NULL DEFAULT '',
            source_path TEXT,
            drive_id TEXT,
            target_folder_path TEXT,
            organization_status TEXT NOT NULL DEFAULT 'unassigned',
            total_size_bytes INTEGER NOT NULL DEFAULT 0,
            custom_order INTEGER NOT NULL DEFAULT 0,
            tmdb_id INTEGER,
            folder_name TEXT,
            source_html_name TEXT,
            media_format TEXT,
            primary_file_name TEXT,
            notes TEXT,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE seasons (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            media_id TEXT NOT NULL,
            season_number INTEGER NOT NULL,
            episode_count INTEGER NOT NULL DEFAULT 0,
            folder_name TEXT,
            episode_files_json TEXT NOT NULL DEFAULT '[]',
            UNIQUE(media_id, season_number)
        );
        INSERT INTO media_items (id, media_type, title, custom_order, created_at)
        VALUES ('legacy-1', 'movie', 'Legacy Movie', 1, 1);
        "#,
    )
    .execute(&legacy)
    .await
    .expect("اجرای اسکیمای قدیمی");
    legacy.close().await;

    let pool = db::init(dir.path())
        .await
        .expect("init باید پایگاه‌داده قدیمی را بدون خطا ارتقا بدهد");

    let title: String =
        sqlx::query_scalar("SELECT title FROM media_items WHERE id = 'legacy-1'")
            .fetch_one(&pool)
            .await
            .expect("داده قدیمی باید حفظ شود");
    assert_eq!(title, "Legacy Movie");

    for (table, column) in [
        ("media_items", "primary_file_path"),
        ("media_items", "poster_path"),
        ("media_items", "trailer_path"),
        ("media_items", "metadata_path"),
        ("media_items", "age_rating"),
        ("media_items", "is_kids"),
        ("media_items", "needs_review"),
        ("seasons", "folder_path"),
    ] {
        let rows = sqlx::query(&format!("PRAGMA table_info('{table}')"))
            .fetch_all(&pool)
            .await
            .unwrap();
        assert!(
            rows.iter().any(|row| row
                .try_get::<String, _>("name")
                .map(|name| name == column)
                .unwrap_or(false)),
            "ستون {table}.{column} باید در ارتقای پایگاه‌داده قدیمی ساخته شود"
        );
    }

    let indexes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN (
            'idx_media_target_folder',
            'idx_media_primary_path',
            'idx_media_status_drive',
            'idx_seasons_folder_path'
        )",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(indexes, 4, "ایندکس‌های مسیر باید بعد از افزودن ستون‌ها ساخته شوند");
}

#[tokio::test]
async fn library_roundtrip_keeps_exact_folder_and_file_paths() {
    let dir = TempDir::new("exact-paths");
    let pool = pool_for(&dir).await;

    let mut item = sample_item("m1", "Dune");
    item.media_files = Some(MediaFileMeta {
        primary_file_name: Some("movie.mkv".to_string()),
        total_size_bytes: Some(2048),
        primary_file_path: Some(r"D:\Archive\Dune (2024)\movie.mkv".to_string()),
        poster_path: Some(r"D:\Archive\Dune (2024)\poster.jpg".to_string()),
        trailer_path: Some(r"D:\Archive\Dune (2024)\trailer.mp4".to_string()),
        metadata_path: Some(r"D:\Archive\Dune (2024)\metadata.json".to_string()),
        ..Default::default()
    });
    item.target_folder_path = Some(r"D:\Archive\Dune (2024)".to_string());
    item.seasons[0].folder_path = Some(r"D:\Archive\Dune (2024)\Season 1".to_string());

    media::persist_library(&pool, &[item]).await.unwrap();
    let items = media::fetch_library(&pool).await.unwrap();
    let meta = items[0].media_files.as_ref().expect("متادیتای فایل");

    assert_eq!(
        meta.primary_file_path.as_deref(),
        Some(r"D:\Archive\Dune (2024)\movie.mkv")
    );
    assert_eq!(
        meta.trailer_path.as_deref(),
        Some(r"D:\Archive\Dune (2024)\trailer.mp4")
    );
    assert_eq!(
        items[0].seasons[0].folder_path.as_deref(),
        Some(r"D:\Archive\Dune (2024)\Season 1")
    );
}

#[test]
fn trailer_urls_and_poster_extensions_are_classified() {
    assert!(mover::is_direct_trailer_url(
        "https://cdn.example.com/trailer.mp4?token=1"
    ));
    assert!(mover::is_direct_trailer_url("https://cdn.example.com/a.WEBM"));
    assert!(!mover::is_direct_trailer_url("https://youtu.be/abc123"));
    assert!(!mover::is_direct_trailer_url("https://site.example/watch?id=1"));

    assert_eq!(mover::poster_extension(Some("image/png"), "x"), "png");
    assert_eq!(
        mover::poster_extension(None, "https://x.example/cover.webp"),
        "webp"
    );
    assert_eq!(mover::poster_extension(None, "https://x.example/cover"), "jpg");
}

#[tokio::test]
async fn stale_ui_state_cannot_wipe_transferred_paths() {
    let dir = TempDir::new("stale-paths");
    let pool = pool_for(&dir).await;

    let archive = dir.path().join("Dune (2024)");
    let season = archive.join("Season 1");
    std::fs::create_dir_all(&season).unwrap();
    std::fs::write(archive.join("movie.mkv"), b"x").unwrap();
    std::fs::write(archive.join("poster.jpg"), b"x").unwrap();
    let archive_text = archive.to_string_lossy().to_string();

    let mut item = sample_item("m1", "Dune");
    item.organization_status = Some("moved".to_string());
    item.target_folder_path = Some(archive_text.clone());
    item.media_files = Some(MediaFileMeta {
        primary_file_name: Some("movie.mkv".to_string()),
        primary_file_path: Some(archive.join("movie.mkv").to_string_lossy().to_string()),
        poster_path: Some(archive.join("poster.jpg").to_string_lossy().to_string()),
        ..Default::default()
    });
    item.seasons[0].folder_path = Some(season.to_string_lossy().to_string());
    media::persist_library(&pool, &[item]).await.unwrap();

    // وضعیت کهنهٔ رابط کاربری: هیچ مسیری ندارد و دوباره ready شده است.
    let mut stale = sample_item("m1", "Dune");
    stale.organization_status = Some("ready".to_string());
    stale.target_folder_path = None;
    stale.media_files = Some(MediaFileMeta {
        primary_file_name: Some("movie.mkv".to_string()),
        ..Default::default()
    });
    stale.seasons[0].folder_path = None;
    media::persist_library(&pool, &[stale]).await.unwrap();

    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(
        items[0].organization_status.as_deref(),
        Some("moved"),
        "وضعیت منتقل‌شده نباید با save_library کهنه برگردد"
    );
    assert_eq!(
        items[0].target_folder_path.as_deref(),
        Some(archive_text.as_str())
    );
    let meta = items[0].media_files.as_ref().expect("متادیتای فایل");
    assert_eq!(
        meta.primary_file_path.as_deref(),
        Some(archive.join("movie.mkv").to_string_lossy().as_ref())
    );
    assert_eq!(
        meta.poster_path.as_deref(),
        Some(archive.join("poster.jpg").to_string_lossy().as_ref())
    );
    assert_eq!(
        items[0].seasons[0].folder_path.as_deref(),
        Some(season.to_string_lossy().as_ref())
    );
}

#[tokio::test]
async fn reconcile_keeps_series_with_valid_season_folder() {
    let dir = TempDir::new("reconcile-seasons");
    let pool = pool_for(&dir).await;

    let season = dir.path().join("s1");
    std::fs::create_dir_all(&season).unwrap();

    let mut item = sample_item("m1", "Series");
    item.organization_status = Some("moved".to_string());
    item.target_folder_path = Some(dir.path().join("missing-root").to_string_lossy().to_string());
    item.media_files = Some(MediaFileMeta {
        primary_file_name: Some("01.mkv".to_string()),
        ..Default::default()
    });
    item.seasons[0].folder_path = Some(season.to_string_lossy().to_string());
    media::persist_library(&pool, &[item]).await.unwrap();

    let corrected = files::reconcile_moved_inner(&pool).await.unwrap();
    assert!(corrected.is_empty(), "سریال با پوشه فصل معتبر نباید برگردد");
    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(items[0].organization_status.as_deref(), Some("moved"));
}

#[test]
fn transferred_item_reports_already_moved_instead_of_missing_source() {
    let dir = TempDir::new("already-moved");
    let mut item = sample_item("m1", "Dune");
    item.organization_status = Some("moved".to_string());
    item.target_folder_path = Some(dir.path().to_string_lossy().to_string());

    let error = mover::resolve_transfer_source(
        &item,
        Some(Path::new("Z:\\missing\\movie.mkv")),
    )
    .expect_err("انتقال دوباره باید رد شود");
    assert!(error.contains("قبلاً"), "پیام باید «قبلاً منتقل شده» باشد: {error}");
}

#[test]
fn source_resolution_falls_back_to_db_path() {
    let dir = TempDir::new("source-fallback");
    let source = dir.path().join("movie.mkv");
    std::fs::write(&source, b"x").unwrap();

    let mut item = sample_item("m1", "Dune");
    item.organization_status = Some("ready".to_string());
    item.source_path = Some(source.to_string_lossy().to_string());

    let resolved = mover::resolve_transfer_source(
        &item,
        Some(Path::new("Z:\\missing\\movie.mkv")),
    )
    .expect("باید مسیر معتبر ذخیره‌شده را برگرداند");
    assert_eq!(resolved, source);
}

#[test]
fn automatic_routing_excludes_kids_drive_for_unrated_or_adult_titles() {
    let dir = TempDir::new("drive-special");
    drives::test_disk_identity_archive_root(dir.path());
    let mut target = drive("special", dir.path(), vec![]);
    target.name = "Kids".into();
    let mut item = sample_item("changed", "Example");
    for rating in [None, Some("R".into())] {
        item.age_rating = rating;
        assert!(drives::compute_plan_for(&item, std::slice::from_ref(&target)).drive.is_none());
    }
    item.age_rating = Some("TV-Y".into());
    assert!(drives::compute_plan_for(&item, &[target]).drive.is_some());
}

#[test]
fn stale_kids_flag_cannot_override_restrictive_rating() {
    let mut item = sample_item("changed", "Example");
    item.is_kids = true;
    for rating in ["R", "TV-MA", "PG - 13", "unknown", "TV-14"] {
        item.age_rating = Some(rating.into());
        assert!(!drives::build_relative_path(&item, "{type}/{title}").contains("کودکان"), "{rating}");
    }
}

#[tokio::test]
async fn restrictive_rating_clears_previous_kids_flag() {
    let dir = TempDir::new("changed-rating");
    let pool = pool_for(&dir).await;
    let mut item = sample_item("changed", "Example");
    item.age_rating = Some("TV-Y".into());
    media::persist_library(&pool, &[item.clone()]).await.unwrap();
    item.age_rating = Some("TV-MA".into());
    media::persist_library(&pool, &[item]).await.unwrap();
    let saved = media::fetch_library(&pool).await.unwrap();
    assert!(!saved[0].is_kids);
}

#[test]
fn kids_content_is_placed_in_a_separate_folder() {
    let mut kids = sample_item("m1", "Bluey");
    kids.genres = vec!["Family".to_string()];
    kids.is_kids = true;
    let kids_path = drives::build_relative_path(&kids, "{type}/{country}/{title}");
    assert!(kids_path.contains("کودکان"), "path={kids_path}");

    let mut adult = sample_item("m2", "Sicario");
    adult.genres = vec!["Crime".to_string()];
    adult.age_rating = Some("R".to_string());
    let adult_path = drives::build_relative_path(&adult, "{type}/{country}/{title}");
    assert!(!adult_path.contains("کودکان"), "path={adult_path}");
}

#[test]
fn local_folder_assets_are_reused_without_network() {
    let dir = TempDir::new("local-assets");
    std::fs::write(
        dir.path().join("metadata.json"),
        r#"{"title":"Dune","year":2021,"overview":"خلاصه","genres":["Family"],"ageRating":"PG"}"#,
    )
    .unwrap();
    std::fs::write(dir.path().join("poster.jpg"), b"img").unwrap();
    std::fs::write(dir.path().join("trailer.mp4"), b"trailer").unwrap();

    let assets = local_assets::discover(dir.path());
    assert_eq!(assets.title.as_deref(), Some("Dune"));
    assert!(assets.poster.is_some());
    assert!(assets.trailer.is_some());

    let local = enrichment::from_local_folder(dir.path()).expect("غنی‌سازی محلی باید موجود باشد");
    assert_eq!(local.year, Some(2021));
    assert!(local.poster_url.is_some(), "پوستر محلی باید data URL شود");
    assert!(local.trailer_url.is_some(), "تریلر محلی باید استفاده شود");
    assert!(local.is_kids);
}

#[tokio::test]
async fn kids_flag_survives_save_library() {
    let dir = TempDir::new("kids-flag");
    let pool = pool_for(&dir).await;

    let mut item = sample_item("m1", "Bluey");
    item.is_kids = true;
    item.age_rating = Some("TV-Y".to_string());
    media::persist_library(&pool, &[item]).await.unwrap();

    // UI کهنه پرچم را ندارد؛ مقدار پایگاه‌داده باید حفظ شود.
    let stale = sample_item("m1", "Bluey");
    media::persist_library(&pool, &[stale]).await.unwrap();

    let items = media::fetch_library(&pool).await.unwrap();
    assert!(items[0].is_kids, "پرچم کودکان نباید با save_library پاک شود");
    assert_eq!(items[0].age_rating.as_deref(), Some("TV-Y"));
}

#[tokio::test]
async fn duplicate_items_are_merged_into_one_row_and_paths_survive() {
    let dir = TempDir::new("dedupe");
    let pool = pool_for(&dir).await;

    let archive = dir.path().join("Dune (2024)");
    std::fs::create_dir_all(&archive).unwrap();
    let movie = archive.join("movie.mkv");
    std::fs::write(&movie, b"x").unwrap();

    let mut first = sample_item("a1", "Dune: Part Two");
    first.year = Some(2024);
    first.target_folder_path = Some(archive.to_string_lossy().to_string());
    first.organization_status = Some("moved".to_string());
    first.media_files = Some(MediaFileMeta {
        primary_file_name: Some("movie.mkv".to_string()),
        primary_file_path: Some(movie.to_string_lossy().to_string()),
        ..Default::default()
    });

    // رکورد دوم همان فیلم با شناسه دیگر و عنوان کمی متفاوت.
    let mut second = sample_item("a2", "dune part two");
    second.year = Some(2024);
    second.overview = "خلاصه تازه".to_string();

    let saved = media::persist_library(&pool, &[first, second]).await.unwrap();
    assert_eq!(saved, 1, "دو رکورد یکسان باید یکی شوند");

    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.overview, "خلاصه تازه");
    assert_eq!(
        item.target_folder_path.as_deref(),
        Some(archive.to_string_lossy().as_ref())
    );
    assert_eq!(item.organization_status.as_deref(), Some("moved"));
    let meta = item.media_files.as_ref().expect("متادیتای فایل");
    assert_eq!(
        meta.primary_file_path.as_deref(),
        Some(movie.to_string_lossy().as_ref())
    );
}

#[tokio::test]
async fn extension_capture_updates_matching_item_without_duplicate() {
    let dir = TempDir::new("capture-replace");
    let pool = pool_for(&dir).await;
    media::persist_library(&pool, &[sample_item("m1", "Dune")])
        .await
        .unwrap();

    let payload = serde_json::json!({
        "pageUrl": "https://zardfilm.example/movie/dune",
        "title": "Dune",
        "year": 2024,
        "originalTitle": "Dune: Part Two",
        "genres": ["ماجراجویی", "علمی-تخیلی"],
        "countries": ["آمریکا"],
        "posterUrl": "https://example.com/new-poster.jpg",
        "backdropUrl": "https://example.com/new-backdrop.jpg",
        "trailerUrl": "https://example.com/trailer.mp4",
        "overview": "خلاصه از صفحه سایت",
        "rating": 8.3,
        "cast": [{ "name": "Timothée Chalamet", "character": "Paul" }]
    });

    let applied = extension_bridge::apply_capture_to_media(&pool, &payload)
        .await
        .unwrap();
    assert_eq!(applied.as_deref(), Some("m1"));

    let items = media::fetch_library(&pool).await.unwrap();
    assert_eq!(items.len(), 1, "داده افزونه نباید رکورد تکراری بسازد");
    let item = &items[0];
    assert_eq!(item.id, "m1");
    assert_eq!(item.original_title.as_deref(), Some("Dune: Part Two"));
    assert_eq!(item.overview, "خلاصه از صفحه سایت");
    assert!(item.genres.iter().any(|genre| genre == "ماجراجویی"));
    assert!(item.poster_url.contains("new-poster"));
    assert!(item.backdrop_url.as_deref().unwrap_or_default().contains("new-backdrop"));
    assert_eq!(item.cast.len(), 1);
    assert!((item.rating - 8.3).abs() < 0.01);
}

#[tokio::test]
async fn series_with_missing_episodes_is_marked_for_review() {
    let dir = TempDir::new("missing-episodes");
    let pool = pool_for(&dir).await;

    let mut series = sample_item("s1", "Bluey");
    series.media_type = MediaType::Series;
    series.episodes_count = Some(10);
    series.seasons = vec![SeasonInfo {
        season_number: 1,
        episode_count: 4,
        folder_name: Some("Season 1".to_string()),
        ..Default::default()
    }];
    media::persist_library(&pool, &[series]).await.unwrap();

    let items = media::fetch_library(&pool).await.unwrap();
    assert!(items[0].needs_review, "۱۰ قسمت اعلام‌شده با ۴ قسمت ثبت‌شده ناقص است");

    let mut complete = items[0].clone();
    complete.episodes_count = Some(4);
    media::persist_library(&pool, &[complete]).await.unwrap();
    let items = media::fetch_library(&pool).await.unwrap();
    assert!(!items[0].needs_review, "تعداد کامل نباید بازبینی بخواهد");
}

#[test]
fn transfer_source_accepts_existing_season_folder() {
    let dir = TempDir::new("season-source");
    let season = dir.path().join("Season 1");
    std::fs::create_dir_all(&season).unwrap();

    let mut item = sample_item("s1", "Bluey");
    item.media_type = MediaType::Series;
    item.organization_status = Some("ready".to_string());
    item.seasons[0].folder_path = Some(season.to_string_lossy().to_string());
    item.source_path = None;
    item.media_files = None;

    let resolved = mover::resolve_transfer_source(&item, None)
        .expect("پوشه فصل معتبر باید به عنوان مبدأ پذیرفته شود");
    assert_eq!(resolved, season);

    item.organization_status = Some("moved".to_string());
    let error = mover::resolve_transfer_source(&item, None)
        .expect_err("اثر منتقل‌شده با پوشه فصل موجود نباید دوباره منتقل شود");
    assert!(error.contains("قبلاً"), "پیام: {error}");
}

#[tokio::test]
async fn extension_queue_keeps_selected_season() {
    let dir = TempDir::new("extension-queue");
    let pool = pool_for(&dir).await;
    media::persist_library(&pool, &[sample_item("m1", "Dune")])
        .await
        .unwrap();

    let queued = extension_bridge::queue_media_inner(&pool, "m1", Some(2))
        .await
        .unwrap();
    assert_eq!(queued.media_id, "m1");
    assert_eq!(queued.season_number, Some(2));

    let all = extension_bridge::list_queue_inner(&pool).await.unwrap();
    assert_eq!(all.len(), 1, "صف نباید تکراری شود");

    extension_bridge::queue_media_inner(&pool, "m1", None).await.unwrap();
    let all = extension_bridge::list_queue_inner(&pool).await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].season_number, Some(2), "فصل قبلی باید حفظ شود");
}

#[cfg(windows)]
#[test]
fn free_bytes_for_matches_the_longest_mount_point() {
    let snapshot = vec![
        ("c:\\".to_string(), 10_u64),
        ("c:\\archive".to_string(), 20_u64),
    ];
    assert_eq!(
        drives::free_bytes_for(Path::new("C:\\Archive\\Movies"), &snapshot),
        Some(20)
    );
    assert_eq!(
        drives::free_bytes_for(Path::new("C:\\Other"), &snapshot),
        Some(10)
    );
    assert_eq!(
        drives::free_bytes_for(Path::new("D:\\Archive"), &snapshot),
        None
    );
}

#[tokio::test]
async fn catalog_sync_copies_titles_and_merges_both_sites() {
    let dir = TempDir::new("catalog-sync");
    let pool = pool_for(&dir).await;
    let catalog_dir = dir.path().join("catalog");
    std::fs::create_dir_all(&catalog_dir).expect("catalog dir");
    let db_path = catalog_dir.join("catalog.sqlite3");
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true);
    let cat = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("catalog db");
    sqlx::raw_sql(
        "CREATE TABLE titles (id TEXT PRIMARY KEY, type TEXT, title_fa TEXT, title_en TEXT, year INTEGER, imdb_rating REAL, status TEXT, synopsis_short TEXT, genres TEXT, countries TEXT, directors TEXT, languages TEXT, updated_at TEXT, first_seen TEXT);
         CREATE TABLE sources (id TEXT PRIMARY KEY, site TEXT, title_id TEXT, url TEXT);
         CREATE TABLE assets (id TEXT PRIMARY KEY, kind TEXT, title_id TEXT, source_url TEXT, file_path TEXT, status TEXT);
         CREATE TABLE trailers (id TEXT PRIMARY KEY, title_id TEXT, file_path TEXT, status TEXT);
         CREATE TABLE links (id TEXT PRIMARY KEY, title_id TEXT);
         CREATE TABLE people (id TEXT PRIMARY KEY, name_en TEXT);
         CREATE TABLE title_people (title_id TEXT, person_id TEXT, role_type TEXT, character_name TEXT, billing_order INTEGER);
         INSERT INTO titles VALUES ('t1','movie','وریتی','Verity',2026,7.4,'completed','خلاصه','[\"جنایی\"]','[{\"fa\":\"آمریکا\",\"iso\":\"US\"}]','[\"کارگردان\"]','[\"انگلیسی\"]','2026-12-15T00:00:00','2026-12-15');
         INSERT INTO sources VALUES ('s1','f2m','t1','https://www.behnegar.top/88003/verity-2026/');
         INSERT INTO sources VALUES ('s2','zard','t1','https://zardfilm.in/movie/verity-2026/');
         INSERT INTO assets VALUES ('a1','poster','t1','https://img/p.jpg','media/posters/t1.webp','ok');
         INSERT INTO links VALUES ('l1','t1');
         INSERT INTO people VALUES ('p1','Jane Doe');
         INSERT INTO title_people VALUES ('t1','p1','actor','Lead',1);",
    )
    .execute(&cat)
    .await
    .expect("seed catalog");
    sqlx::raw_sql("ALTER TABLE titles ADD COLUMN is_animation INTEGER DEFAULT 0;
                   ALTER TABLE titles ADD COLUMN has_dub INTEGER DEFAULT 1;
                   INSERT INTO assets VALUES ('a2','backdrop','t1',NULL,'media/banner.jpg','ok');")
        .execute(&cat).await.unwrap();
    std::fs::create_dir_all(catalog_dir.join("media/posters")).unwrap();
    std::fs::write(catalog_dir.join("media/posters/t1.webp"), b"poster").unwrap();
    std::fs::write(catalog_dir.join("media/banner.jpg"), b"banner").unwrap();
    cat.close().await;

    let result = crate::commands::catalog::sync_catalog(&pool, &catalog_dir)
        .await
        .expect("sync");
    assert!(result.ok);
    assert_eq!(result.items, 1);
    assert_eq!(result.both, 1);
    assert_eq!(result.new_items, 1);

    let row = sqlx::query(
        "SELECT title, original_title, site, year, imdb_rating, poster_path, poster_url,
                links_count, cast_json, countries_json, genres_json, backdrop_path,payload_json
         FROM f2m_items WHERE id = 't1'",
    )
    .fetch_one(&pool)
    .await
    .expect("synced row");
    assert_eq!(row.get::<String, _>("title"), "وریتی");
    assert_eq!(row.get::<String, _>("site"), "both");
    assert_eq!(row.get::<i64, _>("year"), 2026);
    assert_eq!(row.get::<i64, _>("links_count"), 1);
    let poster: Option<String> = row.get("poster_path");
    assert!(poster.unwrap_or_default().ends_with("t1.webp"));
    assert!(row.get::<String,_>("backdrop_path").ends_with("banner.jpg"));
    let payload:serde_json::Value=serde_json::from_str(&row.get::<String,_>("payload_json")).unwrap();
    assert_eq!(payload["hasDub"],true);
    assert_eq!(payload["isAnimation"],false);
    assert_eq!(row.get::<String, _>("poster_url"), "https://img/p.jpg");
    assert_eq!(row.get::<String, _>("cast_json"), "[\"Jane Doe\"]");
    assert!(row.get::<String, _>("countries_json").contains("آمریکا"));
    assert!(row.get::<String, _>("genres_json").contains("جنایی"));

    let connection = sqlx::sqlite::SqlitePoolOptions::new().connect_with(
        sqlx::sqlite::SqliteConnectOptions::new().filename(&db_path)
    ).await.unwrap();
    sqlx::query("UPDATE assets SET file_path='media/missing.jpg'")
        .execute(&connection).await.unwrap();
    connection.close().await;
    let again = crate::commands::catalog::sync_catalog(&pool, &catalog_dir)
        .await
        .expect("second sync");
    assert_eq!(again.new_items, 0);
    let paths:(String,String)=sqlx::query_as("SELECT poster_path,backdrop_path FROM f2m_items WHERE id='t1'")
        .fetch_one(&pool).await.unwrap();
    assert!(paths.0.ends_with("t1.webp"));
    assert!(paths.1.ends_with("banner.jpg"));
}

/// پایگاه‌داده‌های قدیمی جدول `f2m_items` را بدون ستون‌های `site`، `poster_url` و
/// `links_count` دارند. راه‌اندازی برنامه باید بدون خطا ستون‌ها و ایندکس‌ها را اضافه
/// کند و داده‌های قبلی حفظ شوند (رفع کرش «no such column: site»).
#[tokio::test]
async fn db_init_migrates_legacy_f2m_items_table() {
    let dir = TempDir::new("legacy-f2m");
    let db_path = db::db_path(dir.path());
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true);
    let legacy = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("legacy db");
    sqlx::raw_sql(
        "CREATE TABLE f2m_items (
            id TEXT PRIMARY KEY,
            source_url TEXT NOT NULL DEFAULT '',
            title TEXT NOT NULL DEFAULT '',
            original_title TEXT,
            kind TEXT,
            year INTEGER,
            imdb_rating REAL,
            duration TEXT,
            quality TEXT,
            status TEXT NOT NULL DEFAULT '',
            overview TEXT NOT NULL DEFAULT '',
            genres_json TEXT NOT NULL DEFAULT '[]',
            countries_json TEXT NOT NULL DEFAULT '[]',
            directors_json TEXT NOT NULL DEFAULT '[]',
            cast_json TEXT NOT NULL DEFAULT '[]',
            languages_json TEXT NOT NULL DEFAULT '[]',
            poster_id TEXT,
            poster_path TEXT,
            backdrop_path TEXT,
            trailer_path TEXT,
            images_count INTEGER NOT NULL DEFAULT 0,
            trailers_count INTEGER NOT NULL DEFAULT 0,
            payload_json TEXT NOT NULL DEFAULT '{}',
            updated_at TEXT,
            scraped_at TEXT,
            imported_at INTEGER NOT NULL
        );
        INSERT INTO f2m_items (id, title, year, imported_at)
        VALUES ('old-1', 'Old Title', 2020, 1);",
    )
    .execute(&legacy)
    .await
    .expect("legacy schema");
    legacy.close().await;

    let pool = pool_for(&dir).await;
    let cols: Vec<String> = sqlx::query("PRAGMA table_info('f2m_items')")
        .fetch_all(&pool)
        .await
        .expect("table info")
        .iter()
        .map(|row| row.get::<String, _>("name"))
        .collect();
    for col in ["site", "poster_url", "links_count"] {
        assert!(cols.iter().any(|c| c == col), "missing column {col}");
    }
    let row = sqlx::query("SELECT title, site, links_count FROM f2m_items WHERE id = 'old-1'")
        .fetch_one(&pool)
        .await
        .expect("legacy row kept");
    assert_eq!(row.get::<String, _>("title"), "Old Title");
    assert_eq!(row.get::<String, _>("site"), "f2m");
    assert_eq!(row.get::<i64, _>("links_count"), 0);
    let indexes: Vec<String> = sqlx::query(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx_f2m_items_%'",
    )
    .fetch_all(&pool)
    .await
    .expect("indexes")
    .iter()
    .map(|row| row.get::<String, _>("name"))
    .collect();
    for idx in [
        "idx_f2m_items_site_year",
        "idx_f2m_items_rating",
        "idx_f2m_items_title",
    ] {
        assert!(indexes.iter().any(|i| i == idx), "missing index {idx}");
    }
}

#[test]
fn stale_status_does_not_claim_unrelated_process() {
    let dir = TempDir::new("stale-status");
    let status = serde_json::json!({"state": "running", "pid": std::process::id()});
    std::fs::write(dir.path().join("catalog_status.json"), status.to_string()).unwrap();
    assert_eq!(crate::commands::catalog::status_pid(dir.path()), None);
    assert_eq!(crate::commands::catalog::active_catalog_pid(dir.path()), None);
}

#[test]
fn pid_alive_checks_real_process() {
    assert!(crate::commands::catalog::pid_alive(std::process::id()));
    assert!(!crate::commands::catalog::pid_alive(999_999));
}

#[tokio::test]
async fn persist_library_preserves_relations_and_extension_queue() {
    let dir = TempDir::new("persist-relations");
    let pool = pool_for(&dir).await;

    let mut item = sample_item("rel1", "Dune");
    item.seasons = vec![SeasonInfo {
        season_number: 1,
        episode_count: 12,
        folder_name: Some("Season 01".to_string()),
        episode_files: Some((1..=12).map(|i| format!("{:02}.mp4", i)).collect()),
        folder_path: None,
    }];
    item.cast = vec![CastMember {
        name: "Timothée Chalamet".to_string(),
        character: Some("Paul".to_string()),
    }];
    media::persist_library(&pool, &[item.clone()]).await.unwrap();
    sqlx::query("INSERT INTO extension_queue (media_id, season_number, status, added_at) VALUES (?,?,?,?)")
        .bind("rel1")
        .bind(1i64)
        .bind("pending")
        .bind(1i64)
        .execute(&pool)
        .await
        .unwrap();

    // به‌روزرسانی همان رکورد (بدون حذف ردیف)
    let mut updated = item.clone();
    updated.title = "Dune Part Two".to_string();
    updated.overview = "توضیح تازه".to_string();
    let saved = media::persist_library(&pool, &[updated]).await.unwrap();
    assert_eq!(saved, 1);

    let seasons: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM seasons WHERE media_id = 'rel1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let cast: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_cast WHERE media_id = 'rel1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM extension_queue WHERE media_id = 'rel1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(seasons, 1, "season relation must survive persist_library");
    assert_eq!(cast, 1, "cast relation must survive persist_library");
    assert_eq!(queued, 1, "extension_queue must not be cascade-deleted");
}

#[tokio::test]
async fn concurrent_reservations_allow_only_one_for_same_volume() {
    let dir = TempDir::new("reserve");
    let pool = pool_for(&dir).await;
    let gib: u64 = 1_073_741_824;
    let free = 100 * gib;
    let size = 60 * gib;

    let a = drives::reserve_job_inner(&pool, "m1", "d1", "e:", size, 200 * gib, free, free);
    let b = drives::reserve_job_inner(&pool, "m2", "d2", "e:", size, 200 * gib, free, free);
    let (ra, rb) = tokio::join!(a, b);
    let successes = [ra.is_ok(), rb.is_ok()].iter().filter(|ok| **ok).count();
    assert_eq!(successes, 1, "only one reservation must succeed: {:?} {:?}", ra, rb);
    let reserved = drives::reserved_by_volume(&pool).await.unwrap();
    assert_eq!(reserved.get("e:").copied(), Some(size));
}

#[tokio::test]
async fn reservations_are_counted_once_across_two_roots_on_same_volume() {
    let dir = TempDir::new("reserve-two-roots");
    let pool = pool_for(&dir).await;
    let gib: u64 = 1_073_741_824;
    let first = drives::reserve_job_inner(&pool, "m1", "d1", "e:", 40 * gib, 200 * gib, 100 * gib, 100 * gib)
        .await
        .unwrap();
    assert!(!first.is_empty());
    // ریشه دوم همان Volume: رزرو قبلی باید لحاظ شود (40+60+6=106 > 100)
    let second = drives::reserve_job_inner(&pool, "m2", "d2", "e:", 60 * gib, 200 * gib, 100 * gib, 100 * gib).await;
    assert!(second.is_err(), "second root must see first root's reservation");
}

#[test]
fn capacity_model_matches_required_examples() {
    let gib: u64 = 1_073_741_824;
    // دو مقصد 2000 و 4000 GiB با مصرف 1200 و 2000 و ورودی 100 GiB → 65% و 52.5%
    let fill_a = drives::predicted_fill_percent(2000 * gib, 800 * gib, 0, 100 * gib);
    let fill_b = drives::predicted_fill_percent(4000 * gib, 2000 * gib, 0, 100 * gib);
    assert!((fill_a - 65.0).abs() < 0.001, "fill_a={fill_a}");
    assert!((fill_b - 52.5).abs() < 0.001, "fill_b={fill_b}");
    assert!(fill_b < fill_a);

    // ورودی 2.69 GiB روی هارد با 0.723 GiB آزاد: حتی با ترجیح کشور/انتخاب دستی رد می‌شود.
    let required = (2.69 * gib as f64) as u64;
    let free = (0.723 * gib as f64) as u64;
    let margin = drives::safety_margin_bytes(required);
    assert!(!drives::core_accepts(free, free, 0, required, margin));

    // حاشیه امن: بزرگ‌ترِ ۵ GiB و ۱۰٪ با گرد رو به بالا
    assert_eq!(drives::safety_margin_bytes(1), 5 * gib);
    assert_eq!(drives::safety_margin_bytes(0), 5 * gib);
    assert_eq!(drives::safety_margin_bytes(100 * gib), 10 * gib);
    // ۱۰٪ از 61 GiB = 6.1 GiB با گرد رو به بالا در سطح بایت
    let expected_61 = (61 * gib) / 10 + if (61 * gib) % 10 == 0 { 0 } else { 1 };
    assert_eq!(drives::safety_margin_bytes(61 * gib), expected_61);
    assert!(drives::safety_margin_bytes(61 * gib) > 6 * gib);
}

#[tokio::test]
async fn destination_evaluation_reports_reasons_and_manual_filter() {
    let dir = TempDir::new("eval");
    let pool = pool_for(&dir).await;
    // drive root does not exist → offline with clear reason
    let missing = drive("d-missing", &dir.path().join("not-there"), vec![]);
    let repo_item = sample_item("m1", "Dune");
    let evals = drives::evaluate_destinations(
        &repo_item,
        std::slice::from_ref(&missing),
        &std::collections::HashMap::new(),
        None,
        None,
    );
    assert_eq!(evals.len(), 1);
    assert!(!evals[0].online);
    assert!(!evals[0].eligible);
    assert!(evals[0].reason.contains("آفلاین"));

    // manual drive that exists but wrong category → rejected with reason
    let target = drive("d-target", dir.path(), vec![DriveCategoryKey::Series]);
    let mut manual_item = repo_item.clone();
    manual_item.media_files = Some(MediaFileMeta {
        total_size_bytes: Some(1024),
        ..Default::default()
    });
    let evals = drives::evaluate_destinations(
        &manual_item,
        std::slice::from_ref(&target),
        &std::collections::HashMap::new(),
        Some("d-target"),
        None,
    );
    assert!(!evals[0].eligible);
    assert!(evals[0].reason.contains("دسته"));
    let _ = pool;
}


#[tokio::test]
async fn saving_partial_library_does_not_shrink_archive() {
    let dir = TempDir::new("partial-save");
    let pool = pool_for(&dir).await;

    let mut a = sample_item("keep-a", "فیلم اول");
    a.seasons = vec![SeasonInfo {
        season_number: 1,
        episode_count: 12,
        folder_name: Some("Season 01".to_string()),
        episode_files: Some((1..=12).map(|i| format!("{:02}.mp4", i)).collect()),
        folder_path: None,
    }];
    let b = sample_item("keep-b", "فیلم دوم");
    let mut c = sample_item("keep-c", "فیلم سوم");
    c.cast = vec![CastMember {
        name: "بازیگر نمونه".to_string(),
        character: Some("نقش".to_string()),
    }];
    media::persist_library(&pool, &[a.clone(), b.clone(), c.clone()])
        .await
        .unwrap();
    sqlx::query("INSERT INTO extension_queue (media_id, season_number, status, added_at) VALUES (?,?,?,?)")
        .bind("keep-a")
        .bind(1i64)
        .bind("pending")
        .bind(1i64)
        .execute(&pool)
        .await
        .unwrap();

    // فقط یک اثر اصلاح و ذخیره می‌شود؛ ورودی ناقص است.
    let mut edited = a.clone();
    edited.title = "فیلم اول (اصلاح‌شده)".to_string();
    edited.overview = "توضیح تازه".to_string();
    let saved = media::persist_library(&pool, &[edited.clone()]).await.unwrap();
    assert_eq!(saved, 1);

    let after = media::fetch_library(&pool).await.unwrap();
    assert_eq!(after.len(), 3, "ذخیره بخشی نباید آرشیو را کوچک کند");
    let got_b = after.iter().find(|item| item.id == "keep-b").expect("فیلم دوم باید بماند");
    assert_eq!(got_b.title, "فیلم دوم");
    let got_c = after.iter().find(|item| item.id == "keep-c").expect("فیلم سوم باید بماند");
    assert_eq!(got_c.cast.len(), 1, "بازیگر فیلم ذخیره‌نشده باید بماند");
    let got_a = after.iter().find(|item| item.id == "keep-a").unwrap();
    assert_eq!(got_a.title, "فیلم اول (اصلاح‌شده)");
    assert_eq!(got_a.seasons.len(), 1);
    assert_eq!(got_a.seasons[0].episode_count, 12);

    // ذخیره لیست خالی نیز مجوز حذف نیست.
    media::persist_library(&pool, &[]).await.unwrap();
    assert_eq!(media::fetch_library(&pool).await.unwrap().len(), 3);

    let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM extension_queue WHERE media_id = 'keep-a'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(queued, 1, "صف افزونه باید بماند");
}

#[tokio::test]
async fn saving_158_of_10000_preserves_other_rows_and_relations() {
    let dir = TempDir::new("partial-10k");
    let pool = pool_for(&dir).await;

    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 10000)
         INSERT INTO media_items
            (id, media_type, title, year, rating, director, genres_json, countries_json,
             overview, poster_url, trailer_url, organization_status, episodes_count,
             seasons_count, custom_order, created_at)
         SELECT printf('bulk-%05d', x), 'movie', printf('عنوان %05d', x), 2024, 7.5, '',
                '[]', '[]', 'خلاصه', '', '', 'ready', 0, 0, x, 1700000000000
         FROM cnt",
    )
    .execute(&pool)
    .await
    .expect("درج ۱۰٬۰۰۰ عنوان آزمایشی");

    sqlx::query("INSERT INTO seasons (media_id, season_number, episode_count, folder_name, episode_files_json) VALUES ('bulk-09000', 1, 12, 'Season 01', '[\"01.mp4\"]')")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO actors (id, name, created_at) VALUES ('actor-bulk', 'بازیگر پایه', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO media_cast (media_id, actor_id, character_name, cast_order) VALUES ('bulk-09000', 'actor-bulk', 'نقش', 0)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO extension_queue (media_id, season_number, status, added_at) VALUES ('bulk-09000', 1, 'pending', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO actors (id, name, created_at) VALUES ('actor-edit', 'بازیگر ویرایشی', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO media_cast (media_id, actor_id, character_name, cast_order) VALUES ('bulk-00001', 'actor-edit', 'نقش', 0)")
        .execute(&pool)
        .await
        .unwrap();

    let all = media::fetch_library(&pool).await.unwrap();
    assert_eq!(all.len(), 10000);

    // ۱۵۸ عنوان اول اصلاح می‌شوند؛ ۹٬۸۴۲ عنوان دیگر در ورودی نیستند.
    let mut edited: Vec<MediaItem> = all.iter().take(158).cloned().collect();
    for item in edited.iter_mut() {
        item.title = format!("ویرایش‌شده {}", item.id);
        item.overview = "توضیح اصلاح‌شده".to_string();
    }
    let dirty_guard = all
        .iter()
        .filter(|item| item.id == "bulk-00001")
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(dirty_guard.len(), 1);
    let saved = media::persist_library(&pool, &edited).await.unwrap();
    assert_eq!(saved, 158);

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 10000, "تعداد کل عنوان‌ها باید ۱۰٬۰۰۰ بماند");
    let edited_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items WHERE title LIKE 'ویرایش‌شده %'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let untouched_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items WHERE title LIKE 'عنوان %'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(edited_count, 158);
    assert_eq!(untouched_count, 9842, "۹٬۸۴۲ عنوان دیگر نباید تغییر کنند");

    // رکورد ویرایش‌نشده با روابطش دست‌نخورده است.
    let untouched_relations = media::load_item(&pool, "bulk-09000").await.unwrap();
    assert_eq!(untouched_relations.title, "عنوان 09000");
    assert_eq!(untouched_relations.seasons.len(), 1);
    assert_eq!(untouched_relations.seasons[0].episode_count, 12);
    assert_eq!(untouched_relations.cast.len(), 1);
    assert_eq!(untouched_relations.cast[0].name, "بازیگر پایه");
    let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM extension_queue WHERE media_id = 'bulk-09000'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(queued, 1);

    // رکورد ویرایش‌شده نیز روابطش را حفظ کرده است.
    let edited_relations = media::load_item(&pool, "bulk-00001").await.unwrap();
    assert_eq!(edited_relations.title, "ویرایش‌شده bulk-00001");
    assert_eq!(edited_relations.cast.len(), 1);
    assert_eq!(edited_relations.cast[0].name, "بازیگر ویرایشی");
}


fn make_real_video(path: &Path, seconds: u32) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("ساخت پوشه ویدئو");
    }
    let _ = std::fs::remove_file(path);
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("color=c=black:s=160x120:d={}", seconds),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(path)
        .status()
        .expect("اجرای ffmpeg برای ساخت ویدئوی واقعی");
    assert!(status.success(), "ffmpeg نتوانست ویدئوی آزمایشی بسازد");
    assert!(std::fs::metadata(path).unwrap().len() > 0);
}

#[tokio::test]
async fn real_video_with_wrong_name_from_scan_to_playback_blocks_episode_as_trailer() {
    let dir = TempDir::new("real-video-playback");
    let pool = pool_for(&dir).await;
    let series_root = dir.path().join("Zakhm Kari");
    let season = series_root.join("Season 01");
    // فایل‌های واقعی mp4 با نام قسمت
    make_real_video(&season.join("01.mp4"), 1);
    make_real_video(&season.join("02.mp4"), 1);

    let scan = scanner::scan_folder_impl(&series_root).expect("اسکن پوشه سریال");
    assert_eq!(scan.kind, "series_folder");
    assert_eq!(scan.episodes_count, Some(2));
    assert!(scan.trailer_files.is_empty(), "قسمت‌ها نباید تریلر باشند");
    assert!(scan
        .files
        .iter()
        .all(|file| file.role != "trailer"));

    // ساخت اثر از نتیجه اسکن با ارجاع اشتباه قدیمی: trailer_path = Season 01/01.mp4
    let mut item = sample_item("zk-series", &scan.title);
    item.media_type = MediaType::Series;
    item.source_path = Some(scan.source_path.clone());
    item.seasons = scan.seasons.clone();
    item.seasons_count = scan.seasons_count.map(|v| v as i64);
    item.episodes_count = scan.episodes_count.map(|v| v as i64);
    item.media_files = Some(MediaFileMeta {
        primary_file_name: Some("01.mp4".to_string()),
        source_path_hint: Some(scan.source_path.clone()),
        trailer_path: Some(season.join("01.mp4").to_string_lossy().to_string()),
        ..Default::default()
    });
    item.cast.clear();
    media::persist_library(&pool, &[item.clone()]).await.unwrap();

    let loaded = media::load_item(&pool, "zk-series").await.unwrap();
    let sources = crate::commands::playback::collect_sources(&loaded, None);
    assert!(
        sources.trailer_path.is_none(),
        "قسمت 01.mp4 هرگز نباید به‌جای تریلر پخش شود"
    );
    assert!(sources.trailer_blocked);
    assert!(sources
        .trailer_block_reason
        .as_deref()
        .unwrap_or("")
        .contains("مسدود"));
    assert!(sources.movie_path.is_some(), "پخش مستقل قسمت باید ممکن باشد");

    // اکنون تریلر واقعی ۲ ثانیه‌ای به پوشه اضافه می‌شود.
    make_real_video(&series_root.join("trailer.mp4"), 2);
    let rescan = scanner::scan_folder_impl(&series_root).expect("اسکن دوم");
    assert_eq!(rescan.episodes_count, Some(2));
    assert!(rescan.trailer_files.iter().any(|name| name == "trailer.mp4"));

    let mut updated = loaded.clone();
    updated.media_files = Some(MediaFileMeta {
        primary_file_name: Some("01.mp4".to_string()),
        source_path_hint: Some(rescan.source_path.clone()),
        trailer_path: Some(series_root.join("trailer.mp4").to_string_lossy().to_string()),
        ..Default::default()
    });
    media::persist_library(&pool, &[updated]).await.unwrap();
    let reloaded = media::load_item(&pool, "zk-series").await.unwrap();
    let good = crate::commands::playback::collect_sources(&reloaded, None);
    assert!(!good.trailer_blocked);
    assert_eq!(
        good.trailer_path.as_deref(),
        Some(series_root.join("trailer.mp4").to_string_lossy().as_ref())
    );
    assert!(good.movie_path.is_some());
}

#[test]
fn intelligence_scanner_preserves_numeric_titles() {
    for (name,title,year) in [
        ("1917.2019.1080p.BluRay.x265.mkv","1917",2019),
        ("1984.1984.BluRay.mkv","1984",1984),
        ("2012.2009.mkv","2012",2009),
        ("2001.A.Space.Odyssey.1968.mkv","2001 A Space Odyssey",1968),
        ("Blade.Runner.2049.2017.mkv","Blade Runner 2049",2017),
    ] { assert_eq!(scanner::clean_media_title(name),(title.into(),Some(year))); }
}

#[tokio::test]
async fn intelligence_provider_is_kind_scoped_and_never_chooses_arbitrary_releases() {
    let dir = TempDir::new("kind-scope");
    let pool = pool_for(&dir).await;
    let mut movie = sample_item("film", "Fargo");
    movie.tmdb_id = Some(42);
    media::upsert_item(&pool,&movie).await.unwrap();
    assert_eq!(media::find_matching_id(&pool,"Fargo",movie.year,"series",Some(42)).await.unwrap(),None);
    assert_eq!(media::find_matching_id(&pool,"Fargo",movie.year,"movie",Some(43)).await.unwrap(),None);
    let mut tv = movie.clone();
    tv.id = "show".into();
    tv.media_type = MediaType::Series;
    assert_eq!(media::upsert_item(&pool,&tv).await.unwrap(),"show");
    let mut variant = movie.clone();
    variant.id = "uhd".into();
    variant.source_path = Some(dir.path().join("UHD.mkv").to_string_lossy().into());
    assert_eq!(media::upsert_item(&pool,&variant).await.unwrap(),"uhd");
    assert_eq!(media::find_matching_id(&pool,"Fargo",movie.year,"movie",Some(42)).await.unwrap(),None);
    assert_eq!(media::find_matching_id(&pool,"Fargo",tv.year,"tv",Some(42)).await.unwrap(),Some("show".into()));
    pool.close().await;
}

#[tokio::test]
async fn intelligence_multi_episode_sqlite_roundtrip() {
    let dir=TempDir::new("multiple-episodes");
    let pool=pool_for(&dir).await;
    let mut show=sample_item("org-multi","News");
    show.media_type=MediaType::Series;
    show.episode_number=Some(1);
    show.episode_numbers=Some(vec![1,2,3]);
    show.episode_date=Some("2024-02-29".into());
    media::upsert_item(&pool,&show).await.unwrap();
    pool.close().await;
    let reopened=pool_for(&dir).await;
    let stored=media::load_item(&reopened,&show.id).await.unwrap();
    assert_eq!(stored.episode_numbers,show.episode_numbers);
    assert_eq!(stored.episode_date,show.episode_date);
    reopened.close().await;
}

#[tokio::test]
async fn intelligence_reimport_preserves_original_id_and_distinct_providers() {
    let dir = TempDir::new("repeat");
    let pool = pool_for(&dir).await;
    let mut item = sample_item("stable","Movie");
    item.tmdb_id = Some(1);
    media::persist_library(&pool,&[item.clone()]).await.unwrap();
    item.id = "later".into();
    media::persist_library(&pool,&[item.clone(),item.clone()]).await.unwrap();
    let rows = media::fetch_library(&pool).await.unwrap();
    assert_eq!(rows.len(),1);
    assert_eq!(rows[0].id,"stable");
    item.tmdb_id = Some(2);
    assert_eq!(media::upsert_item(&pool,&item).await.unwrap(),"later");
    assert_eq!(media::fetch_library(&pool).await.unwrap().len(),2);
    pool.close().await;
}


#[tokio::test]
async fn persist_library_applies_shared_animation_and_country_rules() {
    let dir = TempDir::new("classify");
    let pool = pool_for(&dir).await;

    let mut movie = sample_item("anim-movie", "Toy Story 3");
    movie.genres = vec!["انیمیشن".to_string()];
    let mut series = sample_item("anim-series", "Naruto");
    series.media_type = MediaType::Series;
    series.genres = vec!["Anime".to_string()];
    let mut broken = sample_item("anim-broken", "Cars");
    broken.animation_format = Some(AnimationFormat::Movie);
    let mut plain = sample_item("plain", "Drama");
    plain.genres = vec!["درام".to_string()];
    plain.countries = vec!["بریتانیا".to_string(), "South Africa".to_string()];

    media::persist_library(&pool, &[movie, series, broken, plain])
        .await
        .unwrap();
    let rows: HashMap<String, MediaItem> = media::fetch_library(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect();
    assert_eq!(rows["anim-movie"].media_type, MediaType::Animation);
    assert_eq!(rows["anim-movie"].animation_format, Some(AnimationFormat::Movie));
    assert_eq!(rows["anim-series"].media_type, MediaType::Animation);
    assert_eq!(rows["anim-series"].animation_format, Some(AnimationFormat::Series));
    assert_eq!(rows["anim-broken"].media_type, MediaType::Animation);
    assert_eq!(rows["anim-broken"].animation_format, Some(AnimationFormat::Movie));
    assert_eq!(rows["plain"].media_type, MediaType::Movie);
    assert_eq!(rows["plain"].animation_format, None);
    assert_eq!(rows["plain"].countries, vec!["انگلستان", "آفریقای جنوبی"]);
    pool.close().await;
}

#[test]
fn animation_genre_evidence_supports_persian_and_english_terms() {
    for term in [
        "انیمیشن",
        "پویانمایی",
        "کارتون",
        "انیمه",
        "Animation",
        "Animated",
        "Cartoon",
        "Anime",
    ] {
        assert!(
            media::is_animation_genre(&[term.to_string()]),
            "genre {term} must mark animation"
        );
    }
    for term in ["انیمه", "Anime", "anime"] {
        assert!(
            media::is_anime_genre(&[term.to_string()]),
            "genre {term} must mark anime"
        );
    }
    for term in ["انیمیشن", "پویانمایی", "کارتون", "Animation", "Cartoon"] {
        assert!(
            !media::is_anime_genre(&[term.to_string()]),
            "genre {term} alone must not mark anime"
        );
    }
    assert!(!media::is_animation_genre(&["درام".to_string()]));
}

#[tokio::test]
async fn persist_library_covers_six_media_classes_from_structured_evidence() {
    let dir = TempDir::new("six-classes");
    let pool = pool_for(&dir).await;

    let mut live_movie = sample_item("live-movie", "Japanese Drama");
    live_movie.genres = vec!["درام".to_string()];
    live_movie.countries = vec!["ژاپن".to_string()];

    let mut live_series = sample_item("live-series", "Japanese Show");
    live_series.media_type = MediaType::Series;
    live_series.genres = vec!["درام".to_string()];
    live_series.countries = vec!["ژاپن".to_string()];

    let mut animated_movie = sample_item("anim-movie", "Pixar Film");
    animated_movie.genres = vec!["پویانمایی".to_string()];
    animated_movie.countries = vec!["ژاپن".to_string()];

    let mut animated_series = sample_item("anim-series", "Cartoon Show");
    animated_series.media_type = MediaType::Series;
    animated_series.genres = vec!["Cartoon".to_string()];

    let mut anime_movie = sample_item("anime-movie", "Anime Film");
    anime_movie.genres = vec!["انیمه".to_string()];

    let mut anime_series = sample_item("anime-series", "Anime Show");
    anime_series.media_type = MediaType::Series;
    anime_series.genres = vec!["Anime".to_string()];

    let mut title_only = sample_item("title-only", "انیمه ناروتو");
    title_only.genres = vec!["درام".to_string()];
    title_only.overview = "an anime about ninjas".to_string();

    media::persist_library(
        &pool,
        &[
            live_movie,
            live_series,
            animated_movie,
            animated_series,
            anime_movie,
            anime_series,
            title_only,
        ],
    )
    .await
    .unwrap();
    let rows: HashMap<String, MediaItem> = media::fetch_library(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect();

    assert_eq!(rows["live-movie"].media_type, MediaType::Movie);
    assert_eq!(rows["live-movie"].animation_format, None);
    assert!(!rows["live-movie"].is_anime);
    assert_eq!(rows["live-movie"].media_kind(), MediaKind::LiveActionMovie);

    assert_eq!(rows["live-series"].media_type, MediaType::Series);
    assert!(!rows["live-series"].is_anime);
    assert_eq!(rows["live-series"].media_kind(), MediaKind::LiveActionSeries);

    assert_eq!(rows["anim-movie"].media_type, MediaType::Animation);
    assert_eq!(rows["anim-movie"].animation_format, Some(AnimationFormat::Movie));
    assert!(!rows["anim-movie"].is_anime, "Japan alone must not imply anime");
    assert_eq!(rows["anim-movie"].media_kind(), MediaKind::AnimatedMovie);

    assert_eq!(rows["anim-series"].media_type, MediaType::Animation);
    assert_eq!(rows["anim-series"].animation_format, Some(AnimationFormat::Series));
    assert!(!rows["anim-series"].is_anime);
    assert_eq!(rows["anim-series"].media_kind(), MediaKind::AnimatedSeries);

    assert_eq!(rows["anime-movie"].media_type, MediaType::Animation);
    assert_eq!(rows["anime-movie"].animation_format, Some(AnimationFormat::Movie));
    assert!(rows["anime-movie"].is_anime);
    assert_eq!(rows["anime-movie"].media_kind(), MediaKind::AnimeMovie);

    assert_eq!(rows["anime-series"].media_type, MediaType::Animation);
    assert_eq!(rows["anime-series"].animation_format, Some(AnimationFormat::Series));
    assert!(rows["anime-series"].is_anime);
    assert_eq!(rows["anime-series"].media_kind(), MediaKind::AnimeSeries);

    assert_eq!(
        rows["title-only"].media_type,
        MediaType::Movie,
        "title and plot keywords alone must not classify animation or anime"
    );
    assert!(!rows["title-only"].is_anime);
    pool.close().await;
}

#[tokio::test]
async fn animation_and_anime_are_sticky_without_downgrade_but_manual_override_wins() {
    let dir = TempDir::new("sticky");
    let pool = pool_for(&dir).await;

    let mut anime = sample_item("sticky-anime", "Naruto");
    anime.media_type = MediaType::Series;
    anime.genres = vec!["انیمه".to_string()];
    media::persist_library(&pool, &[anime.clone()]).await.unwrap();

    // A rescan with missing genres must not erase the verified anime classification.
    let mut stale = anime.clone();
    stale.media_type = MediaType::Movie;
    stale.animation_format = None;
    stale.is_anime = false;
    stale.genres = Vec::new();
    media::persist_library(&pool, &[stale.clone()]).await.unwrap();
    let stored = media::load_item(&pool, "sticky-anime").await.unwrap();
    assert_eq!(stored.media_type, MediaType::Animation);
    assert_eq!(stored.animation_format, Some(AnimationFormat::Series));
    assert!(stored.is_anime);
    assert_eq!(stored.media_kind(), MediaKind::AnimeSeries);

    // Even the upsert path keeps the existing animation classification.
    media::upsert_item(&pool, &stale).await.unwrap();
    let stored = media::load_item(&pool, "sticky-anime").await.unwrap();
    assert_eq!(stored.media_type, MediaType::Animation);
    assert!(stored.is_anime);

    // A manual correction is persisted and outranks the animation genre evidence.
    let mut corrected = sample_item("manual-anime", "Toy Story");
    corrected.genres = vec!["انیمیشن".to_string()];
    corrected.classification_override = Some(MediaKind::LiveActionMovie);
    media::persist_library(&pool, &[corrected]).await.unwrap();
    let stored = media::load_item(&pool, "manual-anime").await.unwrap();
    assert_eq!(stored.media_type, MediaType::Movie);
    assert_eq!(stored.animation_format, None);
    assert!(!stored.is_anime);
    assert_eq!(stored.classification_override, Some(MediaKind::LiveActionMovie));

    // Later saves without the override field still respect the stored override.
    let mut refreshed = sample_item("manual-anime", "Toy Story");
    refreshed.genres = vec!["انیمیشن".to_string()];
    media::persist_library(&pool, &[refreshed]).await.unwrap();
    let stored = media::load_item(&pool, "manual-anime").await.unwrap();
    assert_eq!(stored.media_type, MediaType::Movie);
    assert_eq!(stored.classification_override, Some(MediaKind::LiveActionMovie));

    // Manual anime override wins over live-action genres.
    let mut forced_anime = sample_item("manual-anime-force", "Show");
    forced_anime.genres = vec!["درام".to_string()];
    forced_anime.classification_override = Some(MediaKind::AnimeSeries);
    media::persist_library(&pool, &[forced_anime]).await.unwrap();
    let stored = media::load_item(&pool, "manual-anime-force").await.unwrap();
    assert_eq!(stored.media_type, MediaType::Animation);
    assert_eq!(stored.animation_format, Some(AnimationFormat::Series));
    assert!(stored.is_anime);
    pool.close().await;
}

#[test]
fn iran_inference_requires_production_evidence() {
    assert!(!crate::commands::media::has_iran_country_evidence(
        "Foreign Film",
        Some("Foreign Film"),
        "یک مأمور آمریکایی به ایران سفر می‌کند."
    ));
    assert!(crate::commands::media::has_iran_country_evidence(
        "Sample",
        Some("Sample"),
        "سریال جدید ایرانی محصول نمایش خانگی"
    ));
    assert!(crate::commands::media::has_iran_country_evidence(
        "ایرانی یک تصادف ساده",
        None,
        ""
    ));
    assert!(!crate::commands::media::has_iran_country_evidence(
        "Foreign Film",
        Some("Foreign Film"),
        "داستان در کشور ایران رخ می‌دهد"
    ));
}
