"""Phase 1: statistics definitions and source-association regression tests."""

from __future__ import annotations

import logging
import sqlite3

from catalog_scraper.config import Settings
from catalog_scraper.store import Store


def _store(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger("stats-test"))
    return settings, store


def _scalar(store, sql, params=()):
    return int(store.conn.execute(sql, params).fetchone()[0])


def test_stats_empty_database(tmp_path):
    _settings, store = _store(tmp_path)
    stats = store.stats()
    for key in ("titles", "movies", "series", "sources", "links", "versions",
                "titles_with_source", "titles_without_source", "titles_shared",
                "orphan_sources", "complete"):
        assert stats[key] == 0, key
    assert stats["titles_by_site"] == {}
    store.close()


def test_stats_one_title_one_source(tmp_path):
    _settings, store = _store(tmp_path)
    tid = store.upsert_title({"type": "movie", "title_en": "One", "title_en_norm": "one",
                              "year": 2024})
    store.upsert_source("f2m", tid, "https://f2m.test/1/one/")
    stats = store.stats()
    assert stats["titles"] == 1 and stats["sources"] == 1
    assert stats["titles_with_source"] == 1 and stats["titles_without_source"] == 0
    assert stats["titles_shared"] == 0 and stats["orphan_sources"] == 0
    assert stats["titles_by_site"] == {"f2m": 1}
    store.close()


def test_stats_titles_without_source_and_multiple_sources(tmp_path):
    _settings, store = _store(tmp_path)
    shared = store.upsert_title({"type": "movie", "title_en": "Shared",
                                 "title_en_norm": "shared", "year": 2020})
    store.upsert_title({"type": "series", "title_en": "No Source",
                        "title_en_norm": "no source", "year": 2021})
    store.upsert_source("f2m", shared, "https://f2m.test/1/shared/")
    store.upsert_source("zard", shared, "https://zard.test/1/shared/")
    store.upsert_source("hexdl_doc", shared, "https://hexdl.test/shared/")
    stats = store.stats()
    assert stats["titles"] == 2 and stats["sources"] == 3
    assert stats["titles_with_source"] == 1
    assert stats["titles_without_source"] == 1
    assert stats["titles_shared"] == 1
    assert stats["titles_by_site"] == {"f2m": 1, "hexdl_doc": 1, "zard": 1}
    assert stats["titles_with_source"] + stats["titles_without_source"] == stats["titles"]
    store.close()


def test_duplicate_source_associations_are_counted_as_rows_not_titles(tmp_path):
    _settings, store = _store(tmp_path)
    tid = store.upsert_title({"type": "movie", "title_en": "Dup",
                              "title_en_norm": "dup", "year": 2022})
    store.upsert_source("f2m", tid, "https://f2m.test/1/dup/")
    store.upsert_source("f2m", tid, "https://f2m.test/2/dup-2/")
    # The same URL is still unique per site.
    store.upsert_source("f2m", tid, "https://f2m.test/1/dup/")
    stats = store.stats()
    assert stats["sources"] == 2
    assert stats["titles_by_site"] == {"f2m": 1}
    assert stats["titles_with_source"] == 1
    assert stats["titles_shared"] == 0
    assert _scalar(store, "SELECT COUNT(*) FROM sources WHERE site='f2m' AND title_id=?",
                   (tid,)) == 2
    store.close()


def test_multiple_versions_and_links_do_not_multiply_title_counts(tmp_path):
    _settings, store = _store(tmp_path)
    tid = store.upsert_title({"type": "series", "title_en": "Multi",
                              "title_en_norm": "multi", "year": 2023})
    sid = store.upsert_source("zard", tid, "https://zard.test/movie/multi/")
    v1 = store.upsert_version(tid, sid, "hardsub", "فصل ۱", 1, 2, "720")
    v2 = store.upsert_version(tid, sid, "dubbed_dual", "فصل ۱", 1, 2, "720")
    for index, vid in enumerate((v1, v2), start=1):
        for episode in (1, 2):
            store.upsert_link(tid, vid, quality=720,
                              url_raw=f"https://dl.test/{index}-e{episode}.mkv",
                              url_canonical=f"https://dl.test/{index}-e{episode}.mkv",
                              season=1, episode=episode, host="dl.test", ext="mkv",
                              filename_norm=f"multi {index} e{episode}")
    stats = store.stats()
    assert stats["titles"] == 1 and stats["sources"] == 1
    assert stats["versions"] == 2 and stats["links"] == 4
    assert stats["titles_shared"] == 0
    # Every stats number matches its direct SQL definition on the same snapshot.
    assert stats["titles"] == _scalar(store, "SELECT COUNT(*) FROM titles")
    assert stats["movies"] == _scalar(store, "SELECT COUNT(*) FROM titles WHERE type='movie'")
    assert stats["series"] == _scalar(store, "SELECT COUNT(*) FROM titles WHERE type='series'")
    assert stats["sources"] == _scalar(store, "SELECT COUNT(*) FROM sources")
    assert stats["links"] == _scalar(store, "SELECT COUNT(*) FROM links WHERE quality IN (480,720)")
    assert stats["versions"] == _scalar(store, "SELECT COUNT(*) FROM versions")
    # The catalog view used by the UI/database listing has one row per title.
    assert _scalar(store, "SELECT COUNT(*) FROM v_catalog") == stats["titles"]
    store.close()


def test_orphan_source_is_reported_and_excluded_from_distinct_title_counts(tmp_path):
    _settings, store = _store(tmp_path)
    tid = store.upsert_title({"type": "movie", "title_en": "Orphan",
                              "title_en_norm": "orphan", "year": 2020})
    store.upsert_source("zard", tid, "https://zard.test/movie/orphan/")
    store.conn.execute(
        "INSERT INTO sources(id, site, title_id, url) VALUES('s-orphan', 'zard', 'missing', "
        "'https://zard.test/movie/missing/')"
    )
    store.conn.commit()
    stats = store.stats()
    assert stats["orphan_sources"] == 1
    assert stats["sources"] == 2
    assert stats["titles_by_site"]["zard"] == 1
    assert stats["titles_with_source"] == 1
    store.close()
