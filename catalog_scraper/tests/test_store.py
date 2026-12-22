"""SQLite schema, idempotency, FTS, view and file matching."""

from __future__ import annotations

import logging
import sqlite3

import pytest

from catalog_scraper.config import Settings
from catalog_scraper.store import Store
from catalog_scraper.utils import filename_norm


@pytest.fixture()
def store(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    store = Store(settings, logging.getLogger("test"))
    yield store
    store.close()


def _title(store: Store, en="Verity", year=2026, kind="movie"):
    return store.upsert_title({
        "type": kind, "title_en": en, "title_en_norm": en.lower(), "title_fa": "وریتی",
        "year": year, "countries": [{"fa": "آمریکا", "iso": "US"}], "genres": ["جنایی"],
        "languages": ["انگلیسی"], "has_dub": 1, "has_hardsub": 1, "completeness": 80.0,
    })


def test_tables_and_view_exist(store):
    names = {row[0] for row in store.conn.execute(
        "SELECT name FROM sqlite_master WHERE type IN ('table','view')")}
    for table in ("titles", "people", "title_people", "assets", "trailers", "sources",
                  "versions", "links", "subtitles", "items_state", "review_queue", "meta"):
        assert table in names
    assert "v_catalog" in names
    assert store.get_meta("schema_version") == "5"


def test_upsert_is_idempotent(store):
    first = _title(store)
    second = _title(store)
    assert first == second
    assert store.stats()["titles"] == 1


def test_link_quality_check(store):
    title_id = _title(store)
    store.upsert_link(title_id, "v1", quality=720, url_raw="https://h/x.mkv",
                      url_canonical="https://h/x.mkv", season=1, episode=1, host="h",
                      ext="mkv", filename_norm="x")
    with pytest.raises(sqlite3.IntegrityError):
        store.upsert_link(title_id, "v1", quality=1080, url_raw="https://h/y.mkv",
                          url_canonical="https://h/y.mkv", season=1, episode=2, host="h",
                          ext="mkv", filename_norm="y")
    assert store.stats()["links_720"] == 1


def test_fts_search(store):
    _title(store)
    rows = store.search("وریتی")
    assert rows and rows[0]["title_en"] == "Verity"


def test_catalog_view(store):
    title_id = _title(store)
    store.upsert_asset({"kind": "poster", "title_id": title_id,
                        "source_url": "https://x/p.jpg",
                        "file_path": f"media/posters/{title_id}.webp", "status": "ok"})
    store.upsert_link(title_id, "v1", quality=480, url_raw="https://h/x.mkv",
                      url_canonical="https://h/x.mkv", season=None, episode=None,
                      host="h", ext="mkv", filename_norm="verity.2026")
    row = store.conn.execute("SELECT * FROM v_catalog WHERE id = ?", (title_id,)).fetchone()
    assert row["poster_path"].endswith(".webp")
    assert row["qualities"] == "480"


def test_match_by_filename_norm(store):
    title_id = _title(store)
    name = "Verity.2026.1080p.WEB-DL.Farsi.Dubbed.Film2Media.mkv"
    store.upsert_link(title_id, "v1", quality=720, url_raw="https://h/x.mkv",
                      url_canonical="https://h/x.mkv", season=None, episode=None,
                      host="h", ext="mkv", filename_norm=filename_norm(name))
    row = store.match_link(filename_norm("Verity.2026.720p.Farsi.Dubbed.mkv"))
    assert row is not None and row["title_en"] == "Verity"


def test_source_unique_per_site(store):
    title_id = _title(store)
    store.upsert_source("f2m", title_id, "https://www.behnegar.top/1/verity/")
    store.upsert_source("f2m", title_id, "https://www.behnegar.top/1/verity/")
    sources = store.conn.execute("SELECT COUNT(*) FROM sources").fetchone()[0]
    assert sources == 1


def test_title_gaps_lists_missing_fields(store):
    title_id = _title(store)
    gaps = store.title_gaps(title_id)
    for field in ("synopsis_short", "imdb_rating", "poster", "cast", "links"):
        assert field in gaps
    assert "genres" not in gaps
    store.upsert_asset({"kind": "poster", "title_id": title_id,
                        "source_url": "https://x/p.jpg", "status": "pending"})
    store.upsert_link(title_id, "v1", quality=720, url_raw="https://h/x.mkv",
                      url_canonical="https://h/x.mkv", season=None, episode=None,
                      host="h", ext="mkv", filename_norm="verity.2026")
    gaps = store.title_gaps(title_id)
    assert "poster" not in gaps and "links" not in gaps


def test_upsert_title_keeps_explicit_id(store):
    first = _title(store)
    second = store.upsert_title(
        {"type": "movie", "title_en": "Verity", "title_en_norm": "verity", "year": 2026,
         "synopsis_short": "خلاصه از سایت دیگر"}, title_id=first)
    assert second == first
    assert store.stats()["titles"] == 1
    assert store.title_by_id(first)["synopsis_short"] == "خلاصه از سایت دیگر"
