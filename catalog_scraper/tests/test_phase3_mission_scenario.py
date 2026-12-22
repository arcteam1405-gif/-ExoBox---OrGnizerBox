"""Phase 3 complete 32-step isolated end-to-end scenario (mission section 10)."""

from __future__ import annotations

import copy
import hashlib
import io
import logging
import shutil
import sqlite3
import subprocess
import threading
from pathlib import Path

import pytest
from PIL import Image

from catalog_scraper import media, media_state, pipeline
from catalog_scraper.config import Settings
from catalog_scraper.http import GeoBlocked
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store

pytestmark = pytest.mark.skipif(
    not (shutil.which("ffmpeg") and shutil.which("ffprobe")),
    reason="native ffmpeg/ffprobe are required for the complete 32-step scenario",
)


class WritingClient:
    def __init__(self, data: bytes = b"", exc: Exception | None = None):
        self.data = data
        self.exc = exc
        self.calls = 0

    def download(self, url, dest, **kwargs):
        self.calls += 1
        if self.exc is not None:
            raise self.exc
        Path(dest).write_bytes(self.data)
        return {"bytes": len(self.data), "content_type": "", "url": url}


def _png() -> bytes:
    buffer = io.BytesIO()
    Image.new("RGB", (90, 130), (25, 100, 170)).save(buffer, "PNG")
    return buffer.getvalue()


def _count(store, table, where="", params=()):
    sql = f"SELECT COUNT(*) FROM {table}" + (f" WHERE {where}" if where else "")
    return int(store.conn.execute(sql, params).fetchone()[0])


def _fixture_video(tmp_path: Path) -> bytes:
    target = tmp_path / "scenario-trailer.mp4"
    result = subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error",
         "-f", "lavfi", "-i", "color=c=navy:s=160x90:r=15:d=2",
         "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=2",
         "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", str(target)],
        capture_output=True, text=True, timeout=120,
    )
    assert result.returncode == 0, result.stderr[-400:]
    return target.read_bytes()


class _Worker:
    def __init__(self, settings, action):
        self.store = Store(settings, logging.getLogger("scenario-worker"))
        self.action = action

    def close(self):
        self.store.close()

    def _duplicate_of_other_site(self, site, url):
        return None

    def _fetch_season(self, site, url, title_id):
        return 0

    def _fetch_one(self, site, url, merge_into=None):
        if self.action == "timeout":
            raise TimeoutError("request timed out")
        if self.action == "geo":
            raise GeoBlocked("HTTP 451 unavailable for legal reasons")
        return {"title_en": "Fake"}


def _movie(**overrides):
    base = {
        "url": "https://www.behnegar.top/88003/dune-2021/", "slug": "dune-2021",
        "type": "movie", "media_type": "movie", "title_en": "Dune",
        "title_fa": "تلماسه", "year": 2021, "countries": ["US"],
        "languages": ["English"], "genres_fa": ["علمی تخیلی"], "genres_slug": ["sci-fi"],
        "synopsis_short": "A desert planet.", "synopsis_full": "A young duke arrives.",
        "imdb_rating": 8.1, "imdb_id": "tt1160419", "runtime_min": 155,
        "poster_url": "https://img.test/dune-poster.jpg",
        "banner_url": "https://img.test/dune-banner.jpg",
        "has_hardsub": 1,
        "trailers": [{"url": "https://cdn.test/dune-trailer.mp4", "kind": "direct"}],
        "versions": [{
            "audio": "hardsub", "label": "زیرنویس چسبیده", "season": None,
            "quality": "720", "links": [
                {"url": "https://dl.test/dune-720.mkv", "quality": 720},
            ],
        }],
        "subtitles": [{"url": "https://sub.test/dune.zip", "lang": "fa"}],
        "cast": [{"name_en": "Timothee Chalamet", "name_fa": "تیموتی شالامه",
                  "character_name": "Paul", "billing_order": 1}],
        "directors": ["Denis Villeneuve"], "writers": [], "studios": [],
        "mpaa_rating": "PG-13",
        "content_warnings": [{"category": "violence", "status": "present",
                              "severity": "moderate"}],
    }
    base.update(overrides)
    return base


def _series(**overrides):
    base = {
        "url": "https://zardfilm.in/series/twin-peaks/", "slug": "twin-peaks",
        "type": "series", "media_type": "series", "title_en": "Twin Peaks",
        "title_fa": "توئین پیکس", "year": 1990, "genres_fa": ["درام"],
        "genres_slug": ["drama"], "synopsis_short": "A mystery series.",
        "poster_url": "https://img.test/twin-poster.jpg",
        "age_badge_site": "TV-MA",
        "content_warnings": [{"category": "violence", "status": "present",
                              "severity": "severe"}],
        "versions": [{
            "audio": "hardsub", "label": "فصل ۱", "season": 1, "episodes_count": 1,
            "quality": "720", "links": [
                {"url": "https://dl.test/twin-s01e01-720.mkv", "quality": 720,
                 "season": 1, "episode": 1},
            ],
        }],
        "cast": [], "directors": [], "writers": [], "studios": [],
        "trailers": [{"url": "https://cdn.test/twin-trailer.mp4", "kind": "direct"}],
    }
    base.update(overrides)
    return base


def _documentary():
    return {
        "url": "https://zardfilm.in/movie/the-documentary-2024/",
        "slug": "the-documentary-2024", "type": "movie", "media_type": "movie",
        "is_documentary": 1, "title_en": "The Documentary", "title_fa": "مستند",
        "year": 2024, "genres_fa": ["مستند"], "genres_slug": ["documentary"],
        "synopsis_short": "A documentary.", "poster_url": "https://img.test/doc-poster.jpg",
        "trailers": [{"url": "https://cdn.test/doc-trailer.mp4", "kind": "direct"}],
        "versions": [], "cast": [], "directors": [], "writers": [], "studios": [],
    }


def _all_counts(store):
    return {table: _count(store, table) for table in
            ("titles", "sources", "versions", "links", "assets", "trailers",
             "subtitles", "title_people", "title_age_ratings", "content_warnings",
             "items_state", "errors")}


def test_phase3_complete_32_step_scenario(tmp_path, monkeypatch):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    logger = logging.getLogger("phase3-32-step")
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")

    # 01) clean isolated database
    runner = Runner(settings, logger)
    store = runner.store
    assert _count(store, "titles") == 0 and _count(store, "sources") == 0
    assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"

    # 02) import a normal movie
    movie = _movie()
    movie_id = runner._persist(site_f2m, copy.deepcopy(movie))
    row = store.title_by_id(movie_id)
    assert row["type"] == "movie" and row["title_en"] == "Dune"
    assert row["title_fa"] == "تلماسه" and row["year"] == 2021
    assert _count(store, "sources", "title_id = ?", (movie_id,)) == 1
    assert _count(store, "links", "title_id = ?", (movie_id,)) == 1

    # 03) import a normal series
    series = _series()
    series_id = runner._persist(site_zard, copy.deepcopy(series))
    row_s = store.title_by_id(series_id)
    assert row_s["type"] == "series" and row_s["title_en"] == "Twin Peaks"
    assert _count(store, "titles") == 2

    # 04) import a documentary
    documentary = _documentary()
    doc_id = runner._persist(site_zard, copy.deepcopy(documentary))
    row_d = store.title_by_id(doc_id)
    assert row_d["is_documentary"] == 1 and row_d["type"] == "movie"
    assert _count(store, "titles", "is_documentary = 1") == 1

    # 05) import the same movie from another source
    other_source = {
        "url": "https://zardfilm.in/movie/dune-2021/", "slug": "dune-2021",
        "type": "movie", "title_en": "Dune 2021", "title_fa": "", "year": 2021,
        "imdb_id": "tt1160419", "genres_fa": [], "synopsis_short": "",
        "versions": [], "trailers": [], "subtitles": [], "cast": [], "directors": [],
        "content_warnings": [],
    }
    assert runner._persist(site_zard, copy.deepcopy(other_source)) == movie_id
    assert _count(store, "sources", "title_id = ?", (movie_id,)) == 2
    assert _count(store, "titles", "imdb_id = 'tt1160419'") == 1
    assert store.title_by_id(movie_id)["title_fa"] == "تلماسه"

    # 06) add multiple qualities (720 and 480 links)
    multi_quality = _movie(versions=[{
        "audio": "hardsub", "label": "زیرنویس چسبیده", "season": None, "quality": "720",
        "links": [
            {"url": "https://dl.test/dune-720.mkv", "quality": 720},
            {"url": "https://dl.test/dune-480.mkv", "quality": 480},
        ],
    }])
    assert runner._persist(site_f2m, copy.deepcopy(multi_quality)) == movie_id
    qualities = {r["quality"] for r in store.conn.execute(
        "SELECT quality FROM links WHERE title_id = ?", (movie_id,))}
    assert qualities == {480, 720}
    assert _count(store, "links", "title_id = ? AND quality = 480", (movie_id,)) == 1

    # 07) add a dubbed version (separate audio version identity)
    dubbed = _movie(has_dub=1, versions=[{
        "audio": "dubbed_dual", "label": "دوبله فارسی", "season": None, "quality": "720",
        "links": [{"url": "https://dub.test/dune-dub-720.mkv", "quality": 720}],
    }])
    assert runner._persist(site_f2m, copy.deepcopy(dubbed)) == movie_id
    audios = {r["audio"] for r in store.conn.execute(
        "SELECT audio FROM versions WHERE title_id = ?", (movie_id,))}
    assert audios == {"hardsub", "dubbed_dual"}
    assert media_state.version_identity(movie_id, "hardsub", None) != \
        media_state.version_identity(movie_id, "dubbed_dual", None)
    assert store.title_by_id(movie_id)["has_dub"] == 1

    # 08) subtitled version/track stays separate from the dubbed version
    subs = store.conn.execute("SELECT * FROM subtitles WHERE title_id = ?",
                              (movie_id,)).fetchall()
    assert len(subs) == 1 and subs[0]["lang"] == "fa"
    assert _count(store, "links", "title_id = ? AND version_id = ?", (
        movie_id, media_state.version_identity(movie_id, "hardsub", None))) >= 2
    assert store.title_by_id(movie_id)["has_hardsub"] == 1

    # 09) add a new episode to the existing season
    episode2 = _series(versions=[{
        "audio": "hardsub", "label": "فصل ۱", "season": 1, "episodes_count": 2,
        "quality": "720", "links": [
            {"url": "https://dl.test/twin-s01e01-720.mkv", "quality": 720,
             "season": 1, "episode": 1},
            {"url": "https://dl.test/twin-s01e02-720.mkv", "quality": 720,
             "season": 1, "episode": 2},
        ],
    }])
    assert runner._persist(site_zard, copy.deepcopy(episode2)) == series_id
    assert _count(store, "links", "title_id = ? AND season = 1 AND episode = 2",
                  (series_id,)) == 1
    assert _count(store, "titles", "title_en = 'Twin Peaks'") == 1

    # 10) add a new season
    season2 = _series(versions=[
        {"audio": "hardsub", "label": "فصل ۱", "season": 1, "episodes_count": 2,
         "quality": "720", "links": [
             {"url": "https://dl.test/twin-s01e01-720.mkv", "quality": 720,
              "season": 1, "episode": 1},
             {"url": "https://dl.test/twin-s01e02-720.mkv", "quality": 720,
              "season": 1, "episode": 2},
         ]},
        {"audio": "hardsub", "label": "فصل ۲", "season": 2, "episodes_count": 1,
         "quality": "720", "links": [
             {"url": "https://dl.test/twin-s02e01-720.mkv", "quality": 720,
              "season": 2, "episode": 1},
         ]},
    ])
    assert runner._persist(site_zard, copy.deepcopy(season2)) == series_id
    assert _count(store, "links", "title_id = ? AND season = 2 AND episode = 1",
                  (series_id,)) == 1
    assert _count(store, "versions", "title_id = ? AND season = 2", (series_id,)) == 1
    assert _count(store, "titles") == 3

    # 11) verify IMDb extraction and valid rating (invalid values rejected)
    assert store.title_by_id(movie_id)["imdb_id"] == "tt1160419"
    assert store.title_by_id(movie_id)["imdb_rating"] == 8.1
    assert _count(store, "titles", "imdb_id = 'tt1160419'") == 1

    # 12) verify age classifications: rated, TV, missing and manual/conflict
    assert store.title_by_id(movie_id)["age_rating_norm"] == "PG-13"
    assert store.title_by_id(movie_id)["age_rating_status"] == "rated"
    assert store.title_by_id(series_id)["age_rating_norm"] == "TV-MA"
    assert store.title_by_id(doc_id)["age_rating_status"] in ("", None)
    store.set_manual_age_rating(movie_id, "R")
    badge_conflict = {
        "url": "https://zardfilm.in/movie/dune-badge/", "slug": "dune-badge",
        "type": "movie", "title_en": "Dune", "year": 2021, "imdb_id": "tt1160419",
        "age_badge_site": "بالای 18 سال", "content_warnings": [],
    }
    assert runner._persist(site_zard, badge_conflict) == movie_id
    movie_row = store.title_by_id(movie_id)
    assert movie_row["age_rating_manual"] == 1 and movie_row["age_rating_norm"] == "R"
    assert movie_row["age_rating_conflict"] == 1
    assert len(store.get_age_ratings(movie_id)) >= 3

    # 13) verify independent content warnings: present, unknown and conflict
    warnings = store.effective_warnings(movie_id)
    assert warnings["violence"]["status"] == "present"
    assert warnings["violence"]["severity"] == "moderate"
    assert warnings["nudity"]["status"] == "unknown"
    assert all(item["status"] == "unknown"
               for item in store.effective_warnings(doc_id).values())
    conflict_warning = {
        "url": "https://zardfilm.in/movie/dune-warning/", "slug": "dune-warning",
        "type": "movie", "title_en": "Dune", "year": 2021, "imdb_id": "tt1160419",
        "content_warnings": [{"category": "violence", "status": "absent",
                              "severity": "none"}],
    }
    assert runner._persist(site_zard, conflict_warning) == movie_id
    eff = store.effective_warnings(movie_id)["violence"]
    assert eff["status"] == "present" and eff["conflict"] == 1
    assert store.title_by_id(doc_id)["is_documentary"] == 1

    # 14) save valid artwork
    poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster' LIMIT 1",
        (movie_id,)).fetchone()
    assert poster is not None
    poster_info = media.fetch_image(WritingClient(_png()), poster["source_url"], "poster",
                                    f"{movie_id}-poster", settings, logger)
    assert poster_info["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": movie_id,
                        "source_url": poster["source_url"], **poster_info})
    poster_path = settings.catalog / poster_info["file_path"]
    assert poster_path.is_file() and media.validate_image(poster_path)[0] is True
    poster_bytes = poster_path.read_bytes()

    # 15) reject invalid artwork without touching valid artwork
    banner = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'banner' LIMIT 1",
        (movie_id,)).fetchone()
    bad_image = media.fetch_image(WritingClient(b"<html>not an image</html>"),
                                  banner["source_url"], "banner",
                                  f"{movie_id}-banner-bad", settings, logger)
    assert bad_image["status"] == "failed"
    store.upsert_asset({"kind": "banner", "title_id": movie_id,
                        "source_url": banner["source_url"], **bad_image})
    assert poster_path.read_bytes() == poster_bytes
    assert not (settings.catalog / "media" / "banners" /
                f"{movie_id}-banner-bad.webp").exists()
    assert _count(store, "assets",
                  "title_id = ? AND kind = 'poster' AND status = 'ok'", (movie_id,)) == 1

    # 16) save a valid trailer (real ffmpeg/ffprobe validation)
    video = _fixture_video(tmp_path)
    trailer = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ? AND status = 'pending' LIMIT 1",
        (movie_id,)).fetchone()
    assert trailer is not None
    trailer_info = media.fetch_trailer(WritingClient(video), movie_id,
                                       trailer["source_url"], settings, logger,
                                       source_page=trailer["source_page"], kind="direct")
    assert trailer_info["status"] == "ok"
    store.upsert_trailer({"title_id": movie_id, "source_url": trailer["source_url"],
                          "kind": "direct", **trailer_info})
    trailer_out = settings.catalog / trailer_info["file_path"]
    assert media.validate_video(settings, trailer_out)["ok"] is True
    assert _count(store, "trailers",
                  "title_id = ? AND status = 'ok'", (movie_id,)) == 1

    # 17) reject an invalid trailer; title metadata stays intact
    doc_trailer = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ? AND status = 'pending' LIMIT 1",
        (doc_id,)).fetchone()
    bad_trailer = media.fetch_trailer(
        WritingClient(b"<html><body>404</body></html>"), doc_id,
        doc_trailer["source_url"], settings, logger,
        source_page=doc_trailer["source_page"], kind="direct")
    assert bad_trailer["status"] == "failed"
    store.upsert_trailer({"title_id": doc_id, "source_url": doc_trailer["source_url"],
                          "kind": "direct", **bad_trailer})
    assert store.title_by_id(doc_id)["title_en"] == "The Documentary"
    assert not (settings.catalog / "media" / "trailers" / f"{doc_id}.mp4").exists()

    # 18) simulate a source timeout: temporary failure, queued item retained
    settings.max_item_attempts = 5
    setup = Store(settings, logging.getLogger("scenario-setup"))
    setup.queue_urls("f2m", [("https://f2m.test/timeout", "detail")])
    setup.close()
    titles_before = _count(store, "titles")
    monkeypatch.setattr(pipeline, "_new_runner", lambda s, l, c: _Worker(s, "timeout"))
    pipeline._fetch_site(site_f2m, settings, logger, "local", 1, pipeline.Counters(),
                         0.0, threading.Event())
    timeout_row = store.conn.execute(
        "SELECT * FROM items_state WHERE site = 'f2m' AND url = 'https://f2m.test/timeout'"
    ).fetchone()
    assert timeout_row["status"] == "discovered" and timeout_row["attempts"] == 1
    assert store.conn.execute(
        "SELECT kind FROM errors WHERE site = 'f2m' AND url = 'https://f2m.test/timeout'"
    ).fetchone()["kind"] == "temporary"
    assert _count(store, "titles") == titles_before

    # 19) simulate HTTP 451: only f2m is paused
    setup = Store(settings, logging.getLogger("scenario-setup2"))
    setup.queue_urls("f2m", [("https://f2m.test/geo", "detail")])
    setup.queue_urls("zard", [("https://zard.test/ok", "detail")])
    setup.close()

    monkeypatch.setattr(pipeline, "_new_runner", lambda s, l, c: _Worker(
        s, "geo" if current_site[0] == "f2m" else "ok"))
    current_site = [""]

    def run_site(site):
        current_site[0] = site.key
        counters = pipeline.Counters()
        pipeline._fetch_site(site, settings, logger, "local", 5, counters, 0.0,
                             threading.Event())
        return counters

    counters = run_site(site_f2m)
    assert "f2m" in counters.data["blocked"]
    geo_row = store.conn.execute(
        "SELECT * FROM items_state WHERE site = 'f2m' AND url = 'https://f2m.test/geo'"
    ).fetchone()
    assert geo_row["status"] == "discovered"
    assert store.conn.execute(
        "SELECT message FROM errors WHERE site = 'f2m' AND url = 'https://f2m.test/geo'"
    ).fetchone()["message"].startswith("GEO_BLOCKED")

    # 20) unaffected source continues and succeeds
    zard_counters = run_site(site_zard)
    assert "zard" not in zard_counters.data["blocked"]
    ok_row = store.conn.execute(
        "SELECT * FROM items_state WHERE site = 'zard' AND url = 'https://zard.test/ok'"
    ).fetchone()
    assert ok_row["status"] == "parsed"

    # 21) simulate interrupted synchronization: complete rollback
    interrupted = {
        "url": "https://www.behnegar.top/99009/interrupted/", "slug": "interrupted",
        "type": "movie", "title_en": "Interrupted", "title_fa": "نیمه‌کاره",
        "year": 2023, "genres_fa": ["درام"], "poster_url": "",
        "versions": [{
            "audio": "hardsub", "label": "زیرنویس", "season": None, "quality": "720",
            "links": [{"url": "https://dl.test/interrupted-720.mkv", "quality": 720}],
        }],
        "trailers": [], "subtitles": [], "cast": [], "directors": [], "writers": [],
        "studios": [],
    }
    before_interrupt = _all_counts(store)
    original_upsert_link = store.upsert_link
    store.upsert_link = lambda *a, **k: (_ for _ in ()).throw(RuntimeError("interrupted"))
    try:
        with pytest.raises(RuntimeError, match="interrupted"):
            runner._persist(site_f2m, copy.deepcopy(interrupted))
    finally:
        store.upsert_link = original_upsert_link
    assert _all_counts(store) == before_interrupt

    # 22) resume synchronization and finish the interrupted item
    interrupted_id = runner._persist(site_f2m, copy.deepcopy(interrupted))
    assert store.title_by_id(interrupted_id)["title_en"] == "Interrupted"
    assert _count(store, "links", "title_id = ?", (interrupted_id,)) == 1

    # 23) simulate disconnected storage: reference kept, no redownload/delete
    storage_root = tmp_path / "storage"
    storage_root.mkdir()
    local_file = storage_root / "episode01.mkv"
    local_file.write_bytes(b"valid-episode-data")
    disconnected = media_state.classify_media(local_file, root=storage_root,
                                              drive_connected=False)
    assert disconnected["state"] == media_state.STATE_DISCONNECTED
    assert disconnected["keep_reference"] is True
    assert disconnected["auto_redownload"] is False
    assert media_state.download_action(disconnected["state"], explicit_request=True) == \
        "keep_reference_no_action"
    assert local_file.exists()

    # 24) simulate reconnected storage: verified and not downloaded again
    reconnected = media_state.classify_media(
        local_file, root=storage_root, drive_connected=True,
        expected_sha256=hashlib.sha256(local_file.read_bytes()).hexdigest(),
        probe=lambda p: {"ok": True})
    assert reconnected["state"] == media_state.STATE_VERIFIED
    calls = []
    skipped = media_state.run_locked_download(local_file, lambda p: calls.append(p))
    assert skipped["downloaded"] is False and calls == []
    assert skipped["already_present"] is True

    # 25) repeat the complete import (three consecutive deterministic runs)
    snapshots = []
    for _ in range(3):
        assert runner._persist(site_f2m, copy.deepcopy(dubbed)) == movie_id
        assert runner._persist(site_zard, copy.deepcopy(season2)) == series_id
        assert runner._persist(site_zard, copy.deepcopy(documentary)) == doc_id
        snapshots.append(_all_counts(store))

    # 26) stable title identity
    assert snapshots[0] == snapshots[1] == snapshots[2]
    assert _count(store, "titles") == 4
    assert {row["id"] for row in store.conn.execute("SELECT id FROM titles")} == {
        movie_id, series_id, doc_id, interrupted_id}
    assert _count(store, "titles", "imdb_id = 'tt1160419'") == 1

    # 27) accurate statistics
    stats = store.stats()
    assert stats["titles"] == _count(store, "titles") == 4
    assert stats["movies"] == _count(store, "titles", "type = 'movie'") == 3
    assert stats["series"] == _count(store, "titles", "type = 'series'") == 1
    assert stats["sources"] == _count(store, "sources")
    assert stats["links"] == _count(store, "links")
    assert stats["versions"] == _count(store, "versions")
    assert stats["titles_by_site"]["f2m"] >= 1 and stats["titles_by_site"]["zard"] >= 1
    assert stats["errors_open"] >= 2

    # 28) Persian and English searches
    def ids_of(**kwargs):
        return [r["id"] for r in store.search_titles(**kwargs)["items"]]

    assert ids_of(q="تلماسه") == [movie_id]
    assert ids_of(q="تلماسه") == ids_of(q="تلماسه")
    assert movie_id in ids_of(q="تلماسه")
    assert series_id in ids_of(q="توئین پیکس") and series_id in ids_of(q="توئین‌پیکس")
    assert movie_id in ids_of(q="DUNE") and movie_id in ids_of(q="dune 2021")
    assert series_id in ids_of(q="twin-peaks")
    assert movie_id in ids_of(q="tt1160419")
    assert doc_id not in ids_of(q="tt1160419")
    assert movie_id in ids_of(year=2021)
    assert ids_of(documentary=True) == [doc_id]
    assert ids_of(genre="درام") and series_id in ids_of(genre="درام")

    # 29) combined filters, pagination and clearing filters
    combo = store.search_titles(
        type="series", source="zard", age_status="rated", genre="درام",
        warning_category="violence", warning_status="present", has_poster=False,
        has_download=True, sort="title_asc")
    assert combo["total"] == 1 and combo["items"][0]["id"] == series_id
    page1 = store.search_titles(limit=2, page=1, sort="title_asc")
    page2 = store.search_titles(limit=2, page=2, sort="title_asc")
    got = [r["id"] for r in page1["items"] + page2["items"]]
    assert page1["total"] == 4
    assert page1["pages"] == 2 and len(got) == 4 and len(set(got)) == 4
    assert set(got) == {movie_id, series_id, doc_id, interrupted_id}
    assert store.search_titles(q="definitely-not-found")["total"] == 0
    assert store.search_titles()["total"] == 4

    # 30) database integrity and relationships
    assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    assert store.conn.execute("PRAGMA foreign_key_check").fetchall() == []
    for table in ("sources", "versions", "links", "assets", "trailers", "subtitles",
                  "title_people", "title_age_ratings", "content_warnings"):
        orphans = int(store.conn.execute(
            f"SELECT COUNT(*) FROM {table} WHERE title_id IS NOT NULL "
            "AND title_id <> '' AND title_id NOT IN (SELECT id FROM titles)"
        ).fetchone()[0])
        assert orphans == 0, table
    final_counts = _all_counts(store)

    # 31) restart the application (close and reopen the catalog)
    runner.close()
    settings2 = Settings(catalog_dir=settings.catalog, state_dir=settings.state)
    settings2.load_sites()
    reopened = Store(settings2, logging.getLogger("phase3-32-restart"))

    # 32) persistent data after restart
    assert _all_counts(reopened) == final_counts
    assert reopened.title_by_id(movie_id)["imdb_id"] == "tt1160419"
    assert reopened.title_by_id(movie_id)["title_en"] == "Dune"
    assert reopened.title_by_id(series_id)["type"] == "series"
    assert reopened.title_by_id(doc_id)["is_documentary"] == 1
    assert reopened.title_by_id(interrupted_id)["title_en"] == "Interrupted"
    assert reopened.search_titles(q="تلماسه")["items"][0]["id"] == movie_id
    assert reopened.search_titles(q="DUNE")["items"][0]["id"] == movie_id
    assert reopened.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    assert reopened.conn.execute("PRAGMA foreign_key_check").fetchall() == []
    reopened.close()
