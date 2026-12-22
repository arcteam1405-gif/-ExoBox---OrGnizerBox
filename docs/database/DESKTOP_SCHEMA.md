# فرهنگ پایگاه محلی دسکتاپ

پایگاه `cinematec.db` در app_data_dir با WAL، foreign_keys=ON و busy_timeout ده ثانیه باز می‌شود. نصب تازه با اجرای SQLهای [اول](../../src-tauri/src/db/migrations/001_init.sql) و [دوم](../../src-tauri/src/db/migrations/002_film2media.sql) و تغییرات [db::init](../../src-tauri/src/db/mod.rs) مدل شد. ALTER فقط برای ستون غایب اجرا می‌شود. در این سند وضعیت نصب قبلی کاربر UNKNOWN است. متن DDL شامل نوع، کلید، پیش‌فرض، NOT NULL، قیود و روابط واقعی است. نبود DEFAULT به معنی پیش‌فرض NULL و نبود REFERENCES به معنی فقدان قید خارجی است. ایندکس ضمنی PK یا UNIQUE جداگانه تکرار نشده است.

## actors

actors • نام، شناسه و تصویر افراد. حذف فرد بر واسط نقش اثر دارد.

```sql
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
CREATE INDEX idx_actors_order ON actors(custom_order);
```

## extension_captures

extension_bridge • دریافت صفحه و JSON افزونه. دادهٔ حساس را منتشر نکنید.

```sql
CREATE TABLE extension_captures (
            id TEXT PRIMARY KEY,
            page_url TEXT NOT NULL,
            title TEXT NOT NULL DEFAULT '',
            payload_json TEXT NOT NULL,
            received_at INTEGER NOT NULL,
            consumed INTEGER NOT NULL DEFAULT 0
        );
```

## extension_queue

extension_bridge • صف درخواست متادیتا با کلید عنوان. وضعیت هنگام دریافت تغییر می‌کند.

```sql
CREATE TABLE extension_queue (
            media_id TEXT PRIMARY KEY REFERENCES media_items(id) ON DELETE CASCADE,
            season_number INTEGER,
            status TEXT NOT NULL DEFAULT 'pending',
            added_at INTEGER NOT NULL
        );
```

## extractor_scripts

extension_bridge • تعریف استخراج‌کننده‌ها. پیش از تغییر از تنظیمات نسخه بگیرید.

```sql
CREATE TABLE extractor_scripts (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            url_pattern TEXT NOT NULL,
            version TEXT NOT NULL DEFAULT '',
            script_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );
```

## f2m_assets

film2media • مسیر و نقش رسانه‌های منبع. هنگام تغییر رکورد، وجود فایل جداگانه بررسی شود.

```sql
CREATE TABLE f2m_assets (
    id TEXT PRIMARY KEY,
    movie_id TEXT NOT NULL,
    kind TEXT NOT NULL,          -- image | trailer
    role TEXT NOT NULL DEFAULT '', -- poster | gallery | trailer
    source_url TEXT NOT NULL DEFAULT '',
    file_path TEXT NOT NULL DEFAULT '',
    abs_path TEXT NOT NULL DEFAULT '',
    bytes INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT '',
    updated_at TEXT
);
CREATE INDEX idx_f2m_assets_movie ON f2m_assets(movie_id, kind);
CREATE INDEX idx_f2m_assets_role ON f2m_assets(role);
```

## f2m_items

catalog و film2media • نمای محلی عنوان‌های کاتالوگ. همگام‌سازی در تراکنش و خواندن برای جست‌وجو.

```sql
CREATE TABLE f2m_items (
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
    poster_url TEXT,
    backdrop_path TEXT,
    trailer_path TEXT,
    site TEXT NOT NULL DEFAULT 'f2m',
    links_count INTEGER NOT NULL DEFAULT 0,
    images_count INTEGER NOT NULL DEFAULT 0,
    trailers_count INTEGER NOT NULL DEFAULT 0,
    payload_json TEXT NOT NULL DEFAULT '{}',
    updated_at TEXT,
    scraped_at TEXT,
    imported_at INTEGER NOT NULL
, is_iranian INTEGER NOT NULL DEFAULT 0, is_anime INTEGER NOT NULL DEFAULT 0, animation_type TEXT, media_type TEXT);
CREATE INDEX idx_f2m_items_year ON f2m_items(year);
CREATE INDEX idx_f2m_items_kind ON f2m_items(kind);
CREATE INDEX idx_f2m_items_status ON f2m_items(status);
CREATE INDEX idx_f2m_items_updated ON f2m_items(updated_at DESC);
CREATE INDEX idx_f2m_items_url ON f2m_items(source_url);
CREATE INDEX idx_f2m_items_site_year ON f2m_items(site, year DESC);
CREATE INDEX idx_f2m_items_rating ON f2m_items(imdb_rating DESC);
CREATE INDEX idx_f2m_items_title ON f2m_items(title COLLATE NOCASE);
CREATE INDEX idx_f2m_items_iranian ON f2m_items(is_iranian, year DESC);
CREATE INDEX idx_f2m_items_kind_year ON f2m_items(kind, year DESC);
```

## f2m_runs

film2media • اطلاعات اجرای اسکرپر قدیمی. وضعیت را با لاگ مقایسه کنید.

```sql
CREATE TABLE f2m_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at INTEGER NOT NULL,
    finished_at INTEGER,
    status TEXT NOT NULL DEFAULT 'running',
    new_items INTEGER NOT NULL DEFAULT 0,
    found INTEGER NOT NULL DEFAULT 0,
    processed INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    message TEXT NOT NULL DEFAULT ''
);
```

## inbox_folders

inbox • مسیرهای ورودی. ثبت یا حذف مسیر از فهرست مستقل از وجود فایل است.

```sql
CREATE TABLE inbox_folders (
            path TEXT PRIMARY KEY,
            added_at INTEGER NOT NULL
        );
```

## media_cast

media و actors • ارتباط افراد و عناوین. درج پس از ایجاد دو طرف رابطه.

```sql
CREATE TABLE media_cast (
    media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    actor_id TEXT NOT NULL REFERENCES actors(id) ON DELETE CASCADE,
    character_name TEXT,
    cast_order INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (media_id, actor_id)
);
CREATE INDEX idx_cast_media ON media_cast(media_id);
CREATE INDEX idx_cast_actor ON media_cast(actor_id);
```

## media_items

media • کتابخانهٔ محلی، وضعیت انتقال و رده. مسیر ثبت‌شده و متادیتا در ذخیرهٔ ناقص حفظ می‌شوند.

```sql
CREATE TABLE media_items (
    id TEXT PRIMARY KEY,
    media_type TEXT NOT NULL CHECK (media_type IN ('movie', 'series', 'animation')),
    animation_format TEXT CHECK (animation_format IN ('movie', 'series')),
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
, age_rating TEXT, is_kids INTEGER NOT NULL DEFAULT 0, needs_review INTEGER NOT NULL DEFAULT 0);
CREATE INDEX idx_media_order ON media_items(custom_order);
CREATE INDEX idx_media_type ON media_items(media_type);
CREATE INDEX idx_media_drive ON media_items(drive_id);
CREATE INDEX idx_media_target_folder ON media_items(target_folder_path);
CREATE INDEX idx_media_primary_path ON media_items(primary_file_path);
CREATE INDEX idx_media_status_drive ON media_items(organization_status, drive_id);
```

## seasons

media • فصل‌های هر عنوان و مسیر پوشه. تغییرات همراه کتابخانه ثبت می‌شوند.

```sql
CREATE TABLE seasons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    media_id TEXT NOT NULL REFERENCES media_items(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_count INTEGER NOT NULL DEFAULT 0,
    folder_name TEXT,
    episode_files_json TEXT NOT NULL DEFAULT '[]',
    folder_path TEXT,                -- مسیر مطلق پوشه فصل پس از انتقال
    UNIQUE(media_id, season_number)
);
CREATE INDEX idx_seasons_media ON seasons(media_id);
CREATE INDEX idx_seasons_folder_path ON seasons(folder_path);
```

## site_profiles

site_profiles • تنظیمات استخراج سایت. نوشتن از فرمان‌های تنظیمات سایت.

```sql
CREATE TABLE site_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url_signature TEXT NOT NULL DEFAULT '',
    selectors_json TEXT NOT NULL DEFAULT '{}',
    poster_file_pattern TEXT NOT NULL DEFAULT '',
    type_keywords_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);
```

## storage_drives

drives • تنظیم مقصد، ظرفیت و دسته‌های مجاز. پیش از انتقال فضای واقعی را دوباره بسنجید.

```sql
CREATE TABLE storage_drives (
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
```
