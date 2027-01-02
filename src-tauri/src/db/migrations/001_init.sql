-- سینماتک مک — اسکیمای پایگاه‌داده محلی (SQLite, WAL)
-- همه اطلاعات جای localStorage در این فایل نگهداری می‌شود.
-- نکته: WAL و foreign_keys در `db::init` روی اتصال تنظیم می‌شوند؛ PRAGMA اینجا
-- اجرا نمی‌شود چون sqlx این اسکریپت را داخل یک تراکنش ضمنی اجرا می‌کند و
-- SQLite تغییر journal_mode را داخل تراکنش نمی‌پذیرد.

CREATE TABLE IF NOT EXISTS storage_drives (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    root_path TEXT NOT NULL,
    capacity_bytes INTEGER NOT NULL,
    used_bytes INTEGER NOT NULL,
    allowed_categories_json TEXT NOT NULL DEFAULT '[]',
    preferred_countries_json TEXT NOT NULL DEFAULT '[]',
    path_template TEXT NOT NULL DEFAULT '{type}/{subtype}/{country}/{title}',
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS media_items (
    id TEXT PRIMARY KEY,
    media_type TEXT NOT NULL CHECK (media_type IN ('movie', 'series', 'animation')),
    animation_format TEXT CHECK (animation_format IN ('movie', 'series')),
    is_anime INTEGER NOT NULL DEFAULT 0,
    classification_override TEXT,
    title TEXT NOT NULL,
    original_title TEXT,
    year INTEGER,
    rating REAL NOT NULL DEFAULT 0,
    runtime INTEGER,
    seasons_count INTEGER,           -- تعداد فصل اعلام‌شده در متادیتا
    episodes_count INTEGER,          -- تعداد کل قسمت اعلام‌شده در متادیتا
    director TEXT NOT NULL DEFAULT '',
    genres_json TEXT NOT NULL DEFAULT '[]',
    countries_json TEXT NOT NULL DEFAULT '[]',
    overview TEXT NOT NULL DEFAULT '',
    poster_url TEXT NOT NULL DEFAULT '',
    backdrop_url TEXT,
    trailer_url TEXT NOT NULL DEFAULT '',
    source_path TEXT,                 -- مسیر واقعی فایل یا پوشه روی دیسک
    drive_id TEXT REFERENCES storage_drives(id) ON DELETE SET NULL,
    target_folder_path TEXT,
    organization_status TEXT NOT NULL DEFAULT 'unassigned',
    total_size_bytes INTEGER NOT NULL DEFAULT 0,
    custom_order INTEGER NOT NULL DEFAULT 0,
    tmdb_id INTEGER,
    folder_name TEXT,
    source_html_name TEXT,
    media_format TEXT,
    primary_file_name TEXT,
    primary_file_path TEXT,          -- مسیر مطلق فایل ویدیویی اصلی پس از مرتب‌سازی
    poster_path TEXT,                -- مسیر مطلق پوستر/کاور داخل پوشه فیلم
    trailer_path TEXT,               -- مسیر مطلق trailer.mp4 داخل پوشه فیلم
    metadata_path TEXT,              -- مسیر مطلق metadata.json داخل پوشه فیلم
    notes TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS seasons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_count INTEGER NOT NULL DEFAULT 0,
    folder_name TEXT,
    episode_files_json TEXT NOT NULL DEFAULT '[]',
    folder_path TEXT,                -- مسیر مطلق پوشه فصل پس از انتقال
    UNIQUE(media_id, season_number)
);

CREATE TABLE IF NOT EXISTS actors (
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

CREATE TABLE IF NOT EXISTS media_cast (
    media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    actor_id TEXT NOT NULL REFERENCES actors(id) ON DELETE CASCADE,
    character_name TEXT,
    cast_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (media_id, actor_id)
);

CREATE TABLE IF NOT EXISTS site_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url_signature TEXT NOT NULL DEFAULT '',
    selectors_json TEXT NOT NULL DEFAULT '{}',
    poster_file_pattern TEXT NOT NULL DEFAULT '',
    type_keywords_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_media_order ON media_items(custom_order);
CREATE INDEX IF NOT EXISTS idx_media_type ON media_items(media_type);
CREATE INDEX IF NOT EXISTS idx_media_drive ON media_items(drive_id);
CREATE INDEX IF NOT EXISTS idx_seasons_media ON seasons(media_id);
CREATE INDEX IF NOT EXISTS idx_cast_media ON media_cast(media_id);
CREATE INDEX IF NOT EXISTS idx_cast_actor ON media_cast(actor_id);
CREATE INDEX IF NOT EXISTS idx_actors_order ON actors(custom_order);

-- ایندکس‌های وابسته به ستون‌های مسیر عمداً اینجا ساخته نمی‌شوند:
-- در نصب‌های قدیمی این ستون‌ها هنوز وجود ندارند و `db::migrate_path_indexes`
-- اول ستون را با ALTER TABLE اضافه می‌کند و بعد ایندکس را می‌سازد.
