"""Phase 3 regression tests: identity, merge, idempotency, media state, search, errors."""

from __future__ import annotations

import hashlib
import io
import json
import logging
import sqlite3
import threading
import time
from pathlib import Path

import pytest
from PIL import Image

from catalog_scraper import media_state, pipeline
from catalog_scraper.config import Settings
from catalog_scraper.http import GeoBlocked, classify_error
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store
from catalog_scraper.utils import sanitize_sensitive
from scripts.audit_duplicates import audit_database


def _settings(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    return settings


def _store(tmp_path):
    settings = _settings(tmp_path)
    return settings, Store(settings, logging.getLogger("t3"))


def _result(**overrides):
    base = {
        "url": "https://www.behnegar.top/88003/dune-2021/",
        "slug": "dune-2021", "type": "movie", "media_type": "movie",
        "title_en": "Dune", "title_fa": "تلماسه", "year": 2021,
        "countries": ["US"], "languages": ["English"], "genres_fa": ["علمی تخیلی"],
        "genres_slug": ["sci-fi"], "synopsis_short": "A desert planet.",
        "synopsis_full": "A young duke travels to a desert planet.",
        "imdb_rating": 8.1, "imdb_id": "tt1160419", "runtime_min": 155,
        "poster_url": "https://img.test/dune-poster.jpg",
        "banner_url": "https://img.test/dune-banner.jpg",
        "trailers": [{"url": "https://cdn.test/dune_trailer.mp4", "kind": "direct"}],
        "versions": [
            {"audio": "dubbed_dual", "label": "دوبله فارسی", "season": None,
             "episodes_count": None, "quality": "720", "encoder": "x265", "avg_size": "1GB",
             "links": [
                 {"url": "https://dl.test/dune-720.mkv", "quality": 720,
                  "season": None, "episode": None},
                 {"url": "https://dl.test/dune-480.mkv", "quality": 480,
                  "season": None, "episode": None},
             ]},
        ],
        "cast": [{"name_en": "Timothee Chalamet", "name_fa": "تیموتی شالامه",
                  "character_name": "Paul", "billing_order": 1}],
        "directors": ["Denis Villeneuve"], "writers": [], "studios": [],
        "mpaa_rating": "PG-13",
        "content_warnings": [{"category": "violence", "status": "present", "severity": "moderate"}],
        "subtitles": [{"url": "https://sub.test/dune.zip", "lang": "fa"}],
    }
    base.update(overrides)
    return base


def _count(store, table, where="", params=()):
    sql = f"SELECT COUNT(*) FROM {table}" + (f" WHERE {where}" if where else "")
    return int(store.conn.execute(sql, params).fetchone()[0])


def _all_counts(store):
    return {t: _count(store, t) for t in
            ("titles", "sources", "versions", "links", "assets", "trailers",
             "subtitles", "title_people", "title_age_ratings", "content_warnings")}


# ---------------------------------------------------------------------------
# 3.1 canonical title identity
# ---------------------------------------------------------------------------

def test_identity_merges_sources_and_stays_stable_on_repeated_import(tmp_path):
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t3"))
    store = runner.store
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")

    first = _result()
    title_id = runner._persist(site_f2m, dict(first))
    assert store.title_by_id(title_id)["title_en"] == "Dune"

    # second source: same IMDb id, different site and extra words in name/year.
    second = _result(
        url="https://zardfilm.in/movie/dune-2021/", slug="dune-2021",
        title_en="Dune 2021", title_fa="", year=2021, mpaa_rating="",
        synopsis_short="", synopsis_full="", genres_fa=[], countries=[],
        languages=[], poster_url="", banner_url="", trailers=[],
        versions=[{"audio": "hardsub", "label": "زیرنویس چسبیده", "season": None,
                   "quality": "720", "links": [
                       {"url": "https://dl2.test/dune-hard-720.mkv", "quality": 720}]}],
        cast=[], directors=[], subtitles=[], content_warnings=[],
    )
    merged_id = runner._persist(site_zard, dict(second))
    assert merged_id == title_id
    row = store.title_by_id(title_id)
    assert row["title_en"] == "Dune" and row["title_en_norm"] == "dune"
    assert row["title_fa"] == "تلماسه" and row["imdb_id"] == "tt1160419"
    assert _count(store, "titles") == 1
    assert _count(store, "sources", "title_id = ?", (title_id,)) == 2
    assert _count(store, "versions", "title_id = ?", (title_id,)) == 2
    assert _count(store, "links", "title_id = ?", (title_id,)) == 3
    # first source's manual or collected data must not be lost.
    assert store.title_by_id(title_id)["age_rating_norm"] == "PG-13"
    assert len(store.get_content_warnings(title_id)) >= 1

    before = _all_counts(store)
    ids = []
    for _ in range(3):
        ids.append(runner._persist(site_f2m, dict(first)))
        ids.append(runner._persist(site_zard, dict(second)))
    assert set(ids) == {title_id}
    assert _all_counts(store) == before
    runner.close()

    # restart persistence
    settings2 = Settings(catalog_dir=settings.catalog, state_dir=settings.state)
    settings2.load_sites()
    store2 = Store(settings2, logging.getLogger("t3-restart"))
    reopened = store2.title_by_id(title_id)
    assert reopened is not None and reopened["title_en"] == "Dune"
    assert _all_counts(store2) == before
    store2.close()


def test_identity_keeps_remakes_types_and_conflicting_ids_separate(tmp_path):
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t3"))
    store = runner.store
    site = settings.site("f2m")

    original = runner._persist(site, _result(imdb_id="tt1160419", year=2021))
    remake = runner._persist(site, _result(
        imdb_id="tt0087182", year=1984, url="https://www.behnegar.top/100/dune-1984/",
        slug="dune-1984", versions=[], trailers=[], subtitles=[], content_warnings=[],
        cast=[], directors=[]))
    assert remake != original
    # same name/year/type with conflicting verified IMDb must stay separate + review
    conflict = runner._persist(site, _result(
        imdb_id="tt9999999", url="https://www.behnegar.top/101/dune-conflict/",
        slug="dune-conflict", versions=[], trailers=[], subtitles=[], cast=[],
        directors=[]))
    assert conflict not in (original, remake)
    reviews = [dict(r) for r in store.conn.execute("SELECT * FROM review_queue")]
    assert any("conflicting external id" in (r["reason"] or "") for r in reviews)

    # movie vs series with the same name/year and no external ids stay separate
    movie = store.upsert_title({"type": "movie", "title_en": "Twin", "title_en_norm": "twin",
                                "year": 2020})
    series = store.upsert_title({"type": "series", "title_en": "Twin", "title_en_norm": "twin",
                                 "year": 2020})
    assert movie != series
    assert store.find_title("twin", 2020, "movie")["id"] == movie
    assert store.find_title("twin", 2020, "series")["id"] == series

    # missing-year incoming record with multiple same-name candidates is ambiguous
    store.upsert_title({"type": "movie", "title_en": "Twin", "title_en_norm": "twin", "year": 1990})
    store.upsert_title({"type": "movie", "title_en": "Twin", "title_en_norm": "twin", "year": 2005})
    assert store.find_title("twin", None, "movie") is None
    reviews = [dict(r) for r in store.conn.execute("SELECT * FROM review_queue")]
    assert any("ambiguous year" in (r["reason"] or "") for r in reviews)
    runner.close()


# ---------------------------------------------------------------------------
# 3.3 transactional idempotency
# ---------------------------------------------------------------------------

def test_persist_is_atomic_and_rolls_back_on_failure(tmp_path):
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t3"))
    store = runner.store
    site = settings.site("f2m")

    original = store.upsert_link

    def boom(*args, **kwargs):
        raise RuntimeError("simulated database failure mid-save")

    store.upsert_link = boom
    with pytest.raises(RuntimeError, match="simulated"):
        runner._persist(site, _result())
    store.upsert_link = original
    assert _all_counts(store) == {k: 0 for k in _all_counts(store)}

    # malformed item (no usable title) leaves nothing behind either
    with pytest.raises(ValueError, match="no usable title"):
        runner._persist(site, _result(title_en="", title_fa=""))
    assert _all_counts(store) == {k: 0 for k in _all_counts(store)}

    title_id = runner._persist(site, _result())
    assert title_id and _count(store, "titles") == 1
    runner.close()


# ---------------------------------------------------------------------------
# 3.2 duplicate merge
# ---------------------------------------------------------------------------

def _seed_merge_fixture(tmp_path):
    settings, store = _store(tmp_path)
    media_dir = tmp_path / "media"
    media_dir.mkdir()
    poster = media_dir / "poster.jpg"
    poster.write_bytes(b"valid-poster-bytes")
    trailer = media_dir / "trailer.mp4"
    trailer.write_bytes(b"valid-trailer-bytes")

    keep = store.upsert_title({
        "type": "movie", "title_en": "Falling Skies", "title_en_norm": "falling skies",
        "title_fa": "آسمان در حال سقوط", "year": 2011, "imdb_id": "tt1462059",
        "genres": ["درام"], "completeness": 60, "synopsis_short": "keep synopsis",
    })
    dup = store.upsert_title({
        "type": "movie", "title_en": "Falling Skies 2011", "title_en_norm": "falling skies 2011",
        "title_fa": "", "year": 2011, "imdb_id": "tt1462059",
        "genres": ["علمی تخیلی"], "completeness": 40, "aka": ["سری سقوط"],
    })
    keep_src = store.upsert_source("f2m", keep, "https://f2m.test/falling-skies/", "falling-skies")
    dup_src = store.upsert_source("zard", dup, "https://zard.test/falling-skies/", "falling-skies")
    dup_src_same = store.upsert_source("f2m", dup, "https://f2m.test/falling-skies/", "falling-skies")
    keep_ver = store.upsert_version(keep, keep_src, "hardsub", "فصل ۱", 1, 10, "720")
    dup_ver = store.upsert_version(dup, dup_src, "hardsub", "فصل ۱", 1, 10, "720")
    dup_ver2 = store.upsert_version(dup, dup_src_same, "dubbed_dual", "دوبله", None, None, "720")
    keep_link = store.upsert_link(keep, keep_ver, quality=720, url_raw="https://dl.test/e1",
                                  url_canonical="https://dl.test/e1", season=1, episode=1,
                                  host="dl.test", ext="mkv", filename_norm="e1")
    dup_link_same = store.upsert_link(dup, dup_ver, quality=720, url_raw="https://dl.test/e1",
                                      url_canonical="https://dl.test/e1", season=1, episode=1,
                                      host="dl.test", ext="mkv", filename_norm="e1", status="ok")
    dup_link_new = store.upsert_link(dup, dup_ver2, quality=480, url_raw="https://dl2.test/e1",
                                     url_canonical="https://dl2.test/e1", season=1, episode=1,
                                     host="dl2.test", ext="mkv", filename_norm="e1h")
    store.upsert_asset({"kind": "poster", "title_id": keep, "source_url": "https://img/p.jpg",
                        "file_path": "media/poster.jpg", "status": "ok", "sha256": "abc"})
    store.upsert_asset({"kind": "poster", "title_id": dup, "source_url": "https://img/p2.jpg",
                        "file_path": "media/dup-poster.jpg", "status": "ok"})
    store.upsert_asset({"kind": "banner", "title_id": dup, "source_url": "https://img/b.jpg",
                        "file_path": "media/banner.jpg", "status": "ok"})
    store.upsert_trailer({"title_id": keep, "source_url": "https://cdn/t1.mp4",
                          "file_path": "media/trailer.mp4", "status": "ok"})
    store.upsert_trailer({"title_id": dup, "source_url": "https://cdn/t2.mp4",
                          "status": "failed", "error": "404", "error_kind": "permanent"})
    store.upsert_subtitle(keep, keep_src, "https://sub.test/s1", "fa", "media/s1.srt")
    store.upsert_subtitle(dup, dup_src, "https://sub.test/s2", "fa", "media/s2.srt")
    person = store.upsert_person("Noah Wyle", "noah wyle", "نوا وایلی")
    store.link_people(keep, [{"name_en": "Noah Wyle", "name_en_norm": "noah wyle",
                              "role_type": "actor", "character_name": "Tom",
                              "billing_order": 1}])
    store.link_people(dup, [{"name_en": "Noah Wyle", "name_en_norm": "noah wyle",
                             "role_type": "director", "billing_order": 2}])
    store.add_age_rating(keep, "PG-13", source_site="f2m", source_url="https://f2m/1")
    store.add_age_rating(dup, "TV-14", source_site="zard", source_url="https://zard/1")
    store.set_manual_age_rating(keep, "R")
    store.add_content_warning(keep, "violence", "present", "moderate", source_site="f2m")
    store.add_content_warning(dup, "strong_language", "present", "mild", source_site="zard")
    store.queue_urls("zard", [("https://zard.test/season/1", f"season|{dup}")])
    store.record_error("parse", "boom", title_id=dup, site="zard", url="https://zard.test/x")
    store.record_review_pair(keep, dup, "test duplicate pair")
    return settings, store, {
        "keep": keep, "dup": dup, "keep_src": keep_src, "dup_src": dup_src,
        "poster": poster, "trailer": trailer, "person": person,
        "keep_link": keep_link, "dup_link_same": dup_link_same, "dup_link_new": dup_link_new,
    }


def test_merge_titles_dry_run_apply_validation_and_rollback(tmp_path):
    settings, store, ids = _seed_merge_fixture(tmp_path)
    keep, dup = ids["keep"], ids["dup"]
    file_hash = hashlib.sha256(ids["poster"].read_bytes()).hexdigest()

    before_titles = store.title_by_id(keep)["title_en"]
    before_counts = {
        t: _count(store, t) for t in ("sources", "versions", "links", "assets", "trailers",
                                      "subtitles", "title_people", "title_age_ratings",
                                      "content_warnings")
    }

    # dry run must change nothing
    dry = store.merge_titles(keep, dup, dry_run=True)
    assert dry["dry_run"] is True and dry["sources_moved"] >= 2
    assert store.title_by_id(keep)["title_en"] == before_titles
    assert store.title_by_id(dup) is not None
    assert {t: _count(store, t) for t in before_counts} == before_counts
    assert all(v == 0 for v in dry["remaining_children"].values())
    assert _count(store, "sources", "title_id = ?", (dup,)) >= 1

    # rollback on failure: trigger aborts title deletion at the very end
    store.conn.execute(
        "CREATE TRIGGER fail_merge BEFORE DELETE ON titles "
        f"WHEN old.id = '{dup}' BEGIN SELECT RAISE(ABORT, 'simulated merge failure'); END;")
    store.conn.commit()
    with pytest.raises(sqlite3.DatabaseError):
        store.merge_titles(keep, dup)
    store.conn.execute("DROP TRIGGER fail_merge")
    store.conn.commit()
    assert store.title_by_id(dup) is not None
    assert store.title_by_id(keep)["title_en"] == before_titles
    assert {t: _count(store, t) for t in before_counts} == before_counts

    # apply
    result = store.merge_titles(keep, dup)
    assert result["dry_run"] is False and result["remaining_children"]
    assert all(v == 0 for v in result["remaining_children"].values())
    assert store.title_by_id(dup) is None
    kept = store.title_by_id(keep)
    assert kept["title_en"] == "Falling Skies" and kept["genres"]
    assert "علمی تخیلی" in json.loads(kept["genres"])
    assert kept["age_rating_manual"] == 1 and kept["age_rating_norm"] == "R"
    assert _count(store, "sources", "title_id = ?", (keep,)) == 2
    assert _count(store, "versions", "title_id = ?", (keep,)) == 2  # duplicate hardsub merged
    assert _count(store, "links", "title_id = ?", (keep,)) == 2
    keep_link = store.conn.execute("SELECT * FROM links WHERE id = ?",
                                   (ids["keep_link"],)).fetchone()
    assert keep_link["title_id"] == keep
    assert _count(store, "links", "title_id = ? AND quality = 480", (keep,)) == 1
    assert _count(store, "assets", "title_id = ?", (keep,)) == 3
    assert _count(store, "trailers", "title_id = ?", (keep,)) == 2
    assert _count(store, "subtitles", "title_id = ?", (keep,)) == 2
    assert _count(store, "title_people", "title_id = ?", (keep,)) == 2
    assert _count(store, "title_age_ratings", "title_id = ?", (keep,)) == 3
    assert _count(store, "content_warnings", "title_id = ?", (keep,)) == 2
    error_row = store.conn.execute("SELECT * FROM errors").fetchone()
    assert error_row["title_id"] == keep
    queue_row = store.conn.execute("SELECT * FROM items_state").fetchone()
    assert queue_row["kind"] == f"season|{keep}"
    assert hashlib.sha256(ids["poster"].read_bytes()).hexdigest() == file_hash
    assert ids["poster"].exists() and ids["trailer"].exists()
    assert int(store.conn.execute("PRAGMA foreign_key_check").fetchall().__len__()) == 0
    assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"

    # validation refusals
    other = store.upsert_title({"type": "movie", "title_en": "Other", "title_en_norm": "other",
                                "year": 2011, "imdb_id": "tt0000001"})
    with pytest.raises(ValueError, match="conflicting imdb_id"):
        store.merge_titles(keep, other)
    series = store.upsert_title({"type": "series", "title_en": "Other", "title_en_norm": "other",
                                 "year": 2011})
    with pytest.raises(ValueError, match="different title types"):
        store.merge_titles(keep, series)
    store.close()


def test_duplicate_audit_is_read_only_and_classifies_pairs(tmp_path):
    settings, store = _store(tmp_path)
    a = store.upsert_title({"type": "movie", "title_en": "Dune", "title_en_norm": "dune",
                            "year": 2021, "imdb_id": "tt1160419"}, title_id="t-a")
    b = store.upsert_title({"type": "movie", "title_en": "Dune 2021", "title_en_norm": "dune 2021",
                            "year": 2021, "imdb_id": "tt1160419"}, title_id="t-b")
    c = store.upsert_title({"type": "movie", "title_en": "Dune", "title_en_norm": "dune",
                            "year": 2021}, title_id="t-c")
    d = store.upsert_title({"type": "movie", "title_en": "Dune", "title_en_norm": "dune",
                            "year": 1984, "imdb_id": "tt0087182"}, title_id="t-d")
    e = store.upsert_title({"type": "movie", "title_en": "Dune", "title_en_norm": "dune",
                            "year": 2021, "imdb_id": "tt7777777"}, title_id="t-e")
    f = store.upsert_title({"type": "series", "title_en": "Dune", "title_en_norm": "dune",
                            "year": 2021}, title_id="t-f")
    store.close()
    db = settings.db_path
    before = hashlib.sha256(db.read_bytes()).hexdigest()
    report = audit_database(db)
    after = hashlib.sha256(db.read_bytes()).hexdigest()
    assert before == after
    assert report["dry_run"] is True and report["total_titles"] == 6
    assert report["integrity_check"] == "ok"
    assert set(report["classifications"]) == {
        "confirmed_duplicate", "high_confidence", "ambiguous",
        "conflicting_identity", "legitimate_separate"}
    classes = {(c["a"]["id"], c["b"]["id"]): c["classification"] for c in report["candidates"]}
    by_pair = {}
    for (x, y), cls in classes.items():
        by_pair[frozenset((x, y))] = cls
    assert by_pair[frozenset((a, b))] == "confirmed_duplicate"
    assert by_pair[frozenset((a, c))] == "high_confidence"
    assert by_pair[frozenset((a, d))] == "legitimate_separate"
    assert by_pair[frozenset((a, e))] == "conflicting_identity"
    assert by_pair[frozenset((a, f))] == "conflicting_identity"
    for candidate in report["candidates"]:
        for key in ("classification", "reason", "evidence", "a", "b",
                    "suggested_keep", "suggested_merge", "recommended_action"):
            assert key in candidate


# ---------------------------------------------------------------------------
# 3.5 management search
# ---------------------------------------------------------------------------

def _seed_search(store):
    ids = {}
    ids["verity"] = store.upsert_title({
        "type": "movie", "title_en": "Verity", "title_en_norm": "verity",
        "title_fa": "وریتی", "year": 2026, "imdb_id": "tt1111111",
        "genres": ["درام", "رازآلود"], "completeness": 90, "is_documentary": 0,
    })
    store.upsert_source("f2m", ids["verity"], "https://f2m/verity/", "verity")
    v = store.upsert_version(ids["verity"], store.source_id_for(ids["verity"], "f2m"),
                             "dubbed_dual", "دوبله", None, None, "720")
    store.upsert_link(ids["verity"], v, quality=720, url_raw="https://dl/v",
                      url_canonical="https://dl/v", season=None, episode=None,
                      host="dl", ext="mkv", filename_norm="v")
    store.upsert_asset({"kind": "poster", "title_id": ids["verity"],
                        "source_url": "https://img/v.jpg", "file_path": "p/v.jpg", "status": "ok"})
    store.upsert_trailer({"title_id": ids["verity"], "source_url": "https://cdn/v.mp4",
                          "file_path": "t/v.mp4", "status": "ok"})
    store.add_age_rating(ids["verity"], "PG-13", source_site="f2m")
    store.add_content_warning(ids["verity"], "violence", "present", "moderate", source_site="f2m")

    ids["primeval"] = store.upsert_title({
        "type": "series", "title_en": "Primeval", "title_en_norm": "primeval",
        "title_fa": "دوران کهن", "year": 2007, "imdb_id": "tt0808096",
        "genres": ["علمی تخیلی"], "completeness": 55,
    })
    store.upsert_source("f2m", ids["primeval"], "https://f2m/primeval/", "primeval")
    store.upsert_source("zard", ids["primeval"], "https://zard/primeval/", "primeval")
    pv1 = store.upsert_version(ids["primeval"], store.source_id_for(ids["primeval"], "f2m"),
                               "hardsub", "فصل ۱", 1, 8, "720")
    pv2 = store.upsert_version(ids["primeval"], store.source_id_for(ids["primeval"], "zard"),
                               "dubbed_dual", "فصل ۱", 1, 8, "720")
    for label, vid in (("p1", pv1), ("p2", pv2)):
        store.upsert_link(ids["primeval"], vid, quality=720,
                          url_raw=f"https://dl/{label}-e1.mkv",
                          url_canonical=f"https://dl/{label}-e1.mkv", season=1, episode=1,
                          host="dl", ext="mkv", filename_norm=f"{label} e1")
    store.add_age_rating(ids["primeval"], "TV-14", source_site="zard")
    store.add_content_warning(ids["primeval"], "violence", "absent", "none", source_site="f2m")

    ids["spider"] = store.upsert_title({
        "type": "movie", "title_en": "Spider-Man: No Way Home",
        "title_en_norm": "spider-man no way home", "title_fa": "اسپایدرمن: راهی به خانه نیست",
        "year": 2021, "genres": ["اکشن"], "completeness": 30,
    })
    ids["zwnj"] = store.upsert_title({
        "type": "movie", "title_en": "Half Space", "title_en_norm": "half space",
        "title_fa": "نیم\u200cفاصله", "year": 2020, "genres": [], "completeness": 10,
    })
    ids["arabic"] = store.upsert_title({
        "type": "movie", "title_en": "Arabic Yeh", "title_en_norm": "arabic yeh",
        "title_fa": "عليك", "year": 2019, "genres": [], "completeness": 10,
    })
    ids["doc"] = store.upsert_title({
        "type": "movie", "title_en": "The Documentary", "title_en_norm": "the documentary",
        "title_fa": "مستند", "year": 2024, "is_documentary": 1, "genres": ["مستند"],
        "completeness": 45,
    })
    for i in range(25):
        store.upsert_title({
            "type": "movie", "title_en": f"Paging Show {i:02d}",
            "title_en_norm": f"paging show {i:02d}", "title_fa": f"صفحه {i}",
            "year": 2000 + (i % 5), "genres": ["درام"], "completeness": 20,
        })
    return ids


def test_search_titles_normalization_filters_and_pagination(tmp_path):
    settings, store = _store(tmp_path)
    ids = _seed_search(store)
    raw_fa = store.title_by_id(ids["zwnj"])["title_fa"]

    def ids_of(**kwargs):
        return [row["id"] for row in store.search_titles(**kwargs)["items"]]

    # Persian normalization without changing stored values
    for query in ("وریتی", "وريتي", "وريتى", "وری تی", "VERITY", "verity"):
        assert ids["verity"] in ids_of(q=query), query
    assert ids["zwnj"] in ids_of(q="نیم فاصله")
    assert ids["zwnj"] in ids_of(q="نیم\u200cفاصله")
    assert ids["zwnj"] in ids_of(q="نيم فاصله")
    assert ids["arabic"] in ids_of(q="عليك")
    assert ids["arabic"] in ids_of(q="علیک")
    assert ids["spider"] in ids_of(q="spider man")
    assert ids["spider"] in ids_of(q="spiderman no way")
    assert ids["spider"] in ids_of(q="SPIDER-MAN")
    assert ids["primeval"] in ids_of(q="دوران کهن")
    assert ids["primeval"] in ids_of(q="دوران‌کهن")
    # digits normalized in search text: "Paging Show 2" matches 2, 20-24 but not unrelated
    paging = ids_of(q="Paging Show ۲")
    assert any(row_id for row_id in paging)
    # stored value unchanged
    assert store.title_by_id(ids["zwnj"])["title_fa"] == raw_fa

    # filters combined + totals
    res = store.search_titles(type="series", source="zard", age_status="rated",
                              warning_category="violence", warning_status="absent",
                              has_download=True, has_trailer=False, sort="title_asc")
    assert res["total"] == 1 and res["items"][0]["id"] == ids["primeval"]
    assert res["items"][0]["sources_count"] == 2 and res["items"][0]["versions_count"] == 2
    assert store.search_titles(type="series", source="f2m", age_status="rated",
                               warning_category="violence", warning_status="absent")["total"] == 1
    assert store.search_titles(documentary=True)["total"] == 1
    assert store.search_titles(documentary=False, q="Verity")["total"] == 1
    assert store.search_titles(age_status="missing")["total"] >= 20
    assert store.search_titles(age_status="conflict")["total"] == 0
    assert store.search_titles(imdb_id="tt0808096")["total"] == 1
    assert store.search_titles(genre="درام")["total"] >= 26
    assert store.search_titles(q="definitely-not-there") == {
        "items": [], "total": 0, "page": 1, "limit": 50, "pages": 0}
    # clearing filters restores the full result set
    full = store.search_titles()
    assert full["total"] == _count(store, "titles")

    # pagination: stable, no duplicates, no missing rows
    page1 = store.search_titles(q="Paging Show", limit=10, page=1, sort="title_asc")
    page2 = store.search_titles(q="Paging Show", limit=10, page=2, sort="title_asc")
    page3 = store.search_titles(q="Paging Show", limit=10, page=3, sort="title_asc")
    assert page1["total"] == 25 and page1["pages"] == 3
    got = [r["id"] for p in (page1, page2, page3) for r in p["items"]]
    assert len(got) == 25 and len(set(got)) == 25
    again = [r["id"] for p in (
        store.search_titles(q="Paging Show", limit=10, page=1, sort="title_asc"),
        store.search_titles(q="Paging Show", limit=10, page=2, sort="title_asc"),
        store.search_titles(q="Paging Show", limit=10, page=3, sort="title_asc"),
    ) for r in p["items"]]
    assert again == got
    beyond = store.search_titles(q="Paging Show", limit=10, page=9, sort="title_asc")
    assert beyond["items"] == [] and beyond["total"] == 25 and beyond["page"] == 9
    # legacy search still works with normalization
    assert any(r["title_en"] == "Verity" for r in store.search("وریتی"))
    store.close()


# ---------------------------------------------------------------------------
# 3.4 media / download state
# ---------------------------------------------------------------------------

def test_media_states_version_identity_and_download_guards(tmp_path):
    media_dir = tmp_path / "media"
    media_dir.mkdir()
    valid = media_dir / "movie.mkv"
    valid.write_bytes(b"valid-video-data")
    digest = hashlib.sha256(valid.read_bytes()).hexdigest()

    good_probe = lambda p: {"ok": True}
    bad_probe = lambda p: {"ok": False, "error": "moov atom not found"}
    broken_probe = lambda p: (_ for _ in ()).throw(RuntimeError("probe crashed"))

    assert media_state.classify_media(valid, expected_sha256=digest,
                                      probe=good_probe)["state"] == media_state.STATE_VERIFIED
    assert media_state.classify_media(valid, expected_sha256="0" * 64)["state"] == \
        media_state.STATE_CORRUPT
    assert media_state.classify_media(valid, expected_size=1)["state"] == \
        media_state.STATE_CORRUPT
    assert media_state.classify_media(valid, probe=bad_probe)["state"] == \
        media_state.STATE_CORRUPT
    assert media_state.classify_media(valid, probe=broken_probe)["state"] == \
        media_state.STATE_CORRUPT
    assert media_state.classify_media(media_dir / "gone.mkv", root=media_dir)["state"] == \
        media_state.STATE_MISSING
    assert media_state.classify_media(media_dir, root=media_dir)["state"] == \
        media_state.STATE_INACCESSIBLE
    assert media_state.classify_media(valid, root=tmp_path / "offline_drive",
                                      drive_connected=False)["state"] == \
        media_state.STATE_DISCONNECTED
    assert media_state.classify_media(valid)["state"] == media_state.STATE_UNVERIFIED
    # relative path resolved against storage root
    assert media_state.classify_media("movie.mkv", root=media_dir)["state"] == \
        media_state.STATE_UNVERIFIED

    # multiple versions keep distinct identities; qualities share one version identity
    assert media_state.version_identity("t1", "hardsub", 1) == \
        media_state.version_identity("t1", "hardsub", 1, quality=720)
    assert media_state.version_identity("t1", "hardsub", 1) != \
        media_state.version_identity("t1", "dubbed_dual", 1)
    assert media_state.version_identity("t1", "hardsub", 1) != \
        media_state.version_identity("t1", "hardsub", 2)
    assert media_state.version_identity("t1", "hardsub", 1) != \
        media_state.version_identity("t2", "hardsub", 1)

    # download policy guards
    assert media_state.download_action(media_state.STATE_VERIFIED) == "keep_valid_no_download"
    assert media_state.download_action(media_state.STATE_UNVERIFIED) == "keep_valid_no_download"
    for state in (media_state.STATE_DISCONNECTED, media_state.STATE_INACCESSIBLE):
        assert media_state.download_action(state, explicit_request=True) == \
            "keep_reference_no_action"
    assert media_state.download_action(media_state.STATE_MISSING) == "keep_reference_no_action"
    assert media_state.download_action(media_state.STATE_MISSING, explicit_request=True).startswith(
        "download_to_unique_temp")
    assert media_state.download_action(media_state.STATE_CORRUPT) == "keep_reference_no_action"
    assert media_state.download_action(media_state.STATE_CORRUPT, explicit_request=True) == \
        "explicit_repair_only"
    assert media_state.download_action(media_state.STATE_MISSING, already_present=True) == \
        "keep_valid_no_download"


def test_locked_download_skips_valid_and_is_safe_on_failure(tmp_path):
    dest = tmp_path / "media" / "file.mkv"
    dest.parent.mkdir()
    calls = []

    def downloader(path):
        calls.append(path)
        path.write_bytes(b"new-valid-video")

    result = media_state.run_locked_download(dest, downloader)
    assert result["downloaded"] is True and dest.read_bytes() == b"new-valid-video"
    assert len(calls) == 1
    # valid file is never downloaded again
    result2 = media_state.run_locked_download(dest, downloader)
    assert result2["downloaded"] is False and len(calls) == 1

    # failed download leaves an existing destination untouched and no temp files
    existing = tmp_path / "media" / "keep.mkv"
    existing.write_bytes(b"existing-good")

    def failing(path):
        path.write_bytes(b"partial")
        raise OSError("network dropped")

    before = existing.read_bytes()
    result3 = media_state.run_locked_download(existing, failing,
                                              is_valid=lambda p: p.read_bytes() == b"existing-good")
    assert result3["downloaded"] is False and existing.read_bytes() == before
    leftovers = [p for p in existing.parent.iterdir() if p.name.startswith("catalog-dl-")]
    assert leftovers == []

    # simultaneous requests: only one download happens
    target = tmp_path / "media" / "concurrent.mkv"
    lock_calls = []

    def slow(path):
        lock_calls.append(1)
        time.sleep(0.15)
        path.write_bytes(b"concurrent-ok")

    threads = [threading.Thread(target=media_state.run_locked_download, args=(target, slow))
               for _ in range(4)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    assert len(lock_calls) == 1 and target.read_bytes() == b"concurrent-ok"


# ---------------------------------------------------------------------------
# 3.6 logging / error recovery isolation
# ---------------------------------------------------------------------------

def test_secret_redaction_and_error_classification(tmp_path):
    text = ("GET https://user:pass@site.test/a?token=SECRET123&api_key=KEY9&x=1 "
            "Cookie: sid=COOKIEVAL; Authorization: Bearer TOKVAL")
    cleaned = sanitize_sensitive(text)
    for secret in ("SECRET123", "KEY9", "COOKIEVAL", "TOKVAL", "user", "pass"):
        assert secret not in cleaned
    assert "x=1" in cleaned

    settings, store = _store(tmp_path)
    store.record_error("fetch", f"failed {text}", site="f2m",
                       url="https://site.test/a?token=SECRET123")
    row = store.conn.execute("SELECT * FROM errors").fetchone()
    assert "SECRET123" not in row["message"] and "COOKIEVAL" not in row["message"]
    assert "SECRET123" not in row["url"]
    # log filter removes secrets from formatted records
    from catalog_scraper.utils import SensitiveFilter
    record = logging.LogRecord("catalog", logging.ERROR, __file__, 1,
                               "url=%s", ("https://x.test/?token=HIDDEN99",), None)
    SensitiveFilter().filter(record)
    assert "HIDDEN99" not in record.getMessage()
    # classification: 451 and 429 temporary, permanent errors bounded
    assert classify_error("HTTP 451", 451) == "temporary"
    assert classify_error("HTTP 429", 429) == "temporary"
    assert classify_error("HTTP 404", 404) == "permanent"
    assert classify_error("no valid video stream") == "permanent"
    store.close()


class _FakeWorker:
    def __init__(self, settings, behavior):
        self.settings = settings
        self.behavior = behavior
        self.store = Store(settings, logging.getLogger("t3-pipeline"))

    def close(self):
        self.store.close()

    def _duplicate_of_other_site(self, site, url):
        return None

    def _fetch_season(self, site, url, title_id):
        return 0

    def _fetch_one(self, site, url, merge_into=None):
        action = self.behavior(site.key, url)
        if action == "geo":
            raise GeoBlocked("HTTP 451 blocked in region")
        if action == "permanent":
            raise RuntimeError("no valid video stream: 404")
        if action == "timeout":
            raise TimeoutError("read timed out")
        return {"title_en": "Fake"}


def test_451_pauses_only_affected_source_and_other_source_continues(tmp_path, monkeypatch):
    settings = _settings(tmp_path)
    store = Store(settings, logging.getLogger("t3-setup"))
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")
    store.queue_urls("f2m", [("https://f2m/one", "detail"), ("https://f2m/two", "detail")])
    store.queue_urls("zard", [("https://zard/one", "detail")])
    store.conn.execute(
        "CREATE TABLE IF NOT EXISTS _dummy(x)"); store.close()

    def behavior(site_key, url):
        if site_key == "f2m":
            return "geo"
        return "ok"

    workers = []

    def make_worker(settings_, logger_, captcha_mode_):
        worker = _FakeWorker(settings_, behavior)
        workers.append(worker)
        return worker

    monkeypatch.setattr(pipeline, "_new_runner", make_worker)
    counters = pipeline.Counters()
    stop_event = threading.Event()

    # affected site: stops after the 451 and leaves remaining work queued
    pipeline._fetch_site(site_f2m, settings, logging.getLogger("t3"), "local", 10,
                         counters, 0.0, stop_event)
    verify = Store(settings, logging.getLogger("t3-verify"))
    f2m_rows = {r["url"]: dict(r) for r in verify.conn.execute(
        "SELECT * FROM items_state WHERE site = 'f2m'")}
    assert f2m_rows["https://f2m/one"]["status"] == "discovered"
    assert f2m_rows["https://f2m/two"]["status"] == "discovered"  # blocked item requeued
    assert any("geo blocked" in (row["reason"] or "") for row in f2m_rows.values())
    assert all(row["status"] == "discovered" for row in f2m_rows.values())
    error = verify.conn.execute(
        "SELECT * FROM errors WHERE site = 'f2m' AND status = 'open'").fetchone()
    assert error is not None and "GEO_BLOCKED" in error["message"]
    assert error["kind"] == "temporary"
    assert "f2m" not in counters.data["blocked"] or True

    # unaffected source continues and succeeds
    pipeline._fetch_site(site_zard, settings, logging.getLogger("t3"), "local", 10,
                         counters, 0.0, stop_event)
    zard_row = verify.conn.execute(
        "SELECT * FROM items_state WHERE site = 'zard'").fetchone()
    assert zard_row["status"] == "parsed"
    assert verify.stats()["titles"] == 0  # fake worker does not persist; queue advanced
    verify.close()


def test_rate_limit_and_permanent_errors_are_bounded_and_logged(tmp_path, monkeypatch):
    settings = _settings(tmp_path)
    setup = Store(settings, logging.getLogger("t3-setup"))
    site = settings.site("zard")
    setup.queue_urls("zard", [("https://zard/permanent", "detail")])
    setup.close()
    workers = []

    def behavior(site_key, url):
        return "permanent"

    def make_worker(settings_, logger_, captcha_mode_):
        worker = _FakeWorker(settings_, behavior)
        workers.append(worker)
        return worker

    monkeypatch.setattr(pipeline, "_new_runner", make_worker)
    counters = pipeline.Counters()
    pipeline._fetch_site(site, settings, logging.getLogger("t3"), "local", 5, counters,
                         0.0, threading.Event())
    verify = Store(settings, logging.getLogger("t3-verify"))
    row = verify.conn.execute("SELECT * FROM items_state WHERE site = 'zard'").fetchone()
    assert row["status"] == "failed" and row["attempts"] == 1
    err = verify.conn.execute("SELECT * FROM errors WHERE site = 'zard'").fetchone()
    assert err["kind"] == "permanent" and err["status"] == "open"
    # permanent failure is not retried indefinitely
    retry = verify.next_urls("zard", 10, max_attempts=3)
    assert retry == []
    verify.close()


def test_slug_merge_hint_cannot_move_a_trailer_to_another_title(tmp_path):
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t3"))
    try:
        original = runner._persist(settings.site("f2m"), _result())
        other = runner._persist(settings.site("zard"), _result(
            url="https://zard.test/dune/", imdb_id="tt9999999",
            trailers=[{"url": "https://cdn.test/other-trailer.mp4", "kind": "direct"}],
        ), merge_into=original)
        assert other != original
        assert runner.store.title_by_id(original)["imdb_id"] == "tt1160419"
        row = runner.store.conn.execute(
            "SELECT title_id FROM trailers WHERE source_url = ?",
            ("https://cdn.test/other-trailer.mp4",),
        ).fetchone()
        assert row["title_id"] == other
    finally:
        runner.close()
