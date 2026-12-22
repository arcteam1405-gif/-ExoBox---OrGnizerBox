"""Phase 1 regression tests: stats, schema guard, documentary, ratings, links, HTTP 200 blocks."""

from __future__ import annotations

import logging
import sqlite3

import pytest
import requests

from catalog_scraper.config import Settings
from catalog_scraper.http import Blocked, HttpClient
from catalog_scraper.metadata import is_documentary_genres
from catalog_scraper.parsers import zard
from catalog_scraper.qa import coverage
from catalog_scraper.store import SCHEMA_VERSION, Store
from conftest import fixture

BASE = "https://zardfilm.in"


# ---------------------------------------------------------------------------
# 1. statistics reconciliation
# ---------------------------------------------------------------------------

def _store(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger("test"))
    return settings, store


def test_stats_reconcile_distinct_titles_and_sources(tmp_path):
    _settings_, store = _store(tmp_path)
    t1 = store.upsert_title({"type": "movie", "title_en_norm": "shared", "title_en": "Shared", "year": 2020})
    t2 = store.upsert_title({"type": "movie", "title_en_norm": "only f2m", "title_en": "Only F2M", "year": 2021})
    store.upsert_title({"type": "movie", "title_en_norm": "no source", "title_en": "No Source", "year": 2022})
    store.upsert_source("f2m", t1, "https://f2m.test/movie/shared/")
    store.upsert_source("zard", t1, "https://zardfilm.in/movie/shared/")
    store.upsert_source("f2m", t2, "https://f2m.test/movie/only/")
    stats = store.stats()
    assert stats["titles"] == 3
    assert stats["sources"] == 3
    assert stats["titles_with_source"] == 2
    assert stats["titles_without_source"] == 1
    assert stats["titles_shared"] == 1
    assert stats["orphan_sources"] == 0
    assert stats["titles_by_site"]["f2m"] == 2
    assert stats["titles_by_site"]["zard"] == 1
    assert coverage(store, "f2m")["collected"] == 2
    assert coverage(store, "zard")["collected"] == 1
    store.close()


# ---------------------------------------------------------------------------
# 2. schema version guard
# ---------------------------------------------------------------------------

def test_store_rejects_newer_schema_version(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    db = settings.db_path
    conn = sqlite3.connect(db)
    conn.execute("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT)")
    conn.execute("INSERT INTO meta(key, value) VALUES('schema_version', ?)", (str(SCHEMA_VERSION + 5),))
    conn.commit()
    conn.close()
    with pytest.raises(RuntimeError) as excinfo:
        Store(settings, logging.getLogger("test"))
    assert "schema" in str(excinfo.value).lower()


def test_store_upgrades_older_schema(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger("test"))
    store.set_meta("schema_version", "3")
    store.close()
    store = Store(settings, logging.getLogger("test"))
    assert store.get_meta("schema_version") == str(SCHEMA_VERSION)
    store.close()


# ---------------------------------------------------------------------------
# 3. documentary classification
# ---------------------------------------------------------------------------

def test_zard_nav_keyword_does_not_mark_documentary():
    movie = zard.parse_detail(fixture("zard-movie.html"), BASE + "/movie/clayface-2026/", BASE)
    series = zard.parse_detail(fixture("zard-series.html"), BASE + "/series/dexter-resurrection/", BASE)
    assert movie["is_documentary"] == 0
    assert series["is_documentary"] == 0
    assert is_documentary_genres(["مستند"]) == 1
    assert is_documentary_genres(["درام", "جنایی"]) == 0


def test_plugin_documentary_uses_genres_not_page_text(tmp_path):
    from catalog_scraper.plugins import load_plugins
    from catalog_scraper.parsers import PARSERS

    plugin = tmp_path / "docnav.yaml"
    plugin.write_text(
        "key: docnavtest\nlabel: Doc Nav\nbase_url: https://example.test\n"
        "item_path_regex: '^/movie/[^/]+/?$'\n"
        "detail:\n"
        "  title_en: {selectors: ['h1.en']}\n"
        "  genres: {selectors: ['.genres a'], multiple: true}\n",
        encoding="utf-8",
    )
    settings = Settings(root=tmp_path, plugins_dir=tmp_path)
    loaded = load_plugins(settings)
    assert loaded and loaded[0].ok, loaded[0].error
    html = (
        "<html><body><nav><a>مستند</a></nav><h1 class='en'>Not Doc</h1>"
        "<div class='genres'><a>درام</a></div></body></html>"
    )
    data = PARSERS["docnavtest"].parse_detail(html, "https://example.test/movie/x/", "https://example.test")
    assert data["is_documentary"] == 0
    html2 = html.replace("<a>درام</a>", "<a>مستند</a>")
    data2 = PARSERS["docnavtest"].parse_detail(html2, "https://example.test/movie/x/", "https://example.test")
    assert data2["is_documentary"] == 1


# ---------------------------------------------------------------------------
# 4. IMDb rating extraction
# ---------------------------------------------------------------------------

def test_legacy_parser_ignores_generic_rating_classes():
    from scraper.film2media.parser import parse_detail

    def page(body: str) -> str:
        return f"<html><body><h1>Test Movie 2024</h1>{body}</body></html>"

    generic = parse_detail(page("<div class='rating'>9.51</div>"), "https://site.test/movie/x/", "https://site.test")
    assert generic.imdb_rating is None
    imdb_block = parse_detail(page("<span class='imdb'>7.1</span>"), "https://site.test/movie/x/", "https://site.test")
    assert imdb_block.imdb_rating == 7.1
    itemprop = parse_detail(page("<span itemprop='ratingValue'>8.2</span>"), "https://site.test/movie/x/", "https://site.test")
    assert itemprop.imdb_rating == 8.2


def test_f2m_parser_rating_requires_imdb_context():
    from catalog_scraper.parsers import f2m

    html = (
        "<html><body><h1 class='entry-title'>Test 2024</h1>"
        "<div id='post-intro'>امتیاز کاربران 9 / 10</div></body></html>"
    )
    data = f2m.parse_detail(html, "https://www.behnegar.top/movie/x/", "https://www.behnegar.top")
    assert data["imdb_rating"] is None
    data2 = f2m.parse_detail(
        fixture("f2m-detail.html"), "https://www.behnegar.top/movie/verity-2026/", "https://www.behnegar.top"
    )
    if data2["imdb_rating"] is not None:
        assert 0 < data2["imdb_rating"] <= 10


# ---------------------------------------------------------------------------
# 5. Zard link extraction (Dexter fixture)
# ---------------------------------------------------------------------------

def test_zard_dexter_links_split_by_audio_and_season():
    data = zard.parse_detail(fixture("zard-series.html"), BASE + "/series/dexter-resurrection/", BASE)
    versions = {v["audio"]: v for v in data["versions"]}
    assert set(versions) == {"hardsub", "dubbed_dual"}
    sub_links = versions["hardsub"]["links"]
    dub_links = versions["dubbed_dual"]["links"]
    assert len(sub_links) == 34
    assert len(dub_links) == 32
    assert len(sub_links) + len(dub_links) == 66
    assert {l["quality"] for l in sub_links + dub_links} <= {480, 720}
    assert data["has_1080"] == 1
    assert all(l["audio"] == "hardsub" for l in sub_links)
    assert all(l["audio"] == "dubbed_dual" for l in dub_links)
    assert all(l["season"] in (1, 2) and l["episode"] for l in sub_links + dub_links)
    sub_s1 = {l["episode"] for l in sub_links if l["season"] == 1}
    sub_s2 = {l["episode"] for l in sub_links if l["season"] == 2}
    dub_s1 = {l["episode"] for l in dub_links if l["season"] == 1}
    dub_s2 = {l["episode"] for l in dub_links if l["season"] == 2}
    assert len(sub_s1) == 10 and len(sub_s2) == 7
    assert len(dub_s1) == 10 and len(dub_s2) == 6
    allowed_hosts = {
        "d.tarahipro.ir", "zardfilm.upera.tv",
        "z2fwzmlsbwrvd25sb2fkcw.gapfilm.ir", "fcdn17.salamcinama.ir",
    }
    assert all(l["url"].startswith("https://") for l in sub_links + dub_links)
    assert all(l["host"] in allowed_hosts for l in sub_links + dub_links)
    assert not any(l["url"].endswith(".m3u8") for l in sub_links + dub_links)


# ---------------------------------------------------------------------------
# 6. HTTP 200 challenge page
# ---------------------------------------------------------------------------

def _client(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    settings.delay_min = settings.delay_max = 0.0
    settings.max_retries = 1
    return HttpClient(settings.site("zard"), settings, logging.getLogger("test"))


def _fake_response(body: str, status: int = 200) -> requests.Response:
    response = requests.Response()
    response.status_code = status
    response.url = "https://zardfilm.in/movie/"
    response._content = body.encode("utf-8")
    response.encoding = "utf-8"
    response.headers["Content-Type"] = "text/html; charset=utf-8"
    return response


def test_http_200_cloudflare_challenge_raises_blocked(tmp_path, monkeypatch):
    client = _client(tmp_path)
    monkeypatch.setattr(client.session, "request", lambda *a, **k: _fake_response(
        "<html><title>Just a moment...</title><div id='cf-chl'></div></html>"))
    with pytest.raises(Blocked):
        client._request("GET", "https://zardfilm.in/movie/")


def test_http_200_anubis_challenge_raises_blocked(tmp_path, monkeypatch):
    client = _client(tmp_path)
    monkeypatch.setattr(client.session, "request", lambda *a, **k: _fake_response(
        "<html><script id='anubis_challenge' type='application/json'>not-json</script></html>"))
    with pytest.raises(Blocked):
        client._request("GET", "https://zardfilm.in/movie/")
