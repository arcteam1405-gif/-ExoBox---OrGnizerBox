"""Phase 1: real migration tests on disposable historical schema v3/v4 databases."""

from __future__ import annotations

import logging
import sqlite3

from catalog_scraper.config import Settings
from catalog_scraper.store import SCHEMA_VERSION, Store

LEGACY_DDL = """
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE titles (
    id TEXT PRIMARY KEY,
    type TEXT NOT NULL CHECK (type IN ('movie','series')),
    is_animation INTEGER DEFAULT 0,
    animation_kind TEXT,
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
    dual_audio INTEGER DEFAULT 0,
    uncut INTEGER DEFAULT 0,
    has_1080 INTEGER DEFAULT 0,
    release_dates TEXT,
    site_published_at TEXT,
    site_updated_note TEXT,
    merge_confidence REAL DEFAULT 1.0,
    completeness REAL DEFAULT 0,
    first_seen TEXT,
    updated_at TEXT
);
CREATE TABLE people (
    id TEXT PRIMARY KEY, name_en TEXT, name_en_norm TEXT UNIQUE, name_fa TEXT,
    aliases TEXT, photo_asset_id TEXT, imdb_id TEXT, tmdb_id TEXT, updated_at TEXT
);
CREATE TABLE title_people (
    title_id TEXT NOT NULL, person_id TEXT NOT NULL, role_type TEXT NOT NULL,
    character_name TEXT, billing_order INTEGER,
    PRIMARY KEY (title_id, person_id, role_type)
);
CREATE TABLE assets (
    id TEXT PRIMARY KEY, kind TEXT NOT NULL, title_id TEXT, person_id TEXT,
    source_url TEXT, file_path TEXT, width INTEGER, height INTEGER, format TEXT,
    bytes INTEGER, sha256 TEXT, status TEXT DEFAULT 'ok', error TEXT, updated_at TEXT
);
CREATE TABLE trailers (
    id TEXT PRIMARY KEY, title_id TEXT, source_page TEXT, source_url TEXT,
    kind TEXT DEFAULT 'direct', file_path TEXT, duration_s REAL, width INTEGER,
    height INTEGER, bytes_raw INTEGER, bytes_compressed INTEGER, crf INTEGER,
    status TEXT DEFAULT 'ok', error TEXT, updated_at TEXT
);
CREATE TABLE sources (
    id TEXT PRIMARY KEY, site TEXT NOT NULL, title_id TEXT, url TEXT NOT NULL,
    slug TEXT, last_crawled TEXT, etag TEXT, last_modified TEXT,
    parser_version TEXT, item_status TEXT, UNIQUE (site, url)
);
CREATE TABLE versions (
    id TEXT PRIMARY KEY, title_id TEXT NOT NULL, source_id TEXT, audio TEXT NOT NULL,
    label_fa TEXT, season INTEGER, episodes_count INTEGER, quality TEXT,
    encoder TEXT, avg_size TEXT, airing INTEGER DEFAULT 0, note TEXT,
    UNIQUE (title_id, audio, season)
);
CREATE TABLE links (
    id TEXT PRIMARY KEY, version_id TEXT, title_id TEXT NOT NULL, season INTEGER,
    episode INTEGER, quality INTEGER NOT NULL, url_raw TEXT NOT NULL,
    url_canonical TEXT, resolved_url TEXT, host TEXT, host_scope TEXT DEFAULT 'user_domain',
    ext TEXT, filename_norm TEXT, size_bytes INTEGER, status TEXT DEFAULT 'unverified',
    checked_at TEXT
);
CREATE TABLE subtitles (
    id TEXT PRIMARY KEY, title_id TEXT, source_id TEXT, lang TEXT DEFAULT 'fa',
    url TEXT NOT NULL, local_path TEXT
);
CREATE TABLE items_state (
    site TEXT NOT NULL, url TEXT NOT NULL, kind TEXT DEFAULT 'detail',
    status TEXT DEFAULT 'discovered', reason TEXT, attempts INTEGER DEFAULT 0,
    updated_at TEXT, PRIMARY KEY (site, url)
);
CREATE TABLE errors (
    id TEXT PRIMARY KEY, title_id TEXT, title_name TEXT, stage TEXT NOT NULL,
    site TEXT DEFAULT '', url TEXT DEFAULT '', message TEXT, attempts INTEGER DEFAULT 1,
    kind TEXT DEFAULT 'temporary', status TEXT DEFAULT 'open', created_at TEXT,
    updated_at TEXT, last_attempt_at TEXT
);
CREATE TABLE review_queue (
    id TEXT PRIMARY KEY, title_a TEXT, title_b TEXT, reason TEXT, created_at TEXT
);
CREATE TABLE site_counters (
    site TEXT NOT NULL, section TEXT NOT NULL, count INTEGER, checked_at TEXT,
    PRIMARY KEY (site, section)
);
"""

V4_DDL = """
ALTER TABLE items_state ADD COLUMN lease_until TEXT;
ALTER TABLE assets ADD COLUMN error_kind TEXT DEFAULT '';
ALTER TABLE trailers ADD COLUMN error_kind TEXT DEFAULT '';
"""


def _legacy_db(tmp_path, version: int):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    conn = sqlite3.connect(settings.db_path)
    conn.executescript(LEGACY_DDL)
    if version >= 4:
        conn.executescript(V4_DDL)
    conn.execute("INSERT INTO meta(key, value) VALUES('schema_version', ?)", (str(version),))
    conn.execute(
        "INSERT INTO titles(id, type, title_en, title_en_norm, year, is_documentary, "
        "genres, imdb_rating, imdb_id, first_seen, updated_at) "
        "VALUES('t-old', 'movie', 'Old Movie', 'old movie', 2020, 1, "
        "'[\"درام\"]', 7.1, 'tt1234567', '2026-01-01', '2026-01-01')"
    )
    conn.execute(
        "INSERT INTO sources(id, site, title_id, url, slug) "
        "VALUES('s-old', 'f2m', 't-old', 'https://f2m.test/1/old/', 'old')"
    )
    conn.execute(
        "INSERT INTO versions(id, title_id, source_id, audio, label_fa, quality) "
        "VALUES('v-old', 't-old', 's-old', 'hardsub', 'قسمت ۱', '720')"
    )
    conn.execute(
        "INSERT INTO links(id, version_id, title_id, quality, url_raw) "
        "VALUES('l-old', 'v-old', 't-old', 720, 'https://dl.test/old-720.mkv')"
    )
    conn.commit()
    conn.close()
    return settings


def _upgrade_and_check(tmp_path, version: int):
    settings = _legacy_db(tmp_path, version)
    store = Store(settings, logging.getLogger("migration-test"))
    try:
        assert store.get_meta("schema_version") == str(SCHEMA_VERSION)
        row = store.title_by_id("t-old")
        assert row is not None
        assert row["title_en"] == "Old Movie" and row["year"] == 2020
        assert row["imdb_id"] == "tt1234567" and row["genres"] == '["درام"]'
        assert row["age_rating_status"] == ""
        assert store.conn.execute("SELECT COUNT(*) FROM sources").fetchone()[0] == 1
        assert store.conn.execute("SELECT COUNT(*) FROM links").fetchone()[0] == 1
        columns = {r["name"] for r in store.conn.execute("PRAGMA table_info(titles)")}
        assert {"age_rating_status", "age_rating_norm", "age_rating_conflict",
                "age_rating_manual", "media_type", "has_sub", "meta_json"} <= columns
        tables = {r[0] for r in store.conn.execute(
            "SELECT name FROM sqlite_master WHERE type='table'")}
        assert {"title_age_ratings", "content_warnings"} <= tables
        for table, column in (("items_state", "lease_until"), ("assets", "error_kind"),
                              ("trailers", "error_kind")):
            cols = {r["name"] for r in store.conn.execute(f"PRAGMA table_info({table})")}
            assert column in cols, (table, column)
        assert store.conn.execute("SELECT COUNT(*) FROM v_catalog").fetchone()[0] == 1
        assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
        assert store.conn.execute("PRAGMA foreign_key_check").fetchall() == []
    finally:
        store.close()
    # Repeated migration is idempotent.
    store = Store(settings, logging.getLogger("migration-test"))
    try:
        assert store.get_meta("schema_version") == str(SCHEMA_VERSION)
        assert store.conn.execute("SELECT COUNT(*) FROM titles").fetchone()[0] == 1
        assert store.conn.execute("SELECT COUNT(*) FROM links").fetchone()[0] == 1
    finally:
        store.close()


def test_migrates_v3_database_and_preserves_data(tmp_path):
    _upgrade_and_check(tmp_path, 3)


def test_migrates_v4_database_and_preserves_data(tmp_path):
    _upgrade_and_check(tmp_path, 4)


def test_newer_unsupported_schema_is_rejected_without_changes(tmp_path):
    settings = _legacy_db(tmp_path, 4)
    conn = sqlite3.connect(settings.db_path)
    conn.execute("UPDATE meta SET value = ? WHERE key = 'schema_version'",
                 (str(SCHEMA_VERSION + 1),))
    conn.commit()
    conn.close()
    try:
        Store(settings, logging.getLogger("migration-test"))
        assert False, "newer schema must be rejected"
    except RuntimeError as exc:
        assert "newer" in str(exc).lower()
    conn = sqlite3.connect(settings.db_path)
    try:
        assert conn.execute(
            "SELECT value FROM meta WHERE key='schema_version'").fetchone()[0] == str(SCHEMA_VERSION + 1)
        cols = {r[1] for r in conn.execute("PRAGMA table_info(titles)")}
        assert "age_rating_status" not in cols
        assert conn.execute("SELECT COUNT(*) FROM titles").fetchone()[0] == 1
    finally:
        conn.close()


def test_failed_migration_rolls_back_and_can_retry(tmp_path):
    settings = _legacy_db(tmp_path, 4)

    class FailingStore(Store):
        def _migrate(self):
            self.conn.execute("ALTER TABLE titles ADD COLUMN age_rating_status TEXT")
            raise RuntimeError("simulated interruption")

    try:
        FailingStore(settings, logging.getLogger("migration-test"))
        assert False, "interrupted migration must raise"
    except RuntimeError as exc:
        assert "simulated" in str(exc)
    conn = sqlite3.connect(settings.db_path)
    try:
        assert conn.execute(
            "SELECT value FROM meta WHERE key='schema_version'").fetchone()[0] == "4"
        cols = {r[1] for r in conn.execute("PRAGMA table_info(titles)")}
        assert "age_rating_status" not in cols
        assert conn.execute("SELECT COUNT(*) FROM titles").fetchone()[0] == 1
    finally:
        conn.close()
    # A normal reopen after the failure completes the upgrade.
    store = Store(settings, logging.getLogger("migration-test"))
    try:
        assert store.get_meta("schema_version") == str(SCHEMA_VERSION)
        assert store.title_by_id("t-old")["title_en"] == "Old Movie"
    finally:
        store.close()
