"""Phase 2 controlled end-to-end dataset with real ffmpeg/ffprobe on an isolated DB."""

from __future__ import annotations

import io
import json
import logging
import shutil
import sqlite3
import subprocess
import threading
from pathlib import Path

import pytest
from PIL import Image

from catalog_scraper import media, pipeline
from catalog_scraper.config import Settings
from catalog_scraper.parsers import f2m, zard
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store
from conftest import fixture
from scripts import audit_media_consistency as audit

pytestmark = pytest.mark.skipif(
    not (shutil.which("ffmpeg") and shutil.which("ffprobe")),
    reason="native ffmpeg/ffprobe are required for the full Phase 2 dataset",
)

BASE_F2M = "https://www.behnegar.top"
BASE_ZARD = "https://zardfilm.in"


class FakeClient:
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
    Image.new("RGB", (80, 120), (20, 90, 160)).save(buffer, "PNG")
    return buffer.getvalue()


def _count(store, table: str, where: str = "", params: tuple = ()) -> int:
    sql = f"SELECT COUNT(*) FROM {table}" + (f" WHERE {where}" if where else "")
    return int(store.conn.execute(sql, params).fetchone()[0])


def _fixture_video(tmp_path: Path) -> bytes:
    target = tmp_path / "source-trailer.mp4"
    result = subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error",
         "-f", "lavfi", "-i", "color=c=green:s=160x90:r=15:d=2",
         "-f", "lavfi", "-i", "sine=frequency=330:sample_rate=44100:duration=2",
         "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", str(target)],
        capture_output=True, text=True, timeout=120,
    )
    assert result.returncode == 0, result.stderr[-400:]
    return target.read_bytes()


class _TimeoutWorker:
    def __init__(self, settings):
        self.store = Store(settings, logging.getLogger("phase2-timeout"))

    def close(self):
        self.store.close()

    def _duplicate_of_other_site(self, site, url):
        return None

    def _fetch_season(self, site, url, title_id):
        return 0

    def _fetch_one(self, site, url, merge_into=None):
        raise TimeoutError("read timed out")


def _dataset():
    verity = f2m.parse_detail(fixture("f2m-detail.html"),
                              f"{BASE_F2M}/88003/verity-2026/", BASE_F2M)
    verity.update({
        "title_en": "Verity", "title_fa": "وریتی", "year": 2026, "imdb_id": "tt1234567",
        "imdb_rating": 7.8, "mpaa_rating": "PG-13",
        "poster_url": "https://img.test/verity-poster.jpg",
        "trailers": [{"url": "https://cdn.test/verity-trailer.mp4", "kind": "direct"}],
        "content_warnings": [
            {"category": "violence", "status": "present", "severity": "moderate"},
            {"category": "strong_language", "status": "present", "severity": "mild"},
            {"category": "frightening_scenes", "status": "absent", "severity": "none"},
        ],
    })
    dexter = zard.parse_detail(fixture("zard-series.html"),
                               f"{BASE_ZARD}/series/dexter/", BASE_ZARD)
    dexter.update({
        "title_en": "Dexter", "year": 2006, "type": "series",
        "poster_url": "https://img.test/dexter-poster.jpg",
        "trailers": [{"url": "https://cdn.test/dexter-trailer.mp4", "kind": "direct"}],
        "content_warnings": [
            {"category": "violence", "status": "present", "severity": "severe"},
        ],
    })
    documentary_movie = {
        "url": f"{BASE_ZARD}/movie/the-documentary-2024/", "slug": "the-documentary-2024",
        "type": "movie", "media_type": "movie", "is_documentary": 1,
        "title_en": "The Documentary", "title_fa": "مستند", "year": 2024,
        "countries": [], "languages": [], "genres_fa": ["مستند"],
        "genres_slug": ["documentary"], "synopsis_short": "A documentary.",
        "synopsis_full": "A documentary film.", "poster_url": "https://img.test/doc-poster.jpg",
        "trailers": [{"url": "https://cdn.test/doc-trailer.mp4", "kind": "direct"}],
        "versions": [], "cast": [], "directors": [], "writers": [], "studios": [],
    }
    documentary_series = {
        "url": f"{BASE_ZARD}/series/planet-doc/", "slug": "planet-doc",
        "type": "series", "media_type": "series", "is_documentary": 1,
        "title_en": "Planet Doc", "title_fa": "سیاره مستند", "year": 2023,
        "countries": [], "languages": [], "genres_fa": ["مستند"],
        "genres_slug": ["documentary"], "synopsis_short": "A documentary series.",
        "poster_url": "https://img.test/planet-poster.jpg",
        "age_badge_site": "TV-PG", "versions": [], "cast": [], "directors": [],
        "writers": [], "studios": [],
        "content_warnings": [
            {"category": "drugs", "status": "present", "severity": "mild"},
        ],
    }
    no_guidance = {
        "url": f"{BASE_F2M}/99001/no-guidance-2024/", "slug": "no-guidance-2024",
        "type": "movie", "media_type": "movie", "title_en": "No Guidance",
        "title_fa": "بدون راهنما", "year": 2024, "countries": [], "languages": [],
        "genres_fa": ["درام"], "genres_slug": ["drama"], "synopsis_short": "",
        "synopsis_full": "", "versions": [], "cast": [], "directors": [], "writers": [],
        "studios": [],
    }
    unrated_film = {
        "url": f"{BASE_F2M}/99002/unrated-film-2022/", "slug": "unrated-film-2022",
        "type": "movie", "media_type": "movie", "title_en": "Unrated Film",
        "title_fa": "فیلم بدون رده", "year": 2022, "mpaa_rating": "Not Rated",
        "genres_fa": ["درام"], "synopsis_short": "An unrated film.", "versions": [],
        "cast": [], "directors": [], "writers": [], "studios": [],
    }
    return verity, dexter, documentary_movie, documentary_series, no_guidance, unrated_film


def test_phase2_controlled_dataset_end_to_end(tmp_path, monkeypatch):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    logger = logging.getLogger("phase2-dataset")
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")

    # --- temporary source failure: queued item stays retryable, no titles created ---
    setup = Store(settings, logging.getLogger("phase2-setup"))
    setup.queue_urls("f2m", [("https://f2m.test/timeout-item", "detail")])
    setup.close()
    settings.max_item_attempts = 5
    monkeypatch.setattr(pipeline, "_new_runner", lambda s, l, c: _TimeoutWorker(s))
    pipeline._fetch_site(site_f2m, settings, logging.getLogger("phase2-pipeline"), "local",
                         1, pipeline.Counters(), 0.0, threading.Event())
    verify = Store(settings, logging.getLogger("phase2-verify"))
    queued = verify.conn.execute(
        "SELECT * FROM items_state WHERE site = 'f2m' AND url = ?",
        ("https://f2m.test/timeout-item",)).fetchone()
    assert queued["status"] == "discovered" and queued["attempts"] == 1
    error = verify.conn.execute(
        "SELECT * FROM errors WHERE site = 'f2m' AND status = 'open'").fetchone()
    assert error is not None and error["kind"] == "temporary"
    assert verify.stats()["titles"] == 0
    verify.close()

    runner = Runner(settings, logger)
    store = runner.store
    verity, dexter, doc_movie, doc_series, no_guidance, unrated_film = _dataset()
    ids = {}
    for key, site, result in (
        ("verity", site_f2m, verity),
        ("dexter", site_zard, dexter),
        ("doc_movie", site_zard, doc_movie),
        ("doc_series", site_zard, doc_series),
        ("no_guidance", site_f2m, no_guidance),
        ("unrated", site_f2m, unrated_film),
    ):
        ids[key] = runner._persist(site, dict(result))

    # 1) classifications: rated, TV, missing, unrated, manual and conflicting evidence
    assert store.title_by_id(ids["verity"])["age_rating_norm"] == "PG-13"
    assert store.title_by_id(ids["dexter"])["age_rating_norm"] == "18+"
    assert store.title_by_id(ids["doc_series"])["age_rating_norm"] == "TV-PG"
    assert store.title_by_id(ids["no_guidance"])["age_rating_status"] in ("", None)
    unrated_row = store.title_by_id(ids["unrated"])
    assert unrated_row["age_rating_status"] == "unrated"
    assert unrated_row["age_rating_norm"] not in ("G", "PG", "ALL", "TV-G", "TV-Y", "TV-Y7")
    unrated_evidence = store.get_age_ratings(ids["unrated"])
    assert unrated_evidence[0]["raw_value"] == "Not Rated"
    assert unrated_evidence[0]["source_site"] == "f2m"

    # manual age rating beats later conflicting source evidence
    store.set_manual_age_rating(ids["doc_series"], "TV-14")
    conflicting_meta = {
        "url": f"{BASE_F2M}/77001/planet-doc/", "slug": "planet-doc", "type": "series",
        "title_en": "Planet Doc", "title_fa": "", "year": 2023,
        "age_badge_site": "TV-PG",
        "content_warnings": [
            {"category": "drugs", "status": "absent", "severity": "none"},
        ],
    }
    assert runner._persist(site_f2m, dict(conflicting_meta)) == ids["doc_series"]
    series_row = store.title_by_id(ids["doc_series"])
    assert series_row["age_rating_manual"] == 1
    assert series_row["age_rating_norm"] == "TV-14"
    assert series_row["age_rating_conflict"] == 1
    assert series_row["is_documentary"] == 1 and series_row["type"] == "series"
    assert _count(store, "sources", "title_id = ?", (ids["doc_series"],)) == 2

    # 2) content warnings are independent and preserve conflict/absence/unknown
    verity_warnings = store.effective_warnings(ids["verity"])
    assert verity_warnings["violence"]["status"] == "present"
    assert verity_warnings["violence"]["severity"] == "moderate"
    assert verity_warnings["frightening_scenes"]["status"] == "absent"
    assert verity_warnings["frightening_scenes"]["severity"] == "none"
    assert verity_warnings["nudity"]["status"] == "unknown"
    series_warnings = store.effective_warnings(ids["doc_series"])
    assert series_warnings["drugs"]["status"] == "present"
    assert series_warnings["drugs"]["severity"] == "mild"
    assert series_warnings["drugs"]["conflict"] == 1
    assert len(store.get_content_warnings(ids["doc_series"])) == 2
    assert all(item["status"] == "unknown"
               for item in store.effective_warnings(ids["no_guidance"]).values())
    assert all(item["status"] == "unknown"
               for item in store.effective_warnings(ids["unrated"]).values())

    # 3) conflicting identity (different IMDb id, same title/year) stays separate
    conflicting_work = {
        "url": f"{BASE_ZARD}/movie/verity-2026-remake/", "slug": "verity-2026-remake",
        "type": "movie", "title_en": "Verity", "title_fa": "وریتی دیگر",
        "year": 2026, "imdb_id": "tt9999999", "synopsis_short": "Different work.",
    }
    other_id = runner._persist(site_zard, conflicting_work)
    assert other_id != ids["verity"]
    original = store.title_by_id(ids["verity"])
    assert original["imdb_id"] == "tt1234567" and original["imdb_rating"] == 7.8
    other_work = store.title_by_id(other_id)
    assert other_work["imdb_id"] == "tt9999999" and other_work["synopsis_short"] == "Different work."
    assert other_work["title_fa"] == "وریتی دیگر"

    # 4) artwork: valid poster, invalid poster rejected, valid cached artwork is reused
    poster_row = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster'", (ids["verity"],)).fetchone()
    good_client = FakeClient(_png())
    image_info = media.fetch_image(good_client, poster_row["source_url"], "poster",
                                   f"{ids['verity']}-poster", settings, logger)
    assert image_info["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": ids["verity"],
                        "source_url": poster_row["source_url"], **image_info})
    saved_poster = settings.catalog / image_info["file_path"]
    assert saved_poster.is_file() and media.validate_image(saved_poster)[0] is True
    original_poster = saved_poster.read_bytes()
    cached = media.fetch_image(FakeClient(exc=RuntimeError("must not download")),
                               poster_row["source_url"], "poster",
                               f"{ids['verity']}-poster", settings, logger)
    assert cached["status"] == "ok" and cached["sha256"] == image_info["sha256"]
    assert saved_poster.read_bytes() == original_poster

    bad_poster = media.fetch_image(FakeClient(b"<html><body>no image</body></html>"),
                                   "https://img.test/dexter-poster.jpg", "poster",
                                   f"{ids['dexter']}-poster", settings, logger)
    assert bad_poster["status"] == "failed"
    store.upsert_asset({"kind": "poster", "title_id": ids["dexter"],
                        "source_url": "https://img.test/dexter-poster.jpg", **bad_poster})
    dexter_asset = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster'",
        (ids["dexter"],)).fetchone()
    assert dexter_asset["status"] == "failed"
    assert not (settings.catalog / "media" / "posters" / f"{ids['dexter']}-poster.webp").exists()
    fixed_poster = media.fetch_image(FakeClient(_png()), "https://img.test/dexter-poster.jpg",
                                     "poster", f"{ids['dexter']}-poster", settings, logger)
    assert fixed_poster["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": ids["dexter"],
                        "source_url": "https://img.test/dexter-poster.jpg", **fixed_poster})
    assert media.validate_image(settings.catalog / fixed_poster["file_path"])[0] is True

    # 5) trailers: valid real MP4, invalid HTML, interrupted operation + retry
    video = _fixture_video(tmp_path)
    movie_trailer = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ? AND status = 'pending'",
        (ids["verity"],)).fetchone()
    assert movie_trailer is not None
    valid_info = media.fetch_trailer(FakeClient(video), ids["verity"],
                                     movie_trailer["source_url"], settings, logger,
                                     source_page=movie_trailer["source_page"], kind="direct")
    assert valid_info["status"] == "ok"
    store.upsert_trailer({"title_id": ids["verity"], "source_url": movie_trailer["source_url"],
                          "kind": "direct", **valid_info})
    movie_trailer_path = settings.catalog / valid_info["file_path"]
    assert media.validate_video(settings, movie_trailer_path)["ok"] is True

    series_trailer = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ? AND status = 'pending'",
        (ids["dexter"],)).fetchone()
    invalid_info = media.fetch_trailer(FakeClient(b"<html><body>404</body></html>"),
                                       ids["dexter"], series_trailer["source_url"], settings,
                                       logger, source_page=series_trailer["source_page"],
                                       kind="direct")
    assert invalid_info["status"] == "failed"
    store.upsert_trailer({"title_id": ids["dexter"], "source_url": series_trailer["source_url"],
                          "kind": "direct", **invalid_info})
    assert store.title_by_id(ids["dexter"])["title_en"] == "Dexter"
    assert not (settings.catalog / "media" / "trailers" / f"{ids['dexter']}.mp4").exists()

    doc_trailer = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ?", (ids["doc_movie"],)).fetchone()
    real_compress = media.compress
    attempts = {"n": 0}

    def interrupted(settings_arg, raw, out, **kwargs):
        attempts["n"] += 1
        Path(out).write_bytes(b"partial compressed bytes")
        raise media.MediaError("simulated interruption")

    media.compress = interrupted
    original_limit = settings.trailer_max_output_mb
    settings.trailer_max_output_mb = 1 / (1024 * 1024)  # force >20MB conversion path
    try:
        interrupted_info = media.fetch_trailer(
            FakeClient(video), ids["doc_movie"], doc_trailer["source_url"], settings, logger,
            source_page=doc_trailer["source_page"], kind="direct")
    finally:
        media.compress = real_compress
        settings.trailer_max_output_mb = original_limit
    assert interrupted_info["status"] == "failed" and attempts["n"] == 2
    assert interrupted_info.get("error_kind") == "temporary"
    doc_meta = store.title_by_id(ids["doc_movie"])
    assert doc_meta["title_en"] == "The Documentary" and doc_meta["is_documentary"] == 1
    trailers_dir = settings.catalog / "media" / "trailers"
    assert not (trailers_dir / f"{ids['doc_movie']}.mp4").exists()
    assert not list(trailers_dir.glob(f".{ids['doc_movie']}-*.mp4"))
    retry_info = media.fetch_trailer(FakeClient(video), ids["doc_movie"],
                                     doc_trailer["source_url"], settings, logger,
                                     source_page=doc_trailer["source_page"], kind="direct")
    assert retry_info["status"] == "ok"
    store.upsert_trailer({"title_id": ids["doc_movie"], "source_url": doc_trailer["source_url"],
                          "kind": "direct", **retry_info})
    assert media.validate_video(settings, settings.catalog / retry_info["file_path"])["ok"] is True

    # 6) incomplete refresh preserves metadata, manual rating and validated media
    before_refresh = store.title_by_id(ids["verity"])
    partial = {
        "url": f"{BASE_F2M}/88003/verity-2026/", "slug": "verity-2026", "type": "movie",
        "title_en": "Verity", "title_fa": "", "year": 2026, "synopsis_short": "",
        "imdb_id": "", "mpaa_rating": "", "genres_fa": [],
    }
    assert runner._persist(site_f2m, partial) == ids["verity"]
    after_refresh = store.title_by_id(ids["verity"])
    for field in ("title_fa", "synopsis_short", "imdb_id", "imdb_rating", "genres",
                  "age_rating_norm", "age_rating_status"):
        assert after_refresh[field] == before_refresh[field]
    assert store.conn.execute("SELECT status, file_path FROM assets WHERE id = ?",
                              (poster_row["id"],)).fetchone()["status"] == "ok"
    assert store.conn.execute("SELECT status, file_path FROM trailers WHERE id = ?",
                              (movie_trailer["id"],)).fetchone()["status"] == "ok"

    # 7) repeat ingestion is stable and loses nothing
    before = {
        "titles": _count(store, "titles"), "sources": _count(store, "sources"),
        "assets": _count(store, "assets"), "trailers": _count(store, "trailers"),
        "warnings": _count(store, "content_warnings"),
        "ratings": _count(store, "title_age_ratings"), "links": _count(store, "links"),
    }
    snapshot = {key: dict(store.title_by_id(value)) for key, value in ids.items()}
    for key, site, result in (
        ("verity", site_f2m, verity), ("dexter", site_zard, dexter),
        ("doc_movie", site_zard, doc_movie), ("doc_series", site_zard, doc_series),
        ("no_guidance", site_f2m, no_guidance), ("unrated", site_f2m, unrated_film),
    ):
        assert runner._persist(site, dict(result)) == ids[key]
    after = {
        "titles": _count(store, "titles"), "sources": _count(store, "sources"),
        "assets": _count(store, "assets"), "trailers": _count(store, "trailers"),
        "warnings": _count(store, "content_warnings"),
        "ratings": _count(store, "title_age_ratings"), "links": _count(store, "links"),
    }
    assert after == before
    for key, value in ids.items():
        current = dict(store.title_by_id(value))
        for field in ("title_en", "title_fa", "year", "type", "is_documentary",
                      "imdb_id", "imdb_rating", "synopsis_short", "genres"):
            assert current[field] == snapshot[key][field]
    assert store.title_by_id(ids["doc_series"])["age_rating_manual"] == 1
    assert store.title_by_id(ids["verity"])["age_rating_norm"] == "PG-13"

    # 8) DB integrity and media consistency audit on the final state
    assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    assert store.conn.execute("PRAGMA foreign_key_check").fetchall() == []
    db_path = settings.db_path
    runner.close()
    report = audit.audit_media(db_path, settings.catalog)
    counts = report["counts"]
    assert counts["missing_files"] == 0
    assert counts["empty_files"] == 0
    assert counts["invalid_paths"] == 0
    assert counts["orphan_files"] == 0
    assert counts["temp_files"] == 0
    assert counts["shared_file_paths"] == 0
    assert counts["trailer_duplicate_titles"] == 0
    conn = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True)
    try:
        assert conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    finally:
        conn.close()
