//! لایه ماندگاری: SQLite با حالت WAL و کلیدهای خارجی فعال.

pub mod backup;

use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{Row, SqlitePool};

pub const DB_FILE_NAME: &str = "cinematec.db";

/// نسخه فعلی اسکیمای پایگاه‌داده (در `PRAGMA user_version` ذخیره می‌شود).
/// پایگاه‌داده‌های قدیمی‌تر (نسخه 1.1.9 = 0) پیش از ارتقا بکاپ می‌گیرند.
pub const SCHEMA_VERSION: i32 = 7;

/// گزینه‌های راه‌اندازی پایگاه‌داده (برای تست نقاط شکست هم استفاده می‌شود).
#[derive(Debug, Clone, Default)]
pub struct InitOptions {
    /// شبیه‌سازی شکست Migration پس از بکاپ (فقط تست).
    pub simulate_migration_failure: bool,
    /// مسیر جایگزین فایل پایگاه‌داده در همان پوشه (فقط تست).
    pub db_file_name: Option<String>,
}

/// اتصال به پایگاه‌داده محلی و اجرای Migration اولیه.
/// اگر فایل وجود نداشته باشد ساخته می‌شود؛ داده‌ها هرگز از سیستم خارج نمی‌شوند.
pub async fn init(app_data_dir: &Path) -> Result<SqlitePool, String> {
    init_with_options(app_data_dir, InitOptions::default()).await
}

/// مانند `init` با گزینه‌های اضافه؛ پیش از هر ارتقای اسکیما بکاپ سالم می‌گیرد و
/// اگر بکاپ شکست بخورد Migration را ادامه نمی‌دهد.
pub async fn init_with_options(
    app_data_dir: &Path,
    opts: InitOptions,
) -> Result<SqlitePool, String> {
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("ساخت پوشه داده برنامه ناموفق بود: {e}"))?;

    let db_file = opts
        .db_file_name
        .clone()
        .unwrap_or_else(|| DB_FILE_NAME.to_string());
    let db_path = app_data_dir.join(&db_file);
    let db_existed = db_path.exists();

    // Validate before enabling WAL. Switching an unrelated database to
    // WAL already changes its header, even without running a migration.
    if db_existed {
        let probe = SqlitePoolOptions::new().max_connections(1).connect_with(
            SqliteConnectOptions::new().filename(&db_path).read_only(true)
        ).await.map_err(|e|format!("بررسی اولیه پایگاه‌داده ناموفق بود: {e}"))?;
        let version:i32 = sqlx::query_scalar("PRAGMA user_version").fetch_one(&probe)
            .await.map_err(|e|e.to_string())?;
        let tables:i64=sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
            .fetch_one(&probe).await.map_err(|e|e.to_string())?;
        let columns:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('media_items')
            WHERE name IN ('id','title','media_type','created_at','source_path','tmdb_id','year')")
            .fetch_one(&probe).await.map_err(|e|e.to_string())?;
        // The earliest scraper-only build had no media_items table yet.
        let scraper_only:bool=sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM sqlite_master
             WHERE type='table' AND name IN ('media_items','titles')) AND
             (SELECT COUNT(*) FROM pragma_table_info('f2m_items') WHERE name IN ('id','title','source_url'))=3")
            .fetch_one(&probe).await.map_err(|e|e.to_string())?;
        probe.close().await;
        if version > SCHEMA_VERSION {
            return Err(format!("نسخه پایگاه‌داده ({version}) جدیدتر از نسخه پشتیبانی‌شده است."));
        }
        if (tables > 0 || version > 0) && columns != 7 && !(version==0 && scraper_only) {
            return Err("ساختار فایل با کتابخانه سازگار نیست. فایل کاتالوگ باید جدا بماند.".into());
        }
    }

    let options = SqliteConnectOptions::new()
        .filename(&db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(15))
        .connect_with(options)
        .await
        .map_err(|e| format!("اتصال به پایگاه‌داده SQLite ناموفق بود: {e}"))?;

    // نسخه اسکیمای فعلی روی دیسک؛ پایگاه‌داده قدیمی پیش از هر تغییر بکاپ می‌گیرد.
    let current_version: i32 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&pool)
        .await
        .map_err(|e| format!("خواندن نسخه اسکیمای پایگاه‌داده ناموفق بود: {e}"))?;

    // Fail closed: a database written by a newer application version must not be
    // opened, backed up or rewritten by this older binary.
    if current_version > SCHEMA_VERSION {
        pool.close().await;
        return Err(format!(
            "نسخه اسکیمای پایگاه‌داده ({current_version}) از نسخه پشتیبانی‌شده این برنامه ({SCHEMA_VERSION}) جدیدتر است؛ پایگاه‌داده تغییر نکرد."
        ));
    }

    if db_existed && current_version < SCHEMA_VERSION {
        backup::backup_before_migration(
            app_data_dir,
            &pool,
            &db_file,
            current_version,
            SCHEMA_VERSION,
        )
        .await
        .inspect_err(|_| {
            // خطای بکاپ باید مانع Migration شود؛ pool بسته می‌شود تا فایل قفل نماند.
        })?;
    }

    sqlx::raw_sql(include_str!("migrations/001_init.sql"))
        .execute(&pool)
        .await
        .map_err(|e| format!("اجرای Migration اولیه ناموفق بود: {e}"))?;

    // The earliest scraper-only database has a minimal f2m_items table. The
    // catalog script creates indexes on columns that table lacks, so add the
    // missing columns first. Fresh databases get the table from the script.
    ensure_existing_f2m_columns(&pool).await?;

    // جدول‌های کاتالوگ باید پیش از مایگریشن ستون‌ها ساخته شوند تا روی پایگاه‌داده‌ی
    // تازه هم `ALTER TABLE` روی جدول موجود اجرا شود.
    sqlx::raw_sql(include_str!("migrations/002_film2media.sql"))
        .execute(&pool)
        .await
        .map_err(|e| format!("ساخت جدول‌های فیلم‌۲مدیا ناموفق بود: {e}"))?;

    migrate_path_indexes(&pool).await?;

    if opts.simulate_migration_failure {
        // شبیه‌سازی شکست وسط Migration: نسخه اسکیما ثبت نمی‌شود و بکاپ دست‌نخورده می‌ماند.
        return Err("شبیه‌سازی شکست Migration (فقط تست)".to_string());
    }

    // پوشه‌های خام/Inbox برای اسکن خودکار هنگام اجرای برنامه.
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS inbox_folders (\n            path TEXT PRIMARY KEY,\n            added_at INTEGER NOT NULL\n        )",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("ساخت جدول پوشه‌های خام ناموفق بود: {e}"))?;

    // صف «ارسال به افزونه»: اهدافی که کاربر برای تکمیل در مرورگر انتخاب کرده است.
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS extension_queue (\n            media_id TEXT PRIMARY KEY REFERENCES media_items(id) ON DELETE CASCADE,\n            season_number INTEGER,\n            status TEXT NOT NULL DEFAULT 'pending',\n            added_at INTEGER NOT NULL\n        )",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("ساخت جدول صف افزونه ناموفق بود: {e}"))?;

    // نسخه 1.2.0: ژورنال انتقال، رزرو ظرفیت و صف کارهای ذخیره‌سازی.
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS transfer_journal (\n            id TEXT PRIMARY KEY,\n            media_id TEXT NOT NULL,\n            drive_id TEXT NOT NULL,\n            phase TEXT NOT NULL,\n            detail TEXT NOT NULL DEFAULT '',\n            created_at INTEGER NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE TABLE IF NOT EXISTS storage_reservations (\n            job_id TEXT PRIMARY KEY,\n            volume_key TEXT NOT NULL,\n            drive_id TEXT NOT NULL,\n            media_id TEXT NOT NULL,\n            reserved_bytes INTEGER NOT NULL,\n            state TEXT NOT NULL DEFAULT 'reserved',\n            created_at INTEGER NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS idx_reservations_volume ON storage_reservations(volume_key, state);\n        CREATE TABLE IF NOT EXISTS storage_jobs (\n            id TEXT PRIMARY KEY,\n            media_id TEXT NOT NULL,\n            drive_id TEXT NOT NULL,\n            volume_key TEXT NOT NULL,\n            size_bytes INTEGER NOT NULL,\n            mode TEXT NOT NULL DEFAULT 'move',\n            state TEXT NOT NULL DEFAULT 'queued',\n            message TEXT NOT NULL DEFAULT '',\n            created_at INTEGER NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE INDEX IF NOT EXISTS idx_storage_jobs_state ON storage_jobs(state, created_at);",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("ساخت جدول‌های ذخیره‌سازی ناموفق بود: {e}"))?;

    // نسخه 1.2.0 (نشست تکمیل موتور انتقال): جدول‌های صف واقعی انتقال.
    transfer_engine::schema::ensure(&pool).await?;

    // نسخه 1.2.0 (فاز ۲): وضعیت پایدار اسکن افزایشی کتابخانه.
    crate::commands::library_scanner::ensure_schema(&pool).await?;

    // نسخه 1.2.0 (Library Health Phase 1): جدول‌های افزایشی سلامت کتابخانه.
    crate::commands::library_health::ensure_schema(&pool).await?;

    // نسخه 1.2.0: سطل بازیافت داخلی (فقط جدول افزایشی؛ داده‌ی موجود دست‌نخورده می‌ماند).
    crate::commands::trash::ensure_schema(&pool).await?;

    for (column, definition) in [
        ("volume_guid", "volume_guid TEXT"),
        ("volume_serial", "volume_serial TEXT"),
        ("is_enabled", "is_enabled INTEGER NOT NULL DEFAULT 1"),
        ("min_free_bytes", "min_free_bytes INTEGER"),
    ] {
        ensure_column(&pool, "storage_drives", column, definition).await?;
    }

    // اسکریپت‌های استخراج سایت (مشترک بین برنامه و افزونه مرورگر).
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS extractor_scripts (\n            id TEXT PRIMARY KEY,\n            name TEXT NOT NULL,\n            url_pattern TEXT NOT NULL,\n            version TEXT NOT NULL DEFAULT '',\n            script_json TEXT NOT NULL,\n            updated_at INTEGER NOT NULL\n        );\n        CREATE TABLE IF NOT EXISTS extension_captures (\n            id TEXT PRIMARY KEY,\n            page_url TEXT NOT NULL,\n            title TEXT NOT NULL DEFAULT '',\n            payload_json TEXT NOT NULL,\n            received_at INTEGER NOT NULL,\n            consumed INTEGER NOT NULL DEFAULT 0\n        );",
    )
    .execute(&pool)
    .await
    .map_err(|e| format!("ساخت جدول‌های افزونه ناموفق بود: {e}"))?;

    sqlx::raw_sql(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))
        .execute(&pool)
        .await
        .map_err(|e| format!("ثبت نسخه اسکیمای پایگاه‌داده ناموفق بود: {e}"))?;

    Ok(pool)
}

/// ستون مسیرهای دقیق را به پایگاه‌داده‌های قبلی هم اضافه می‌کند.
///
/// `CREATE TABLE IF NOT EXISTS` جدول‌های موجود را تغییر نمی‌دهد؛ بنابراین برای
/// نصب‌های قدیمی باید ستون‌ها را با `ALTER TABLE` (فقط اگر وجود ندارند) اضافه کنیم.
async fn migrate_path_indexes(pool: &SqlitePool) -> Result<(), String> {
    for (table, column, definition) in [
        ("media_items", "primary_file_path", "primary_file_path TEXT"),
        ("media_items", "poster_path", "poster_path TEXT"),
        ("media_items", "trailer_path", "trailer_path TEXT"),
        ("media_items", "metadata_path", "metadata_path TEXT"),
        ("media_items", "age_rating", "age_rating TEXT"),
        ("media_items", "is_kids", "is_kids INTEGER NOT NULL DEFAULT 0"),
        ("media_items", "needs_review", "needs_review INTEGER NOT NULL DEFAULT 0"),
        ("media_items", "seasons_count", "seasons_count INTEGER"),
        ("media_items", "episodes_count", "episodes_count INTEGER"),
        // Series/episode identity is additive and nullable; old movie rows stay readable.
        ("media_items", "series_id", "series_id TEXT"),
        ("media_items", "season_number", "season_number INTEGER"),
        ("media_items", "episode_number", "episode_number INTEGER"),
        ("media_items", "episode_numbers_json", "episode_numbers_json TEXT"),
        ("media_items", "episode_date", "episode_date TEXT"),
        ("media_items", "episode_title", "episode_title TEXT"),
        ("media_items", "media_role", "media_role TEXT"),
        ("media_items", "is_anime", "is_anime INTEGER NOT NULL DEFAULT 0"),
        ("media_items", "classification_override", "classification_override TEXT"),
        ("seasons", "folder_path", "folder_path TEXT"),
        // ستون‌های کاتالوگ کامل (فیلم‌۲مدیا + زردفیلم) برای نصب‌های قدیمی.
        ("f2m_items", "site", "site TEXT NOT NULL DEFAULT 'f2m'"),
        ("f2m_items", "poster_url", "poster_url TEXT"),
        ("f2m_items", "links_count", "links_count INTEGER NOT NULL DEFAULT 0"),
        ("f2m_items", "is_iranian", "is_iranian INTEGER NOT NULL DEFAULT 0"),
        ("f2m_items", "is_anime", "is_anime INTEGER NOT NULL DEFAULT 0"),
        ("f2m_items", "animation_type", "animation_type TEXT"),
        ("f2m_items", "media_type", "media_type TEXT"),
    ] {
        ensure_column(pool, table, column, definition).await?;
    }

    for index in [
        "CREATE INDEX IF NOT EXISTS idx_media_provider ON media_items(tmdb_id, media_type, animation_format)",
        "CREATE INDEX IF NOT EXISTS idx_media_year ON media_items(year)",
        "CREATE INDEX IF NOT EXISTS idx_media_title ON media_items(title COLLATE NOCASE)",
        "CREATE INDEX IF NOT EXISTS idx_media_original ON media_items(original_title COLLATE NOCASE)",
        r"CREATE INDEX IF NOT EXISTS idx_media_source_key ON media_items(lower(replace(rtrim(source_path, '/\'), '\', '/')))",
        "CREATE INDEX IF NOT EXISTS idx_media_target_folder ON media_items(target_folder_path)",
        "CREATE INDEX IF NOT EXISTS idx_media_primary_path ON media_items(primary_file_path)",
        "CREATE INDEX IF NOT EXISTS idx_media_status_drive ON media_items(organization_status, drive_id)",
        "CREATE INDEX IF NOT EXISTS idx_seasons_folder_path ON seasons(folder_path)",
        "CREATE INDEX IF NOT EXISTS idx_f2m_items_site_year ON f2m_items(site, year DESC)",
        "CREATE INDEX IF NOT EXISTS idx_f2m_items_rating ON f2m_items(imdb_rating DESC)",
        "CREATE INDEX IF NOT EXISTS idx_f2m_items_title ON f2m_items(title COLLATE NOCASE)",
        "CREATE INDEX IF NOT EXISTS idx_f2m_items_iranian ON f2m_items(is_iranian, year DESC)",
        "CREATE INDEX IF NOT EXISTS idx_f2m_items_kind_year ON f2m_items(kind, year DESC)",
    ] {
        sqlx::raw_sql(index)
            .execute(pool)
            .await
            .map_err(|e| format!("ساخت ایندکس مسیر ناموفق بود: {e}"))?;
    }

    Ok(())
}

/// Additive repair for a legacy `f2m_items` table that predates the full
/// catalog columns. It never drops or rewrites existing values.
async fn ensure_existing_f2m_columns(pool: &SqlitePool) -> Result<(), String> {
    let exists: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='f2m_items'",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| format!("بررسی جدول f2m_items ناموفق بود: {e}"))?;
    if exists == 0 {
        return Ok(());
    }
    for (column, definition) in [
        ("original_title", "original_title TEXT"),
        ("kind", "kind TEXT"),
        ("year", "year INTEGER"),
        ("imdb_rating", "imdb_rating REAL"),
        ("duration", "duration TEXT"),
        ("quality", "quality TEXT"),
        ("status", "status TEXT NOT NULL DEFAULT ''"),
        ("overview", "overview TEXT NOT NULL DEFAULT ''"),
        ("genres_json", "genres_json TEXT NOT NULL DEFAULT '[]'"),
        ("countries_json", "countries_json TEXT NOT NULL DEFAULT '[]'"),
        ("directors_json", "directors_json TEXT NOT NULL DEFAULT '[]'"),
        ("cast_json", "cast_json TEXT NOT NULL DEFAULT '[]'"),
        ("languages_json", "languages_json TEXT NOT NULL DEFAULT '[]'"),
        ("poster_id", "poster_id TEXT"),
        ("poster_path", "poster_path TEXT"),
        ("backdrop_path", "backdrop_path TEXT"),
        ("trailer_path", "trailer_path TEXT"),
        ("images_count", "images_count INTEGER NOT NULL DEFAULT 0"),
        ("trailers_count", "trailers_count INTEGER NOT NULL DEFAULT 0"),
        ("payload_json", "payload_json TEXT NOT NULL DEFAULT '{}'"),
        ("updated_at", "updated_at TEXT"),
        ("scraped_at", "scraped_at TEXT"),
        ("imported_at", "imported_at INTEGER NOT NULL DEFAULT 0"),
    ] {
        ensure_column(pool, "f2m_items", column, definition).await?;
    }
    Ok(())
}

async fn ensure_column(
    pool: &SqlitePool,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), String> {
    let pragma = format!("PRAGMA table_info('{table}')");
    let rows = sqlx::query(&pragma)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("خواندن ساختار جدول {table} ناموفق بود: {e}"))?;

    let exists = rows.iter().any(|row| {
        row.try_get::<String, _>("name")
            .map(|name| name.eq_ignore_ascii_case(column))
            .unwrap_or(false)
    });
    if exists {
        return Ok(());
    }

    let alter = format!("ALTER TABLE {table} ADD COLUMN {definition}");
    sqlx::raw_sql(&alter)
        .execute(pool)
        .await
        .map_err(|e| format!("افزودن ستون {table}.{column} ناموفق بود: {e}"))?;
    Ok(())
}

pub fn db_path(app_data_dir: &Path) -> std::path::PathBuf {
    app_data_dir.join(DB_FILE_NAME)
}
