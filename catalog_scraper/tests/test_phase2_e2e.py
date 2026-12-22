"""Phase 2 end-to-end ingestion test with isolated temp DB and media folder."""

from __future__ import annotations

import io
import json
import logging
from pathlib import Path

from PIL import Image

from catalog_scraper import media
from catalog_scraper.config import Settings
from catalog_scraper.parsers import f2m, zard
from catalog_scraper.runner import Runner
from conftest import fixture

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
    Image.new("RGB", (60, 90), (20, 90, 160)).save(buffer, "PNG")
    return buffer.getvalue()


def _count(store, table: str, where: str = "", params: tuple = ()) -> int:
    sql = f"SELECT COUNT(*) FROM {table}" + (f" WHERE {where}" if where else "")
    return int(store.conn.execute(sql, params).fetchone()[0])


def test_phase2_ingestion_end_to_end(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    logger = logging.getLogger("phase2-e2e")
    runner = Runner(settings, logger)
    store = runner.store
    site_f2m = settings.site("f2m")
    site_zard = settings.site("zard")

    # --- normal movie, rated, with warning and trailer candidate ---
    verity = f2m.parse_detail(fixture("f2m-detail.html"), f"{BASE_F2M}/88003/verity-2026/", BASE_F2M)
    verity["mpaa_rating"] = "PG-13"
    verity["content_warnings"] = [
        {"category": "violence", "status": "present", "severity": "moderate"},
        {"category": "strong_language", "status": "present", "severity": "mild"},
    ]
    # --- series with badge and warning ---
    dexter = zard.parse_detail(fixture("zard-series.html"), f"{BASE_ZARD}/series/dexter/", BASE_ZARD)
    dexter["content_warnings"] = [
        {"category": "violence", "status": "present", "severity": "severe"},
    ]
    # --- documentary with no guidance ---
    documentary = {
        "url": f"{BASE_ZARD}/movie/the-documentary-2024/", "slug": "the-documentary-2024",
        "type": "movie", "media_type": "movie", "is_documentary": 1,
        "title_en": "The Documentary", "title_fa": "مستند", "year": 2024, "countries": [],
        "languages": [], "genres_fa": ["مستند"], "genres_slug": ["documentary"],
        "synopsis_short": "A documentary.", "synopsis_full": "A documentary film.",
        "poster_url": "https://img.test/doc-poster.jpg",
        "banner_url": "https://img.test/doc-banner.jpg",
        "trailers": [{"url": "https://cdn.test/doc_trailer.mp4", "kind": "direct"}],
        "versions": [], "cast": [], "directors": [], "writers": [], "studios": [],
    }
    no_guidance = {
        "url": f"{BASE_F2M}/99001/no-guidance-2024/", "slug": "no-guidance-2024",
        "type": "movie", "media_type": "movie",
        "title_en": "No Guidance", "title_fa": "بدون راهنما", "year": 2024,
        "countries": [], "languages": [], "genres_fa": ["درام"], "genres_slug": ["drama"],
        "synopsis_short": "", "synopsis_full": "", "versions": [], "cast": [],
        "directors": [], "writers": [], "studios": [],
    }

    ids = {}
    for key, site, result in (
        ("verity", site_f2m, verity),
        ("dexter", site_zard, dexter),
        ("documentary", site_zard, documentary),
        ("no_guidance", site_f2m, no_guidance),
    ):
        ids[key] = runner._persist(site, dict(result))

    # 1) stable identity and merge of a second, incomplete source into Verity
    manual_title = ids["verity"]
    store.set_manual_age_rating(manual_title, "R")
    other_source = {
        "url": f"{BASE_ZARD}/movie/verity-2026/", "slug": "verity-2026", "type": "movie",
        "title_en": "Verity", "title_fa": "", "year": 2026, "genres_fa": [],
        "synopsis_short": "", "synopsis_full": "",
        "age_badge_site": "بالای 18 سال",
    }
    merged_id = runner._persist(site_zard, other_source)
    assert merged_id == ids["verity"]
    row = store.title_by_id(ids["verity"])
    assert row["title_fa"] == "وریتی"
    assert row["synopsis_short"] == verity["synopsis_short"]
    assert json.loads(row["genres"]) if row["genres"] else True
    assert row["age_rating_manual"] == 1 and row["age_rating_norm"] == "R"
    assert row["age_rating_conflict"] == 1
    assert _count(store, "sources", "title_id = ?", (ids["verity"],)) == 2
    assert _count(store, "title_age_ratings", "title_id = ?", (ids["verity"],)) == 3

    # 2) warnings and absence of guidance are independent from age
    verity_warnings = store.effective_warnings(ids["verity"])
    assert verity_warnings["violence"]["severity"] == "moderate"
    assert verity_warnings["strong_language"]["severity"] == "mild"
    assert verity_warnings["nudity"]["status"] == "unknown"
    doc_warnings = store.effective_warnings(ids["documentary"])
    assert all(item["status"] == "unknown" for item in doc_warnings.values())
    assert store.title_by_id(ids["documentary"])["is_documentary"] == 1
    assert store.title_by_id(ids["no_guidance"])["age_rating_status"] in ("", None)
    assert all(item["status"] == "unknown"
               for item in store.effective_warnings(ids["no_guidance"]).values())
    assert store.title_by_id(ids["verity"])["is_documentary"] in (0, None)
    assert store.title_by_id(ids["dexter"])["type"] == "series"

    # 3) scraped trailers are pending, never downloaded/validated by scraping
    for trailer in store.conn.execute("SELECT * FROM trailers WHERE title_id = ?",
                                      (ids["verity"],)).fetchall():
        assert trailer["status"] in ("pending", "external_only")
        assert not trailer["file_path"]

    # 4) valid artwork download updates DB, then re-import does not reset ok or duplicate
    poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster'", (ids["verity"],)).fetchone()
    assert poster is not None
    img_info = media.fetch_image(FakeClient(_png()), poster["source_url"], "poster",
                                 f"{ids['verity']}-poster", settings, logger)
    assert img_info["status"] == "ok"
    store.upsert_asset({"kind": "poster", "title_id": ids["verity"],
                        "source_url": poster["source_url"], **img_info})
    ok_poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster'", (ids["verity"],)).fetchone()
    assert ok_poster["status"] == "ok" and ok_poster["file_path"]

    # 5) valid trailer download (mocked tools) then re-import preserves validated state
    trailer_row = store.conn.execute(
        "SELECT * FROM trailers WHERE title_id = ? AND status = 'pending' LIMIT 1",
        (ids["verity"],)).fetchone()
    assert trailer_row is not None
    real_which = media.shutil.which
    real_probe = media.probe
    real_compress = media.compress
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
        trailer_info = media.fetch_trailer(FakeClient(b"VALID-RAW"), ids["verity"],
                                           trailer_row["source_url"], settings, logger,
                                           source_page=trailer_row["source_page"],
                                           kind=trailer_row["kind"])
        assert trailer_info["status"] == "ok"
        store.upsert_trailer({"title_id": ids["verity"], "source_url": trailer_row["source_url"],
                              "kind": trailer_row["kind"], **trailer_info})
        # 6) invalid trailer does not invalidate the title
        invalid_info = media.fetch_trailer(FakeClient(b"<html><body>404</body></html>"),
                                           ids["documentary"], "https://cdn.test/doc_trailer.mp4",
                                           settings, logger, kind="direct")
        assert invalid_info["status"] == "failed"
        store.upsert_trailer({"title_id": ids["documentary"], "source_url": "https://cdn.test/doc_trailer.mp4",
                              "kind": "direct", **invalid_info})
    finally:
        media.shutil.which = real_which
        media.probe = real_probe
        media.compress = real_compress
    doc = store.title_by_id(ids["documentary"])
    assert doc["title_en"] == "The Documentary" and doc["is_documentary"] == 1
    assert _count(store, "sources", "title_id = ?", (ids["documentary"],)) == 1
    row_ok = store.conn.execute("SELECT * FROM trailers WHERE id = ?",
                                (trailer_row["id"],)).fetchone()
    assert row_ok["status"] == "ok" and row_ok["file_path"]

    # 7) complete second ingestion: no duplicates, no resets, metadata stable
    before = {
        "titles": _count(store, "titles"), "sources": _count(store, "sources"),
        "assets": _count(store, "assets"), "trailers": _count(store, "trailers"),
        "warnings": _count(store, "content_warnings"),
        "ratings": _count(store, "title_age_ratings"),
        "links": _count(store, "links"),
    }
    snapshot = store.title_by_id(ids["verity"])
    for key, site, result in (
        ("verity", site_f2m, verity),
        ("dexter", site_zard, dexter),
        ("documentary", site_zard, documentary),
        ("no_guidance", site_f2m, no_guidance),
    ):
        again = runner._persist(site, dict(result))
        assert again == ids[key]
    after = {
        "titles": _count(store, "titles"), "sources": _count(store, "sources"),
        "assets": _count(store, "assets"), "trailers": _count(store, "trailers"),
        "warnings": _count(store, "content_warnings"),
        "ratings": _count(store, "title_age_ratings"),
        "links": _count(store, "links"),
    }
    assert after == before
    assert store.title_by_id(ids["verity"])["synopsis_short"] == snapshot["synopsis_short"]
    assert store.title_by_id(ids["verity"])["age_rating_manual"] == 1
    kept_trailer = store.conn.execute("SELECT * FROM trailers WHERE id = ?",
                                      (trailer_row["id"],)).fetchone()
    assert kept_trailer["status"] == "ok" and kept_trailer["file_path"]
    kept_poster = store.conn.execute(
        "SELECT * FROM assets WHERE title_id = ? AND kind = 'poster'", (ids["verity"],)).fetchone()
    assert kept_poster["status"] == "ok" and kept_poster["file_path"]
    runner.close()
