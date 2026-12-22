-- داده‌های اسکرپر فیلم‌۲مدیا (جدا از آرشیو کاربر).
-- هر فیلم یک ردیف، هر عکس/تریلر یک ردیف در f2m_assets.

CREATE TABLE IF NOT EXISTS f2m_items (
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
);

CREATE INDEX IF NOT EXISTS idx_f2m_items_year ON f2m_items(year);
CREATE INDEX IF NOT EXISTS idx_f2m_items_kind ON f2m_items(kind);
CREATE INDEX IF NOT EXISTS idx_f2m_items_status ON f2m_items(status);
CREATE INDEX IF NOT EXISTS idx_f2m_items_updated ON f2m_items(updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_f2m_items_url ON f2m_items(source_url);
-- ایندکس‌های ستون‌های جدید (site، imdb_rating، title) عمداً اینجا نیستند:
-- روی پایگاه‌داده‌های قدیمی، جدول f2m_items این ستون‌ها را ندارد و ساخت ایندکس
-- پیش از ALTER TABLE با خطای «no such column: site» شکست می‌خورد. آن‌ها در
-- migrate_path_indexes پس از افزودن ستون‌ها ساخته می‌شوند.

CREATE TABLE IF NOT EXISTS f2m_assets (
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

CREATE INDEX IF NOT EXISTS idx_f2m_assets_movie ON f2m_assets(movie_id, kind);
CREATE INDEX IF NOT EXISTS idx_f2m_assets_role ON f2m_assets(role);

CREATE TABLE IF NOT EXISTS f2m_runs (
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
