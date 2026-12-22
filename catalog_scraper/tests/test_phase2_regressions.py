"""Phase 2 regression tests: age ratings, warnings, metadata, media, trailers, locks."""

from __future__ import annotations

import errno
import io
import logging
import os
import stat
import sys
import threading
import time
from pathlib import Path

import pytest
from PIL import Image

from catalog_scraper import integrity, media
from catalog_scraper.age_rating import (extract_content_warnings, parse_age_rating,
                                        parse_warning_item, resolve_age_rating)
from catalog_scraper.config import Settings
from catalog_scraper.http import Blocked, HttpError, classify_error
from catalog_scraper.metadata import normalize_genres
from catalog_scraper.parsers import f2m, zard
from catalog_scraper.parsers.common import extract_age_label, find_trailers, soup_of
from catalog_scraper.people import merge_people
from catalog_scraper.store import SCHEMA_VERSION, Store
from conftest import fixture

BASE_ZARD = "https://zardfilm.in"


def _store(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger("test"))
    return settings, store


def _title(store, en="Test", year=2024, kind="movie"):
    return store.upsert_title({"type": kind, "title_en": en, "title_en_norm": en.lower(),
                               "year": year, "title_fa": "تست"})


def _img_bytes(fmt="PNG", size=(80, 120)) -> bytes:
    buffer = io.BytesIO()
    Image.new("RGB", size, (120, 80, 40)).save(buffer, fmt)
    return buffer.getvalue()


class FakeClient:
    def __init__(self, data: bytes = b"", exc: Exception | None = None, delay: float = 0.0):
        self.data = data
        self.exc = exc
        self.delay = delay
        self.calls = 0

    def download(self, url, dest, **kwargs):
        self.calls += 1
        if self.delay:
            time.sleep(self.delay)
        if self.exc is not None:
            raise self.exc
        Path(dest).write_bytes(self.data)
        return {"bytes": len(self.data), "content_type": "", "url": url}


# ---------------------------------------------------------------------------
# 2.1 age ratings
# ---------------------------------------------------------------------------

@pytest.mark.parametrize("raw,expected", [
    ("G", ("G", "MPAA", "US", None, "rated")),
    ("PG", ("PG", "MPAA", "US", None, "rated")),
    ("PG-13", ("PG-13", "MPAA", "US", None, "rated")),
    ("R", ("R", "MPAA", "US", None, "rated")),
    ("NC-17", ("NC-17", "MPAA", "US", None, "rated")),
])
def test_movie_rating_classifications(raw, expected):
    record = parse_age_rating(raw, source="f2m")
    assert (record["normalized"], record["system"], record["country"], record["min_age"],
            record["status"]) == expected
    assert record["raw_value"] == raw and record["source_site"] == "f2m"


@pytest.mark.parametrize("raw", ["TV-Y", "TV-Y7", "TV-G", "TV-PG", "TV-14", "TV-MA"])
def test_tv_rating_classifications(raw):
    record = parse_age_rating(raw)
    assert record["normalized"] == raw
    assert record["system"] == "TV" and record["country"] == "US"
    assert record["min_age"] is None and record["status"] == "rated"


@pytest.mark.parametrize("raw,raw_expected,norm,age", [
    ("بالای ۱۸ سال", "بالای ۱۸ سال", "18+", 18),
    ("بالای 12 سال", "بالای 12 سال", "12+", 12),
    ("رده سنی: +18", "رده سنی: +18", "18+", 18),
])
def test_persian_and_numeric_age_labels(raw, raw_expected, norm, age):
    record = parse_age_rating(raw)
    assert record["raw_value"] == raw_expected
    assert record["normalized"] == norm and record["min_age"] == age
    assert record["normalized"] != "UNKNOWN"


def test_all_age_systems_and_not_rated_unrated():
    assert parse_age_rating("U")["system"] == "BBFC"
    assert parse_age_rating("12A")["min_age"] == 12
    assert parse_age_rating("15")["system"] == "BBFC"
    assert parse_age_rating("16+")["min_age"] == 16
    assert parse_age_rating("18+")["system"] == "numeric"
    assert parse_age_rating("Not Rated")["status"] == "unrated"
    assert parse_age_rating("Unrated")["normalized"] == "UNRATED"
    assert parse_age_rating("مناسب همه سنین")["normalized"] == "ALL"
    assert parse_age_rating("مناسب همه سنین")["min_age"] is None


def test_missing_unknown_and_invalid_values_are_explicit():
    missing = parse_age_rating("")
    assert missing["status"] == "missing" and missing["normalized"] == ""
    unknown = parse_age_rating("weird-label")
    assert unknown["status"] == "unknown" and unknown["normalized"] == "UNKNOWN"
    assert unknown["raw_value"] == "weird-label"
    assert extract_age_label("+ garbage") == ""
    assert extract_age_label("رده سنی: PG-13") == "PG-13"


def test_age_rating_conflict_manual_override_and_refresh(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = _title(store)
    store.add_age_rating(title_id, "PG-13", source_site="f2m", source_url="https://f2m/1")
    store.add_age_rating(title_id, "بالای 18 سال", source_site="zard", source_url="https://zard/1")
    row = store.title_by_id(title_id)
    assert row["age_rating_conflict"] == 1
    assert row["age_rating_norm"] in ("PG-13", "18+")
    assert len(store.get_age_ratings(title_id)) == 2

    store.set_manual_age_rating(title_id, "R")
    row = store.title_by_id(title_id)
    assert row["age_rating_norm"] == "R" and row["age_rating_manual"] == 1
    assert row["age_rating_source"] == "manual"

    # Repeat refresh from sources and incomplete empty refresh must not overwrite manual.
    store.add_age_rating(title_id, "PG-13", source_site="f2m", source_url="https://f2m/1")
    store.add_age_rating(title_id, "", source_site="zard")
    store.upsert_title({"type": "movie", "title_en_norm": "test", "age_rating_norm": "G",
                        "age_rating_raw": "G", "age_rating_manual": 0})
    row = store.title_by_id(title_id)
    assert row["age_rating_norm"] == "R" and row["age_rating_manual"] == 1
    assert len(store.get_age_ratings(title_id)) == 3
    store.close()


def test_zard_age_badge_and_mpaa_extraction():
    movie = zard.parse_detail(fixture("zard-movie.html"), BASE_ZARD + "/movie/clayface-2026/", BASE_ZARD)
    assert movie["age_badge_site"] == "بالای 18 سال"
    assert movie["mpaa_rating"] == ""
    synthetic = zard.parse_detail(fixture("zard-detail-synthetic.html"),
                                  BASE_ZARD + "/movie/drummer-boy-2026/", BASE_ZARD)
    assert synthetic["age_badge_site"].startswith("+18")
    assert synthetic["mpaa_rating"] == "PG-13"
    # Invalid markup with only "+" must not invent an age.
    html = ("<html><body><span class='zh-age-i'>+</span><span class='zh-fk'>رده سنی</span>"
            "<span class='zh-fv'></span><h1>X</h1></body></html>")
    data = zard.parse_detail(html, BASE_ZARD + "/movie/x/", BASE_ZARD)
    assert data["age_badge_site"] == "" and data["mpaa_rating"] == ""


def test_f2m_age_label_extraction():
    html = ("<html><body><h1 class='entry-title'>Test 2024</h1><div id='post-intro'>"
            "رده سنی: TV-14 <span>IMDb</span></div></body></html>")
    data = f2m.parse_detail(html, "https://www.behnegar.top/movie/x/", "https://www.behnegar.top")
    assert data["mpaa_rating"] == "TV-14"


# ---------------------------------------------------------------------------
# 2.2 content warnings
# ---------------------------------------------------------------------------

def test_warning_absence_vs_missing_and_independence(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = _title(store)
    # age rating only, no warnings
    store.add_age_rating(title_id, "R", source_site="f2m")
    effective = store.effective_warnings(title_id)
    assert effective["violence"]["status"] == "unknown"
    assert effective["sexual_content"]["status"] == "unknown"
    assert store.get_content_warnings(title_id) == []
    # explicit absence is preserved and differs from missing
    store.add_content_warning(title_id, "violence", "absent", "none", source_site="f2m")
    effective = store.effective_warnings(title_id)
    assert effective["violence"]["status"] == "absent"
    assert effective["gore"]["status"] == "unknown"
    store.close()


def test_warnings_without_age_rating_and_multiple_severities(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = _title(store)
    store.add_warnings(title_id, [
        {"category": "violence", "status": "present", "severity": "severe"},
        {"category": "strong_language", "status": "present", "severity": "mild"},
        {"category": "drugs", "status": "present", "severity": "unknown"},
    ], source_site="f2m")
    row = store.title_by_id(title_id)
    assert row["age_rating_status"] in ("", None)
    effective = store.effective_warnings(title_id)
    assert effective["violence"]["severity"] == "severe"
    assert effective["strong_language"]["severity"] == "mild"
    assert effective["drugs"]["severity"] == "unknown"
    store.close()


def test_conflicting_warnings_manual_and_incomplete_refresh(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = _title(store)
    store.add_content_warning(title_id, "nudity", "present", "moderate", source_site="f2m",
                              evidence="source A")
    store.add_content_warning(title_id, "nudity", "absent", "none", source_site="zard",
                              evidence="source B")
    effective = store.effective_warnings(title_id)["nudity"]
    assert effective["conflict"] == 1 and effective["status"] == "present"
    assert len(store.get_content_warnings(title_id)) == 2

    # Incomplete refresh (unknown) must not erase reliable present data.
    store.add_content_warning(title_id, "nudity", "unknown", "unknown", source_site="f2m")
    effective = store.effective_warnings(title_id)["nudity"]
    assert effective["status"] == "present" and effective["severity"] == "moderate"

    # Manual correction wins and survives parser refresh.
    store.add_content_warning(title_id, "nudity", "absent", "none", source_site="f2m",
                              manual=True)
    store.add_content_warning(title_id, "nudity", "present", "severe", source_site="f2m")
    effective = store.effective_warnings(title_id)["nudity"]
    assert effective["manual"] == 1 and effective["status"] == "absent"
    with pytest.raises(ValueError):
        store.add_content_warning(title_id, "not-a-category", "present")
    store.close()


def test_persian_and_english_warning_labels():
    item_en = parse_warning_item("Violence severe")
    assert item_en["category"] == "violence" and item_en["severity"] == "severe"
    item_fa = parse_warning_item("خشونت شدید")
    assert item_fa["category"] == "violence" and item_fa["severity"] == "severe"
    item_fa2 = parse_warning_item("فحاشی خفیف")
    assert item_fa2["category"] == "strong_language" and item_fa2["severity"] == "mild"
    soup = soup_of(
        "<html><body><div class='content-warning' data-status='present'>"
        "Violence moderate, Nudity mild</div>"
        "<div class='content-warning' data-content-warning='strong language' "
        "data-status='absent' data-severity='none'></div>"
        "<p>Content warning: alcohol mild</p></body></html>"
    )
    found = extract_content_warnings(soup, soup.get_text(" "))
    by_cat = {item["category"]: item for item in found}
    assert by_cat["violence"]["severity"] == "moderate"
    assert by_cat["nudity"]["status"] == "present"
    assert by_cat["strong_language"]["status"] == "absent"
    assert by_cat["alcohol"]["severity"] == "mild"


# ---------------------------------------------------------------------------
# 2.3 metadata accuracy
# ---------------------------------------------------------------------------

def test_empty_refresh_does_not_overwrite_and_repeat_is_stable(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = store.upsert_title({
        "type": "movie", "title_en": "Verity", "title_en_norm": "verity", "year": 2026,
        "title_fa": "وريتي", "synopsis_short": "خلاصه معتبر", "genres": ["درام", "درام"],
        "imdb_id": "tt1234567", "directors": ["Christopher Nolan", "Christopher Nolan"],
    })
    store.upsert_title({"type": "movie", "title_en_norm": "verity", "title_fa": "",
                        "synopsis_short": "", "genres": [], "imdb_id": "", "directors": []})
    row = store.title_by_id(title_id)
    assert row["title_fa"] == "وریتی"  # Arabic yeh/kaf unified
    assert row["synopsis_short"] == "خلاصه معتبر"
    assert len(__import__("json").loads(row["genres"])) == 1
    assert len(__import__("json").loads(row["directors"])) == 1
    assert row["imdb_id"] == "tt1234567"
    snapshot = dict(row)
    store.upsert_title({"type": "movie", "title_en": "Verity", "title_en_norm": "verity",
                        "year": 2026, "title_fa": "وریتی", "synopsis_short": "خلاصه معتبر",
                        "genres": ["درام"], "imdb_id": "tt1234567",
                        "directors": ["Christopher Nolan"]})
    again = store.title_by_id(title_id)
    assert {k: again[k] for k in ("title_fa", "synopsis_short", "genres", "imdb_id",
                                  "directors", "year")} == {
        k: snapshot[k] for k in ("title_fa", "synopsis_short", "genres", "imdb_id",
                                 "directors", "year")}
    store.close()


def test_html_fragments_invalid_imdb_year_and_duplicates(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = store.upsert_title({
        "type": "movie", "title_en": "Clean <b>Me</b>", "title_en_norm": "clean me",
        "year": 1800, "synopsis_full": "<p>Hello &amp; <i>World</i></p>",
        "imdb_id": "tt123", "genres": ["علمي تخيلي", "علمی تخیلی", "درام"],
        "directors": ["A ي", "A ی"],
    })
    row = store.title_by_id(title_id)
    assert row["year"] is None
    assert row["synopsis_full"] == "Hello & World"
    assert row["imdb_id"] in (None, "")
    genres = __import__("json").loads(row["genres"])
    assert len(genres) == len(set(genres))
    assert normalize_genres(["درام", "درام"]) == ["درام"]
    people = merge_people([
        {"name_en": "Tom Hanks", "name_en_norm": "tom hanks", "role_type": "actor"},
        {"name_en": "Tom Hanks", "name_en_norm": "tom hanks", "role_type": "actor"},
    ])
    assert len(people) == 1
    store.close()


def test_find_title_does_not_attach_source_to_other_year(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = store.upsert_title({"type": "movie", "title_en": "Dune",
                                   "title_en_norm": "dune", "year": 2021})
    assert store.find_title("dune", 2024, "movie") is None
    assert store.find_title("dune", 2021, "movie")["id"] == title_id
    assert store.find_title("dune", None, "movie")["id"] == title_id
    store.close()


def test_asset_and_trailer_refresh_do_not_reset_ok_state(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = _title(store)
    store.upsert_asset({"kind": "poster", "title_id": title_id, "source_url": "https://x/p.jpg",
                        "file_path": "media/posters/a.webp", "status": "ok", "width": 600,
                        "height": 900})
    store.upsert_asset({"kind": "poster", "title_id": title_id, "source_url": "https://x/p.jpg",
                        "file_path": "", "status": "pending"})
    row = store.conn.execute("SELECT * FROM assets WHERE title_id = ?", (title_id,)).fetchone()
    assert row["status"] == "ok" and row["file_path"] == "media/posters/a.webp"
    assert store.conn.execute("SELECT COUNT(*) FROM assets WHERE title_id = ?",
                              (title_id,)).fetchone()[0] == 1
    store.upsert_trailer({"title_id": title_id, "source_url": "https://x/trailer.mp4",
                          "kind": "direct", "status": "ok",
                          "file_path": f"media/trailers/{title_id}.mp4", "duration_s": 30})
    store.upsert_trailer({"title_id": title_id, "source_url": "https://x/trailer.mp4",
                          "kind": "direct", "status": "pending"})
    trailer = store.conn.execute("SELECT * FROM trailers WHERE title_id = ?", (title_id,)).fetchone()
    assert trailer["status"] == "ok" and trailer["duration_s"] == 30
    store.close()


# ---------------------------------------------------------------------------
# 2.4 artwork integrity
# ---------------------------------------------------------------------------

@pytest.mark.parametrize("fmt", ["JPEG", "PNG", "WEBP"])
def test_valid_artwork_formats_and_cached_reuse(tmp_path, fmt):
    settings, _store_obj = _store(tmp_path)
    client = FakeClient(_img_bytes(fmt))
    info = media.fetch_image(client, "https://img/x.jpg", "poster", "asset1", settings,
                             logging.getLogger("t"))
    assert info["status"] == "ok" and info["format"] == "webp" and client.calls == 1
    path = settings.catalog / info["file_path"]
    ok, width, height, error = media.validate_image(path)
    assert ok and width > 0 and height > 0 and error == ""
    again = media.fetch_image(FakeClient(exc=HttpError("must not download")), "https://img/x.jpg",
                              "poster", "asset1", settings, logging.getLogger("t"))
    assert again["status"] == "ok" and again["sha256"] == info["sha256"]


@pytest.mark.parametrize("payload", [
    b"<html><body>error page</body></html>",
    b"",
    b"\x89PNG\r\n\x1a\n" + b"0" * 40,
    b"GIF89a" + b"\x00" * 30,
])
def test_invalid_artwork_is_rejected(tmp_path, payload):
    settings, _store_obj = _store(tmp_path)
    info = media.fetch_image(FakeClient(payload), "https://img/bad.jpg", "poster", "bad1",
                             settings, logging.getLogger("t"))
    assert info["status"] == "failed"
    assert not (settings.catalog / f"media/posters/bad1.webp").exists()


def test_valid_artwork_preserved_when_refresh_fails(tmp_path):
    settings, _store_obj = _store(tmp_path)
    first = media.fetch_image(FakeClient(_img_bytes("PNG")), "https://img/p.jpg", "poster",
                              "keep1", settings, logging.getLogger("t"))
    assert first["status"] == "ok"
    path = settings.catalog / first["file_path"]
    original = path.read_bytes()
    # URL changed but same asset id; download fails -> existing valid file stays.
    failed = media.fetch_image(FakeClient(exc=HttpError("network down")), "https://img/new.jpg",
                               "poster", "keep1", settings, logging.getLogger("t"))
    assert failed["status"] == "ok"  # cached valid asset is returned without download
    assert path.read_bytes() == original


def test_unavailable_storage_is_reported_safely(tmp_path):
    settings, _store_obj = _store(tmp_path)
    blocker = tmp_path / "blocked"
    blocker.write_text("file", encoding="utf-8")
    settings.catalog_dir = blocker / "catalog"
    info = media.fetch_image(FakeClient(_img_bytes("PNG")), "https://img/p.jpg", "poster",
                             "a2", settings, logging.getLogger("t"))
    assert info["status"] == "failed" and info["error_kind"] == "temporary"
    assert info["error"]


def test_simultaneous_image_requests_are_serialized(tmp_path):
    settings, _store_obj = _store(tmp_path)
    client = FakeClient(_img_bytes("PNG"), delay=0.15)
    results = []

    def worker():
        results.append(media.fetch_image(client, "https://img/p.jpg", "poster", "same1",
                                         settings, logging.getLogger("t")))

    threads = [threading.Thread(target=worker) for _ in range(2)]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert len(results) == 2 and all(item["status"] == "ok" for item in results)
    assert client.calls == 1
    assert not list((settings.catalog / "media/posters").glob("*.part"))


# ---------------------------------------------------------------------------
# 2.5 trailer classification
# ---------------------------------------------------------------------------

def test_trailer_context_classification():
    def parse(html):
        return find_trailers(soup_of(html), html, "https://site.test/movie/x/", "https://site.test")

    both = parse(
        "<html><body><div id='trailerModal'><video src='https://cdn/x_t.mp4'></video></div>"
        "<div id='downloads'><a href='https://cdn/Full.Movie.2024.720p.mkv'>film</a></div>"
        "</body></html>")
    assert len(both) == 1 and both[0]["url"].endswith("x_t.mp4") and both[0]["kind"] == "direct"
    multiple = parse(
        "<html><body><div class='trailer'><video src='https://cdn/trailer1.mp4'></video>"
        "<video src='https://cdn/trailer2.mp4'></video></div></body></html>")
    assert len(multiple) == 2
    only_movie = parse(
        "<html><body><video src='https://cdn/FullMovie2024.mp4'></video>"
        "<a href='https://cdn/film.mkv'>download</a></body></html>")
    assert only_movie == []
    ad = parse(
        "<html><body><video src='https://cdn/ad_promo.mp4' title='advertisement'></video>"
        "<div class='trailer'><video src='https://cdn/ad_t.mp4' title='تریلر'></video></div>"
        "</body></html>")
    assert len(ad) == 1 and ad[0]["url"].endswith("ad_t.mp4")
    assert parse("<html><body><p>no video here</p></body></html>") == []
    malformed = parse("<html><body><video src='https://cdn/trailer.mp4'><broken></body>")
    assert malformed and malformed[0]["url"].endswith("trailer.mp4")
    ambiguous = parse("<html><body><video src='https://cdn/unknown.mp4'></video></body></html>")
    assert ambiguous == []


# ---------------------------------------------------------------------------
# 2.6 invalid MP4 / video validation
# ---------------------------------------------------------------------------

def _patch_video_tools(monkeypatch):
    monkeypatch.setattr(media.shutil, "which", lambda name: f"/fake/{name}")

    def fake_probe(settings, path):
        data = Path(path).read_bytes()
        if b"AUDIOONLY" in data:
            return {"duration": 10.0, "video_duration": 0.0, "width": 0, "height": 0, "fps": 0}
        if b"TRUNCATED" in data:
            raise media.MediaError("moov atom not found")
        if b"UNSUPPORTED" in data:
            raise media.MediaError("Invalid data found when processing input")
        if b"VALID" not in data:
            raise media.MediaError("invalid data found")
        return {"duration": 30.0, "video_duration": 30.0, "width": 640, "height": 360, "fps": 25.0}

    def fake_compress(settings, raw, out, **kwargs):
        out.write_bytes(b"VALID-COMPRESSED")
        return {"bytes": len(b"VALID-COMPRESSED"), "crf": kwargs.get("crf", 29),
                "width": 640, "height": 360}

    monkeypatch.setattr(media, "probe", fake_probe)
    monkeypatch.setattr(media, "compress", fake_compress)


def test_video_validation_fixtures(tmp_path, monkeypatch):
    settings, _store_obj = _store(tmp_path)
    monkeypatch.setattr(media.shutil, "which", lambda name: f"/fake/{name}")
    monkeypatch.setattr(media, "probe", lambda s, p: (
        {"duration": 30.0, "video_duration": 30.0, "width": 640, "height": 360, "fps": 25.0}
        if b"VALID" in Path(p).read_bytes() else (_ for _ in ()).throw(media.MediaError("bad"))))
    cases = {
        "empty.mp4": (b"", "invalid"),
        "html.mp4": (b"<html><body>404</body></html>", "invalid"),
        "truncated.mp4": (b"not-a-video", "invalid"),
    }
    for name, (data, expected) in cases.items():
        path = tmp_path / name
        path.write_bytes(data)
        result = media.validate_video(settings, path)
        assert result["status"] == expected and not result["ok"]
    valid = tmp_path / "valid.mp4"
    valid.write_bytes(b"VALID-DATA")
    assert media.validate_video(settings, valid)["ok"] is True


def test_video_validation_unverified_without_ffprobe(tmp_path, monkeypatch):
    settings, _store_obj = _store(tmp_path)
    path = tmp_path / "some.mp4"
    path.write_bytes(b"VALID-DATA")
    monkeypatch.setattr(media.shutil, "which", lambda name: None)
    result = media.validate_video(settings, path)
    assert result["status"] == "unverified" and result["ok"] is False
    assert "ffprobe" in result["error"]


@pytest.mark.parametrize("payload,expected_status", [
    (b"VALID-RAW", "ok"),
    (b"<html><body>error</body></html>", "failed"),
    (b"", "failed"),
    (b"AUDIOONLY", "failed"),
    (b"TRUNCATED", "failed"),
    (b"UNSUPPORTED", "failed"),
])
def test_fetch_trailer_validation_cases(tmp_path, monkeypatch, payload, expected_status):
    settings, _store_obj = _store(tmp_path)
    _patch_video_tools(monkeypatch)
    info = media.fetch_trailer(FakeClient(payload), "t1", "https://cdn/trailer.mp4", settings,
                               logging.getLogger("t"), source_page="https://site/p", kind="direct")
    assert info["status"] == expected_status
    out = settings.catalog / "media" / "trailers" / "t1.mp4"
    if expected_status == "ok":
        assert out.exists() and out.stat().st_size > 0


def test_fetch_trailer_interrupted_download(tmp_path, monkeypatch):
    settings, _store_obj = _store(tmp_path)
    _patch_video_tools(monkeypatch)
    info = media.fetch_trailer(FakeClient(exc=HttpError("connection reset")), "t2",
                               "https://cdn/trailer.mp4", settings, logging.getLogger("t"),
                               kind="direct")
    assert info["status"] == "failed" and info["error_kind"] == "temporary"
    assert not (settings.catalog / "media/trailers/t2.mp4").exists()


def test_existing_valid_trailer_preserved_and_not_redownloaded(tmp_path, monkeypatch):
    settings, _store_obj = _store(tmp_path)
    _patch_video_tools(monkeypatch)
    out = settings.catalog / "media/trailers/t3.mp4"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(b"VALID-OLD")
    client = FakeClient(b"VALID-NEW")
    info = media.fetch_trailer(client, "t3", "https://cdn/trailer.mp4", settings,
                               logging.getLogger("t"), kind="direct")
    assert info["status"] == "ok" and client.calls == 0
    assert out.read_bytes() == b"VALID-OLD"
    # Failed replacement attempt must also keep the previous valid file.
    failed = media.fetch_trailer(FakeClient(exc=HttpError("network down")), "t3",
                                 "https://cdn/trailer2.mp4", settings, logging.getLogger("t"),
                                 kind="direct")
    assert failed["status"] == "ok" and out.read_bytes() == b"VALID-OLD"


def test_fetch_trailer_reports_unverified_without_tools(tmp_path, monkeypatch):
    settings, _store_obj = _store(tmp_path)
    monkeypatch.setattr(media.shutil, "which", lambda name: None)
    out = settings.catalog / "media/trailers/t4.mp4"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(b"EXISTING-BYTES")
    info = media.fetch_trailer(FakeClient(b"VALID"), "t4", "https://cdn/trailer.mp4", settings,
                               logging.getLogger("t"), kind="direct")
    assert info["status"] == "unverified"
    assert "ffprobe" in info["error"]
    assert out.read_bytes() == b"EXISTING-BYTES"


def test_title_refresh_queues_trailer_without_marking_ok(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = _title(store)
    store.upsert_trailer({"title_id": title_id, "source_page": "https://site/p",
                          "source_url": "https://cdn/trailer.mp4", "kind": "direct",
                          "status": "pending"})
    row = store.conn.execute("SELECT status FROM trailers WHERE title_id = ?",
                             (title_id,)).fetchone()
    assert row["status"] == "pending"
    store.close()


# ---------------------------------------------------------------------------
# 2.7 locks, temp files, atomic replacement
# ---------------------------------------------------------------------------

def test_atomic_replace_retries_transient_lock(tmp_path, monkeypatch):
    src = tmp_path / "src.tmp"
    dest = tmp_path / "dest.bin"
    src.write_bytes(b"new")
    dest.write_bytes(b"old")
    real_replace = os.replace
    attempts = {"n": 0}

    def flaky_replace(a, b):
        attempts["n"] += 1
        if attempts["n"] <= 2:
            exc = PermissionError("locked")
            exc.winerror = 32
            raise exc
        return real_replace(a, b)

    monkeypatch.setattr(integrity.os, "replace", flaky_replace)
    integrity.atomic_replace(src, dest, retries=4, delay=0.01)
    assert attempts["n"] == 3 and dest.read_bytes() == b"new"


def test_atomic_replace_persistent_lock_is_bounded(tmp_path, monkeypatch):
    src = tmp_path / "src.tmp"
    dest = tmp_path / "dest.bin"
    src.write_bytes(b"new")
    dest.write_bytes(b"old")
    attempts = {"n": 0}

    def locked(a, b):
        attempts["n"] += 1
        exc = PermissionError("still locked")
        exc.winerror = 32
        raise exc

    monkeypatch.setattr(integrity.os, "replace", locked)
    with pytest.raises(integrity.FileReplacementError):
        integrity.atomic_replace(src, dest, retries=3, delay=0.01)
    assert attempts["n"] == 3 and dest.read_bytes() == b"old"


def test_atomic_replace_permission_denied_and_disk_full(tmp_path, monkeypatch):
    src = tmp_path / "src.tmp"
    dest = tmp_path / "dest.bin"
    src.write_bytes(b"new")
    dest.write_bytes(b"old")

    def denied(a, b):
        raise PermissionError(errno.EACCES, "denied")

    monkeypatch.setattr(integrity.os, "replace", denied)
    with pytest.raises(integrity.FileReplacementError):
        integrity.atomic_replace(src, dest, retries=2, delay=0.01)

    def disk_full(a, b):
        raise OSError(errno.ENOSPC, "No space left on device")

    monkeypatch.setattr(integrity.os, "replace", disk_full)
    with pytest.raises(integrity.FileReplacementError):
        integrity.atomic_replace(src, dest, retries=2, delay=0.01)
    assert classify_error("No space left on device") == "temporary"
    assert classify_error("WinError 32 file in use") == "temporary"


def test_safe_unlink_failed_cleanup_is_reported(tmp_path, monkeypatch, caplog):
    path = tmp_path / "x.bin"
    path.write_bytes(b"x")

    def deny_unlink(self, missing_ok=False):
        raise PermissionError("denied")

    monkeypatch.setattr(Path, "unlink", deny_unlink)
    with caplog.at_level(logging.WARNING):
        assert integrity.safe_unlink(path, logging.getLogger("t")) is False
    assert "cleanup failed" in caplog.text


@pytest.mark.skipif(sys.platform != "win32", reason="native Windows lock check")
def test_native_windows_lock_then_release(tmp_path):
    src = tmp_path / "src.tmp"
    dest = tmp_path / "dest.bin"
    src.write_bytes(b"new")
    dest.write_bytes(b"old")
    handle = open(dest, "rb")
    try:
        with pytest.raises(integrity.FileReplacementError):
            integrity.atomic_replace(src, dest, retries=2, delay=0.05)
    finally:
        handle.close()
    integrity.atomic_replace(src, dest, retries=4, delay=0.05)
    assert dest.read_bytes() == b"new"


def test_two_threads_replace_same_destination(tmp_path):
    dest = tmp_path / "dest.bin"
    dest.write_bytes(b"initial")
    errors = []

    def worker(payload):
        try:
            for _ in range(5):
                src = integrity.unique_temp_path(tmp_path, suffix=".tmp")
                src.write_bytes(payload)
                with integrity.destination_lock(dest):
                    integrity.atomic_replace(src, dest)
        except Exception as exc:  # pragma: no cover
            errors.append(exc)

    threads = [threading.Thread(target=worker, args=(b"A" * 1000,)),
               threading.Thread(target=worker, args=(b"B" * 1000,))]
    for th in threads:
        th.start()
    for th in threads:
        th.join()
    assert not errors
    assert dest.read_bytes() in (b"A" * 1000, b"B" * 1000)
    assert not list(tmp_path.glob("*.tmp"))
