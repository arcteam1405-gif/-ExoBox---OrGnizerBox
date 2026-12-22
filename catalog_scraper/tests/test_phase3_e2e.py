"""Phase 3 isolated end-to-end test with 30 explicit steps (Section 9)."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import logging
import threading
from pathlib import Path

from PIL import Image

from catalog_scraper import media, media_state, pipeline
from catalog_scraper.config import Settings
from catalog_scraper.http import GeoBlocked
from catalog_scraper.parsers import f2m, zard
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store
from conftest import fixture

BASE_F2M = "https://www.behnegar.top"
BASE_ZARD = "https://zardfilm.in"


class FakeClient:
    def __init__(self, data: bytes = b""):
        self.data = data
        self.calls = 0

    def download(self, url, dest, **kwargs):
        self.calls += 1
        Path(dest).write_bytes(self.data)
        return {"bytes": len(self.data), "content_type": "", "url": url}


def _png() -> bytes:
    buffer = io.BytesIO()
    Image.new("RGB", (60, 90), (30, 120, 180)).save(buffer, "PNG")
    return buffer.getvalue()


def _count(store, table, where="", params=()):
    sql = f"SELECT COUNT(*) FROM {table}" + (f" WHERE {where}" if where else "")
    return int(store.conn.execute(sql, params).fetchone()[0])


def _all_counts(store):
    return {t: _count(store, t) for t in
            ("titles", "sources", "versions", "links", "assets", "trailers", "subtitles",
             "title_people", "title_age_ratings", "content_warnings", "items_state", "errors")}


class _Worker:
    def __init__(self, settings, behavior):
        self.settings = settings
        self.behavior = behavior
        self.store = Store(settings, logging.getLogger("t3-e2e-worker"))

    def close(self):
        self.store.close()

    def _duplicate_of_other_site(self, site, url):
        return None

    def _fetch_season(self, site, url, title_id):
        return 0

    def _fetch_one(self, site, url, merge_into=None):
        action = self.behavior(site.key, url)
        if action == "geo":
            raise GeoBlocked("HTTP 451 unavailable for legal reasons")
        if action == "timeout":
            raise TimeoutError("request timed out after 30s")
        return {"title_en": "Fake persisted by worker"}


def test_phase3_isolated_e2e_30_steps(tmp_path, monkeypatch):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    logger = logging.getLogger("phase3-e2e")
    runner = Runner(settings, logger)
    store = runner.store
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")

    # 1) clean isolated database
    assert _count(store, "titles") == 0 and _count(store, "sources") == 0
    assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"

    # 2) movie with verified IMDb, age rating and warnings
    verity = f2m.parse_detail(fixture("f2m-detail.html"),
                              f"{BASE_F2M}/88003/verity-2026/", BASE_F2M)
    verity["imdb_id"] = "tt1234567"
    verity["imdb_rating"] = 7.5
    verity["mpaa_rating"] = "PG-13"
    verity["content_warnings"] = [
        {"category": "violence", "status": "present", "severity": "moderate"},
        {"category": "strong_language", "status": "present", "severity": "mild"},
    ]
    verity_id = runner._persist(site_f2m, copy.deepcopy(verity))
    movie = store.title_by_id(verity_id)
    assert movie["title_en"] == "Verity" and movie["year"] == 2026
    assert movie["imdb_id"] == "tt1234567" and movie["type"] == "movie"

    # 3) series
    dexter = zard.parse_detail(fixture("zard-series.html"),
                               f"{BASE_ZARD}/series/dexter/", BASE_ZARD)
    dexter["content_warnings"] = [
        {"category": "violence", "status": "present", "severity": "severe"},
    ]
    dexter_id = runner._persist(site_zard, copy.deepcopy(dexter))
    series = store.title_by_id(dexter_id)
    assert series["type"] == "series" and series["year"] == 2025
    assert series["title_en"] == "Dexter: Resurrection"

    # 4) documentary
    documentary = {
        "url": f"{BASE_ZARD}/movie/the-documentary-2024/", "slug": "the-documentary-2024",
        "type": "movie", "media_type": "movie", "is_documentary": 1,
        "title_en": "The Documentary", "title_fa": "مستند", "year": 2024,
        "countries": [], "languages": [], "genres_fa": ["مستند"], "genres_slug": ["documentary"],
        "synopsis_short": "A documentary.", "synopsis_full": "A documentary film.",
        "poster_url": "https://img.test/doc-poster.jpg",
        "banner_url": "https://img.test/doc-banner.jpg",
        "trailers": [{"url": "https://cdn.test/doc_trailer.mp4", "kind": "direct"}],
        "versions": [], "cast": [], "directors": [], "writers": [], "studios": [],
    }
    doc_id = runner._persist(site_zard, copy.deepcopy(documentary))
    assert store.title_by_id(doc_id)["is_documentary"] == 1
    assert store.title_by_id(doc_id)["type"] == "movie"

    # 5) second source attaches to the same canonical movie
    other_source = {
        "url": f"{BASE_ZARD}/movie/verity-2026/", "slug": "verity-2026", "type": "movie",
        "title_en": "Verity 2026", "title_fa": "", "year": 2026,
        "imdb_id": "tt1234567", "genres_fa": [], "synopsis_short": "",
        "age_badge_site": "",
    }
    merged = runner._persist(site_zard, copy.deepcopy(other_source))
    assert merged == verity_id
    assert _count(store, "sources", "title_id = ?", (verity_id,)) == 2
    assert store.title_by_id(verity_id)["title_en"] == "Verity"

    # 6) both qualities exist for the movie
    qualities = {row["quality"] for row in store.conn.execute(
        "SELECT quality FROM links WHERE title_id = ?", (verity_id,))}
    assert qualities == {480, 720}

    # 7) dubbed and subtitled versions are distinct identities
    audios = {row["audio"] for row in store.conn.execute(
        "SELECT audio FROM versions WHERE title_id = ?", (verity_id,))}
    assert {"dubbed_dual", "hardsub"} <= audios
    version_ids = {media_state.version_identity(verity_id, "dubbed_dual", None),
                   media_state.version_identity(verity_id, "hardsub", None)}
    assert len(version_ids) == 2

    # 8) a new season/episode for the series is added without a duplicate title
    link_before = _count(store, "links", "title_id = ?", (dexter_id,))
    dexter2 = copy.deepcopy(dexter)
    dexter2["versions"] = [{
        "audio": "hardsub", "label": "فصل ۳", "season": 3, "episodes_count": 1,
        "quality": "720", "encoder": "", "avg_size": "", "airing": True,
        "links": [{"url": "https://dl.test/dexter-s03e01-720.mkv", "quality": 720,
                   "season": 3, "episode": 1, "host": "dl.test", "ext": "mkv"}],
    }]
    assert runner._persist(site_zard, dexter2) == dexter_id
    assert _count(store, "links", "title_id = ?", (dexter_id,)) == link_before + 1
    assert _count(store, "links", "title_id = ? AND season = 3 AND episode = 1",
                  (dexter_id,)) == 1
    assert _count(store, "titles", "title_en = ?", ("Dexter: Resurrection",)) == 1

    # 9) a different source name with the same verified IMDb maps to the canonical id
    imdb_dup = {
        "url": f"{BASE_F2M}/99001/verity-reloaded/", "slug": "verity-reloaded",
        "type": "movie", "title_en": "Verity Reloaded", "title_fa": "", "year": 2026,
        "imdb_id": "tt1234567", "genres_fa": [], "synopsis_short": "",
    }
    assert runner._persist(site_f2m, copy.deepcopy(imdb_dup)) == verity_id
    assert _count(store, "titles", "imdb_id = ?", ("tt1234567",)) == 1
    assert _count(store, "sources", "title_id = ?", (verity_id,)) == 3

    # 10) manual age rating wins over conflicting source evidence
    store.set_manual_age_rating(verity_id, "R")
    badge_only = copy.deepcopy(other_source)
    badge_only["url"] = f"{BASE_ZARD}/movie/verity-badge/"
    badge_only["age_badge_site"] = "بالای 18 سال"
    assert runner._persist(site_zard, badge_only) == verity_id
    row = store.title_by_id(verity_id)
    assert row["age_rating_manual"] == 1 and row["age_rating_norm"] == "R"
    assert row["age_rating_conflict"] == 1

    # 11) warnings: present category and unknown category stay distinguishable
    warnings = store.effective_warnings(verity_id)
    assert warnings["violence"]["status"] == "present"
    assert warnings["violence"]["severity"] == "moderate"
    assert warnings["nudity"]["status"] == "unknown"
    assert all(item["status"] == "unknown"
               for item in store.effective_warnings(doc_id).values())

    # 12) valid artwork is accepted and stored
    poster_row = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster' LIMIT 1",
        (verity_id,)).fetchone()
    assert poster_row is not None
    img_info = media.fetch_image(FakeClient(_png()), poster_row["source_url"], "poster",
                                 f"{verity_id}-poster", settings, logger)
    assert img_info["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": verity_id,
                        "source_url": poster_row["source_url"], **img_info})
    kept_poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster' AND status = 'ok'",
        (verity_id,)).fetchone()
    assert kept_poster is not None and kept_poster["file_path"]
    assert (settings.catalog / kept_poster["file_path"]).exists() or Path(
        kept_poster["file_path"]).exists()
    # The series also gets a verified poster, so the combined artwork filter can match it.
    dexter_poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster' LIMIT 1",
        (dexter_id,)).fetchone()
    assert dexter_poster is not None
    dexter_img = media.fetch_image(FakeClient(_png()), dexter_poster["source_url"], "poster",
                                   f"{dexter_id}-poster", settings, logger)
    assert dexter_img["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": dexter_id,
                        "source_url": dexter_poster["source_url"], **dexter_img})

    # 13) invalid artwork is rejected without touching the valid poster
    banner_row = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'banner' LIMIT 1",
        (verity_id,)).fetchone()
    bad_img = media.fetch_image(FakeClient(b"<html><body>not an image</body></html>"),
                                banner_row["source_url"], "banner",
                                f"{verity_id}-banner-bad", settings, logger)
    assert bad_img["status"] == "failed"
    store.upsert_asset({"kind": "banner", "title_id": verity_id,
                        "source_url": banner_row["source_url"], **bad_img})
    assert _count(store, "assets",
                  "title_id = ? AND kind = 'poster' AND status = 'ok'", (verity_id,)) >= 1

    # 14) valid trailer (tools mocked because ffmpeg/ffprobe are not installed)
    trailer_row = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ? AND status = 'pending' LIMIT 1",
        (verity_id,)).fetchone()
    assert trailer_row is not None
    real_which, real_probe, real_compress = media.shutil.which, media.probe, media.compress
    try:
        media.shutil.which = lambda name: f"/fake/{name}"

        def fake_probe(settings_arg, path):
            if b"VALID" not in Path(path).read_bytes():
                raise media.MediaError("invalid data found")
            return {"duration": 30.0, "video_duration": 30.0, "width": 640,
                    "height": 360, "fps": 25.0}

        def fake_compress(settings_arg, raw, out, **kwargs):
            out.write_bytes(b"VALID-COMPRESSED")
            return {"bytes": 17, "crf": kwargs.get("crf", 29), "width": 640, "height": 360}

        media.probe = fake_probe
        media.compress = fake_compress
        info = media.fetch_trailer(FakeClient(b"VALID-RAW"), verity_id,
                                   trailer_row["source_url"], settings, logger,
                                   source_page=trailer_row["source_page"],
                                   kind=trailer_row["kind"])
        assert info["status"] == "ok"
        store.upsert_trailer({"title_id": verity_id,
                              "source_url": trailer_row["source_url"],
                              "kind": trailer_row["kind"], **info})
        ok_trailer = store.conn.execute(
            "SELECT * FROM trailers WHERE title_id = ? AND status = 'ok'",
            (verity_id,)).fetchone()
        assert ok_trailer is not None and ok_trailer["file_path"]

        # 15) invalid trailer fails only the trailer, not the title
        bad_trailer = media.fetch_trailer(
            FakeClient(b"<html><body>404</body></html>"), doc_id,
            "https://cdn.test/doc_trailer.mp4", settings, logger, kind="direct")
        assert bad_trailer["status"] == "failed"
        store.upsert_trailer({"title_id": doc_id,
                              "source_url": "https://cdn.test/doc_trailer.mp4",
                              "kind": "direct", **bad_trailer})
        assert store.title_by_id(doc_id)["title_en"] == "The Documentary"
    finally:
        media.shutil.which, media.probe, media.compress = real_which, real_probe, real_compress

    # 16) timeout on one queued item is temporary and does not create a title
    setup = Store(settings, logging.getLogger("t3-setup"))
    setup.queue_urls("f2m", [("https://f2m.test/timeout-item", "detail")])
    setup.close()
    titles_before = _count(store, "titles")

    def timeout_behavior(site_key, url):
        return "timeout"

    def make_timeout_worker(settings_, logger_, captcha_mode_):
        return _Worker(settings_, timeout_behavior)

    monkeypatch.setattr(pipeline, "_new_runner", make_timeout_worker)
    pipeline._fetch_site(site_f2m, settings, logger, "local", 1, pipeline.Counters(),
                         0.0, threading.Event())
    timeout_row = store.conn.execute(
        "SELECT * FROM items_state WHERE site = 'f2m' AND url = 'https://f2m.test/timeout-item'"
    ).fetchone()
    assert timeout_row["status"] == "discovered" and timeout_row["attempts"] == 1
    timeout_error = store.conn.execute(
        "SELECT * FROM errors WHERE site = 'f2m' AND url = 'https://f2m.test/timeout-item'"
    ).fetchone()
    assert timeout_error is not None and timeout_error["kind"] == "temporary"
    assert _count(store, "titles") == titles_before

    # 17) HTTP 451 pauses only the affected source
    setup = Store(settings, logging.getLogger("t3-setup2"))
    setup.queue_urls("f2m", [("https://f2m.test/geo-item", "detail")])
    setup.queue_urls("zard", [("https://zard.test/ok-item", "detail")])
    setup.close()

    def geo_behavior(site_key, url):
        return "geo" if site_key == "f2m" else "ok"

    def make_geo_worker(settings_, logger_, captcha_mode_):
        return _Worker(settings_, geo_behavior)

    monkeypatch.setattr(pipeline, "_new_runner", make_geo_worker)
    counters = pipeline.Counters()
    pipeline._fetch_site(site_f2m, settings, logger, "local", 5, counters, 0.0,
                         threading.Event())
    assert "f2m" in counters.data["blocked"]
    geo_row = store.conn.execute(
        "SELECT * FROM items_state WHERE site = 'f2m' AND url = 'https://f2m.test/geo-item'"
    ).fetchone()
    assert geo_row["status"] == "discovered" and "geo blocked" in (geo_row["reason"] or "")
    geo_error = store.conn.execute(
        "SELECT * FROM errors WHERE site = 'f2m' AND url = 'https://f2m.test/geo-item'"
    ).fetchone()
    assert geo_error is not None and geo_error["message"].startswith("GEO_BLOCKED")
    assert "zard" not in counters.data["blocked"]

    # 18) unaffected source continues and is parsed
    pipeline._fetch_site(site_zard, settings, logger, "local", 5, counters, 0.0,
                         threading.Event())
    ok_row = store.conn.execute(
        "SELECT * FROM items_state WHERE site = 'zard' AND url = 'https://zard.test/ok-item'"
    ).fetchone()
    assert ok_row["status"] == "parsed"

    # 19) interrupted sync rolls back completely (no partial title rows)
    interrupted = {
        "url": f"{BASE_F2M}/99002/interrupted-movie/", "slug": "interrupted-movie",
        "type": "movie", "title_en": "Interrupted Movie", "title_fa": "فیلم نیمه‌کاره",
        "year": 2023, "genres_fa": ["درام"], "poster_url": "https://img.test/int.jpg",
        "trailers": [{"url": "https://cdn.test/int.mp4", "kind": "direct"}],
        "versions": [{
            "audio": "hardsub", "label": "زیرنویس", "season": None, "quality": "720",
            "links": [{"url": "https://dl.test/interrupted-720.mkv", "quality": 720,
                       "season": None, "episode": None, "host": "dl.test", "ext": "mkv"}],
        }],
    }
    titles_before = _count(store, "titles")
    sources_before = _count(store, "sources")
    original_upsert_link = store.upsert_link

    def fail_mid_sync(*args, **kwargs):
        raise RuntimeError("network drop during save")

    store.upsert_link = fail_mid_sync
    try:
        try:
            runner._persist(site_f2m, copy.deepcopy(interrupted))
            assert False, "persist should have failed"
        except RuntimeError as exc:
            assert "network drop" in str(exc)
    finally:
        store.upsert_link = original_upsert_link
    assert _count(store, "titles") == titles_before
    assert _count(store, "sources") == sources_before

    # 20) resume after interruption succeeds with a valid title and link
    interrupted_id = runner._persist(site_f2m, copy.deepcopy(interrupted))
    assert store.title_by_id(interrupted_id)["title_en"] == "Interrupted Movie"
    assert _count(store, "links", "title_id = ?", (interrupted_id,)) == 1

    # 21) disconnected drive: state is explicit, no automatic redownload/deletion
    drive = tmp_path / "drive"
    drive.mkdir()
    media_file = drive / "episode01.mkv"
    media_file.write_bytes(b"valid-episode-data")
    disconnected = media_state.classify_media(media_file, root=drive, drive_connected=False)
    assert disconnected["state"] == media_state.STATE_DISCONNECTED
    assert disconnected["auto_redownload"] is False and disconnected["keep_reference"] is True
    assert media_state.download_action(disconnected["state"], explicit_request=True) == \
        "keep_reference_no_action"
    assert media_file.exists()

    # 22) reconnected drive: file verifies and is not downloaded again
    reconnected = media_state.classify_media(
        media_file, root=drive, drive_connected=True,
        expected_sha256=hashlib.sha256(media_file.read_bytes()).hexdigest(),
        probe=lambda p: {"ok": True})
    assert reconnected["state"] == media_state.STATE_VERIFIED
    calls = []
    result = media_state.run_locked_download(media_file, lambda p: calls.append(p))
    assert result["downloaded"] is False and calls == []

    # 23) three repeated imports: same IDs, same counts
    snapshot = _all_counts(store)
    ids_before = {row["id"] for row in store.conn.execute("SELECT id FROM titles")}
    for _ in range(3):
        assert runner._persist(site_f2m, copy.deepcopy(verity)) == verity_id
        assert runner._persist(site_zard, copy.deepcopy(dexter)) == dexter_id
        assert runner._persist(site_zard, copy.deepcopy(documentary)) == doc_id
        assert runner._persist(site_zard, copy.deepcopy(other_source)) == verity_id
    assert _all_counts(store) == snapshot
    assert {row["id"] for row in store.conn.execute("SELECT id FROM titles")} == ids_before

    # 24) no duplicate titles and no duplicate verified IDs
    assert _count(store, "titles") == 4
    assert _count(store, "titles", "imdb_id = 'tt1234567'") == 1
    assert store.search_titles(q="verity")["total"] == 1

    # 25) stats match explicit table counts
    stats = store.stats()
    assert stats["titles"] == _count(store, "titles") == 4
    assert stats["series"] == 1 and stats["movies"] == 3
    assert stats["sources"] == _count(store, "sources")
    assert stats["links"] == _count(store, "links")
    assert stats["links"] == _count(store, "links", "title_id = ?", (verity_id,)) + \
        _count(store, "links", "title_id = ?", (dexter_id,)) + \
        _count(store, "links", "title_id = ?", (interrupted_id,))

    # 26) Persian search with Arabic/Persian letter and ZWNJ variants
    assert store.search_titles(q="وریتی")["items"][0]["id"] == verity_id
    assert store.search_titles(q="وريتى")["items"][0]["id"] == verity_id
    assert store.search_titles(q="دکستر")["items"][0]["id"] == dexter_id
    assert store.search_titles(q="دکستر: رستاخیز")["total"] == 1
    assert store.search_titles(q="مستند")["total"] == 1

    # 27) English search is case-insensitive and punctuation-tolerant
    assert store.search_titles(q="VERITY")["items"][0]["id"] == verity_id
    assert store.search_titles(q="dexter resurrection")["items"][0]["id"] == dexter_id
    assert store.search_titles(q="the-documentary")["items"][0]["id"] == doc_id

    # 28) combined filters and pagination are correct and stable
    combo = store.search_titles(type="series", source="zard", age_status="rated",
                                warning_category="violence", warning_status="present",
                                has_download=True, has_poster=True, sort="title_asc")
    assert combo["total"] == 1 and combo["items"][0]["id"] == dexter_id
    page1 = store.search_titles(limit=2, page=1, sort="title_asc")
    page2 = store.search_titles(limit=2, page=2, sort="title_asc")
    all_ids = [r["id"] for r in page1["items"] + page2["items"]]
    assert page1["total"] == 4 and page1["pages"] == 2
    assert len(all_ids) == 4 and len(set(all_ids)) == 4
    assert store.search_titles(q="no-such-title")["total"] == 0

    # 29) database integrity and foreign keys remain valid
    assert store.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    assert store.conn.execute("PRAGMA foreign_key_check").fetchall() == []
    for table in ("sources", "versions", "links", "assets", "trailers", "subtitles",
                  "title_people", "title_age_ratings", "content_warnings"):
        orphans = int(store.conn.execute(
            f"SELECT COUNT(*) FROM {table} WHERE title_id IS NOT NULL "
            "AND title_id <> '' AND title_id NOT IN (SELECT id FROM titles)"
        ).fetchone()[0])
        assert orphans == 0, table
    final_links = _count(store, "links", "title_id = ?", (verity_id,))

    # 30) restart persistence: reopen the same catalog and verify data stays
    runner.close()
    settings2 = Settings(catalog_dir=settings.catalog, state_dir=settings.state)
    settings2.load_sites()
    reopened = Store(settings2, logging.getLogger("phase3-e2e-restart"))
    assert reopened.title_by_id(verity_id)["imdb_id"] == "tt1234567"
    assert reopened.title_by_id(dexter_id)["type"] == "series"
    assert reopened.title_by_id(doc_id)["is_documentary"] == 1
    assert _count(reopened, "titles") == 4
    assert _count(reopened, "links", "title_id = ?", (verity_id,)) == final_links
    assert reopened.conn.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
    reopened.close()
