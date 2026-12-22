"""Phase 3 extended tests: audit evidence, availability, logging, search, sync."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import logging
import sys
from pathlib import Path

import pytest
from PIL import Image

from catalog_scraper import media, media_state
from catalog_scraper.config import Settings
from catalog_scraper.http import HttpError
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store
from catalog_scraper.utils import log_operation
from scripts.audit_duplicates import audit_database


def _settings(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    return settings


def _store(tmp_path):
    settings = _settings(tmp_path)
    return settings, Store(settings, logging.getLogger("t3-ext"))


def _count(store, table, where="", params=()):
    sql = f"SELECT COUNT(*) FROM {table}" + (f" WHERE {where}" if where else "")
    return int(store.conn.execute(sql, params).fetchone()[0])


def _png():
    buf = io.BytesIO()
    Image.new("RGB", (80, 120), (40, 110, 160)).save(buf, "PNG")
    return buf.getvalue()


# ---------------------------------------------------------------------------
# Duplicate audit evidence and classification
# ---------------------------------------------------------------------------

def test_duplicate_audit_reports_evidence_sources_local_refs_and_year_conflict(tmp_path):
    settings, store = _store(tmp_path)
    base = {
        "type": "movie", "title_en": "Dune", "title_en_norm": "dune", "year": 2021,
        "imdb_id": "tt1160419", "title_fa": "تلماسه",
    }
    a = store.upsert_title(copy.deepcopy(base), title_id="t-a")
    b = store.upsert_title({**base, "title_en": "Dune 2021",
                            "title_en_norm": "dune 2021"}, title_id="t-b")
    g = store.upsert_title({**base, "year": 1984}, title_id="t-g")
    store.upsert_source("f2m", a, "https://f2m.test/dune", "dune")
    store.upsert_source("zard", a, "https://zard.test/dune", "dune")
    store.upsert_source("f2m", b, "https://f2m.test/dune-dup", "dune-dup")
    va = store.upsert_version(a, store.source_id_for(a, "f2m"), "dubbed_dual", "دوبله",
                              None, None, "720")
    store.upsert_link(a, va, quality=720, url_raw="https://dl.test/dune-720.mkv",
                      url_canonical="https://dl.test/dune-720.mkv", season=None, episode=None,
                      host="dl.test", ext="mkv", filename_norm="dune 720")
    store.upsert_asset({"kind": "poster", "title_id": a, "source_url": "https://img/p.jpg",
                        "file_path": "media/posters/a.webp", "status": "ok"})
    store.upsert_trailer({"title_id": a, "source_url": "https://cdn/trailer.mp4",
                          "file_path": "media/trailers/a.mp4", "status": "ok"})
    store.upsert_subtitle(a, store.source_id_for(a, "f2m"), "https://sub.test/a.srt",
                          "fa", "media/subs/a.srt")
    store.close()
    db = settings.db_path
    before = hashlib.sha256(db.read_bytes()).hexdigest()
    report = audit_database(db, limit=50)
    assert hashlib.sha256(db.read_bytes()).hexdigest() == before
    pairs = {frozenset((c["a"]["id"], c["b"]["id"])): c for c in report["candidates"]}
    dup = pairs[frozenset((a, b))]
    assert dup["classification"] == "confirmed_duplicate"
    assert "same IMDb id" in dup["matching_evidence"]
    assert "same name" not in dup["matching_evidence"]  # names differ; evidence is ID-based
    assert "same year" in dup["matching_evidence"]
    assert dup["conflicting_evidence"] == []
    assert dup["proposed_operation"] == "dry_run_merge_check_then_manual_apply"
    side_a = dup["a"] if dup["a"]["id"] == a else dup["b"]
    assert {item["site"] for item in side_a["sources"]} == {"f2m", "zard"}
    assert "media/posters/a.webp" in side_a["local_media_refs"]
    assert "media/trailers/a.mp4" in side_a["local_media_refs"]
    assert "media/subs/a.srt" in side_a["local_media_refs"]
    assert side_a["counts"]["sources"] == 2
    assert side_a["counts"]["versions"] == 1 and side_a["counts"]["links"] == 1
    assert side_a["counts"]["assets"] == 1 and side_a["counts"]["trailers"] == 1
    assert side_a["counts"]["local_media_refs"] == 3
    # Same IMDb id with far-apart years is a conflict, not a legitimate remake.
    conflict = pairs[frozenset((a, g))]
    assert conflict["classification"] == "conflicting_identity"
    assert "incompatible years" in conflict["reason"]
    assert any("year differs" in item for item in conflict["conflicting_evidence"])
    assert conflict["proposed_operation"] == "keep_separate_review_conflict"


# ---------------------------------------------------------------------------
# Availability / download states
# ---------------------------------------------------------------------------

def test_availability_states_and_download_lifecycle():
    no_meta = media_state.classify_availability(metadata_present=False)
    assert no_meta["metadata_available"] is False
    assert no_meta["metadata_state"] == media_state.STATE_METADATA_MISSING
    assert no_meta["action"] == "no_metadata_no_action"
    assert no_meta["auto_redownload"] is False

    no_link = media_state.classify_availability(metadata_present=True, link=None)
    assert no_link["link_available"] is False
    assert no_link["action"] == "no_link_no_action"
    assert no_link["download_state"] == media_state.DOWNLOAD_NOT_STARTED

    link = {"url": "https://dl.test/a.mkv", "status": "unverified"}
    missing = media_state.classify_availability(metadata_present=True, link=link,
                                                local_state=media_state.STATE_MISSING)
    assert missing["link_available"] is True
    assert missing["link_state"] == media_state.STATE_LINK_AVAILABLE
    assert missing["download_state"] == media_state.DOWNLOAD_NOT_STARTED
    assert missing["action"] == "keep_reference_no_action"
    assert missing["keep_reference"] is True and missing["auto_redownload"] is False
    explicit = media_state.classify_availability(
        metadata_present=True, link=link, local_state=media_state.STATE_MISSING,
        explicit_request=True)
    assert explicit["action"] == "download_to_unique_temp_then_atomic_replace"

    verified = media_state.classify_availability(
        metadata_present=True, link=link, local_state=media_state.STATE_VERIFIED)
    assert verified["download_state"] == media_state.DOWNLOAD_COMPLETED
    assert verified["action"] == "keep_valid_no_download"
    assert media_state.classify_availability(
        metadata_present=True, link=link, local_state=media_state.STATE_CORRUPT
    )["action"] == "keep_reference_no_action"
    assert media_state.classify_availability(
        metadata_present=True, link=link, local_state=media_state.STATE_CORRUPT,
        explicit_request=True)["action"] == "explicit_repair_only"

    in_progress = media_state.classify_availability(
        metadata_present=True, link=link, download_status="downloading")
    assert in_progress["download_state"] == media_state.DOWNLOAD_IN_PROGRESS
    assert in_progress["action"] == "keep_reference_no_action"
    interrupted = media_state.classify_availability(
        metadata_present=True, link=link, download_status="interrupted")
    assert interrupted["download_state"] == media_state.DOWNLOAD_INTERRUPTED
    assert interrupted["action"] == "keep_reference_no_action"
    failed = media_state.classify_availability(
        metadata_present=True, link={"url": "https://dl.test/a.mkv", "status": "failed"})
    assert failed["download_state"] == media_state.DOWNLOAD_FAILED

    offline = media_state.classify_availability(
        metadata_present=True, link=link, local_state=media_state.STATE_VERIFIED,
        storage_connected=False)
    assert offline["file_state"] == media_state.STATE_DISCONNECTED
    assert offline["action"] == "keep_reference_no_action"
    assert offline["keep_reference"] is True and offline["auto_redownload"] is False


@pytest.mark.skipif(sys.platform != "win32", reason="native Windows lock test")
def test_native_locked_destination_is_temporarily_inaccessible(tmp_path):
    dest = tmp_path / "locked.mkv"
    dest.write_bytes(b"old-data")
    handle = open(dest, "rb")
    try:
        def valid_temp(path):
            return path != dest and path.exists() and path.stat().st_size > 0

        result = media_state.run_locked_download(
            dest, lambda temp: Path(temp).write_bytes(b"new-data"),
            is_valid=valid_temp)
        assert result["downloaded"] is False
        assert result["state"] == media_state.STATE_INACCESSIBLE
        assert result["download_state"] == media_state.DOWNLOAD_FAILED
        assert result["keep_reference"] is True and result["auto_redownload"] is False
        assert dest.read_bytes() == b"old-data"
        assert not list(tmp_path.glob("catalog-dl-*"))
    finally:
        handle.close()

    def valid_new(path):
        if path == dest:
            return path.read_bytes() == b"new-data"
        return path.exists() and path.stat().st_size > 0

    retry = media_state.run_locked_download(
        dest, lambda temp: Path(temp).write_bytes(b"new-data"), is_valid=valid_new)
    assert retry["downloaded"] is True and retry["state"] == media_state.STATE_VERIFIED
    assert retry["download_state"] == media_state.DOWNLOAD_COMPLETED
    assert dest.read_bytes() == b"new-data"


# ---------------------------------------------------------------------------
# Structured logging
# ---------------------------------------------------------------------------

def test_structured_operation_log_fields_and_secret_redaction(caplog):
    logger = logging.getLogger("phase3-structured-log")
    logger.setLevel(logging.INFO)
    with caplog.at_level(logging.INFO, logger="phase3-structured-log"):
        line = log_operation(
            logger, "image_fetch", status="failed", source="f2m", title_id="title-1",
            version_id="ver-1", asset_category="poster", retry_count=2,
            error_category="temporary", final_outcome="image_failed",
            details="url=https://x.test/a?token=SECRET123 Authorization: Bearer TOKVAL",
        )
    message = caplog.records[-1].getMessage()
    for token in ("ts=", "op=image_fetch", "source=f2m", "title_id=title-1",
                  "version_id=ver-1", "asset=poster", "status=failed", "retry=2",
                  "error_category=temporary", "outcome=image_failed"):
        assert token in message
    assert "SECRET123" not in message and "TOKVAL" not in message
    assert line == message


def test_persist_and_media_failures_emit_structured_logs(tmp_path, caplog):
    settings = _settings(tmp_path)
    logger = logging.getLogger("phase3-integration-log")
    logger.setLevel(logging.INFO)
    runner = Runner(settings, logger)
    site = settings.site("f2m")
    result = {
        "url": "https://f2m.test/log-movie/", "slug": "log-movie", "type": "movie",
        "title_en": "Log Movie", "title_fa": "فیلم لاگ", "year": 2024,
        "genres_fa": ["درام"], "versions": [], "cast": [], "directors": [], "writers": [],
        "studios": [],
    }
    with caplog.at_level(logging.INFO, logger="phase3-integration-log"):
        title_id = runner._persist(site, result)
        bad_image = media.fetch_image(lambda *a, **k: (_ for _ in ()).throw(
            HttpError("HTTP 503 token=LEAKME")), "https://img.test/p.jpg", "poster",
            "log-poster", settings, logger)
    assert bad_image["status"] == "failed"
    text = caplog.text
    assert "op=persist_title" in text and f"title_id={title_id}" in text
    assert "source=f2m" in text and "outcome=saved" in text
    assert "op=image_fetch" in text and "asset=poster" in text
    assert "status=failed" in text and "error_category=" in text and "outcome=image_failed" in text
    assert "LEAKME" not in text
    runner.close()


# ---------------------------------------------------------------------------
# Search gaps: missing metadata and unknown warnings
# ---------------------------------------------------------------------------

def test_search_missing_metadata_unknown_warnings_and_persian_digits(tmp_path):
    settings, store = _store(tmp_path)
    sparse = store.upsert_title({
        "type": "movie", "title_en": "Sparse Film", "title_en_norm": "sparse film",
        "title_fa": "فیلم ناقص", "title_fa_norm": "فیلم ناقص",
    })
    complete = store.upsert_title({
        "type": "movie", "title_en": "Complete Film", "title_en_norm": "complete film",
        "title_fa": "قسمت ۲", "year": 2024, "imdb_id": "tt7654321", "imdb_rating": 8.0,
        "synopsis_short": "A complete synopsis.", "age_rating_status": "rated",
        "age_rating_norm": "PG-13", "genres": ["درام"],
    })
    src = store.upsert_source("zard", complete, "https://zard.test/complete", "complete")
    store.upsert_version(complete, src, "hardsub", "زیرنویس", None, None, "720")
    store.upsert_asset({"kind": "poster", "title_id": complete,
                        "source_url": "https://img/c.jpg", "file_path": "media/posters/c.webp",
                        "status": "ok"})
    store.upsert_trailer({"title_id": complete, "source_url": "https://cdn/c.mp4",
                          "file_path": "media/trailers/c.mp4", "status": "ok"})
    store.upsert_asset({"kind": "banner", "title_id": complete,
                        "source_url": "https://img/b.jpg", "file_path": "media/banners/c.webp",
                        "status": "ok"})
    store.add_age_rating(complete, "PG-13", source_site="zard")
    store.add_content_warning(complete, "violence", "present", "moderate", source_site="zard")
    store.link_people(complete, [{"name_en": "Actor One", "name_en_norm": "actor one",
                                  "role_type": "actor"}])
    v = store.conn.execute("SELECT id FROM versions WHERE title_id = ?", (complete,)).fetchone()["id"]
    store.upsert_link(complete, v, quality=720, url_raw="https://dl/c.mkv",
                      url_canonical="https://dl/c.mkv", season=None, episode=None,
                      host="dl", ext="mkv", filename_norm="c")

    def ids_of(**kwargs):
        return [row["id"] for row in store.search_titles(**kwargs)["items"]]

    missing_all = ids_of(missing_field="imdb,year,synopsis,poster,trailer,cast,links,rating,genres")
    assert missing_all == [sparse]
    assert ids_of(missing_field="age") == [sparse]
    assert ids_of(q="Complete Film", missing_field="imdb") == []
    with pytest.raises(ValueError, match="unknown missing_field"):
        store.search_titles(missing_field="does-not-exist")

    # Unknown warning = no known present/absent row for the requested category.
    assert ids_of(warning_category="violence", warning_status="unknown") == [sparse]
    assert ids_of(warning_category="violence", warning_status="present") == [complete]
    assert ids_of(warning_category="violence", warning_status="absent") == []
    assert ids_of(warning_status="unknown") == [sparse]

    # Persian digits normalize without changing stored display values.
    stored_fa = store.title_by_id(complete)["title_fa"]
    assert ids_of(q="قسمت 2") == [complete]
    assert ids_of(q="قسمت ٢") == [complete]
    assert ids_of(q="قسمت ۲") == [complete]
    assert store.title_by_id(complete)["title_fa"] == stored_fa

    # Combined filters and clearing work together.
    combined = store.search_titles(
        type="movie", source="zard", age_status="rated", genre="درام",
        warning_category="violence", warning_status="present", has_poster=True,
        has_trailer=True, has_download=True, year=2024, imdb_id="tt7654321",
        sort="title_asc")
    assert [row["id"] for row in combined["items"]] == [complete]
    assert store.search_titles()["total"] == 2
    assert store.search_titles(q="no match at all")["total"] == 0
    store.close()


# ---------------------------------------------------------------------------
# Repeated deterministic ingestion (three consecutive runs)
# ---------------------------------------------------------------------------

def _sync_result(**overrides):
    base = {
        "url": "https://f2m.test/dune-2021/", "slug": "dune-2021", "type": "movie",
        "media_type": "movie", "title_en": "Dune", "title_fa": "تلماسه", "year": 2021,
        "countries": ["US"], "languages": ["English"], "genres_fa": ["علمی تخیلی"],
        "genres_slug": ["sci-fi"], "synopsis_short": "A desert planet.",
        "synopsis_full": "A young duke travels to a desert planet.",
        "imdb_rating": 8.1, "imdb_id": "tt1160419", "runtime_min": 155,
        "poster_url": "https://img.test/dune-poster.jpg",
        "banner_url": "https://img.test/dune-banner.jpg",
        "trailers": [{"url": "https://cdn.test/dune-trailer.mp4", "kind": "direct"}],
        "versions": [{
            "audio": "dubbed_dual", "label": "دوبله فارسی", "season": None,
            "quality": "720", "links": [
                {"url": "https://dl.test/dune-720.mkv", "quality": 720},
            ],
        }],
        "cast": [{"name_en": "Timothee Chalamet", "name_fa": "تیموتی شالامه",
                  "character_name": "Paul", "billing_order": 1}],
        "directors": ["Denis Villeneuve"], "writers": [], "studios": [],
        "mpaa_rating": "PG-13",
        "content_warnings": [{"category": "violence", "status": "present",
                              "severity": "moderate"}],
        "subtitles": [{"url": "https://sub.test/dune.zip", "lang": "fa"}],
    }
    base.update(overrides)
    return base


def _sync_series():
    return {
        "url": "https://zard.test/series/dexter/", "slug": "dexter", "type": "series",
        "media_type": "series", "title_en": "Dexter", "title_fa": "دکستر", "year": 2006,
        "genres_fa": ["درام"], "genres_slug": ["drama"],
        "mpaa_rating": "TV-MA",
        "content_warnings": [{"category": "violence", "status": "present",
                              "severity": "severe"}],
        "poster_url": "https://img.test/dexter.jpg",
        "versions": [{
            "audio": "hardsub", "label": "فصل ۱", "season": 1, "episodes_count": 1,
            "quality": "720", "links": [
                {"url": "https://dl.test/dexter-s01e01-720.mkv", "quality": 720,
                 "season": 1, "episode": 1},
            ],
        }],
        "cast": [], "directors": [], "writers": [], "studios": [],
    }


def _sync_snapshot(store):
    skip = {"updated_at", "created_at", "last_crawled", "last_seen", "checked_at",
            "lease_until", "first_seen"}
    tables = {
        "titles": "SELECT * FROM titles ORDER BY id",
        "sources": "SELECT * FROM sources ORDER BY id",
        "versions": "SELECT * FROM versions ORDER BY id",
        "links": "SELECT * FROM links ORDER BY id",
        "assets": "SELECT * FROM assets ORDER BY id",
        "trailers": "SELECT * FROM trailers ORDER BY id",
        "subtitles": "SELECT * FROM subtitles ORDER BY id",
        "title_age_ratings": "SELECT * FROM title_age_ratings ORDER BY id",
        "content_warnings": "SELECT * FROM content_warnings ORDER BY id",
        "title_people": "SELECT * FROM title_people ORDER BY title_id, person_id, role_type",
        "items_state": "SELECT site, url, kind, status, attempts FROM items_state ORDER BY site, url",
    }
    out = {}
    for name, sql in tables.items():
        rows = []
        for row in store.conn.execute(sql):
            item = {k: v for k, v in dict(row).items()
                    if k not in skip and k not in ("last_attempt_at", "lease_until")}
            rows.append(item)
        out[name] = rows
    return out


def test_idempotent_ingestion_three_runs_with_updates_and_rollback(tmp_path):
    settings = _settings(tmp_path)
    logger = logging.getLogger("phase3-sync")
    runner = Runner(settings, logger)
    store = runner.store
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")

    movie = _sync_result()
    series = _sync_series()
    doc = {
        "url": "https://zard.test/movie/doc-2024/", "slug": "doc-2024", "type": "movie",
        "media_type": "movie", "is_documentary": 1, "title_en": "The Documentary",
        "title_fa": "مستند", "year": 2024, "genres_fa": ["مستند"],
        "genres_slug": ["documentary"], "versions": [], "cast": [], "directors": [],
        "writers": [], "studios": [],
    }
    ids = {
        "movie": runner._persist(site_f2m, copy.deepcopy(movie)),
        "series": runner._persist(site_zard, copy.deepcopy(series)),
        "doc": runner._persist(site_zard, copy.deepcopy(doc)),
    }

    # Save a valid poster and an ok trailer/artwork state before refresh tests.
    poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster'", (ids["movie"],)).fetchone()
    img_info = media.fetch_image(type("C", (), {
        "download": lambda self, url, dest, **kw: Path(dest).write_bytes(_png()) or
        {"bytes": len(_png()), "content_type": "", "url": url},
    })(), poster["source_url"], "poster", f"{ids['movie']}-poster", settings, logger)
    assert img_info["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": ids["movie"],
                        "source_url": poster["source_url"], **img_info})
    old_poster_path = settings.catalog / img_info["file_path"]
    old_poster_bytes = old_poster_path.read_bytes()
    store.upsert_trailer({"title_id": ids["movie"], "source_url": movie["trailers"][0]["url"],
                          "kind": "direct", "status": "ok",
                          "file_path": f"media/trailers/{ids['movie']}.mp4"})

    # Run 1 unchanged, then two more identical runs: everything logical is stable.
    snapshots = []
    for _ in range(3):
        assert runner._persist(site_f2m, copy.deepcopy(movie)) == ids["movie"]
        assert runner._persist(site_zard, copy.deepcopy(series)) == ids["series"]
        assert runner._persist(site_zard, copy.deepcopy(doc)) == ids["doc"]
        snapshots.append(_sync_snapshot(store))
    assert snapshots[0] == snapshots[1] == snapshots[2]
    assert len(store.conn.execute("SELECT id FROM titles").fetchall()) == 3

    # Controlled update dataset: new metadata, new source, new quality, new episodes/seasons.
    updated_movie = _sync_result(
        url="https://zard.test/movie/dune-2021/", slug="dune-2021",
        title_en="Dune 2021", synopsis_short="Updated synopsis.", imdb_rating=8.3,
        poster_url="https://img.test/dune-poster-new.jpg",
        trailers=[{"url": "https://cdn.test/dune-trailer.mp4", "kind": "direct"},
                  {"url": "https://cdn.test/dune-trailer-2.mp4", "kind": "direct"}],
        versions=[
            {"audio": "dubbed_dual", "label": "دوبله فارسی", "season": None,
             "quality": "720", "links": [
                 {"url": "https://dl.test/dune-720.mkv", "quality": 720},
                 {"url": "https://dl.test/dune-480.mkv", "quality": 480},
             ]},
            {"audio": "hardsub", "label": "زیرنویس چسبیده", "season": None,
             "quality": "720", "links": [
                 {"url": "https://dl2.test/dune-hard-720.mkv", "quality": 720},
             ]},
        ],
    )
    updated_series = _sync_series()
    updated_series["versions"] = [
        {"audio": "hardsub", "label": "فصل ۱", "season": 1, "episodes_count": 2,
         "quality": "720", "links": [
             {"url": "https://dl.test/dexter-s01e01-720.mkv", "quality": 720,
              "season": 1, "episode": 1},
             {"url": "https://dl.test/dexter-s01e02-720.mkv", "quality": 720,
              "season": 1, "episode": 2},
         ]},
        {"audio": "hardsub", "label": "فصل ۲", "season": 2, "episodes_count": 1,
         "quality": "720", "links": [
             {"url": "https://dl.test/dexter-s02e01-720.mkv", "quality": 720,
              "season": 2, "episode": 1},
         ]},
    ]

    # Interrupted sync rolls back; resume succeeds.
    original_upsert_link = store.upsert_link
    interrupted = _sync_result(
        url="https://f2m.test/interrupted/", slug="interrupted", title_en="Interrupted",
        imdb_id="tt5555555", versions=[{
            "audio": "hardsub", "label": "زیرنویس", "season": None, "quality": "720",
            "links": [{"url": "https://dl.test/int-720.mkv", "quality": 720}],
        }])
    before_interrupt = _sync_snapshot(store)
    store.upsert_link = lambda *a, **k: (_ for _ in ()).throw(RuntimeError("interrupted"))
    try:
        with pytest.raises(RuntimeError, match="interrupted"):
            runner._persist(site_f2m, copy.deepcopy(interrupted))
    finally:
        store.upsert_link = original_upsert_link
    assert _sync_snapshot(store) == before_interrupt
    resumed_id = runner._persist(site_f2m, copy.deepcopy(interrupted))
    assert store.title_by_id(resumed_id)["title_en"] == "Interrupted"
    interrupted_snapshot = _sync_snapshot(store)

    # Incomplete source update must not erase existing values/counts.
    incomplete = _sync_result(url=movie["url"], slug=movie["slug"],
                              title_fa="", synopsis_short="", genres_fa=[],
                              poster_url="", trailers=[], versions=[], subtitles=[],
                              cast=[], directors=[], mpaa_rating="", content_warnings=[])
    assert runner._persist(site_f2m, copy.deepcopy(incomplete)) == ids["movie"]
    assert _sync_snapshot(store) == interrupted_snapshot

    # Apply update three times; each repetition is stable.
    update_snapshots = []
    for _ in range(3):
        assert runner._persist(site_zard, copy.deepcopy(updated_movie)) == ids["movie"]
        assert runner._persist(site_zard, copy.deepcopy(updated_series)) == ids["series"]
        update_snapshots.append(_sync_snapshot(store))
    assert update_snapshots[0] == update_snapshots[1] == update_snapshots[2]

    row = store.title_by_id(ids["movie"])
    assert row["synopsis_short"] == "Updated synopsis." and row["imdb_rating"] == 8.3
    assert row["title_fa"] == "تلماسه" and row["imdb_id"] == "tt1160419"
    assert _count(store, "sources", "title_id = ?", (ids["movie"],)) == 2
    assert {r["quality"] for r in store.conn.execute(
        "SELECT quality FROM links WHERE title_id = ?", (ids["movie"],))} == {480, 720}
    audios = {r["audio"] for r in store.conn.execute(
        "SELECT audio FROM versions WHERE title_id = ?", (ids["movie"],))}
    assert audios == {"dubbed_dual", "hardsub"}
    assert _count(store, "links", "title_id = ? AND title_id IS NOT NULL AND episode IS NULL",
                  (ids["movie"],)) == 3
    # Series: new episode and new season exist without duplicate title.
    assert _count(store, "titles", "title_en = ?", ("Dexter",)) == 1
    assert _count(store, "links", "title_id = ? AND season = 1 AND episode = 2",
                  (ids["series"],)) == 1
    assert _count(store, "links", "title_id = ? AND season = 2 AND episode = 1",
                  (ids["series"],)) == 1
    assert _count(store, "versions", "title_id = ? AND season = 2", (ids["series"],)) == 1

    # Artwork/trailer refresh: old valid files stay; new pending candidates are queued; invalid
    # replacements do not erase validated state.
    assert old_poster_path.read_bytes() == old_poster_bytes
    assert store.conn.execute(
        "SELECT status FROM trailers WHERE title_id = ? AND source_url = ?",
        (ids["movie"], movie["trailers"][0]["url"])).fetchone()["status"] == "ok"
    pending_assets = _count(store, "assets",
                            "title_id = ? AND kind = 'poster' AND status = 'pending'",
                            (ids["movie"],))
    assert pending_assets == 1
    pending_trailers = _count(store, "trailers",
                              "title_id = ? AND status = 'pending'", (ids["movie"],))
    assert pending_trailers == 1
    bad = media.fetch_image(type("C", (), {
        "download": lambda self, url, dest, **kw: Path(dest).write_bytes(
            b"<html>bad</html>") or {"bytes": 15, "content_type": "", "url": url},
    })(), "https://img.test/dune-poster-new.jpg", "poster",
        f"{ids['movie']}-poster-new", settings, logger)
    assert bad["status"] == "failed"
    store.upsert_asset({"kind": "poster", "title_id": ids["movie"],
                        "source_url": "https://img.test/dune-poster-new.jpg", **bad})
    assert old_poster_path.read_bytes() == old_poster_bytes
    assert _count(store, "assets",
                  "title_id = ? AND kind = 'poster' AND status = 'ok'", (ids["movie"],)) == 1
    assert _count(store, "trailers",
                  "title_id = ? AND status = 'ok'", (ids["movie"],)) == 1
    runner.close()
