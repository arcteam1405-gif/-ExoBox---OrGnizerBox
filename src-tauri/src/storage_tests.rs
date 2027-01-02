//! تست‌های یکپارچه سیستم ذخیره‌سازی و انتقال (بدون پنجره Tauri).
//! همه تست‌ها روی پوشه موقت و پایگاه‌داده آزمایشی اجرا می‌شوند.

use std::path::{Path, PathBuf};

use sqlx::{Row, SqlitePool};

use crate::db;

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "cinematec-storage-test-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&path).expect("ساخت پوشه موقت");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// ساخت پایگاه‌داده آزمایشی مشابه نسخه 1.1.9 (اسکیمای قدیمی بدون ستون‌های مسیر)
/// در حالت WAL با داده‌های انبوه. اتصال برگشتی باید تا پایان آزمون بسته شود.
pub async fn create_legacy_119_db(dir: &TempDir, titles: i64) -> SqlitePool {
    let legacy_path = dir.path().join(db::DB_FILE_NAME);
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&legacy_path)
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
    let legacy = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("ساخت پایگاه‌داده قدیمی 1.1.9");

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
        CREATE TABLE actors (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            original_name TEXT,
            photo_path_or_url TEXT NOT NULL DEFAULT '',
            bio TEXT NOT NULL DEFAULT '',
            nationality TEXT DEFAULT '',
            tmdb_person_id INTEGER,
            custom_order INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE media_cast (
            media_id TEXT NOT NULL,
            actor_id TEXT NOT NULL,
            character_name TEXT,
            cast_order INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (media_id, actor_id)
        );
        "#,
    )
    .execute(&legacy)
    .await
    .expect("اجرای اسکیمای قدیمی");

    // خاموش‌کردن checkpoint خودکار تا داده‌های واردشده داخل فایل -wal بمانند.
    sqlx::raw_sql("PRAGMA wal_autocheckpoint = 0")
        .execute(&legacy)
        .await
        .unwrap();
    sqlx::raw_sql(
        r#"
        INSERT INTO storage_drives (id, name, root_path, capacity_bytes, used_bytes, created_at)
        VALUES ('d1', 'Archive 1', 'E:\Archive', 1000000000000, 100, 1);
        "#,
    )
    .execute(&legacy)
    .await
    .unwrap();

    for chunk_start in (1..=titles).step_by(2500) {
        let chunk_end = (chunk_start + 2499).min(titles);
        sqlx::raw_sql(&format!(
            r#"
            WITH RECURSIVE n(i) AS (SELECT {chunk_start} UNION ALL SELECT i+1 FROM n WHERE i < {chunk_end})
            INSERT INTO media_items (id, media_type, title, custom_order, created_at, drive_id, organization_status)
            SELECT 'm'||i, 'series', 'Title '||i, i, 1700000000000,
                   CASE WHEN i % 2 = 0 THEN 'd1' ELSE NULL END, 'moved' FROM n;
            "#
        ))
        .execute(&legacy)
        .await
        .unwrap();
    }
    let actors = 1000.min(titles);
    sqlx::raw_sql(&format!(
        r#"
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < {titles})
        INSERT INTO seasons (media_id, season_number, episode_count, episode_files_json)
        SELECT 'm'||i, 1, 10, '["01.mkv"]' FROM n;
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < {half})
        INSERT INTO seasons (media_id, season_number, episode_count)
        SELECT 'm'||i, 2, 8 FROM n;
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < {actors})
        INSERT INTO actors (id, name, created_at) SELECT 'a'||i, 'Actor '||i, 1 FROM n;
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < {titles})
        INSERT INTO media_cast (media_id, actor_id, character_name, cast_order)
        SELECT 'm'||i, 'a'||((i % {actors}) + 1), 'Role '||i, 0 FROM n;
        "#,
        half = titles / 2,
    ))
    .execute(&legacy)
    .await
    .unwrap();

    legacy
}

async fn count_table(pool: &SqlitePool, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap_or(-1)
}

#[tokio::test]
async fn backup_before_migration_captures_wal_and_is_not_duplicated() {
    let dir = TempDir::new("backup-wal");
    let writer = create_legacy_119_db(&dir, 10_000).await;
    assert_eq!(count_table(&writer, "media_items").await, 10_000);

    let wal = dir.path().join(format!("{}-wal", db::DB_FILE_NAME));
    let wal_len = std::fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
    assert!(wal_len > 0, "داده‌های تازه باید در فایل -wal باشند");

    // پایگاه‌داده در حالت WAL و با اتصال نویسنده باز است؛ بکاپ باید کل داده را بگیرد.
    let pool = db::init(dir.path())
        .await
        .expect("ارتقای پایگاه‌داده 1.1.9");
    let backups = db::backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1, "پیش از ارتقا باید یک بکاپ ساخته شود");
    let meta = &backups[0];
    assert_eq!(meta.reason, "pre-migration");
    assert_eq!(meta.from_schema_version, 0);
    assert_eq!(meta.to_schema_version, db::SCHEMA_VERSION);
    assert!(meta.integrity_ok && meta.foreign_key_ok, "بکاپ باید سالم باشد");
    assert_eq!(meta.media_items, 10_000, "بکاپ WAL باید همه عنوان‌ها را داشته باشد");
    assert!(meta.size_bytes > 0 && meta.sha256.len() == 64);

    let version: i32 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version, db::SCHEMA_VERSION);

    pool.close().await;
    writer.close().await;

    // اجرای دوباره برنامه نباید بکاپ تکراری بسازد.
    let pool2 = db::init(dir.path()).await.expect("init دوم");
    assert_eq!(
        db::backup::list_backups(dir.path()).len(),
        1,
        "اجرای بعدی بدون ارتقای اسکیما نباید بکاپ تکراری بسازد"
    );
    assert_eq!(count_table(&pool2, "media_items").await, 10_000);
    assert_eq!(count_table(&pool2, "seasons").await, 15_000);
    assert_eq!(count_table(&pool2, "media_cast").await, 10_000);
}

#[tokio::test]
async fn failed_migration_restores_backup_with_integrity_and_foreign_keys() {
    let dir = TempDir::new("backup-restore");
    let writer = create_legacy_119_db(&dir, 10_000).await;
    writer.close().await;

    // شبیه‌سازی شکست وسط Migration.
    let failed = db::init_with_options(
        dir.path(),
        db::InitOptions {
            simulate_migration_failure: true,
            db_file_name: None,
        },
    )
    .await;
    assert!(failed.is_err(), "Migration شبیه‌سازی‌شده باید شکست بخورد");

    let backups = db::backup::list_backups(dir.path());
    assert!(!backups.is_empty());
    let meta = backups[0].clone();
    assert!(meta.integrity_ok && meta.foreign_key_ok);
    assert_eq!(meta.media_items, 10_000);

    let db_file = dir.path().join(db::DB_FILE_NAME);
    let (_, _, count_before) = db::backup::verify_db_file(&db_file).await.unwrap();
    assert_eq!(count_before, 10_000);

    // بازیابی واقعی روی مسیر آزمایشی.
    let report = db::backup::restore_backup(dir.path(), &meta.id)
        .await
        .expect("بازیابی باید موفق شود");
    assert_eq!(report.restored_from, meta.id);
    assert!(report.integrity_ok);
    assert!(report.foreign_key_ok);
    assert_eq!(report.media_items, 10_000);

    // بررسی سلامت با کوئری مستقیم روی فایل بازیابی‌شده.
    let (integrity_ok, foreign_key_ok, media_items) = db::backup::verify_db_file(&db_file)
        .await
        .expect("verify فایل بازیابی‌شده");
    assert!(integrity_ok, "integrity_check باید ok باشد");
    assert!(foreign_key_ok, "foreign_key_check باید خالی باشد");
    assert_eq!(media_items, 10_000);

    // اسکیمای بازیابی‌شده باید همان نسخه 1.1.9 (بدون ستون جدید) باشد.
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(&db_file);
    let restored = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let cols = sqlx::query("PRAGMA table_info('media_items')")
        .fetch_all(&restored)
        .await
        .unwrap();
    let has_primary = cols.iter().any(|row| {
        row.try_get::<String, _>("name")
            .map(|name| name == "primary_file_path")
            .unwrap_or(false)
    });
    assert!(!has_primary, "بازیابی باید اسکیمای 1.1.9 را برگرداند");
    assert_eq!(count_table(&restored, "seasons").await, 15_000);
    assert_eq!(count_table(&restored, "actors").await, 1_000);
    assert_eq!(count_table(&restored, "media_cast").await, 10_000);
    let orphan_cast: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_cast c LEFT JOIN media_items m ON m.id = c.media_id \
         LEFT JOIN actors a ON a.id = c.actor_id WHERE m.id IS NULL OR a.id IS NULL",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(orphan_cast, 0);
    let version: i32 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(version, 0, "نسخه اسکیمای فایل بازیابی‌شده باید 0 باشد");
    restored.close().await;

    // اجرای دوباره Migration روی پایگاه‌داده بازیابی‌شده باید موفق باشد و داده را حفظ کند.
    let pool = db::init(dir.path()).await.expect("Migration پس از بازیابی");
    assert_eq!(count_table(&pool, "media_items").await, 10_000);
    assert_eq!(count_table(&pool, "seasons").await, 15_000);
    assert_eq!(count_table(&pool, "media_cast").await, 10_000);
    let version: i32 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version, db::SCHEMA_VERSION);
}

#[tokio::test]
async fn backup_failure_blocks_migration_and_keeps_legacy_data() {
    let dir = TempDir::new("backup-block");
    let writer = create_legacy_119_db(&dir, 20).await;
    writer.close().await;

    // مسدودکردن ساخت پوشه بکاپ با یک فایل هم‌نام.
    std::fs::write(dir.path().join(db::backup::BACKUP_DIR_NAME), b"blocker").unwrap();

    let result = db::init(dir.path()).await;
    assert!(result.is_err(), "شکست بکاپ باید مانع Migration شود");
    assert!(result.unwrap_err().contains("بکاپ"));

    // پایگاه‌داده باید همچنان سالم و در اسکیمای قبلی باشد.
    let db_file = dir.path().join(db::DB_FILE_NAME);
    let (integrity_ok, foreign_key_ok, count) = db::backup::verify_db_file(&db_file)
        .await
        .expect("پایگاه‌داده دست‌نخورده");
    assert!(integrity_ok && foreign_key_ok);
    assert_eq!(count, 20);
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(&db_file);
    let raw = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let version: i32 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&raw)
        .await
        .unwrap();
    assert_eq!(version, 0, "Migration نباید اجرا شده باشد");
    let cols = sqlx::query("PRAGMA table_info('media_items')")
        .fetch_all(&raw)
        .await
        .unwrap();
    assert!(!cols.iter().any(|row| row
        .try_get::<String, _>("name")
        .map(|name| name == "primary_file_path")
        .unwrap_or(false)));
    raw.close().await;
}

#[tokio::test]
async fn backup_retention_limits_growth_and_keeps_latest_healthy() {
    let dir = TempDir::new("backup-retention");
    let pool = db::init(dir.path()).await.unwrap();

    let policy = db::backup::save_policy(
        dir.path(),
        db::backup::BackupPolicy {
            retention: 2,
            max_total_bytes: u64::MAX,
        },
    )
    .unwrap();
    assert_eq!(policy.retention, 2);

    let mut ids = Vec::new();
    for _ in 0..4 {
        let meta = db::backup::create_backup(
            dir.path(),
            &pool,
            db::DB_FILE_NAME,
            "manual",
            db::SCHEMA_VERSION,
            db::SCHEMA_VERSION,
        )
        .await
        .expect("ساخت بکاپ دستی");
        ids.push(meta.id);
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }

    let backups = db::backup::list_backups(dir.path());
    assert_eq!(backups.len(), 2, "فقط دو بکاپ باید نگه داشته شوند");
    assert!(backups.iter().any(|b| b.id == ids[3]), "جدیدترین باید بماند");
    assert!(backups.iter().any(|b| b.id == ids[2]));
    let dir_path = db::backup::backup_dir(dir.path());
    for (index, id) in ids.iter().enumerate() {
        let file = dir_path.join(format!("cinematec-backup-{id}.db"));
        assert_eq!(file.exists(), index >= 2, "فایل بکاپ قدیمی باید حذف شده باشد");
    }

    // سقف حجم: با سقف بسیار کوچک، آخرین نسخه سالم هرگز حذف نمی‌شود.
    db::backup::save_policy(
        dir.path(),
        db::backup::BackupPolicy {
            retention: 50,
            max_total_bytes: 1,
        },
    )
    .unwrap();
    let meta = db::backup::create_backup(
        dir.path(),
        &pool,
        db::DB_FILE_NAME,
        "manual",
        db::SCHEMA_VERSION,
        db::SCHEMA_VERSION,
    )
    .await
    .unwrap();
    let backups = db::backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1, "با سقف حجم فقط آخرین بکاپ سالم می‌ماند");
    assert_eq!(backups[0].id, meta.id);
    assert!(dir_path.join(format!("cinematec-backup-{}.db", meta.id)).exists());

    // سیاست نامعتبر: retention=0 به ۱ اصلاح می‌شود.
    let fixed = db::backup::save_policy(
        dir.path(),
        db::backup::BackupPolicy {
            retention: 0,
            max_total_bytes: 0,
        },
    )
    .unwrap();
    assert_eq!(fixed.retention, 1);
    assert_eq!(fixed.max_total_bytes, db::backup::DEFAULT_MAX_TOTAL_BYTES);
}

#[tokio::test]
async fn intelligence_reject_catalog_masquerading_as_library_before_migration() {
    let dir = TempDir::new("not-library");
    let path=dir.path().join(db::DB_FILE_NAME);
    let pool=sqlx::sqlite::SqlitePoolOptions::new().connect_with(
        sqlx::sqlite::SqliteConnectOptions::new().filename(&path).create_if_missing(true)
    ).await.unwrap();
    sqlx::raw_sql(&format!("CREATE TABLE titles(id TEXT PRIMARY KEY); PRAGMA user_version={}",db::SCHEMA_VERSION))
        .execute(&pool).await.unwrap();
    pool.close().await;
    let before=std::fs::read(&path).unwrap();
    assert!(db::init(dir.path()).await.is_err());
    assert_eq!(std::fs::read(&path).unwrap(),before);
}

#[tokio::test]
async fn phase43_newer_schema_is_rejected_without_any_change() {
    let dir = TempDir::new("newer-schema");
    let fresh = db::init(dir.path()).await.expect("init تازه");
    let newer = db::SCHEMA_VERSION + 1;
    sqlx::raw_sql(&format!("PRAGMA user_version = {newer}"))
        .execute(&fresh)
        .await
        .unwrap();
    // A marker row must survive untouched.
    sqlx::raw_sql(
        "INSERT INTO media_items (id, media_type, title, created_at) VALUES ('keep-1', 'movie', 'Keep Me', 1)",
    )
    .execute(&fresh)
    .await
    .unwrap();
    fresh.close().await;

    let result = db::init(dir.path()).await;
    assert!(result.is_err(), "نسخه اسکیمای جدیدتر باید رد شود");
    let message = result.unwrap_err();
    assert!(message.contains("جدیدتر"), "پیام باید علت را بگوید: {message}");

    let backups = db::backup::list_backups(dir.path());
    assert!(backups.is_empty(), "برای نسخه جدیدتر نباید بکاپ/مهاجرت ساخته شود");

    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(dir.path().join(db::DB_FILE_NAME));
    let raw = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    let version: i32 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&raw).await.unwrap();
    assert_eq!(version, newer, "نسخه ذخیره‌شده نباید تغییر کند");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM media_items WHERE id = 'keep-1'")
        .fetch_one(&raw)
        .await
        .unwrap();
    assert_eq!(count, 1, "داده موجود باید دست‌نخورده بماند");
    raw.close().await;
}

async fn sql_on(path: &Path, sql: &str) {
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap();
    sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    pool.close().await;
}

fn has_column(rows: &[sqlx::sqlite::SqliteRow], column: &str) -> bool {
    rows.iter().any(|row| {
        row.try_get::<String, _>("name")
            .map(|name| name == column)
            .unwrap_or(false)
    })
}

/// Fill a fresh database with one movie, one series episode, a drive, a cast
/// link and transfer queue rows so a later downgrade/upgrade can prove that
/// values (not only row counts) survive.
async fn seed_library(pool: &SqlitePool) {
    sqlx::raw_sql(
        r#"
        INSERT INTO storage_drives (id, name, root_path, capacity_bytes, used_bytes, created_at)
        VALUES ('d1', 'Archive', 'E:\Archive', 1000000, 10, 1);
        INSERT INTO media_items (id, media_type, title, year, tmdb_id, source_path, drive_id,
            target_folder_path, organization_status, poster_path, primary_file_path,
            series_id, season_number, episode_number, episode_numbers_json, episode_date,
            media_role, created_at)
        VALUES
            ('movie-1', 'movie', 'Movie Five', 2011, 12345, 'E:\Archive\Movies\Movie Five', NULL,
             NULL, 'moved', 'covers/movie.jpg', 'E:\Archive\Movies\Movie Five\movie.mkv',
             NULL, NULL, NULL, NULL, NULL, 'movie', 1700000000000),
            ('ep-1', 'series', 'Dark', 2017, 70523, 'E:\Archive\Series\Dark\S01E02.mkv', 'd1',
             'E:\Archive\Series\Dark\Season 01', 'moved', NULL, 'E:\Archive\Series\Dark\Season 01\S01E02.mkv',
             't-dark', 1, 2, '[1,2]', '2020-01-02', 'episode', 1700000000001);
        INSERT INTO seasons (media_id, season_number, episode_count, folder_path, episode_files_json)
        VALUES ('ep-1', 1, 1, 'E:\Archive\Series\Dark\Season 01', '["S01E02.mkv"]');
        INSERT INTO actors (id, name, created_at) VALUES ('a1', 'Actor One', 1);
        INSERT INTO media_cast (media_id, actor_id, character_name, cast_order) VALUES ('movie-1', 'a1', 'Lead', 0);
        INSERT INTO transfer_jobs (id, media_id, title, drive_id, source_path, destination_root,
            allowed_root, mode, state, total_bytes, created_at, updated_at)
        VALUES ('job-1', 'movie-1', 'Movie Five', 'd1', 'D:\Incoming\movie.mkv',
            'E:\Archive\Movies\Movie Five', 'E:\Archive', 'copy', 'queued', 4096, 1, 1);
        INSERT INTO transfer_files (job_id, relative_path, source_path, destination_path, size_bytes, updated_at)
        VALUES ('job-1', 'movie.mkv', 'D:\Incoming\movie.mkv',
            'E:\Archive\Movies\Movie Five\movie.mkv', 4096, 1);
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn assert_seeded_library_is_preserved(pool: &SqlitePool) {
    let movie = sqlx::query(
        "SELECT title, year, tmdb_id, poster_path, primary_file_path, organization_status FROM media_items WHERE id = 'movie-1'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(movie.get::<String, _>("title"), "Movie Five");
    assert_eq!(movie.get::<Option<i64>, _>("year"), Some(2011));
    assert_eq!(movie.get::<Option<i64>, _>("tmdb_id"), Some(12345));
    assert_eq!(movie.get::<Option<String>, _>("poster_path").as_deref(), Some("covers/movie.jpg"));
    assert_eq!(
        movie.get::<Option<String>, _>("primary_file_path").as_deref(),
        Some("E:\\Archive\\Movies\\Movie Five\\movie.mkv")
    );
    assert_eq!(movie.get::<String, _>("organization_status"), "moved");

    let ep = sqlx::query(
        "SELECT series_id, season_number, episode_number, media_role, episode_numbers_json, episode_date FROM media_items WHERE id = 'ep-1'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(ep.get::<Option<String>, _>("series_id").as_deref(), Some("t-dark"));
    assert_eq!(ep.get::<Option<i64>, _>("season_number"), Some(1));
    assert_eq!(ep.get::<Option<i64>, _>("episode_number"), Some(2));
    assert_eq!(ep.get::<Option<String>, _>("media_role").as_deref(), Some("episode"));

    let season_folder: Option<String> = sqlx::query_scalar(
        "SELECT folder_path FROM seasons WHERE media_id = 'ep-1' AND season_number = 1",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(season_folder.as_deref(), Some("E:\\Archive\\Series\\Dark\\Season 01"));

    let cast: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM media_cast c JOIN actors a ON a.id = c.actor_id WHERE c.media_id = 'movie-1' AND a.name = 'Actor One'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(cast, 1);

    let job = sqlx::query("SELECT state, mode, destination_root FROM transfer_jobs WHERE id = 'job-1'")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(job.get::<String, _>("state"), "queued");
    assert_eq!(job.get::<String, _>("mode"), "copy");
    assert_eq!(job.get::<String, _>("destination_root"), "E:\\Archive\\Movies\\Movie Five");
    let file: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transfer_files WHERE job_id = 'job-1' AND relative_path = 'movie.mkv'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(file, 1);

    let integrity: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(integrity, "ok");
    let fk: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_foreign_key_check")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(fk, 0);
}

async fn downgrade_seeded_library(dir: &TempDir, version: i32) {
    let pool = db::init(dir.path()).await.expect("init اولیه");
    seed_library(&pool).await;
    // A schema 4/5 library has no multi-episode or episode-date columns.
    sqlx::raw_sql("ALTER TABLE media_items DROP COLUMN episode_numbers_json; ALTER TABLE media_items DROP COLUMN episode_date")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    sql_on(&dir.path().join(db::DB_FILE_NAME), &format!("PRAGMA user_version = {version}")).await;
}

#[tokio::test]
async fn schema5_upgrade_to_v6_preserves_values_and_takes_backup() {
    let dir = TempDir::new("v5-upgrade");
    downgrade_seeded_library(&dir, 5).await;

    let pool = db::init(dir.path()).await.expect("ارتقای 5 به 6");
    let version: i32 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&pool).await.unwrap();
    assert_eq!(version, db::SCHEMA_VERSION);

    let backups = db::backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].from_schema_version, 5);
    assert_eq!(backups[0].to_schema_version, db::SCHEMA_VERSION);
    assert!(backups[0].integrity_ok && backups[0].foreign_key_ok);

    let cols = sqlx::query("PRAGMA table_info('media_items')")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(has_column(&cols, "episode_numbers_json"));
    assert!(has_column(&cols, "episode_date"));

    assert_seeded_library_is_preserved(&pool).await;
    // Old rows keep null optional fields after the additive migration.
    let ep = sqlx::query("SELECT episode_numbers_json, episode_date FROM media_items WHERE id = 'ep-1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(ep.get::<Option<String>, _>("episode_numbers_json").is_none());
    assert!(ep.get::<Option<String>, _>("episode_date").is_none());
    pool.close().await;

    // Repeated initialization never migrates or backs up again.
    let again = db::init(dir.path()).await.expect("init دوم");
    assert_eq!(db::backup::list_backups(dir.path()).len(), 1);
    assert_seeded_library_is_preserved(&again).await;
}

#[tokio::test]
async fn schema4_upgrade_to_v6_preserves_values() {
    let dir = TempDir::new("v4-upgrade");
    downgrade_seeded_library(&dir, 4).await;

    let pool = db::init(dir.path()).await.expect("ارتقای 4 به 6");
    let version: i32 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&pool).await.unwrap();
    assert_eq!(version, db::SCHEMA_VERSION);
    let backups = db::backup::list_backups(dir.path());
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].from_schema_version, 4);
    assert_eq!(backups[0].to_schema_version, db::SCHEMA_VERSION);
    assert_seeded_library_is_preserved(&pool).await;
    let cols = sqlx::query("PRAGMA table_info('media_items')")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(has_column(&cols, "episode_numbers_json"));
    assert!(has_column(&cols, "episode_date"));
}

#[tokio::test]
async fn schema6_with_missing_optional_columns_is_repaired() {
    let dir = TempDir::new("v6-repair");
    let pool = db::init(dir.path()).await.unwrap();
    seed_library(&pool).await;
    sqlx::raw_sql("ALTER TABLE media_items DROP COLUMN episode_numbers_json; ALTER TABLE media_items DROP COLUMN episode_date")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let repaired = db::init(dir.path()).await.expect("ترمیم ستون‌های جاافتاده");
    let cols = sqlx::query("PRAGMA table_info('media_items')")
        .fetch_all(&repaired)
        .await
        .unwrap();
    assert!(has_column(&cols, "episode_numbers_json"));
    assert!(has_column(&cols, "episode_date"));
    assert_seeded_library_is_preserved(&repaired).await;
    assert!(db::backup::list_backups(dir.path()).is_empty(), "همان نسخه 6 بکاپ مهاجرت نمی‌گیرد");
}

#[tokio::test]
async fn schema6_with_missing_required_column_is_rejected_without_change() {
    let dir = TempDir::new("v6-broken");
    let path = dir.path().join(db::DB_FILE_NAME);
    sql_on(&path, "CREATE TABLE media_items(id TEXT PRIMARY KEY, source_path TEXT); PRAGMA user_version = 6;").await;
    let before = std::fs::read(&path).unwrap();
    let result = db::init(dir.path()).await;
    assert!(result.is_err(), "ستون‌های اصلی ناقص باید رد شوند");
    assert_eq!(std::fs::read(&path).unwrap(), before, "فایل نامعتبر نباید تغییر کند");
    assert!(db::backup::list_backups(dir.path()).is_empty());
}

#[tokio::test]
async fn legacy_scraper_only_database_is_upgraded_to_v6() {
    let dir = TempDir::new("scraper-only");
    let path = dir.path().join(db::DB_FILE_NAME);
    sql_on(
        &path,
        "CREATE TABLE f2m_items (id TEXT PRIMARY KEY, title TEXT, source_url TEXT);\n         INSERT INTO f2m_items (id, title, source_url) VALUES ('f1', 'Catalog Title', 'https://example.invalid/a');",
    )
    .await;

    let pool = db::init(dir.path()).await.expect("پایگاه‌داده قدیمی فقط اسکرپر باید ارتقا یابد");
    let version: i32 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&pool).await.unwrap();
    assert_eq!(version, db::SCHEMA_VERSION);
    let title: String = sqlx::query_scalar("SELECT title FROM f2m_items WHERE id = 'f1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(title, "Catalog Title");
    let cols = sqlx::query("PRAGMA table_info('f2m_items')")
        .fetch_all(&pool)
        .await
        .unwrap();
    for column in ["site", "poster_url", "links_count", "is_iranian", "is_anime", "animation_type", "media_type"] {
        assert!(has_column(&cols, column), "{column}");
    }
    let media_tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='media_items'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(media_tables, 1, "جدول کتابخانه باید ساخته شود");
}
