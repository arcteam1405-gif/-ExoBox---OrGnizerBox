"""M7 - SQLite storage: schema, idempotent upserts, FTS5, views, export.

WAL mode, one transaction per item, all media paths stored relative so the
whole ``catalog/`` folder stays portable.
"""

from __future__ import annotations

import json
import logging
import sqlite3
import time
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Iterable, Iterator

from .config import Settings
from .utils import (clean_text, normalize_search_compact, normalize_search_text,
                    sanitize_sensitive, stable_id, unify_persian, utc_now,
                    write_json_atomic)

SCHEMA_VERSION = 5
SCRAPER_VERSION = "1.1.3"

SCHEMA = """
PRAGMA journal_mode=WAL;
PRAGMA busy_timeout=30000;
PRAGMA synchronous=NORMAL;
PRAGMA foreign_keys=ON;
BEGIN IMMEDIATE;

CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT
);

CREATE TABLE IF NOT EXISTS titles (
    id TEXT PRIMARY KEY,
    type TEXT NOT NULL CHECK (type IN ('movie','series')),
    is_animation INTEGER DEFAULT 0,
    animation_kind TEXT,
    animation_type TEXT,
    is_anime INTEGER DEFAULT 0,
    anime_type TEXT,
    is_iranian INTEGER DEFAULT 0,
    plot_fa TEXT,
    is_documentary INTEGER DEFAULT 0,
    title_fa TEXT,
    title_en TEXT,
    title_en_norm TEXT NOT NULL,
    aka TEXT,
    year INTEGER,
    countries TEXT,
    country_inferred INTEGER DEFAULT 0,
    languages TEXT,
    genres TEXT,
    genres_slug TEXT,
    imdb_rating REAL,
    imdb_id TEXT,
    tmdb_id TEXT,
    runtime_min INTEGER,
    age_rating_raw TEXT DEFAULT '',
    age_rating_norm TEXT,
    age_rating_system TEXT DEFAULT '',
    age_rating_country TEXT DEFAULT '',
    age_rating_min_age INTEGER,
    age_rating_source TEXT DEFAULT '',
    age_rating_status TEXT DEFAULT '',
    age_rating_conflict INTEGER DEFAULT 0,
    age_rating_manual INTEGER DEFAULT 0,
    age_badge_site TEXT,
    mpaa_rating TEXT,
    synopsis_short TEXT,
    synopsis_full TEXT,
    directors TEXT,
    writers TEXT,
    studios TEXT,
    budget_usd INTEGER,
    box_office_usd INTEGER,
    like_pct REAL,
    likes INTEGER,
    dislikes INTEGER,
    user_rating_pct REAL,
    votes INTEGER,
    status TEXT DEFAULT 'completed',
    latest_season INTEGER,
    latest_episode INTEGER,
    has_dub INTEGER DEFAULT 0,
    has_hardsub INTEGER DEFAULT 0,
    has_sub INTEGER DEFAULT 0,
    dual_audio INTEGER DEFAULT 0,
    uncut INTEGER DEFAULT 0,
    has_1080 INTEGER DEFAULT 0,
    audio_langs TEXT,
    subtitle_langs TEXT,
    meta_json TEXT,
    release_dates TEXT,
    site_published_at TEXT,
    site_updated_note TEXT,
    merge_confidence REAL DEFAULT 1.0,
    completeness REAL DEFAULT 0,
    first_seen TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS people (
    id TEXT PRIMARY KEY,
    name_en TEXT,
    name_en_norm TEXT UNIQUE,
    name_fa TEXT,
    aliases TEXT,
    photo_asset_id TEXT,
    imdb_id TEXT,
    tmdb_id TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS title_people (
    title_id TEXT NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    person_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
    role_type TEXT NOT NULL CHECK (role_type IN ('actor','director','writer')),
    character_name TEXT,
    billing_order INTEGER,
    PRIMARY KEY (title_id, person_id, role_type)
);

CREATE TABLE IF NOT EXISTS assets (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('poster','banner','actor_photo')),
    title_id TEXT,
    person_id TEXT,
    source_url TEXT,
    file_path TEXT,
    width INTEGER,
    height INTEGER,
    format TEXT,
    bytes INTEGER,
    sha256 TEXT,
    status TEXT DEFAULT 'ok',
    error TEXT,
    error_kind TEXT DEFAULT '',
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS trailers (
    id TEXT PRIMARY KEY,
    title_id TEXT,
    source_page TEXT,
    source_url TEXT,
    kind TEXT DEFAULT 'direct',
    file_path TEXT,
    duration_s REAL,
    width INTEGER,
    height INTEGER,
    bytes_raw INTEGER,
    bytes_compressed INTEGER,
    crf INTEGER,
    status TEXT DEFAULT 'ok',
    error TEXT,
    error_kind TEXT DEFAULT '',
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS title_age_ratings (
    id TEXT PRIMARY KEY,
    title_id TEXT NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    raw_value TEXT NOT NULL DEFAULT '',
    normalized TEXT NOT NULL DEFAULT '',
    system TEXT NOT NULL DEFAULT '',
    country TEXT NOT NULL DEFAULT '',
    min_age INTEGER,
    status TEXT NOT NULL DEFAULT 'unknown',
    source_site TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    evidence TEXT NOT NULL DEFAULT '',
    manual INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS content_warnings (
    id TEXT PRIMARY KEY,
    title_id TEXT NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    category TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('present','absent','unknown')),
    severity TEXT NOT NULL DEFAULT 'unknown'
        CHECK (severity IN ('none','mild','moderate','severe','unknown')),
    source_site TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    evidence TEXT NOT NULL DEFAULT '',
    manual INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS sources (
    id TEXT PRIMARY KEY,
    site TEXT NOT NULL,
    title_id TEXT,
    url TEXT NOT NULL,
    slug TEXT,
    last_crawled TEXT,
    etag TEXT,
    last_modified TEXT,
    parser_version TEXT,
    item_status TEXT,
    UNIQUE (site, url)
);

CREATE TABLE IF NOT EXISTS versions (
    id TEXT PRIMARY KEY,
    title_id TEXT NOT NULL,
    source_id TEXT,
    audio TEXT NOT NULL CHECK (audio IN ('dubbed_dual','hardsub')),
    label_fa TEXT,
    season INTEGER,
    episodes_count INTEGER,
    quality TEXT,
    encoder TEXT,
    avg_size TEXT,
    airing INTEGER DEFAULT 0,
    note TEXT,
    UNIQUE (title_id, audio, season)
);

CREATE TABLE IF NOT EXISTS links (
    id TEXT PRIMARY KEY,
    version_id TEXT,
    title_id TEXT NOT NULL,
    season INTEGER,
    episode INTEGER,
    quality INTEGER NOT NULL CHECK (quality IN (480,720)),
    url_raw TEXT NOT NULL,
    url_canonical TEXT,
    resolved_url TEXT,
    host TEXT,
    host_scope TEXT DEFAULT 'user_domain',
    ext TEXT,
    filename_norm TEXT,
    size_bytes INTEGER,
    status TEXT DEFAULT 'unverified',
    checked_at TEXT
);

CREATE TABLE IF NOT EXISTS subtitles (
    id TEXT PRIMARY KEY,
    title_id TEXT,
    source_id TEXT,
    lang TEXT DEFAULT 'fa',
    url TEXT NOT NULL,
    local_path TEXT
);

CREATE TABLE IF NOT EXISTS items_state (
    site TEXT NOT NULL,
    url TEXT NOT NULL,
    kind TEXT DEFAULT 'detail',
    status TEXT DEFAULT 'discovered',
    reason TEXT,
    attempts INTEGER DEFAULT 0,
    lease_until TEXT,
    updated_at TEXT,
    PRIMARY KEY (site, url)
);

CREATE TABLE IF NOT EXISTS errors (
    id TEXT PRIMARY KEY,
    title_id TEXT,
    title_name TEXT,
    stage TEXT NOT NULL,
    site TEXT DEFAULT '',
    url TEXT DEFAULT '',
    message TEXT,
    attempts INTEGER DEFAULT 1,
    kind TEXT DEFAULT 'temporary',
    status TEXT DEFAULT 'open',
    created_at TEXT,
    updated_at TEXT,
    last_attempt_at TEXT
);

CREATE TABLE IF NOT EXISTS review_queue (
    id TEXT PRIMARY KEY,
    title_a TEXT,
    title_b TEXT,
    reason TEXT,
    created_at TEXT
);

CREATE TABLE IF NOT EXISTS site_counters (
    site TEXT NOT NULL,
    section TEXT NOT NULL,
    count INTEGER,
    checked_at TEXT,
    PRIMARY KEY (site, section)
);

CREATE INDEX IF NOT EXISTS idx_titles_norm_year ON titles(title_en_norm, year);
CREATE INDEX IF NOT EXISTS idx_titles_type ON titles(type);
CREATE INDEX IF NOT EXISTS idx_titles_type_year ON titles(type, year DESC);
CREATE INDEX IF NOT EXISTS idx_titles_year ON titles(year DESC);
CREATE INDEX IF NOT EXISTS idx_titles_rating ON titles(imdb_rating DESC);
CREATE INDEX IF NOT EXISTS idx_sources_slug ON sources(slug);
CREATE INDEX IF NOT EXISTS idx_trailers_title_status ON trailers(title_id, status);
CREATE INDEX IF NOT EXISTS idx_links_title_quality ON links(title_id, quality);
CREATE INDEX IF NOT EXISTS idx_links_filename ON links(filename_norm);
CREATE INDEX IF NOT EXISTS idx_title_people_person ON title_people(person_id);
CREATE INDEX IF NOT EXISTS idx_sources_url ON sources(url);
CREATE INDEX IF NOT EXISTS idx_items_state_status ON items_state(site, status);
CREATE INDEX IF NOT EXISTS idx_assets_title ON assets(title_id, kind);
CREATE INDEX IF NOT EXISTS idx_errors_status ON errors(status, kind, stage);
CREATE INDEX IF NOT EXISTS idx_errors_stage ON errors(stage);

CREATE VIRTUAL TABLE IF NOT EXISTS titles_fts USING fts5(
    title_fa, title_en, aka, content='titles', content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS titles_ai AFTER INSERT ON titles BEGIN
    INSERT INTO titles_fts(rowid, title_fa, title_en, aka)
    VALUES (new.rowid, new.title_fa, new.title_en, new.aka);
END;

CREATE TRIGGER IF NOT EXISTS titles_ad AFTER DELETE ON titles BEGIN
    INSERT INTO titles_fts(titles_fts, rowid, title_fa, title_en, aka)
    VALUES ('delete', old.rowid, old.title_fa, old.title_en, old.aka);
END;

CREATE TRIGGER IF NOT EXISTS titles_au AFTER UPDATE ON titles BEGIN
    INSERT INTO titles_fts(titles_fts, rowid, title_fa, title_en, aka)
    VALUES ('delete', old.rowid, old.title_fa, old.title_en, old.aka);
    INSERT INTO titles_fts(rowid, title_fa, title_en, aka)
    VALUES (new.rowid, new.title_fa, new.title_en, new.aka);
END;

CREATE VIEW IF NOT EXISTS v_catalog AS
SELECT
    t.id, t.type, t.is_animation, t.animation_kind, t.title_fa, t.title_en,
    t.year, t.status, t.has_dub, t.has_hardsub, t.dual_audio, t.has_1080,
    t.imdb_rating, t.countries, t.genres,
    (SELECT a.file_path FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster'
       AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '' LIMIT 1) AS poster_path,
    (SELECT a.file_path FROM assets a WHERE a.title_id = t.id AND a.kind = 'banner'
       AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '' LIMIT 1) AS banner_path,
    (SELECT tr.file_path FROM trailers tr WHERE tr.title_id = t.id AND tr.status IN ('ok','oversize')
       AND COALESCE(tr.file_path,'') <> '' LIMIT 1) AS trailer_path,
    (SELECT group_concat(DISTINCT l.quality) FROM links l WHERE l.title_id = t.id) AS qualities,
    CASE WHEN EXISTS (SELECT 1 FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster'
                        AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '')
         THEN 1 ELSE 0 END AS has_poster,
    CASE WHEN EXISTS (SELECT 1 FROM assets a WHERE a.title_id = t.id AND a.kind = 'banner'
                        AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '')
         THEN 1 ELSE 0 END AS has_banner,
    CASE WHEN EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.status IN ('ok','oversize')
                        AND COALESCE(tr.file_path,'') <> '')
         THEN 1 ELSE 0 END AS has_trailer,
    CASE WHEN EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.status = 'none'
                      AND tr.kind = 'none' AND tr.error = 'no trailer exists')
              AND NOT EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.kind <> 'none')
         THEN 1 ELSE 0 END AS no_trailer,
    CASE WHEN COALESCE(TRIM(t.title_en_norm),'') <> '' AND COALESCE(TRIM(t.title_en),'') <> ''
              AND t.year > 0
              AND COALESCE(NULLIF(TRIM(t.synopsis_short),''), NULLIF(TRIM(t.synopsis_full),'')) IS NOT NULL
              AND typeof(t.imdb_rating) IN ('integer','real') AND t.imdb_rating > 0 AND t.imdb_rating <= 10
              AND CASE WHEN json_valid(t.genres) THEN json_array_length(t.genres) > 0 ELSE 0 END
              AND CASE WHEN json_valid(t.countries) THEN json_array_length(t.countries) > 0 ELSE 0 END
              AND EXISTS (SELECT 1 FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster'
                            AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '')
              AND EXISTS (SELECT 1 FROM assets a WHERE a.title_id = t.id AND a.kind = 'banner'
                            AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '')
              AND (EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.status IN ('ok','oversize')
                            AND COALESCE(tr.file_path,'') <> '')
                   OR (EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.status = 'none'
                               AND tr.kind = 'none' AND tr.error = 'no trailer exists')
                       AND NOT EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.kind <> 'none')))
         THEN 1 ELSE 0 END AS is_complete
FROM titles t;
"""

JSON_FIELDS = ("aka", "countries", "languages", "genres", "genres_slug", "directors",
               "writers", "studios", "release_dates", "audio_langs", "subtitle_langs",
               "meta_json")


def _unify(value: str) -> str:
    return (value or "").replace("ي", "ی").replace("ك", "ک")


_LOCK_MARKERS = ("locked", "busy")


class SchemaVersionError(RuntimeError):
    """The database was written by a newer schema than this code supports."""


class Store:
    """Thin, explicit SQLite wrapper. All writes are idempotent."""

    def __init__(self, settings: Settings, logger: logging.Logger, *, init_schema: bool = True) -> None:
        self.settings = settings
        self.logger = logger
        self.db_path = settings.db_path
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.conn = sqlite3.connect(self.db_path, timeout=60, check_same_thread=False)
        self.conn.row_factory = sqlite3.Row
        self._tx_depth = 0
        self.conn.execute("PRAGMA busy_timeout=60000")
        self.conn.create_function("exo_norm", 1, normalize_search_text, deterministic=True)
        self.conn.create_function("exo_compact", 1, normalize_search_compact, deterministic=True)
        if init_schema:
            try:
                row = self.conn.execute(
                    "SELECT value FROM meta WHERE key = 'schema_version'"
                ).fetchone()
            except sqlite3.OperationalError:
                row = None
            if row is not None:
                try:
                    existing = int(str(row[0]).strip())
                except (TypeError, ValueError):
                    existing = 0
                if existing > SCHEMA_VERSION:
                    self.conn.close()
                    raise SchemaVersionError(
                        f"database schema version {existing} is newer than supported "
                        f"version {SCHEMA_VERSION}: {self.db_path}"
                    )
            try:
                self.conn.executescript(SCHEMA)
                # DDL, migration and all version markers must succeed together.
                self._tx_depth = 1
                self._migrate()
                self._set_meta("schema_version", str(SCHEMA_VERSION))
                self._set_meta("scraper_version", SCRAPER_VERSION)
                self._set_meta("generated_at", utc_now())
                self.conn.commit()
                self._tx_depth = 0
            except BaseException:
                # Migration failed: roll back uncommitted changes and release the file.
                try:
                    self.conn.rollback()
                except sqlite3.Error:
                    pass
                self.conn.close()
                raise
        else:
            # Worker connection: the parent process already created the schema.
            # Skip DDL/WAL pragma writes that compete for the database lock.
            self.conn.execute("PRAGMA foreign_keys=ON")
            self.conn.execute("PRAGMA synchronous=NORMAL")

    # -- migrations ----------------------------------------------------
    def _migrate(self) -> None:
        """Bring an older database up to the current schema (idempotent)."""
        columns = {col["name"] for col in self.conn.execute("PRAGMA table_info(titles)")}
        for name, ddl in (
            ("has_sub", "INTEGER DEFAULT 0"),
            ("audio_langs", "TEXT"),
            ("subtitle_langs", "TEXT"),
            ("meta_json", "TEXT"),
            ("media_type", "TEXT"),
            ("animation_type", "TEXT"),
            ("is_anime", "INTEGER DEFAULT 0"),
            ("anime_type", "TEXT"),
            ("is_iranian", "INTEGER DEFAULT 0"),
            ("plot_fa", "TEXT"),
            ("age_rating_raw", "TEXT DEFAULT ''"),
            ("age_rating_norm", "TEXT"),
            ("age_rating_system", "TEXT DEFAULT ''"),
            ("age_rating_country", "TEXT DEFAULT ''"),
            ("age_rating_min_age", "INTEGER"),
            ("age_rating_source", "TEXT DEFAULT ''"),
            ("age_rating_status", "TEXT DEFAULT ''"),
            ("age_rating_conflict", "INTEGER DEFAULT 0"),
            ("age_rating_manual", "INTEGER DEFAULT 0"),
        ):
            if name not in columns:
                self.conn.execute(f"ALTER TABLE titles ADD COLUMN {name} {ddl}")
        for column in ("is_anime", "is_iranian"):
            self.conn.execute(
                f"UPDATE titles SET {column} = 0 WHERE {column} IS NULL")
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_titles_type_year ON titles(type, year DESC)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_titles_year ON titles(year DESC)")
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_titles_animation ON titles(is_animation, animation_type)")
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_titles_anime ON titles(is_anime, anime_type)")
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_titles_iranian ON titles(is_iranian, type, year DESC)")
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_titles_dub ON titles(has_dub, has_hardsub, has_sub)")
        # ستون‌های نسخه ۴: lease صف و دسته‌بندی خطای رسانه‌ها
        for table, name, ddl in (
            ("items_state", "lease_until", "TEXT"),
            ("assets", "error_kind", "TEXT DEFAULT ''"),
            ("trailers", "error_kind", "TEXT DEFAULT ''"),
            ("trailers", "processing", "TEXT"),
        ):
            cols = {col["name"] for col in self.conn.execute(f"PRAGMA table_info({table})")}
            if name not in cols:
                self.conn.execute(f"ALTER TABLE {table} ADD COLUMN {name} {ddl}")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_errors_status ON errors(status, kind, stage)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_errors_stage ON errors(stage)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_age_ratings_title ON title_age_ratings(title_id)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_warnings_title ON content_warnings(title_id, category)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_titles_imdb ON titles(imdb_id)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_titles_tmdb ON titles(tmdb_id)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_titles_documentary ON titles(is_documentary, type, year DESC)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_titles_age_status ON titles(age_rating_status)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_versions_title ON versions(title_id, audio, season)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_sources_title ON sources(title_id, site)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_links_title ON links(title_id, status)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_subtitles_title ON subtitles(title_id)")
        # نمای کاتالوگ با ستون‌های تکمیل بازسازی شود.
        view_start = SCHEMA.index("CREATE VIEW IF NOT EXISTS v_catalog")
        view_sql = SCHEMA[view_start:].strip().rstrip(";")
        self.conn.execute("DROP VIEW IF EXISTS v_catalog")
        self.conn.execute(view_sql)
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_titles_rating ON titles(imdb_rating DESC)")
        self.conn.execute("CREATE INDEX IF NOT EXISTS idx_sources_slug ON sources(slug)")
        self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_trailers_title_status ON trailers(title_id, status)")
        # نسخه ۱ فقط سایت‌های داخلی را قبول می‌کرد؛ افزونه‌ها هر site key دارند.
        row = self.conn.execute(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'sources'"
        ).fetchone()
        if row and row["sql"] and "CHECK (site IN" in row["sql"]:
            # executescript would implicitly commit the enclosing migration.
            self.conn.execute(
                "CREATE TABLE sources_new ("
                " id TEXT PRIMARY KEY, site TEXT NOT NULL, title_id TEXT, url TEXT NOT NULL,"
                " slug TEXT, last_crawled TEXT, etag TEXT, last_modified TEXT,"
                " parser_version TEXT, item_status TEXT, UNIQUE (site, url))")
            self.conn.execute(
                "INSERT INTO sources_new SELECT id, site, title_id, url, slug, last_crawled, etag,"
                " last_modified, parser_version, item_status FROM sources")
            self.conn.execute("DROP TABLE sources")
            self.conn.execute("ALTER TABLE sources_new RENAME TO sources")
            self.conn.execute("CREATE INDEX idx_sources_url ON sources(url)")
            self.conn.execute("CREATE INDEX idx_sources_slug ON sources(slug)")
            self.conn.execute("CREATE INDEX idx_sources_title ON sources(title_id, site)")
        self._commit()

    # -- plumbing ------------------------------------------------------
    def close(self) -> None:
        try:
            self._commit()
        finally:
            self.conn.close()

    @contextmanager
    def tx(self) -> Iterator[sqlite3.Connection]:
        # SQLite waits on busy_timeout. A context manager cannot replay its caller.
        try:
            yield self.conn
            self._commit()
        except BaseException:
            if not self._tx_depth:
                self.rollback()
            raise

    def _commit(self) -> None:
        if self._tx_depth > 0:
            return
        self.conn.commit()

    @contextmanager
    def transaction(self) -> Iterator[sqlite3.Connection]:
        """Atomic multi-step write (all child rows succeed or nothing is saved)."""
        if self._tx_depth > 0:
            self._tx_depth += 1
            try:
                yield self.conn
            finally:
                self._tx_depth -= 1
            return
        if self.conn.in_transaction:
            self._commit()
        self.conn.execute("BEGIN IMMEDIATE")
        self._tx_depth = 1
        try:
            yield self.conn
            self.conn.commit()
        except BaseException:
            try:
                self.conn.rollback()
            except sqlite3.Error:
                pass
            raise
        finally:
            self._tx_depth = 0

    def rollback(self) -> None:
        """تراکنشِ نیمه‌کاره را ببندد؛ وگرنه قفل نوشتن برای بقیه workerها می‌ماند."""
        try:
            self.conn.rollback()
        except sqlite3.Error:
            pass

    def _set_meta(self, key: str, value: str) -> None:
        self.conn.execute("INSERT INTO meta(key, value) VALUES(?, ?) "
                          "ON CONFLICT(key) DO UPDATE SET value = excluded.value", (key, value))
        self._commit()

    def set_meta(self, key: str, value: str) -> None:
        self._set_meta(key, value)

    def get_meta(self, key: str, default: str = "") -> str:
        row = self.conn.execute("SELECT value FROM meta WHERE key = ?", (key,)).fetchone()
        return row["value"] if row else default

    # -- frontier ------------------------------------------------------
    def queue_urls(self, site: str, urls: Iterable[tuple[str, str]]) -> int:
        added = 0
        with self.tx() as conn:
            for url, kind in urls:
                cur = conn.execute(
                    "INSERT INTO items_state(site, url, kind, status, updated_at) "
                    "VALUES(?,?,?,'discovered',?) ON CONFLICT(site, url) DO NOTHING",
                    (site, url, kind, utc_now()),
                )
                added += cur.rowcount
        return added

    def next_urls(
        self, site: str, limit: int, statuses: tuple[str, ...] = ("discovered",),
        max_attempts: int = 3,
    ) -> list[sqlite3.Row]:
        """آیتم‌های تازه و آیتم‌های ناموفقی که هنوز شانس تلاش دارند (به‌ترتیب اولویت)."""
        placeholders = ",".join("?" for _ in statuses)
        return list(self.conn.execute(
            f"SELECT * FROM items_state WHERE site = ? "
            f"AND (status IN ({placeholders}) OR (status = 'failed' AND attempts < ? "
            "AND NOT EXISTS (SELECT 1 FROM errors e WHERE e.status = 'open' "
            "AND e.kind = 'permanent' AND e.site = items_state.site "
            "AND e.url = items_state.url))) "
            "ORDER BY CASE status WHEN 'failed' THEN 1 ELSE 0 END, rowid DESC LIMIT ?",
            (site, *statuses, max(0, int(max_attempts)), limit),
        ))

    def mark_items(self, site: str, urls: Iterable[str], status: str, reason: str = "",
                   count_attempt: bool = True) -> None:
        with self.tx() as conn:
            for url in urls:
                conn.execute(
                    "UPDATE items_state SET status = ?, reason = ?, lease_until = NULL, "
                    "attempts = attempts + ?, updated_at = ? WHERE site = ? AND url = ?",
                    (status, reason, 1 if count_attempt else 0, utc_now(), site, url),
                )

    def requeue_items(self, site: str, urls: Iterable[str], reason: str = "") -> None:
        """برگرداندن آیتم به صف بدون جریمه‌ی تلاش (مثلاً بعد از قطع نشست)."""
        self.mark_items(site, urls, "discovered", reason, count_attempt=False)

    def requeue_failed(self, site: str) -> int:
        """شروع دوباره‌ی آیتم‌های ناموفق در حالت بی‌وقفه تا هیچ داده‌ای جا نماند."""
        with self.tx() as conn:
            cur = conn.execute(
                "UPDATE items_state SET status = 'discovered', attempts = 0, lease_until = NULL, "
                "updated_at = ? WHERE site = ? AND status = 'failed' AND NOT EXISTS ("
                "SELECT 1 FROM errors e WHERE e.status = 'open' AND e.kind = 'permanent' "
                "AND e.site = items_state.site AND e.url = items_state.url)",
                (utc_now(), site),
            )
            return cur.rowcount

    def item_status_counts(self, site: str) -> dict[str, int]:
        rows = self.conn.execute(
            "SELECT status, COUNT(*) AS c FROM items_state WHERE site = ? GROUP BY status", (site,)
        )
        return {row["status"]: row["c"] for row in rows}

    def known_urls(self, site: str) -> set[str]:
        return {row["url"] for row in self.conn.execute(
            "SELECT url FROM sources WHERE site = ?", (site,))}

    # -- parallel lease-based claims -----------------------------------
    def _claim_conn(self) -> sqlite3.Connection:
        conn = sqlite3.connect(self.db_path, timeout=30, isolation_level=None)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA busy_timeout=30000")
        conn.execute("PRAGMA foreign_keys=ON")
        return conn

    @staticmethod
    def _iso_ago(seconds: int) -> str:
        from datetime import datetime, timedelta, timezone

        return (datetime.now(timezone.utc) - timedelta(seconds=int(seconds))).isoformat(
            timespec="seconds")

    def claim_urls(self, site: str, limit: int, lease_seconds: int = 900,
                   max_attempts: int = 3) -> list[dict[str, Any]]:
        """برداشتن اتمی کار با lease: هیچ URL بین workerها دوبار برداشته نمی‌شود."""
        conn = self._claim_conn()
        try:
            now = utc_now()
            lease_until = self._iso_ago(-int(lease_seconds))
            for _ in range(5):
                try:
                    conn.execute("BEGIN IMMEDIATE")
                    rows = conn.execute(
                        "SELECT * FROM items_state WHERE site = ? AND ("
                        " status IN ('discovered') OR (status = 'failed' AND attempts < ? "
                        "AND NOT EXISTS (SELECT 1 FROM errors e WHERE e.status = 'open' "
                        "AND e.kind = 'permanent' AND e.site = items_state.site "
                        "AND e.url = items_state.url))"
                        " OR (status = 'in_progress' AND (lease_until IS NULL OR lease_until < ?))"
                        ") ORDER BY CASE status WHEN 'failed' THEN 1 ELSE 0 END, rowid DESC LIMIT ?",
                        (site, max(0, int(max_attempts)), now, max(1, int(limit))),
                    ).fetchall()
                    for row in rows:
                        conn.execute(
                            "UPDATE items_state SET status = 'in_progress', lease_until = ?, "
                            "updated_at = ? WHERE site = ? AND url = ?",
                            (lease_until, now, site, row["url"]),
                        )
                    conn.execute("COMMIT")
                    return [dict(row) for row in rows]
                except sqlite3.OperationalError as exc:
                    try:
                        conn.execute("ROLLBACK")
                    except sqlite3.Error:
                        pass
                    if "locked" in str(exc).lower() or "busy" in str(exc).lower():
                        time.sleep(0.15)
                        continue
                    raise
            return []
        finally:
            conn.close()

    def claim_media(self, table: str, lease_seconds: int = 900, kind: str = "",
                    limit: int = 1, exclude_permanent: bool = True,
                    retry_after_seconds: int = 300, *, movies_only: bool = False,
                    host_available=None, title_available=None) -> list[dict[str, Any]]:
        """برداشتن اتمی ردیف رسانه (تصویر/تریلر) برای دانلود موازی."""
        if table not in ("trailers", "assets"):
            raise ValueError("table must be trailers or assets")
        conn = self._claim_conn()
        try:
            if host_available is not None:
                conn.create_function("media_host_available", 1, host_available)
            if title_available is not None:
                conn.create_function("media_title_available", 1, title_available)
            now = utc_now()
            stale = self._iso_ago(int(lease_seconds))
            retry_before = self._iso_ago(int(retry_after_seconds))
            for _ in range(5):
                try:
                    conn.execute("BEGIN IMMEDIATE")
                    site_sql = "(SELECT site FROM sources WHERE title_id = m.title_id ORDER BY site LIMIT 1)"
                    if table == "trailers":
                        site_sql = ("(SELECT site FROM sources WHERE title_id = m.title_id "
                                    "AND url = m.source_page ORDER BY site LIMIT 1)")
                    priority = ("CASE WHEN m.status IN ('pending','missing') THEN 0 "
                                "WHEN m.status = 'downloading' THEN 1 ELSE 2 END, "
                                "COALESCE(t.is_iranian,0) DESC, CASE WHEN t.type = 'movie' THEN 0 ELSE 1 END, m.rowid")
                    group_titles = table == "trailers" and limit > 1
                    ranking = (f", ROW_NUMBER() OVER (PARTITION BY m.title_id ORDER BY {priority}) AS title_rank, "
                               f"ROW_NUMBER() OVER (ORDER BY {priority}) AS queue_rank" if group_titles else "")
                    sql = (
                        f"SELECT m.*, {site_sql} AS site, "
                        "COALESCE(t.is_iranian,0) AS is_iranian, t.type AS title_type "
                        f"{ranking} "
                        f"FROM {table} m LEFT JOIN titles t ON t.id = m.title_id "
                        "WHERE (m.status IN ('pending','missing') "
                        "   OR (m.status IN ('failed','unverified') AND COALESCE(m.updated_at,'') < ?) "
                        "   OR (m.status = 'downloading' AND COALESCE(m.updated_at,'') < ?)) "
                    )
                    params: list[Any] = [retry_before, stale]
                    if exclude_permanent:
                        sql += "AND COALESCE(m.error_kind,'') <> 'permanent' "
                    if table == "assets" and kind:
                        sql += "AND m.kind = ? "
                        params.append(kind)
                    if table == "trailers":
                        sql += ("AND NOT EXISTS (SELECT 1 FROM trailers o WHERE o.title_id = m.title_id "
                                "AND ((o.status IN ('ok','oversize') AND COALESCE(o.file_path,'') <> '') "
                                "OR (o.status = 'downloading' AND o.updated_at >= ?))) ")
                        params.append(stale)
                        sql += ("AND (COALESCE(m.source_page,'') = '' OR "
                                "EXISTS (SELECT 1 FROM sources s WHERE s.title_id = m.title_id AND s.url = m.source_page)) ")
                        sql += ("AND (COALESCE(m.error,'') NOT GLOB 'HTTP 40[13]*' AND "
                                "COALESCE(m.error,'') NOT GLOB 'HTTP 451*' OR m.updated_at < ?) ")
                        params.append(self._iso_ago(6 * 3600))
                        if movies_only:
                            sql += "AND t.type = 'movie' "
                        if host_available is not None:
                            sql += "AND media_host_available(m.source_url) "
                        if title_available is not None:
                            sql += "AND media_title_available(m.title_id) "
                    if group_titles:
                        sql = f"SELECT * FROM ({sql}) WHERE title_rank = 1 ORDER BY queue_rank LIMIT ?"
                    else:
                        sql += f"ORDER BY {priority} LIMIT ?"
                    params.append(max(1, int(limit)))
                    rows = conn.execute(sql, params).fetchall()
                    for row in rows:
                        conn.execute(
                            f"UPDATE {table} SET status = 'downloading', updated_at = ? WHERE id = ?",
                            (now, row["id"]),
                        )
                    conn.execute("COMMIT")
                    return [{**dict(row), "claimed_at": now} for row in rows]
                except sqlite3.OperationalError as exc:
                    try:
                        conn.execute("ROLLBACK")
                    except sqlite3.Error:
                        pass
                    if "locked" in str(exc).lower() or "busy" in str(exc).lower():
                        time.sleep(0.15)
                        continue
                    raise
            return []
        finally:
            conn.close()

    # -- titles --------------------------------------------------------
    @staticmethod
    def title_id(title_en_norm: str, year: int | None, kind: str) -> str:
        return stable_id("title", title_en_norm or "unknown", year or 0, kind)

    def _record_review(self, title_a: str, title_b: str, reason: str) -> str:
        rid = stable_id("review", title_a, title_b, reason)
        self.conn.execute(
            "INSERT OR IGNORE INTO review_queue(id, title_a, title_b, reason, created_at) "
            "VALUES(?,?,?,?,?)",
            (rid, title_a, title_b, reason[:500], utc_now()),
        )
        self._commit()
        return rid

    def record_review_pair(self, title_a: str, title_b: str, reason: str) -> str:
        return self._record_review(title_a, title_b, reason)

    @staticmethod
    def _conflicting_ids(row: sqlite3.Row, imdb_id: str | None, tmdb_id: str | None) -> bool:
        """True when both sides have verified external ids and they differ."""
        row_imdb = (row["imdb_id"] or "").strip()
        row_tmdb = (row["tmdb_id"] or "").strip()
        if imdb_id and row_imdb and imdb_id.strip() != row_imdb:
            return True
        if tmdb_id and row_tmdb and tmdb_id.strip() != row_tmdb:
            return True
        return False

    def find_title(
        self, title_en_norm: str, year: int | None, kind: str,
        imdb_id: str | None = None, tmdb_id: str | None = None,
    ) -> sqlite3.Row | None:
        """Deterministic canonical identity lookup.

        Order: verified IMDb/TMDB id compatible with type and year, then exact
        normalized title + year + type, then unknown-year title + type. Remakes
        (different known years), movies vs series, and conflicting verified ids
        stay separate. Ambiguous matches are recorded in review_queue.
        """
        if imdb_id:
            rows = self.conn.execute(
                "SELECT * FROM titles WHERE imdb_id = ? AND type = ? ORDER BY rowid",
                (imdb_id, kind),
            ).fetchall()
            rows = [r for r in rows if not self._conflicting_ids(r, imdb_id, tmdb_id)]
            if rows:
                if year:
                    compatible = [r for r in rows if not r["year"] or abs(int(r["year"]) - int(year)) <= 1]
                    if compatible:
                        return compatible[0]
                    self._record_review(rows[0]["id"], f"imdb:{imdb_id}",
                                        f"same IMDb id but year differs ({rows[0]['year']} vs {year})")
                    return None
                return rows[0]
        if tmdb_id:
            rows = self.conn.execute(
                "SELECT * FROM titles WHERE tmdb_id = ? AND type = ? ORDER BY rowid",
                (tmdb_id, kind),
            ).fetchall()
            rows = [r for r in rows if not self._conflicting_ids(r, imdb_id, tmdb_id)]
            if rows:
                if year:
                    compatible = [r for r in rows if not r["year"] or abs(int(r["year"]) - int(year)) <= 1]
                    if compatible:
                        return compatible[0]
                    self._record_review(rows[0]["id"], f"tmdb:{tmdb_id}",
                                        f"same TMDB id but year differs ({rows[0]['year']} vs {year})")
                    return None
                return rows[0]
        if not title_en_norm:
            return None
        if year:
            candidates = self.conn.execute(
                "SELECT * FROM titles WHERE title_en_norm = ? AND type = ? "
                "AND (COALESCE(year,0) = ? OR year IS NULL) ORDER BY COALESCE(year,0) DESC, rowid",
                (title_en_norm, kind, int(year)),
            ).fetchall()
        else:
            candidates = self.conn.execute(
                "SELECT * FROM titles WHERE title_en_norm = ? AND type = ? "
                "ORDER BY COALESCE(year,0) DESC, rowid", (title_en_norm, kind),
            ).fetchall()
        usable: list[sqlite3.Row] = []
        for row in candidates:
            if self._conflicting_ids(row, imdb_id, tmdb_id):
                self._record_review(
                    row["id"], imdb_id or tmdb_id or title_en_norm,
                    f"conflicting external id: stored={row['imdb_id'] or row['tmdb_id']} incoming={imdb_id or tmdb_id}",
                )
                continue
            # Do not attach an unknown-year incoming record to one of several remakes.
            if not year and len(candidates) > 1:
                self._record_review(row["id"], title_en_norm,
                                    "ambiguous year: multiple titles share the normalized name")
                continue
            usable.append(row)
        if not usable:
            return None
        exact = [r for r in usable if r["year"] and int(r["year"]) == int(year or 0)]
        if exact:
            return exact[0]
        unknown_year = [r for r in usable if not r["year"]]
        if year and unknown_year:
            return unknown_year[0]
        if not year:
            return usable[0]
        return None

    def find_title_from_any_site(
        self, title_en_norm: str, year: int | None, exclude_site: str,
        kind: str | None = None,
    ) -> sqlite3.Row | None:
        """اگر همین اثر قبلاً از سایت دیگری ثبت شده باشد، ردیفش را برمی‌گرداند."""
        if not title_en_norm:
            return None
        sql = (
            "SELECT t.*, s.site AS _source_site FROM titles t "
            "JOIN sources s ON s.title_id = t.id "
            "WHERE t.title_en_norm = ? AND s.site <> ?"
        )
        params: list[Any] = [title_en_norm, exclude_site]
        if kind:
            sql += " AND t.type = ?"
            params.append(kind)
        sql += " ORDER BY CASE WHEN s.site = 'f2m' THEN 0 ELSE 1 END LIMIT 20"
        for row in self.conn.execute(sql, params).fetchall():
            if year and row["year"] and abs(int(row["year"]) - int(year)) > 1:
                continue
            return row
        return None

    def title_by_id(self, title_id: str) -> sqlite3.Row | None:
        return self.conn.execute("SELECT * FROM titles WHERE id = ?", (title_id,)).fetchone()

    def title_gaps(self, title_id: str) -> list[str]:
        """فیلدهای مهمی که این اثر ندارد (برای تکمیل از سایت دیگر)."""
        row = self.title_by_id(title_id)
        if row is None:
            return []
        gaps: list[str] = []
        for field in ("title_fa", "synopsis_short", "synopsis_full", "imdb_rating", "runtime_min"):
            if not row[field]:
                gaps.append(field)
        for field in ("countries", "languages", "genres", "directors"):
            try:
                value = json.loads(row[field] or "[]")
            except (TypeError, json.JSONDecodeError):
                value = []
            if not value:
                gaps.append(field)
        poster = self.conn.execute(
            "SELECT 1 FROM assets WHERE title_id = ? AND kind = 'poster' "
            "AND (COALESCE(source_url, '') <> '' OR COALESCE(file_path, '') <> '') LIMIT 1",
            (title_id,),
        ).fetchone()
        if not poster:
            gaps.append("poster")
        if not self.conn.execute(
            "SELECT 1 FROM title_people WHERE title_id = ? AND role_type = 'actor' LIMIT 1",
            (title_id,),
        ).fetchone():
            gaps.append("cast")
        if not self.conn.execute("SELECT 1 FROM links WHERE title_id = ? LIMIT 1", (title_id,)).fetchone():
            gaps.append("links")
        return gaps

    @staticmethod
    def _clean_payload(data: dict[str, Any]) -> dict[str, Any]:
        """Normalize text, identifiers and list fields deterministically."""
        import re as _re

        payload = dict(data)
        for key in ("title_fa", "synopsis_short", "synopsis_full", "plot_fa", "site_updated_note"):
            value = payload.get(key)
            if isinstance(value, str):
                payload[key] = clean_text(unify_persian(clean_text(value)))
        if payload.get("imdb_id") and not _re.match(r"^tt\d{7,10}$", str(payload["imdb_id"]).strip()):
            payload.pop("imdb_id", None)
        # Numeric validation: impossible values are dropped so they never replace valid data.
        if "imdb_rating" in payload:
            raw_rating = payload.get("imdb_rating")
            if raw_rating in (None, ""):
                payload.pop("imdb_rating", None)
            else:
                try:
                    rating_value = float(str(raw_rating).replace(",", "."))
                except (TypeError, ValueError):
                    payload.pop("imdb_rating", None)
                else:
                    if rating_value != rating_value or not (0 < rating_value <= 10):
                        payload.pop("imdb_rating", None)
                    else:
                        payload["imdb_rating"] = rating_value
        for key, low, high in (("votes", 0, 10 ** 12), ("runtime_min", 1, 10000)):
            if key in payload:
                raw = payload.get(key)
                if raw in (None, ""):
                    payload.pop(key, None)
                    continue
                try:
                    number = int(float(str(raw).replace(",", "")))
                except (TypeError, ValueError):
                    payload.pop(key, None)
                    continue
                if low <= number <= high:
                    payload[key] = number
                else:
                    payload.pop(key, None)
        if "user_rating_pct" in payload:
            raw_pct = payload.get("user_rating_pct")
            if raw_pct in (None, ""):
                payload.pop("user_rating_pct", None)
            else:
                try:
                    pct_value = float(str(raw_pct).replace(",", "."))
                except (TypeError, ValueError):
                    payload.pop("user_rating_pct", None)
                else:
                    if pct_value == pct_value and 0 <= pct_value <= 100:
                        payload["user_rating_pct"] = pct_value
                    else:
                        payload.pop("user_rating_pct", None)
        year = payload.get("year")
        if year not in (None, ""):
            try:
                year_int = int(year)
                payload["year"] = year_int if 1870 <= year_int <= 2100 else None
            except (TypeError, ValueError):
                payload["year"] = None
        try:
            from .metadata import normalize_genres

            if payload.get("genres") not in (None, "", []):
                payload["genres"] = normalize_genres(payload["genres"])
        except Exception:
            pass
        for key in ("genres", "directors", "writers", "studios", "aka"):
            value = payload.get(key)
            if isinstance(value, (list, tuple)):
                cleaned: list[str] = []
                for item in value:
                    if isinstance(item, dict):
                        item = item.get("fa") or item.get("name") or ""
                    text = unify_persian(str(item or "")).strip()
                    if text and text not in cleaned:
                        cleaned.append(text)
                payload[key] = cleaned
        return payload

    def upsert_title(self, data: dict[str, Any], title_id: str | None = None) -> str:
        payload = self._clean_payload(data)
        kind = payload.get("type", "movie")
        norm = payload.get("title_en_norm") or ""
        tid = title_id or self.title_id(norm, payload.get("year"), kind)
        payload["id"] = tid
        payload.setdefault("first_seen", utc_now())
        payload["updated_at"] = utc_now()
        for key in JSON_FIELDS:
            if key in payload and not isinstance(payload[key], str):
                payload[key] = json.dumps(payload[key], ensure_ascii=False)
        columns = [column["name"] for column in self.conn.execute("PRAGMA table_info(titles)")]
        existing = self.conn.execute("SELECT * FROM titles WHERE id = ?", (tid,)).fetchone()
        if existing is not None:
            existing_keys = set(existing.keys())
            for key in list(payload):
                if key in ("id", "first_seen", "updated_at"):
                    continue
                if key not in columns:
                    payload.pop(key, None)
                    continue
                value = payload[key]
                old = existing[key] if key in existing_keys else None
                if key.startswith("age_rating_") and int(existing["age_rating_manual"] or 0):
                    payload.pop(key, None)
                    continue
                if value is None or value == "" or value == [] or value == {}:
                    payload.pop(key, None)
                    continue
                if key in ("genres", "directors", "writers", "studios", "aka"):
                    try:
                        old_list = json.loads(old) if isinstance(old, str) and old else (old or [])
                    except (TypeError, json.JSONDecodeError):
                        old_list = []
                    new_list = json.loads(value) if isinstance(value, str) else value
                    merged_list: list[str] = []
                    for item in [*(old_list or []), *(new_list or [])]:
                        text = unify_persian(str(item or "")).strip()
                        if text and text not in merged_list:
                            merged_list.append(text)
                    payload[key] = merged_list
                    for item_key in list(payload):
                        if item_key == key and not isinstance(payload[item_key], str):
                            payload[item_key] = json.dumps(merged_list, ensure_ascii=False)
        else:
            payload = {k: v for k, v in payload.items() if k in columns}
        # Ensure all values that were normalized back to lists are JSON strings.
        for key in JSON_FIELDS:
            if key in payload and not isinstance(payload[key], str):
                payload[key] = json.dumps(payload[key], ensure_ascii=False)
        values = {k: v for k, v in payload.items() if k in columns}
        placeholders = ",".join("?" for _ in values)
        updates = ",".join(f"{key} = excluded.{key}" for key in values if key != "id")
        self.conn.execute(
            f"INSERT INTO titles({','.join(values)}) VALUES({placeholders}) "
            f"ON CONFLICT(id) DO UPDATE SET {updates}",
            tuple(values.values()),
        )
        self._commit()
        return tid

    # -- age ratings / content warnings ----------------------------------
    def add_age_rating(self, title_id: str, raw: str, *, source_site: str = "",
                       source_url: str = "", system: str = "", country: str = "",
                       evidence: str = "", manual: bool = False) -> str:
        from .age_rating import parse_age_rating

        record = parse_age_rating(raw, system=system, country=country,
                                  source=source_site, source_url=source_url,
                                  evidence=evidence, manual=manual)
        if not record["raw_value"]:
            self._refresh_age_rating(title_id)
            return ""
        rid = stable_id("age-rating", title_id, record["source_site"],
                        record["raw_value"], record["system"])
        existing = self.conn.execute(
            "SELECT * FROM title_age_ratings WHERE id = ?", (rid,)).fetchone()
        if existing is not None and int(existing["manual"] or 0) and not manual:
            return rid
        self.conn.execute(
            "INSERT INTO title_age_ratings(id, title_id, raw_value, normalized, system, "
            "country, min_age, status, source_site, source_url, evidence, manual, updated_at) "
            "VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET "
            "raw_value = excluded.raw_value, normalized = excluded.normalized, "
            "system = excluded.system, country = excluded.country, "
            "min_age = excluded.min_age, status = excluded.status, "
            "source_url = COALESCE(NULLIF(excluded.source_url,''), title_age_ratings.source_url), "
            "evidence = COALESCE(NULLIF(excluded.evidence,''), title_age_ratings.evidence), "
            "manual = excluded.manual, updated_at = excluded.updated_at",
            (rid, title_id, record["raw_value"], record["normalized"], record["system"],
             record["country"], record["min_age"], record["status"], record["source_site"],
             record["source_url"], record["evidence"], int(manual), utc_now()),
        )
        self._commit()
        self._refresh_age_rating(title_id)
        return rid

    def set_manual_age_rating(self, title_id: str, raw: str, *, system: str = "",
                              country: str = "", evidence: str = "") -> str:
        return self.add_age_rating(title_id, raw, source_site="manual", system=system,
                                   country=country, evidence=evidence or "manual override",
                                   manual=True)

    def _refresh_age_rating(self, title_id: str) -> dict[str, Any]:
        from .age_rating import resolve_age_rating

        rows = [dict(row) for row in self.conn.execute(
            "SELECT * FROM title_age_ratings WHERE title_id = ? ORDER BY id", (title_id,))]
        resolved = resolve_age_rating(rows)
        record = resolved["record"]
        if record is None:
            self._commit()
            return resolved
        self.conn.execute(
            "UPDATE titles SET age_rating_raw = ?, age_rating_norm = ?, age_rating_system = ?, "
            "age_rating_country = ?, age_rating_min_age = ?, age_rating_source = ?, "
            "age_rating_status = ?, age_rating_conflict = ?, age_rating_manual = ? WHERE id = ?",
            (record.get("raw_value") or "", record.get("normalized") or None,
             record.get("system") or "", record.get("country") or "", record.get("min_age"),
             record.get("source_site") or "", record.get("status") or "",
             int(resolved["conflict"]), int(record.get("manual") or 0), title_id),
        )
        self._commit()
        return resolved

    def get_age_ratings(self, title_id: str) -> list[dict[str, Any]]:
        return [dict(row) for row in self.conn.execute(
            "SELECT * FROM title_age_ratings WHERE title_id = ? ORDER BY manual DESC, source_site, id",
            (title_id,))]

    def add_content_warning(self, title_id: str, category: str, status: str = "present",
                            severity: str = "unknown", *, source_site: str = "",
                            source_url: str = "", evidence: str = "",
                            manual: bool = False) -> str:
        from .age_rating import (WARNING_CATEGORIES, WARNING_SEVERITIES,
                                 WARNING_STATUSES, normalize_category, normalize_severity)

        cat = normalize_category(category)
        if cat not in WARNING_CATEGORIES:
            raise ValueError(f"unknown warning category: {category}")
        st = str(status or "unknown").lower()
        if st not in WARNING_STATUSES:
            raise ValueError(f"unknown warning status: {status}")
        sev = normalize_severity(severity) if severity else "unknown"
        if sev not in WARNING_SEVERITIES:
            raise ValueError(f"unknown warning severity: {severity}")
        wid = stable_id("warning", title_id, cat, source_site, source_url)
        existing = self.conn.execute(
            "SELECT * FROM content_warnings WHERE id = ?", (wid,)).fetchone()
        if existing is not None:
            if int(existing["manual"] or 0) and not manual:
                return wid
            if (not manual and st == "unknown"
                    and existing["status"] in ("present", "absent")):
                if evidence and not existing["evidence"]:
                    self.conn.execute(
                        "UPDATE content_warnings SET evidence = ?, updated_at = ? WHERE id = ?",
                        (evidence[:500], utc_now(), wid))
                    self._commit()
                return wid
            if (existing["severity"] not in ("unknown", "") and sev == "unknown"
                    and existing["status"] == st):
                sev = existing["severity"]
            evidence = evidence or existing["evidence"] or ""
        self.conn.execute(
            "INSERT INTO content_warnings(id, title_id, category, status, severity, "
            "source_site, source_url, evidence, manual, updated_at) "
            "VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET "
            "status = excluded.status, severity = excluded.severity, "
            "evidence = excluded.evidence, manual = excluded.manual, "
            "updated_at = excluded.updated_at",
            (wid, title_id, cat, st, sev, clean_text(source_site), clean_text(source_url),
             clean_text(evidence)[:500], int(manual), utc_now()),
        )
        self._commit()
        return wid

    def add_warnings(self, title_id: str, warnings: Iterable[dict[str, Any]], *,
                     source_site: str = "", source_url: str = "", manual: bool = False) -> int:
        count = 0
        for item in warnings or []:
            category = item.get("category") or ""
            if not category:
                continue
            self.add_content_warning(
                title_id, category, item.get("status", "present"),
                item.get("severity", "unknown"), source_site=source_site,
                source_url=source_url, evidence=item.get("evidence", ""), manual=manual)
            count += 1
        return count

    def get_content_warnings(self, title_id: str) -> list[dict[str, Any]]:
        return [dict(row) for row in self.conn.execute(
            "SELECT * FROM content_warnings WHERE title_id = ? ORDER BY category, source_site, id",
            (title_id,))]

    def effective_warnings(self, title_id: str) -> dict[str, dict[str, Any]]:
        """Resolve effective warning per category; missing is unknown, never absent."""
        from .age_rating import WARNING_CATEGORIES

        rows = self.get_content_warnings(title_id)
        result: dict[str, dict[str, Any]] = {}
        for category in WARNING_CATEGORIES:
            items = [row for row in rows if row["category"] == category]
            if not items:
                result[category] = {"status": "unknown", "severity": "unknown",
                                    "sources": 0, "conflict": 0, "manual": 0}
                continue
            statuses = {row["status"] for row in items if row["status"] in ("present", "absent")}
            ordered = sorted(items, key=lambda row: (
                0 if int(row.get("manual") or 0) else 1,
                {"present": 0, "absent": 1, "unknown": 2}.get(row["status"], 3),
                {"severe": 0, "moderate": 1, "mild": 2, "none": 3}.get(row["severity"], 4),
                row.get("source_site") or "",
            ))
            chosen = ordered[0]
            result[category] = {
                "status": chosen["status"], "severity": chosen["severity"],
                "sources": len(items), "conflict": int(len(statuses) > 1),
                "manual": int(chosen.get("manual") or 0),
                "evidence": chosen.get("evidence") or "",
                "source_site": chosen.get("source_site") or "",
            }
        return result

    def upsert_source(self, site: str, title_id: str, url: str, slug: str = "",
                      item_status: str = "parsed", parser_version: str = "1") -> str:
        sid = stable_id("source", site, url)
        self.conn.execute(
            "INSERT INTO sources(id, site, title_id, url, slug, last_crawled, parser_version, item_status) "
            "VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(site, url) DO UPDATE SET "
            "title_id = excluded.title_id, last_crawled = excluded.last_crawled, "
            "item_status = excluded.item_status, parser_version = excluded.parser_version",
            (sid, site, title_id, url, slug, utc_now(), parser_version, item_status),
        )
        self._commit()
        return sid

    # -- versions / links ----------------------------------------------
    def upsert_version(self, title_id: str, source_id: str, audio: str, label_fa: str,
                       season: int | None, episodes_count: int | None, quality: str = "",
                       encoder: str = "", avg_size: str = "", airing: bool = False,
                       note: str = "") -> str:
        vid = stable_id("version", title_id, audio, season or 0)
        self.conn.execute(
            "INSERT INTO versions(id, title_id, source_id, audio, label_fa, season, episodes_count, "
            "quality, encoder, avg_size, airing, note) VALUES(?,?,?,?,?,?,?,?,?,?,?,?) "
            "ON CONFLICT(id) DO UPDATE SET label_fa = excluded.label_fa, "
            "episodes_count = excluded.episodes_count, quality = excluded.quality, "
            "encoder = excluded.encoder, avg_size = excluded.avg_size, airing = excluded.airing, "
            "note = excluded.note",
            (vid, title_id, source_id, audio, label_fa, season, episodes_count, quality,
             encoder, avg_size, int(airing), note),
        )
        self._commit()
        return vid

    def upsert_link(self, title_id: str, version_id: str, *, quality: int, url_raw: str,
                    url_canonical: str, season: int | None, episode: int | None,
                    host: str, ext: str, filename_norm: str, status: str = "unverified",
                    resolved_url: str = "", size_bytes: int | None = None) -> str:
        lid = stable_id("link", title_id, quality, url_canonical)
        self.conn.execute(
            "INSERT INTO links(id, version_id, title_id, season, episode, quality, url_raw, "
            "url_canonical, resolved_url, host, host_scope, ext, filename_norm, size_bytes, "
            "status) VALUES(?,?,?,?,?,?,?,?,?,?,'user_domain',?,?,?,?) "
            "ON CONFLICT(id) DO UPDATE SET url_raw = excluded.url_raw, "
            "resolved_url = COALESCE(NULLIF(excluded.resolved_url,''), links.resolved_url), "
            "filename_norm = excluded.filename_norm, size_bytes = excluded.size_bytes, "
            "status = excluded.status",
            (lid, version_id, title_id, season, episode, quality, url_raw, url_canonical,
             resolved_url, host, ext, filename_norm, size_bytes, status),
        )
        self._commit()
        return lid

    def source_id_for(self, title_id: str, site: str | None = None) -> str:
        if site:
            row = self.conn.execute("SELECT id FROM sources WHERE title_id = ? AND site = ?",
                                    (title_id, site)).fetchone()
            if row:
                return row["id"]
        row = self.conn.execute("SELECT id FROM sources WHERE title_id = ? LIMIT 1",
                                (title_id,)).fetchone()
        return row["id"] if row else ""

    def link_count(self, title_id: str) -> int:
        return self.conn.execute("SELECT COUNT(*) AS c FROM links WHERE title_id = ?",
                                 (title_id,)).fetchone()["c"]

    def links_for_title(self, title_id: str) -> list[dict[str, Any]]:
        rows = self.conn.execute(
            "SELECT l.id, l.quality, l.url_raw, l.url_canonical, l.host, l.ext, "
            "l.season, l.episode, l.status, l.filename_norm, "
            "v.audio, v.label_fa, s.site FROM links l "
            "LEFT JOIN versions v ON v.id = l.version_id "
            "LEFT JOIN sources s ON s.id = v.source_id "
            "WHERE l.title_id = ? ORDER BY l.quality DESC, l.rowid", (title_id,)).fetchall()
        return [dict(row) for row in rows]

    def source_title_id(self, site: str, url: str) -> str:
        row = self.conn.execute("SELECT title_id FROM sources WHERE site = ? AND url = ? LIMIT 1",
                                (site, url)).fetchone()
        return row["title_id"] if row else ""

    def assets_for_title(self, title_id: str) -> list[dict[str, Any]]:
        rows = self.conn.execute(
            "SELECT kind, file_path, status, source_url, width, height, bytes "
            "FROM assets WHERE title_id = ? ORDER BY kind", (title_id,)).fetchall()
        return [dict(row) for row in rows]

    def trailers_for_title(self, title_id: str) -> list[dict[str, Any]]:
        rows = self.conn.execute(
            "SELECT source_url, kind, status, file_path, duration_s, width, height, "
            "bytes_compressed, processing FROM trailers WHERE title_id = ? ORDER BY rowid",
            (title_id,)).fetchall()
        return [dict(row) for row in rows]

    # -- people --------------------------------------------------------
    def find_person(self, name_en: str, name_norm: str, name_fa: str = "",
                    aliases: Iterable[str] = ()) -> sqlite3.Row | None:
        """Canonical entity matching: EN norm, then FA name, then aliases."""
        from .people import person_name_norm

        if name_norm:
            row = self.conn.execute(
                "SELECT * FROM people WHERE name_en_norm = ?", (name_norm,)).fetchone()
            if row:
                return row
        names = {name_norm, person_name_norm(name_fa)} & {
            person_name_norm(name_en), person_name_norm(name_fa)}
        for raw in [name_fa, name_en, *aliases]:
            norm = person_name_norm(raw or "")
            if not norm:
                continue
            row = self.conn.execute(
                "SELECT * FROM people WHERE name_en_norm = ? OR lower(COALESCE(name_fa,'')) = ? "
                "OR aliases LIKE ? LIMIT 1",
                (norm, unify_persian(raw).lower(), f'%"{raw.strip()}"%'),
            ).fetchone()
            if row:
                return row
            # aliases are stored as a JSON array; a normalized scan catches variants.
            for candidate in self.conn.execute(
                    "SELECT * FROM people WHERE aliases LIKE ? OR name_fa LIKE ?",
                    (f"%{raw.strip()[:40]}%", f"%{raw.strip()[:40]}%")):
                try:
                    alias_list = json.loads(candidate["aliases"] or "[]")
                except (TypeError, json.JSONDecodeError):
                    alias_list = []
                pool = [candidate["name_fa"] or "", candidate["name_en"] or "", *alias_list]
                if any(person_name_norm(item) == norm for item in pool if item):
                    return candidate
        return None

    def upsert_person(self, name_en: str, name_norm: str, name_fa: str = "",
                      aliases: Iterable[str] = ()) -> str:
        alias_list = [clean for clean in (aliases or []) if clean]
        existing = self.find_person(name_en, name_norm, name_fa, alias_list)
        if existing is not None:
            pid = existing["id"]
            merged_aliases: list[str] = []
            try:
                merged_aliases = json.loads(existing["aliases"] or "[]")
            except (TypeError, json.JSONDecodeError):
                merged_aliases = []
            for extra in [name_en, name_fa, *alias_list]:
                extra = (extra or "").strip()
                if extra and extra not in merged_aliases:
                    merged_aliases.append(extra)
            best_fa = existing["name_fa"] or name_fa
            best_en = existing["name_en"] or name_en
            if name_en and not best_en:
                best_en = name_en
            self.conn.execute(
                "UPDATE people SET name_en = ?, name_fa = ?, aliases = ?, updated_at = ? "
                "WHERE id = ?",
                (best_en, best_fa, json.dumps(merged_aliases, ensure_ascii=False), utc_now(), pid),
            )
            self._commit()
            return pid
        pid = stable_id("person", name_norm)
        self.conn.execute(
            "INSERT INTO people(id, name_en, name_en_norm, name_fa, aliases, updated_at) "
            "VALUES(?,?,?,?,?,?) ON CONFLICT(name_en_norm) DO UPDATE SET "
            "name_en = COALESCE(NULLIF(excluded.name_en,''), people.name_en), "
            "name_fa = COALESCE(NULLIF(excluded.name_fa,''), people.name_fa), "
            "aliases = COALESCE(NULLIF(excluded.aliases,''), people.aliases), "
            "updated_at = excluded.updated_at",
            (pid, name_en, name_norm, name_fa,
             json.dumps(list(aliases) or ([name_fa] if name_fa else []), ensure_ascii=False),
             utc_now()),
        )
        self._commit()
        row = self.conn.execute("SELECT id FROM people WHERE name_en_norm = ?", (name_norm,)).fetchone()
        return row["id"] if row else pid

    def merge_people_rows(self, keep_id: str, merge_id: str) -> dict[str, Any]:
        """Merge one person row into another and move all their title links."""
        if not keep_id or not merge_id or keep_id == merge_id:
            return {"ok": False, "error": "دو شناسه‌ی متفاوت لازم است"}
        keep = self.conn.execute("SELECT * FROM people WHERE id = ?", (keep_id,)).fetchone()
        merge = self.conn.execute("SELECT * FROM people WHERE id = ?", (merge_id,)).fetchone()
        if keep is None or merge is None:
            return {"ok": False, "error": "یکی از افراد پیدا نشد"}
        def _aliases(row: sqlite3.Row) -> list[str]:
            try:
                return [item for item in json.loads(row["aliases"] or "[]") if item]
            except (TypeError, json.JSONDecodeError):
                return []
        aliases = _aliases(keep)
        for item in [merge["name_fa"], merge["name_en"], *_aliases(merge)]:
            item = (item or "").strip()
            if item and item not in aliases:
                aliases.append(item)
        moved = 0
        with self.tx() as conn:
            rows = conn.execute(
                "SELECT title_id, role_type, character_name, billing_order "
                "FROM title_people WHERE person_id = ?", (merge_id,)).fetchall()
            for row in rows:
                conn.execute(
                    "INSERT INTO title_people(title_id, person_id, role_type, character_name, billing_order) "
                    "VALUES(?,?,?,?,?) ON CONFLICT(title_id, person_id, role_type) DO UPDATE SET "
                    "character_name = COALESCE(NULLIF(title_people.character_name,''), excluded.character_name)",
                    (row["title_id"], keep_id, row["role_type"], row["character_name"],
                     row["billing_order"]),
                )
                moved += 1
            conn.execute("DELETE FROM title_people WHERE person_id = ?", (merge_id,))
            conn.execute(
                "UPDATE people SET name_fa = COALESCE(NULLIF(name_fa,''), ?), "
                "name_en = COALESCE(NULLIF(name_en,''), ?), aliases = ?, updated_at = ? WHERE id = ?",
                (merge["name_fa"] or "", merge["name_en"] or "",
                 json.dumps(aliases, ensure_ascii=False), utc_now(), keep_id),
            )
            conn.execute("DELETE FROM people WHERE id = ?", (merge_id,))
        return {"ok": True, "moved_links": moved, "keep_id": keep_id, "merged_id": merge_id}

    def merge_similar_people(self) -> dict[str, Any]:
        """Automatic pass: merge duplicate rows that share normalized FA/EN name."""
        from .people import person_name_norm

        groups: dict[str, list[sqlite3.Row]] = {}
        for row in self.conn.execute("SELECT * FROM people ORDER BY rowid"):
            keys = {person_name_norm(row["name_fa"] or ""), person_name_norm(row["name_en"] or "")}
            try:
                keys.update(person_name_norm(item) for item in json.loads(row["aliases"] or "[]"))
            except (TypeError, json.JSONDecodeError):
                pass
            key = next((item for item in keys if len(item) >= 3), "")
            if key:
                groups.setdefault(key, []).append(row)
        merged = 0
        for rows in groups.values():
            if len(rows) < 2:
                continue
            # keep the row with the most links
            def _weight(row: sqlite3.Row) -> int:
                return int(self.conn.execute(
                    "SELECT COUNT(*) FROM title_people WHERE person_id = ?",
                    (row["id"],)).fetchone()[0])
            rows_sorted = sorted(rows, key=_weight, reverse=True)
            keep = rows_sorted[0]["id"]
            for extra in rows_sorted[1:]:
                result = self.merge_people_rows(keep, extra["id"])
                if result.get("ok"):
                    merged += 1
        return {"merged": merged}

    def link_people(self, title_id: str, people: Iterable[dict[str, Any]]) -> None:
        with self.tx() as conn:
            for person in people:
                pid = self.upsert_person(
                    person.get("name_en", ""), person["name_en_norm"],
                    person.get("name_fa", ""), person.get("aliases", []),
                )
                conn.execute(
                    "INSERT INTO title_people(title_id, person_id, role_type, character_name, billing_order) "
                    "VALUES(?,?,?,?,?) ON CONFLICT(title_id, person_id, role_type) DO UPDATE SET "
                    "character_name = COALESCE(NULLIF(excluded.character_name,''), title_people.character_name), "
                    "billing_order = COALESCE(excluded.billing_order, title_people.billing_order)",
                    (title_id, pid, person["role_type"], person.get("character_name", ""),
                     person.get("billing_order")),
                )

    def set_person_photo(self, person_id: str, asset_id: str) -> None:
        self.conn.execute("UPDATE people SET photo_asset_id = ? WHERE id = ?", (asset_id, person_id))
        self._commit()

    # -- assets / trailers ---------------------------------------------
    def upsert_asset(self, data: dict[str, Any]) -> str:
        aid = stable_id("asset", data.get("kind"), data.get("source_url", ""),
                        data.get("title_id", ""), data.get("person_id", ""))
        existing = self.conn.execute("SELECT * FROM assets WHERE id = ?", (aid,)).fetchone()
        payload = dict(data)
        if existing is not None and existing["status"] == "ok":
            # A later page refresh must not reset verified artwork to pending.
            if payload.get("status") in (None, "", "pending") and not payload.get("file_path"):
                payload["status"] = "ok"
                for field in ("file_path", "width", "height", "format", "bytes", "sha256"):
                    if payload.get(field) in (None, ""):
                        payload[field] = existing[field]
                if not payload.get("error"):
                    payload["error"] = existing["error"] or ""
                    payload["error_kind"] = existing["error_kind"] or ""
        data = {**payload, "id": aid, "updated_at": utc_now()}
        columns = [column["name"] for column in self.conn.execute("PRAGMA table_info(assets)")]
        values = {k: v for k, v in data.items() if k in columns}
        placeholders = ",".join("?" for _ in values)
        updates = ",".join(f"{key} = excluded.{key}" for key in values if key != "id")
        if data.get("status") == "pending":
            updates += " WHERE assets.status NOT IN ('ok','downloading','failed')"
        elif data.get("status") != "ok":
            updates += " WHERE assets.status <> 'ok'"
        try:
            self.conn.execute(
                f"INSERT INTO assets({','.join(values)}) VALUES({placeholders}) "
                f"ON CONFLICT(id) DO UPDATE SET {updates}", tuple(values.values()),
            )
            self._commit()
        except sqlite3.Error:
            self.rollback()
            raise
        return aid

    def upsert_trailer(self, data: dict[str, Any]) -> str:
        tid = stable_id("trailer", data.get("title_id", ""), data.get("source_url", ""))
        payload = dict(data)
        data = {**payload, "id": tid, "updated_at": utc_now()}
        columns = [column["name"] for column in self.conn.execute("PRAGMA table_info(trailers)")]
        values = {k: v for k, v in data.items() if k in columns}
        placeholders = ",".join("?" for _ in values)
        updates = ",".join(f"{key} = excluded.{key}" for key in values if key != "id")
        if payload.get("status") in ("pending", "external_only", None, ""):
            updates = ("source_page = COALESCE(NULLIF(trailers.source_page,''), excluded.source_page), "
                       "kind = COALESCE(NULLIF(trailers.kind,''), excluded.kind)")
        elif payload.get("status") not in ("ok", "oversize"):
            updates += " WHERE trailers.status NOT IN ('ok','oversize')"
        try:
            self.conn.execute(
                f"INSERT INTO trailers({','.join(values)}) VALUES({placeholders}) "
                f"ON CONFLICT(id) DO UPDATE SET {updates}", tuple(values.values()),
            )
            self._commit()
        except sqlite3.Error:
            self.rollback()
            raise
        return tid

    def finish_trailer_claim(self, row: dict[str, Any], result: dict[str, Any]) -> bool:
        """Publish the result to the original row if this worker still owns the claim."""
        fields = ("status", "error", "error_kind", "file_path", "duration_s", "width", "height",
                  "bytes_raw", "bytes_compressed", "crf", "processing")
        payload = {field: result[field] for field in fields if field in result}
        if result["status"] in ("ok", "oversize"):
            payload["error"] = ""
        else:
            # Keep registered evidence if this candidate previously pointed to a missing file.
            payload.pop("file_path", None)
        with self.tx() as conn:
            cursor = conn.execute(
                f"UPDATE trailers SET {', '.join(k + ' = ?' for k in payload)}, updated_at = ? "
                "WHERE id = ? AND status = 'downloading' AND updated_at = ?",
                (*payload.values(), utc_now(), row["id"], row["claimed_at"]),
            )
            if cursor.rowcount and result["status"] in ("ok", "oversize"):
                conn.execute("UPDATE errors SET status = 'resolved', updated_at = ? "
                             "WHERE stage = 'trailer' AND title_id = ? AND status = 'open'",
                             (utc_now(), row["title_id"]))
            elif cursor.rowcount and not result.get("deferred") and result["status"] != "external_only":
                title = self.title_by_id(row["title_id"])
                self.record_error(
                    "trailer", result.get("error") or "trailer failed", title_id=row["title_id"],
                    title_name=(title["title_fa"] or title["title_en"] or "") if title else "",
                    site=row.get("site") or "", url=row["source_url"] or "",
                    kind=result.get("error_kind") or "temporary",
                )
            return bool(cursor.rowcount)

    def reconcile_missing_trailers(self) -> int:
        """Queue absent files only when their catalog and parent volume are reachable."""
        if not self.db_path.is_file():
            return 0
        missing = []
        rows = self.conn.execute(
            "SELECT id, file_path, updated_at FROM trailers WHERE status IN ('ok','oversize')").fetchall()
        for row in rows:
            if not row["file_path"]:
                missing.append((row["id"], row["updated_at"]))
                continue
            path = self.settings.catalog / row["file_path"]
            try:
                present = path.stat().st_size > 0 and path.is_file()
            except FileNotFoundError:
                present = False
            except OSError:
                continue
            if not present and Path(path.anchor).is_dir():
                missing.append((row["id"], row["updated_at"]))
        if not missing or not self.db_path.is_file():
            return 0
        with self.tx() as conn:
            cursor = conn.executemany(
                "UPDATE trailers SET status = 'missing', error = 'registered trailer file is missing', "
                "error_kind = '', updated_at = ? WHERE id = ? AND updated_at IS ? "
                "AND status IN ('ok','oversize')",
                [(utc_now(), rid, updated_at) for rid, updated_at in missing],
            )
            return cursor.rowcount

    def upsert_subtitle(self, title_id: str, source_id: str, url: str, lang: str = "fa",
                        local_path: str = "") -> str:
        sid = stable_id("subtitle", title_id, url)
        self.conn.execute(
            "INSERT INTO subtitles(id, title_id, source_id, lang, url, local_path) "
            "VALUES(?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET "
            "local_path = COALESCE(NULLIF(excluded.local_path,''), subtitles.local_path)",
            (sid, title_id, source_id, lang, url, local_path),
        )
        self._commit()
        return sid

    def add_review(self, title_a: str, title_b: str, reason: str) -> None:
        self.conn.execute(
            "INSERT OR REPLACE INTO review_queue(id, title_a, title_b, reason, created_at) "
            "VALUES(?,?,?,?,?)", (stable_id("review", title_a, title_b), title_a, title_b,
                                  reason, utc_now()),
        )
        self._commit()

    def set_counters(self, site: str, counters: dict[str, int]) -> None:
        with self.tx() as conn:
            for section, count in counters.items():
                conn.execute(
                    "INSERT OR REPLACE INTO site_counters(site, section, count, checked_at) "
                    "VALUES(?,?,?,?)", (site, section, count, utc_now()),
                )

    def counters(self, site: str) -> dict[str, int]:
        return {row["section"]: row["count"] for row in self.conn.execute(
            "SELECT section, count FROM site_counters WHERE site = ?", (site,))}

    # -- queries -------------------------------------------------------
    def pair_sites(self, title_id: str) -> list[str]:
        return [row["site"] for row in self.conn.execute(
            "SELECT site FROM sources WHERE title_id = ? ORDER BY site", (title_id,))]

    def stats(self) -> dict[str, Any]:
        def scalar(sql: str, params: tuple = ()) -> int:
            return int(self.conn.execute(sql, params).fetchone()[0])

        return {
            "titles": scalar("SELECT COUNT(*) FROM titles"),
            "movies": scalar("SELECT COUNT(*) FROM titles WHERE type='movie'"),
            "series": scalar("SELECT COUNT(*) FROM titles WHERE type='series'"),
            "people": scalar("SELECT COUNT(*) FROM people"),
            "assets": scalar("SELECT COUNT(*) FROM assets WHERE status='ok'"),
            "trailers": scalar("SELECT COUNT(*) FROM trailers WHERE status IN ('ok','oversize')"),
            "links": scalar("SELECT COUNT(*) FROM links"),
            "links_720": scalar("SELECT COUNT(*) FROM links WHERE quality=720"),
            "links_480": scalar("SELECT COUNT(*) FROM links WHERE quality=480"),
            "versions": scalar("SELECT COUNT(*) FROM versions"),
            "subtitles": scalar("SELECT COUNT(*) FROM subtitles"),
            "dubbed": scalar("SELECT COUNT(*) FROM titles WHERE has_dub = 1"),
            "subbed": scalar("SELECT COUNT(*) FROM titles WHERE has_sub = 1 OR has_hardsub = 1"),
            "sources": scalar("SELECT COUNT(*) FROM sources"),
            "titles_with_source": scalar(
                "SELECT COUNT(*) FROM titles t WHERE EXISTS "
                "(SELECT 1 FROM sources s WHERE s.title_id = t.id)"),
            "titles_without_source": scalar(
                "SELECT COUNT(*) FROM titles t WHERE NOT EXISTS "
                "(SELECT 1 FROM sources s WHERE s.title_id = t.id)"),
            "titles_shared": scalar(
                "SELECT COUNT(*) FROM (SELECT title_id FROM sources "
                "WHERE title_id IS NOT NULL GROUP BY title_id "
                "HAVING COUNT(DISTINCT site) > 1)"),
            "orphan_sources": scalar(
                "SELECT COUNT(*) FROM sources s WHERE s.title_id IS NULL OR NOT EXISTS "
                "(SELECT 1 FROM titles t WHERE t.id = s.title_id)"),
            "titles_by_site": {
                row["site"]: int(row["c"]) for row in self.conn.execute(
                    "SELECT s.site, COUNT(DISTINCT s.title_id) AS c FROM sources s "
                    "JOIN titles t ON t.id = s.title_id "
                    "GROUP BY s.site ORDER BY s.site")
            },
            "review": scalar("SELECT COUNT(*) FROM review_queue"),
            "complete": scalar("SELECT COUNT(*) FROM v_catalog WHERE is_complete = 1"),
            "errors_open": scalar("SELECT COUNT(*) FROM errors WHERE status = 'open'"),
        }

    def titles_with_media(self, limit: int = 0) -> list[sqlite3.Row]:
        sql = "SELECT * FROM titles ORDER BY updated_at DESC"
        if limit:
            sql += f" LIMIT {int(limit)}"
        return list(self.conn.execute(sql))

    @staticmethod
    def _like_pattern(value: str) -> str:
        escaped = value.replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")
        return f"%{escaped}%"

    def search(self, term: str, limit: int = 20) -> list[sqlite3.Row]:
        """Legacy quick search with Persian/Arabic normalization."""
        limit = max(1, min(int(limit), 200))
        norm = normalize_search_text(term)
        compact = normalize_search_compact(term)
        if not norm:
            return list(self.conn.execute(
                "SELECT id, title_fa, title_en, year, type FROM titles "
                "ORDER BY COALESCE(year,0) DESC, id LIMIT ?", (limit,)))
        pattern = self._like_pattern(norm)
        compact_pattern = self._like_pattern(compact)
        return list(self.conn.execute(
            "SELECT id, title_fa, title_en, year, type FROM titles WHERE "
            "exo_norm(COALESCE(title_fa,'')) LIKE ? ESCAPE '\\' "
            "OR exo_norm(COALESCE(title_en,'')) LIKE ? ESCAPE '\\' "
            "OR exo_compact(COALESCE(title_fa,'')) LIKE ? ESCAPE '\\' "
            "OR exo_compact(COALESCE(title_en,'')) LIKE ? ESCAPE '\\' "
            "OR lower(COALESCE(imdb_id,'')) LIKE ? ESCAPE '\\' "
            "ORDER BY COALESCE(year,0) DESC, id LIMIT ?",
            (pattern, pattern, compact_pattern, compact_pattern,
             self._like_pattern(str(term or '').strip().lower()), limit),
        ))

    def search_titles(
        self,
        *,
        q: str = "",
        title_fa: str = "",
        title_en: str = "",
        aka: str = "",
        imdb_id: str = "",
        year: int | None = None,
        type: str = "",
        documentary: bool | None = None,
        genre: str = "",
        source: str = "",
        age_status: str = "",
        warning_category: str = "",
        warning_status: str = "",
        warning_severity: str = "",
        warning: str = "",
        missing_field: str = "",
        min_completeness: float | None = None,
        has_poster: bool | None = None,
        has_trailer: bool | None = None,
        has_download: bool | None = None,
        local_status: str = "",
        page: int = 1,
        limit: int = 50,
        sort: str = "year_desc",
    ) -> dict[str, Any]:
        """Filtered management search with deterministic pagination and totals."""
        where: list[str] = ["1=1"]
        params: list[Any] = []

        def add_like(expr: str, value: str) -> None:
            text = normalize_search_text(value)
            if not text:
                return
            where.append(f"exo_norm({expr}) LIKE ? ESCAPE '\\'")
            params.append(self._like_pattern(text))
            compact = normalize_search_compact(value)
            where.append(f"exo_compact({expr}) LIKE ? ESCAPE '\\'")
            params.append(self._like_pattern(compact))

        if q:
            term = normalize_search_text(q)
            compact = normalize_search_compact(q)
            if term:
                pattern = self._like_pattern(term)
                compact_pattern = self._like_pattern(compact)
                where.append(
                    "(exo_norm(COALESCE(t.title_fa,'')) LIKE ? ESCAPE '\\' "
                    "OR exo_norm(COALESCE(t.title_en,'')) LIKE ? ESCAPE '\\' "
                    "OR exo_norm(COALESCE(t.aka,'')) LIKE ? ESCAPE '\\' "
                    "OR exo_compact(COALESCE(t.title_fa,'')) LIKE ? ESCAPE '\\' "
                    "OR exo_compact(COALESCE(t.title_en,'')) LIKE ? ESCAPE '\\' "
                    "OR exo_compact(COALESCE(t.aka,'')) LIKE ? ESCAPE '\\' "
                    "OR lower(COALESCE(t.imdb_id,'')) LIKE ? ESCAPE '\\')")
                params.extend([pattern, pattern, pattern, compact_pattern, compact_pattern,
                               compact_pattern, self._like_pattern(str(q).strip().lower())])
        add_like("COALESCE(t.title_fa,'')", title_fa)
        add_like("COALESCE(t.title_en,'')", title_en)
        add_like("COALESCE(t.aka,'')", aka)
        if imdb_id:
            where.append("lower(COALESCE(t.imdb_id,'')) LIKE ? ESCAPE '\\'")
            params.append(self._like_pattern(imdb_id.strip().lower()))
        if year not in (None, ""):
            where.append("t.year = ?")
            params.append(int(year))
        if type:
            where.append("t.type = ?")
            params.append(str(type))
        if documentary is not None:
            where.append("COALESCE(t.is_documentary,0) = ?")
            params.append(1 if documentary else 0)
        if genre:
            value = normalize_search_text(genre)
            where.append(
                "EXISTS (SELECT 1 FROM json_each(CASE WHEN json_valid(t.genres) THEN t.genres "
                "ELSE '[]' END) je WHERE exo_norm(je.value) LIKE ? ESCAPE '\\')")
            params.append(self._like_pattern(value))
        if source:
            where.append("EXISTS (SELECT 1 FROM sources s WHERE s.title_id = t.id AND s.site = ?)")
            params.append(str(source))
        if age_status:
            key = str(age_status).lower()
            if key == "rated":
                where.append("t.age_rating_status = 'rated'")
            elif key == "unrated":
                where.append("t.age_rating_status IN ('unrated')")
            elif key == "conflict":
                where.append("COALESCE(t.age_rating_conflict,0) = 1")
            elif key == "unknown":
                where.append("COALESCE(t.age_rating_status,'') IN ('','unknown')")
            elif key == "missing":
                where.append("COALESCE(t.age_rating_status,'') IN ('','missing')")
            else:
                where.append("t.age_rating_status = ?")
                params.append(key)
        if warning:
            parts = str(warning).split(":", 1)
            warning_category = warning_category or parts[0].strip()
            if len(parts) > 1:
                warning_status = warning_status or parts[1].strip()
        if warning_category or warning_status or warning_severity:
            wanted_status = str(warning_status or "").strip().lower()
            if wanted_status in ("unknown", "missing"):
                # Unknown means no known present/absent evidence for this category.
                conds = ["cw.title_id = t.id", "cw.status IN ('present','absent')"]
                if warning_category:
                    conds.append("cw.category = ?")
                    params.append(str(warning_category).lower())
                if warning_severity:
                    conds.append("cw.severity = ?")
                    params.append(str(warning_severity).lower())
                where.append("NOT EXISTS (SELECT 1 FROM content_warnings cw WHERE "
                             + " AND ".join(conds) + ")")
            else:
                conds = ["cw.title_id = t.id"]
                if warning_category:
                    conds.append("cw.category = ?")
                    params.append(str(warning_category).lower())
                if warning_status:
                    conds.append("cw.status = ?")
                    params.append(wanted_status)
                if warning_severity:
                    conds.append("cw.severity = ?")
                    params.append(str(warning_severity).lower())
                where.append("EXISTS (SELECT 1 FROM content_warnings cw WHERE "
                             + " AND ".join(conds) + ")")
        if missing_field:
            fields = [item.strip().lower() for item in str(missing_field).split(",")
                      if item.strip()]
            for field_name in fields:
                if field_name in ("imdb", "imdb_id"):
                    where.append("COALESCE(t.imdb_id,'') = ''")
                elif field_name == "year":
                    where.append("t.year IS NULL")
                elif field_name in ("rating", "imdb_rating"):
                    where.append("t.imdb_rating IS NULL")
                elif field_name == "synopsis":
                    where.append("(COALESCE(t.synopsis_short,'') = '' "
                                 "AND COALESCE(t.synopsis_full,'') = '')")
                elif field_name in ("age", "age_rating"):
                    where.append("COALESCE(t.age_rating_status,'') IN ('','missing','unknown')")
                elif field_name in ("genre", "genres"):
                    where.append("(t.genres IS NULL OR TRIM(t.genres) IN ('','[]','null'))")
                elif field_name == "poster":
                    where.append(
                        "NOT EXISTS (SELECT 1 FROM assets a WHERE a.title_id = t.id "
                        "AND a.kind = 'poster' AND a.status = 'ok' "
                        "AND COALESCE(a.file_path,'') <> '')")
                elif field_name == "trailer":
                    where.append(
                        "NOT EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id "
                        "AND tr.status IN ('ok','oversize') AND COALESCE(tr.file_path,'') <> '')")
                elif field_name == "cast":
                    where.append(
                        "NOT EXISTS (SELECT 1 FROM title_people tp WHERE tp.title_id = t.id "
                        "AND tp.role_type = 'actor')")
                elif field_name in ("download", "links"):
                    where.append("NOT EXISTS (SELECT 1 FROM links l WHERE l.title_id = t.id)")
                else:
                    raise ValueError(f"unknown missing_field: {field_name}")
        if min_completeness not in (None, ""):
            where.append("COALESCE(t.completeness,0) >= ?")
            params.append(float(min_completeness))
        if has_poster is not None:
            sub = ("EXISTS (SELECT 1 FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster' "
                   "AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '')")
            where.append(sub if has_poster else f"NOT {sub}")
        if has_trailer is not None:
            sub = ("EXISTS (SELECT 1 FROM trailers tr WHERE tr.title_id = t.id AND tr.status IN ('ok','oversize') "
                   "AND COALESCE(tr.file_path,'') <> '')")
            where.append(sub if has_trailer else f"NOT {sub}")
        if has_download is not None:
            sub = "EXISTS (SELECT 1 FROM links l WHERE l.title_id = t.id)"
            where.append(sub if has_download else f"NOT {sub}")
        if local_status:
            where.append("EXISTS (SELECT 1 FROM links l WHERE l.title_id = t.id AND l.status = ?)")
            params.append(str(local_status))

        where_sql = " AND ".join(where)
        total = int(self.conn.execute(
            f"SELECT COUNT(*) FROM titles t WHERE {where_sql}", tuple(params)).fetchone()[0])
        order = {
            "year_desc": "COALESCE(t.year,0) DESC, t.title_en_norm COLLATE NOCASE ASC, t.id ASC",
            "year_asc": "COALESCE(t.year,9999) ASC, t.title_en_norm COLLATE NOCASE ASC, t.id ASC",
            "title_asc": "t.title_en_norm COLLATE NOCASE ASC, t.id ASC",
            "title_desc": "t.title_en_norm COLLATE NOCASE DESC, t.id ASC",
            "rating_desc": "COALESCE(t.imdb_rating,0) DESC, t.id ASC",
            "completeness_desc": "COALESCE(t.completeness,0) DESC, t.id ASC",
        }.get(sort, "COALESCE(t.year,0) DESC, t.title_en_norm COLLATE NOCASE ASC, t.id ASC")
        page = max(1, int(page or 1))
        limit = max(1, min(int(limit or 50), 200))
        offset = (page - 1) * limit
        sql = (
            "SELECT t.id, t.type, t.title_fa, t.title_en, t.title_en_norm, t.year, "
            "t.imdb_id, t.imdb_rating, t.is_documentary, t.genres, t.completeness, "
            "t.age_rating_norm, t.age_rating_status, t.age_rating_conflict, "
            "(SELECT COUNT(DISTINCT s.site) FROM sources s WHERE s.title_id = t.id) AS sources_count, "
            "(SELECT COUNT(*) FROM versions v WHERE v.title_id = t.id) AS versions_count, "
            "(SELECT COUNT(*) FROM links l WHERE l.title_id = t.id) AS links_count, "
            "(SELECT COUNT(*) FROM assets a WHERE a.title_id = t.id AND a.kind = 'poster' "
            " AND a.status = 'ok' AND COALESCE(a.file_path,'') <> '') AS has_poster, "
            "(SELECT COUNT(*) FROM trailers tr WHERE tr.title_id = t.id AND tr.status IN ('ok','oversize') "
            " AND COALESCE(tr.file_path,'') <> '') AS has_trailer, "
            "(SELECT COUNT(*) FROM links l WHERE l.title_id = t.id) AS has_download "
            f"FROM titles t WHERE {where_sql} ORDER BY {order} LIMIT ? OFFSET ?"
        )
        rows = [dict(r) for r in self.conn.execute(sql, (*params, limit, offset))]
        return {"items": rows, "total": total, "page": page, "limit": limit,
                "pages": (total + limit - 1) // limit if total else 0}

    def merge_titles(self, keep_id: str, merge_id: str, *, dry_run: bool = False,
                     force: bool = False) -> dict[str, Any]:
        """Merge duplicate title ``merge_id`` into canonical ``keep_id``.

        All child rows (sources, versions, links, assets, trailers, people,
        ratings, warnings, subtitles, queue refs, errors) move to keep_id;
        duplicate children are combined without losing data or files.
        Refuses incompatible identity unless ``force`` is set. With dry_run
        all changes are rolled back after counting.
        """
        if keep_id == merge_id:
            raise ValueError("keep_id and merge_id must differ")
        keep = self.title_by_id(keep_id)
        other = self.title_by_id(merge_id)
        if keep is None or other is None:
            raise ValueError("both titles must exist")
        if not force:
            if keep["type"] != other["type"]:
                raise ValueError("refusing to merge different title types")
            for key in ("imdb_id", "tmdb_id"):
                a = str(keep[key] or "").strip().lower()
                b = str(other[key] or "").strip().lower()
                if a and b and a != b:
                    raise ValueError(f"conflicting {key}: {a} vs {b}")
            ya, yb = keep["year"], other["year"]
            if ya and yb and abs(int(ya) - int(yb)) > 1:
                raise ValueError("refusing to merge different years")

        stats: dict[str, Any] = {
            "dry_run": dry_run, "keep_id": keep_id, "merge_id": merge_id,
            "sources_moved": 0, "versions_moved": 0, "versions_merged": 0,
            "links_moved": 0, "links_merged": 0, "assets_moved": 0,
            "assets_merged": 0, "trailers_moved": 0, "trailers_merged": 0,
            "subtitles_moved": 0, "subtitles_merged": 0, "people_moved": 0,
            "ratings_moved": 0, "warnings_moved": 0, "fields_filled": 0,
        }
        conn = self.conn

        class _RollbackDryRun(Exception):
            pass

        try:
            with self.transaction():
                # sources
                source_map: dict[str, str] = {}
                for row in conn.execute(
                        "SELECT * FROM sources WHERE title_id = ?", (merge_id,)).fetchall():
                    dup = conn.execute(
                        "SELECT id FROM sources WHERE site = ? AND url = ? AND title_id = ?",
                        (row["site"], row["url"], keep_id)).fetchone()
                    if dup is not None:
                        source_map[row["id"]] = dup["id"]
                        conn.execute("UPDATE versions SET source_id = ? WHERE source_id = ?",
                                     (dup["id"], row["id"]))
                        conn.execute("UPDATE subtitles SET source_id = ? WHERE source_id = ?",
                                     (dup["id"], row["id"]))
                        conn.execute("DELETE FROM sources WHERE id = ?", (row["id"],))
                    else:
                        source_map[row["id"]] = row["id"]
                        conn.execute("UPDATE sources SET title_id = ? WHERE id = ?",
                                     (keep_id, row["id"]))
                    stats["sources_moved"] += 1

                # versions
                version_map: dict[str, str] = {}
                for row in conn.execute(
                        "SELECT * FROM versions WHERE title_id = ?", (merge_id,)).fetchall():
                    target_vid = stable_id("version", keep_id, row["audio"], row["season"] or 0)
                    dup = conn.execute(
                        "SELECT * FROM versions WHERE id = ? OR (title_id = ? AND audio = ? "
                        "AND COALESCE(season,0) = COALESCE(?,0)) LIMIT 1",
                        (target_vid, keep_id, row["audio"], row["season"])).fetchone()
                    if dup is not None:
                        version_map[row["id"]] = dup["id"]
                        for field in ("label_fa", "episodes_count", "quality", "encoder",
                                      "avg_size", "note"):
                            if not dup[field] and row[field]:
                                conn.execute(
                                    f"UPDATE versions SET {field} = ? WHERE id = ?",
                                    (row[field], dup["id"]))
                        conn.execute("UPDATE links SET version_id = ? WHERE version_id = ?",
                                     (dup["id"], row["id"]))
                        conn.execute("DELETE FROM versions WHERE id = ?", (row["id"],))
                        stats["versions_merged"] += 1
                    else:
                        new_source = source_map.get(row["source_id"] or "", row["source_id"])
                        conn.execute("UPDATE versions SET id = ?, title_id = ?, source_id = ? "
                                     "WHERE id = ?", (target_vid, keep_id, new_source, row["id"]))
                        version_map[row["id"]] = target_vid
                        stats["versions_moved"] += 1

                # links
                for row in conn.execute(
                        "SELECT * FROM links WHERE title_id = ?", (merge_id,)).fetchall():
                    url_canonical = row["url_canonical"] or row["url_raw"]
                    target_lid = stable_id("link", keep_id, row["quality"], url_canonical)
                    vid = version_map.get(row["version_id"] or "", row["version_id"])
                    dup = conn.execute("SELECT * FROM links WHERE id = ?",
                                       (target_lid,)).fetchone()
                    if dup is not None:
                        if row["status"] in ("ok", "available") and dup["status"] not in (
                                "ok", "available"):
                            conn.execute(
                                "UPDATE links SET status = ?, resolved_url = COALESCE(NULLIF(?, ''), "
                                "resolved_url), filename_norm = COALESCE(NULLIF(?, ''), filename_norm), "
                                "size_bytes = COALESCE(?, size_bytes), host = COALESCE(NULLIF(?, ''), host) "
                                "WHERE id = ?",
                                (row["status"], row["resolved_url"] or "",
                                 row["filename_norm"] or "", row["size_bytes"], row["host"] or "",
                                 target_lid))
                        conn.execute("DELETE FROM links WHERE id = ?", (row["id"],))
                        stats["links_merged"] += 1
                    else:
                        conn.execute("UPDATE links SET id = ?, title_id = ?, version_id = ? "
                                     "WHERE id = ?", (target_lid, keep_id, vid, row["id"]))
                        stats["links_moved"] += 1

                # assets
                for row in conn.execute(
                        "SELECT * FROM assets WHERE title_id = ?", (merge_id,)).fetchall():
                    target_aid = stable_id("asset", row["kind"], row["source_url"] or "",
                                           keep_id, row["person_id"] or "")
                    dup = conn.execute("SELECT * FROM assets WHERE id = ?",
                                       (target_aid,)).fetchone()
                    if dup is not None:
                        for field in ("file_path", "width", "height", "format", "bytes",
                                      "sha256", "error", "error_kind"):
                            if not dup[field] and row[field]:
                                conn.execute(f"UPDATE assets SET {field} = ? WHERE id = ?",
                                             (row[field], target_aid))
                        if dup["status"] != "ok" and row["status"] == "ok":
                            conn.execute("UPDATE assets SET status = 'ok' WHERE id = ?",
                                         (target_aid,))
                        conn.execute("DELETE FROM assets WHERE id = ?", (row["id"],))
                        stats["assets_merged"] += 1
                    else:
                        conn.execute("UPDATE assets SET id = ?, title_id = ? WHERE id = ?",
                                     (target_aid, keep_id, row["id"]))
                        stats["assets_moved"] += 1

                # trailers
                for row in conn.execute(
                        "SELECT * FROM trailers WHERE title_id = ?", (merge_id,)).fetchall():
                    target_tr = stable_id("trailer", keep_id, row["source_url"] or "")
                    dup = conn.execute("SELECT * FROM trailers WHERE id = ?",
                                       (target_tr,)).fetchone()
                    if dup is not None:
                        for field in ("file_path", "duration_s", "width", "height", "kind",
                                      "bytes_raw", "bytes_compressed", "crf", "source_page",
                                      "error", "error_kind"):
                            if not dup[field] and row[field]:
                                conn.execute(f"UPDATE trailers SET {field} = ? WHERE id = ?",
                                             (row[field], target_tr))
                        if dup["status"] != "ok" and row["status"] == "ok":
                            conn.execute("UPDATE trailers SET status = 'ok' WHERE id = ?",
                                         (target_tr,))
                        conn.execute("DELETE FROM trailers WHERE id = ?", (row["id"],))
                        stats["trailers_merged"] += 1
                    else:
                        conn.execute("UPDATE trailers SET id = ?, title_id = ? WHERE id = ?",
                                     (target_tr, keep_id, row["id"]))
                        stats["trailers_moved"] += 1

                # subtitles
                for row in conn.execute(
                        "SELECT * FROM subtitles WHERE title_id = ?", (merge_id,)).fetchall():
                    target_sub = stable_id("subtitle", keep_id, row["url"])
                    dup = conn.execute("SELECT * FROM subtitles WHERE id = ?",
                                       (target_sub,)).fetchone()
                    if dup is not None:
                        if not dup["local_path"] and row["local_path"]:
                            conn.execute("UPDATE subtitles SET local_path = ? WHERE id = ?",
                                         (row["local_path"], target_sub))
                        conn.execute("DELETE FROM subtitles WHERE id = ?", (row["id"],))
                        stats["subtitles_merged"] += 1
                    else:
                        conn.execute("UPDATE subtitles SET id = ?, title_id = ?, source_id = ? "
                                     "WHERE id = ?",
                                     (target_sub, keep_id,
                                      source_map.get(row["source_id"] or "", row["source_id"]),
                                      row["id"]))
                        stats["subtitles_moved"] += 1

                # people links
                for row in conn.execute(
                        "SELECT * FROM title_people WHERE title_id = ?", (merge_id,)).fetchall():
                    conn.execute(
                        "INSERT INTO title_people(title_id, person_id, role_type, character_name, "
                        "billing_order) VALUES(?,?,?,?,?) ON CONFLICT(title_id, person_id, role_type) "
                        "DO UPDATE SET character_name = COALESCE(NULLIF(title_people.character_name,''), "
                        "excluded.character_name), billing_order = COALESCE(title_people.billing_order, "
                        "excluded.billing_order)",
                        (keep_id, row["person_id"], row["role_type"], row["character_name"],
                         row["billing_order"]))
                    stats["people_moved"] += 1
                conn.execute("DELETE FROM title_people WHERE title_id = ?", (merge_id,))

                # age ratings: keep manual rows; carry unique evidence rows
                for row in conn.execute(
                        "SELECT * FROM title_age_ratings WHERE title_id = ?", (merge_id,)).fetchall():
                    target_rid = stable_id("age-rating", keep_id, row["source_site"],
                                           row["raw_value"], row["system"])
                    dup = conn.execute("SELECT * FROM title_age_ratings WHERE id = ?",
                                       (target_rid,)).fetchone()
                    if dup is not None:
                        if int(row["manual"] or 0) and not int(dup["manual"] or 0):
                            conn.execute(
                                "UPDATE title_age_ratings SET raw_value = ?, normalized = ?, "
                                "system = ?, country = ?, min_age = ?, status = ?, source_site = ?, "
                                "source_url = ?, evidence = ?, manual = 1, updated_at = ? WHERE id = ?",
                                (row["raw_value"], row["normalized"], row["system"], row["country"],
                                 row["min_age"], row["status"], row["source_site"],
                                 row["source_url"], row["evidence"], utc_now(), target_rid))
                    else:
                        conn.execute(
                            "INSERT INTO title_age_ratings(id, title_id, raw_value, normalized, "
                            "system, country, min_age, status, source_site, source_url, evidence, "
                            "manual, updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
                            (target_rid, keep_id, row["raw_value"], row["normalized"],
                             row["system"], row["country"], row["min_age"], row["status"],
                             row["source_site"], row["source_url"], row["evidence"],
                             int(row["manual"] or 0), utc_now()))
                    stats["ratings_moved"] += 1
                conn.execute("DELETE FROM title_age_ratings WHERE title_id = ?", (merge_id,))

                # content warnings
                for row in conn.execute(
                        "SELECT * FROM content_warnings WHERE title_id = ?", (merge_id,)).fetchall():
                    target_wid = stable_id("warning", keep_id, row["category"],
                                           row["source_site"], row["source_url"])
                    dup = conn.execute("SELECT * FROM content_warnings WHERE id = ?",
                                       (target_wid,)).fetchone()
                    if dup is not None:
                        if int(row["manual"] or 0) and not int(dup["manual"] or 0):
                            conn.execute(
                                "UPDATE content_warnings SET status = ?, severity = ?, "
                                "evidence = ?, manual = 1, updated_at = ? WHERE id = ?",
                                (row["status"], row["severity"], row["evidence"],
                                 utc_now(), target_wid))
                    else:
                        conn.execute(
                            "INSERT INTO content_warnings(id, title_id, category, status, severity, "
                            "source_site, source_url, evidence, manual, updated_at) "
                            "VALUES(?,?,?,?,?,?,?,?,?,?)",
                            (target_wid, keep_id, row["category"], row["status"],
                             row["severity"], row["source_site"], row["source_url"],
                             row["evidence"], int(row["manual"] or 0), utc_now()))
                    stats["warnings_moved"] += 1
                conn.execute("DELETE FROM content_warnings WHERE title_id = ?", (merge_id,))

                # queue / errors / review refs
                conn.execute("UPDATE items_state SET kind = ? WHERE kind = ?",
                             (f"season|{keep_id}", f"season|{merge_id}"))
                conn.execute("UPDATE errors SET title_id = ? WHERE title_id = ?",
                             (keep_id, merge_id))
                conn.execute("DELETE FROM review_queue WHERE title_a IN (?,?) OR title_b IN (?,?)",
                             (keep_id, merge_id, keep_id, merge_id))

                # merge title fields into keep (fill only empty fields; union lists)
                columns = [col["name"] for col in conn.execute("PRAGMA table_info(titles)")]
                updates: dict[str, Any] = {}
                union_fields = ("aka", "countries", "languages", "genres", "genres_slug",
                                "directors", "writers", "studios", "audio_langs",
                                "subtitle_langs", "release_dates")
                for field in columns:
                    if field in ("id", "updated_at", "first_seen"):
                        continue
                    old = keep[field]
                    new = other[field]
                    if field.startswith("age_rating_"):
                        continue
                    if field in union_fields:
                        try:
                            old_list = json.loads(old) if isinstance(old, str) and old else (old or [])
                        except (TypeError, json.JSONDecodeError):
                            old_list = []
                        try:
                            new_list = json.loads(new) if isinstance(new, str) and new else (new or [])
                        except (TypeError, json.JSONDecodeError):
                            new_list = []
                        if isinstance(old_list, dict) and isinstance(new_list, dict):
                            if new_list:
                                merged_dict = dict(old_list)
                                for k, v in new_list.items():
                                    if not merged_dict.get(k) and v:
                                        merged_dict[k] = v
                                if merged_dict != old_list:
                                    updates[field] = json.dumps(merged_dict, ensure_ascii=False)
                        else:
                            merged: list[Any] = list(old_list) if isinstance(old_list, list) else []
                            for item in (new_list if isinstance(new_list, list) else []):
                                if item not in merged:
                                    merged.append(item)
                            if merged != old_list:
                                updates[field] = json.dumps(merged, ensure_ascii=False)
                    elif old in (None, "", "[]", "{}") and new not in (None, "", "[]", "{}"):
                        updates[field] = new
                if other["meta_json"]:
                    try:
                        old_meta = json.loads(keep["meta_json"] or "{}")
                        new_meta = json.loads(other["meta_json"] or "{}")
                    except (TypeError, json.JSONDecodeError):
                        old_meta, new_meta = {}, {}
                    if isinstance(old_meta, dict) and isinstance(new_meta, dict):
                        merged_meta = dict(old_meta)
                        for k, v in new_meta.items():
                            if k not in merged_meta or not merged_meta[k]:
                                merged_meta[k] = v
                        if merged_meta != old_meta:
                            updates["meta_json"] = json.dumps(merged_meta, ensure_ascii=False)
                if other["first_seen"] and keep["first_seen"] and other["first_seen"] < keep["first_seen"]:
                    updates["first_seen"] = other["first_seen"]
                if updates:
                    updates["updated_at"] = utc_now()
                    sets = ", ".join(f"{key} = ?" for key in updates)
                    conn.execute(f"UPDATE titles SET {sets} WHERE id = ?",
                                 (*updates.values(), keep_id))
                    stats["fields_filled"] = len(updates)
                conn.execute("DELETE FROM titles WHERE id = ?", (merge_id,))
                self._refresh_age_rating(keep_id)
                stats["remaining_children"] = {
                    table: int(conn.execute(
                        f"SELECT COUNT(*) FROM {table} WHERE title_id = ?", (merge_id,)
                    ).fetchone()[0])
                    for table in ("sources", "versions", "links", "assets", "trailers",
                                  "subtitles", "title_people", "title_age_ratings",
                                  "content_warnings")
                }
                if dry_run:
                    raise _RollbackDryRun()
        except _RollbackDryRun:
            pass
        return stats

    def title_detail(self, title_id: str) -> dict[str, Any] | None:
        row = self.conn.execute("SELECT * FROM titles WHERE id = ?", (title_id,)).fetchone()
        if not row:
            return None
        data = dict(row)
        data["sources"] = [dict(r) for r in self.conn.execute(
            "SELECT site, url FROM sources WHERE title_id = ?", (title_id,))]
        data["versions"] = [dict(r) for r in self.conn.execute(
            "SELECT * FROM versions WHERE title_id = ?", (title_id,))]
        data["links"] = [dict(r) for r in self.conn.execute(
            "SELECT * FROM links WHERE title_id = ? ORDER BY quality DESC LIMIT 200", (title_id,))]
        data["assets"] = [dict(r) for r in self.conn.execute(
            "SELECT kind, file_path FROM assets WHERE title_id = ? AND status='ok'", (title_id,))]
        data["trailers"] = [dict(r) for r in self.conn.execute(
            "SELECT file_path, status FROM trailers WHERE title_id = ?", (title_id,))]
        data["subtitles"] = [dict(r) for r in self.conn.execute(
            "SELECT lang, url, local_path FROM subtitles WHERE title_id = ?", (title_id,))]
        return data

    def match_link(self, filename_norm: str) -> sqlite3.Row | None:
        return self.conn.execute(
            "SELECT l.*, t.title_fa, t.title_en, t.year, t.type FROM links l "
            "JOIN titles t ON t.id = l.title_id WHERE l.filename_norm = ? LIMIT 1",
            (filename_norm,),
        ).fetchone()

    def title_by_norm(self, norm: str, year: int | None = None) -> sqlite3.Row | None:
        if year:
            row = self.conn.execute(
                "SELECT * FROM titles WHERE title_en_norm = ? AND year BETWEEN ? AND ? LIMIT 1",
                (norm, year - 1, year + 1),
            ).fetchone()
            if row:
                return row
        return self.conn.execute(
            "SELECT * FROM titles WHERE title_en_norm = ? LIMIT 1", (norm,)
        ).fetchone()

    # -- instant URL / filename lookup ---------------------------------
    def match_url(self, raw: str) -> dict[str, Any] | None:
        """Find a catalog title from a manual download/page link or filename.

        Ignores protocol/domain/query noise and matches the slug, the numeric
        post id, or the normalized release filename.
        """
        from .utils import lookup_candidates

        candidates = lookup_candidates(raw)
        if not candidates:
            return None
        title_id = ""
        matched_by = ""
        for kind, value in candidates:
            if not value:
                continue
            row = None
            if kind == "slug":
                row = self.conn.execute(
                    "SELECT title_id FROM sources WHERE lower(slug) = ? "
                    "ORDER BY CASE site WHEN 'f2m' THEN 0 ELSE 1 END LIMIT 1",
                    (value,),
                ).fetchone()
            elif kind == "url":
                row = self.conn.execute(
                    "SELECT title_id FROM sources WHERE url LIKE ? LIMIT 1",
                    (f"%{value}%",),
                ).fetchone()
            elif kind == "filename":
                row = self.conn.execute(
                    "SELECT title_id FROM links WHERE filename_norm = ? LIMIT 1", (value,)
                ).fetchone()
            elif kind == "norm":
                row = self.conn.execute(
                    "SELECT id AS title_id FROM titles WHERE title_en_norm = ? "
                    "OR lower(COALESCE(title_fa,'')) LIKE ? LIMIT 1",
                    (value, f"%{value}%"),
                ).fetchone()
            if row and row["title_id"]:
                title_id = row["title_id"]
                matched_by = kind
                break
        if not title_id:
            return None
        detail = self.title_detail(title_id)
        if detail is None:
            return None
        detail["matched_by"] = matched_by
        return detail

    # -- storage / media health ----------------------------------------
    def storage_report(self) -> dict[str, Any]:
        """Counts of catalog content and what is really on disk."""
        import os

        def scalar(sql: str, params: tuple = ()) -> int:
            return int(self.conn.execute(sql, params).fetchone()[0])

        def on_disk(rel: str) -> bool:
            if not rel:
                return False
            path = Path(rel) if os.path.isabs(rel) else self.settings.catalog / rel
            try:
                return path.is_file() and path.stat().st_size > 0
            except OSError:
                return False

        titles = scalar("SELECT COUNT(*) FROM titles")
        iranian = scalar("SELECT COUNT(*) FROM titles WHERE is_iranian = 1")
        poster_ok = poster_disk_ok = 0
        present: dict[str, set[str]] = {"poster": set(), "banner": set(), "trailer": set()}
        missing_files = 0
        for row in self.conn.execute(
                "SELECT title_id, kind, file_path, status FROM assets"):
            if row["status"] == "ok":
                if row["kind"] == "poster":
                    poster_ok += 1
                if on_disk(row["file_path"] or ""):
                    if row["kind"] in present:
                        present[row["kind"]].add(row["title_id"])
                    if row["kind"] == "poster":
                        poster_disk_ok += 1
                else:
                    missing_files += 1
        trailers_ok = trailers_disk_ok = 0
        for row in self.conn.execute("SELECT title_id, file_path, status FROM trailers"):
            if row["status"] in ("ok", "oversize"):
                trailers_ok += 1
                if on_disk(row["file_path"] or ""):
                    trailers_disk_ok += 1
                    present["trailer"].add(row["title_id"])
                else:
                    missing_files += 1
        return {
            "storage_dir": str(self.settings.catalog),
            "db_path": str(self.db_path),
            "db_exists": self.db_path.is_file(),
            "titles": titles,
            "movies": scalar("SELECT COUNT(*) FROM titles WHERE type = 'movie'"),
            "series": scalar("SELECT COUNT(*) FROM titles WHERE type = 'series'"),
            "iranian_titles": iranian,
            "posters_ok": poster_ok,
            "posters_on_disk": poster_disk_ok,
            "posters_pending": scalar(
                "SELECT COUNT(*) FROM assets WHERE kind = 'poster' AND status = 'pending'"),
            "posters_failed": scalar(
                "SELECT COUNT(*) FROM assets WHERE kind = 'poster' AND status = 'failed'"),
            "trailers_ok": trailers_ok,
            "trailers_on_disk": trailers_disk_ok,
            "trailers_pending": scalar(
                "SELECT COUNT(*) FROM trailers WHERE status = 'pending'"),
            "trailers_failed": scalar(
                "SELECT COUNT(*) FROM trailers WHERE status IN ('failed','unverified','missing')"),
            "trailers_external": scalar(
                "SELECT COUNT(*) FROM trailers WHERE status = 'external_only'"),
            "missing_files": missing_files,
            "titles_with_poster": scalar(
                "SELECT COUNT(DISTINCT title_id) FROM assets "
                "WHERE kind = 'poster' AND status = 'ok' AND COALESCE(file_path,'') <> ''"),
            "titles_with_trailer": scalar(
                "SELECT COUNT(DISTINCT title_id) FROM trailers "
                "WHERE status IN ('ok','oversize') AND COALESCE(file_path,'') <> ''"),
            "needing_repair": scalar(
                "SELECT COUNT(*) FROM ("
                "SELECT a.title_id FROM assets a WHERE a.title_id IS NOT NULL AND a.status IN ('pending','failed','missing','unverified','downloading') "
                "AND NOT EXISTS (SELECT 1 FROM assets o WHERE o.title_id=a.title_id AND o.kind=a.kind "
                "AND o.status='ok' AND COALESCE(o.file_path,'') <> '') "
                "UNION SELECT tr.title_id FROM trailers tr WHERE tr.status IN ('pending','failed','missing','unverified','downloading') "
                "AND NOT EXISTS (SELECT 1 FROM trailers o WHERE o.title_id=tr.title_id AND o.status IN ('ok','oversize') "
                "AND COALESCE(o.file_path,'') <> ''))"),
            "titles_complete": sum(
                row["id"] in present["poster"] and row["id"] in present["banner"]
                and (row["no_trailer"] or row["id"] in present["trailer"])
                for row in self.conn.execute("SELECT id, no_trailer FROM v_catalog WHERE is_complete = 1")
            ),
            "errors_open": scalar("SELECT COUNT(*) FROM errors WHERE status = 'open'"),
            "errors_temporary": scalar(
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND kind = 'temporary'"),
            "errors_permanent": scalar(
                "SELECT COUNT(*) FROM errors WHERE status = 'open' AND kind = 'permanent'"),
        }

    # -- errors list ---------------------------------------------------
    def record_error(self, stage: str, message: str, *, title_id: str = "",
                     title_name: str = "", site: str = "", url: str = "",
                     kind: str = "temporary") -> str:
        key_url = url or title_id or title_name
        eid = (stable_id("error", stage, title_id, site, key_url) if stage == "trailer" and title_id
               else stable_id("error", stage, site, key_url))
        if stage == "trailer" and title_id:
            legacy = stable_id("error", stage, site, key_url)
            if self.conn.execute("SELECT 1 FROM errors WHERE id = ? AND title_id = ?", (legacy, title_id)).fetchone():
                eid = legacy
        now = utc_now()
        message = sanitize_sensitive((message or "")[:500]) or "unknown error"
        url = sanitize_sensitive(url)[:1000]
        for _ in range(3):
            try:
                self.conn.execute(
                    "INSERT INTO errors(id, title_id, title_name, stage, site, url, message, "
                    "attempts, kind, status, created_at, updated_at, last_attempt_at) "
                    "VALUES(?,?,?,?,?,?,?,1,?,'open',?,?,?) ON CONFLICT(id) DO UPDATE SET "
                    "title_id = COALESCE(NULLIF(excluded.title_id,''), errors.title_id), "
                    "title_name = COALESCE(NULLIF(excluded.title_name,''), errors.title_name), "
                    "message = excluded.message, attempts = errors.attempts + 1, "
                    "kind = excluded.kind, status = 'open', updated_at = excluded.updated_at, "
                    "last_attempt_at = excluded.last_attempt_at",
                    (eid, title_id, title_name, stage, site, url, message,
                     kind, now, now, now),
                )
                self._commit()
                return eid
            except sqlite3.OperationalError as exc:
                if "locked" in str(exc).lower() or "busy" in str(exc).lower():
                    time.sleep(0.2)
                    continue
                raise
        return eid

    def resolve_error(self, stage: str, *, title_id: str = "", site: str = "",
                      url: str = "") -> None:
        eid = stable_id("error", stage, site, url or title_id)
        try:
            if title_id and not site and not url and stage in ("trailer", "poster", "banner"):
                self.conn.execute("UPDATE errors SET status = 'resolved', updated_at = ? "
                                  "WHERE stage = ? AND title_id = ? AND status = 'open'",
                                  (utc_now(), stage, title_id))
            else:
                self.conn.execute(
                    "UPDATE errors SET status = 'resolved', updated_at = ? "
                    "WHERE id = ? AND status <> 'resolved'", (utc_now(), eid))
            self._commit()
        except sqlite3.Error:
            pass

    def errors_list(self, *, status: str = "", stage: str = "", kind: str = "",
                    limit: int = 200) -> list[dict[str, Any]]:
        sql = "SELECT * FROM errors WHERE 1=1"
        params: list[Any] = []
        if status:
            sql += " AND status = ?"
            params.append(status)
        if stage:
            sql += " AND stage = ?"
            params.append(stage)
        if kind:
            sql += " AND kind = ?"
            params.append(kind)
        sql += " ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, updated_at DESC LIMIT ?"
        params.append(max(1, int(limit)))
        return [dict(row) for row in self.conn.execute(sql, params)]

    def errors_summary(self) -> dict[str, Any]:
        out: dict[str, Any] = {"open": 0, "resolved": 0, "temporary": 0, "permanent": 0,
                               "by_stage": {}, "by_kind": {}}
        for row in self.conn.execute(
            "SELECT status, kind, stage, COUNT(*) AS c FROM errors GROUP BY status, kind, stage"
        ):
            status, kind, stage, count = row["status"], row["kind"], row["stage"], row["c"]
            out[status] = out.get(status, 0) + count
            if status == "open":
                out["by_stage"][stage] = out["by_stage"].get(stage, 0) + count
                if kind in ("temporary", "permanent"):
                    out[kind] += count
                out["by_kind"][kind] = out["by_kind"].get(kind, 0) + count
        return out

    def reset_errors_for_retry(self) -> int:
        """دکمه «تلاش دوباره»: همه خطاها موقت و صف‌ها دوباره فعال می‌شوند."""
        changed = 0
        with self.tx() as conn:
            changed += conn.execute(
                "UPDATE errors SET status = 'open', kind = 'temporary', attempts = 0, "
                "updated_at = ? WHERE status <> 'resolved'", (utc_now(),)).rowcount
            conn.execute(
                "UPDATE items_state SET status = 'discovered', attempts = 0, lease_until = NULL, "
                "updated_at = ? WHERE status = 'failed' OR (status = 'discovered' "
                "AND attempts > 0)", (utc_now(),))
            conn.execute(
                "UPDATE trailers SET status = 'pending', error_kind = '', updated_at = ? "
                "WHERE status IN ('failed','unverified','missing') AND COALESCE(error_kind,'') <> 'permanent'",
                (utc_now(),))
            conn.execute(
                "UPDATE assets SET status = 'pending', error_kind = '', updated_at = ? "
                "WHERE status = 'failed'", (utc_now(),))
        return changed

    # -- completeness --------------------------------------------------
    def mark_no_trailer(self, title_id: str, note: str = "no trailer exists") -> None:
        self.upsert_trailer({
            "title_id": title_id, "source_page": "", "source_url": "",
            "kind": "none", "status": "none", "error": note, "error_kind": "",
        })

    def title_is_complete(self, title_id: str) -> bool:
        row = self.conn.execute(
            "SELECT is_complete FROM v_catalog WHERE id = ?", (title_id,)).fetchone()
        return bool(row and row["is_complete"])

    def dequeue_expired_leases(self) -> int:
        with self.tx() as conn:
            cur = conn.execute(
                "UPDATE items_state SET status = 'discovered', lease_until = NULL, updated_at = ? "
                "WHERE status = 'in_progress' AND lease_until IS NOT NULL AND lease_until < ?",
                (utc_now(), utc_now()),)
            return cur.rowcount

    # -- export --------------------------------------------------------
    def queue_counts(self) -> dict[str, dict[str, int]]:
        out: dict[str, dict[str, int]] = {}
        for row in self.conn.execute(
            "SELECT site, status, COUNT(*) AS c FROM items_state GROUP BY site, status"
        ):
            out.setdefault(row["site"], {})[row["status"]] = row["c"]
        return out

    def export_jsonl(self, path: Path) -> int:
        path.parent.mkdir(parents=True, exist_ok=True)
        count = 0
        with open(path, "w", encoding="utf-8") as handle:
            for row in self.conn.execute(
                "SELECT * FROM v_catalog ORDER BY COALESCE(title_en, title_fa)"
            ):
                payload = dict(row)
                for key in ("countries", "genres"):
                    try:
                        payload[key] = json.loads(payload[key] or "[]")
                    except (TypeError, json.JSONDecodeError):
                        payload[key] = []
                handle.write(json.dumps(payload, ensure_ascii=False) + "\n")
                count += 1
        return count

    def export_manifest(self, path: Path, extra: dict[str, Any] | None = None) -> dict[str, Any]:
        data = {
            "schema_version": SCHEMA_VERSION,
            "scraper_version": SCRAPER_VERSION,
            "generated_at": utc_now(),
            "base_dir": str(self.settings.catalog),
            "database": self.db_path.name,
            "stats": self.stats(),
            "queue": self.queue_counts(),
            "counters": {site.key: self.counters(site.key) for site in self.settings.active_sites()},
        }
        data.update(extra or {})
        write_json_atomic(path, data)
        return data
