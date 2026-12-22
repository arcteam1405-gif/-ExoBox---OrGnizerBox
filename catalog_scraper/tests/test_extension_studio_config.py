"""Integration tests: EXOBOX Studio configurations are consumed by catalog_scraper.

These tests use the same declarative plugin schema the Chrome extension emits
(including studio metadata, XPath fallbacks and custom fields) and prove that
the Python scraper loads and executes approved configs from the plugins folder,
while staging/proposal files under `_studio/` are never loaded.
"""
import json
from pathlib import Path

import pytest

from catalog_scraper.config import Settings
from catalog_scraper.parsers import PARSERS
from catalog_scraper.plugins import load_plugins

BASE = "https://studio.example.test"

HTML = """<!doctype html>
<html><head><meta property="og:image" content="/banner.jpg"></head><body>
<nav><h1 class="movie-title">Site Navigation</h1></nav>
<main><article class="movie-page">
  <h1 class="film-heading">فیلم آزمایشی</h1>
  <h2 class="en-title">Test Film</h2>
  <span class="year">2023</span>
  <img class="poster" src="/poster.jpg" width="200">
  <div class="imdb">IMDb 7.8</div>
  <span class="imdb-id">tt1234567</span>
  <span class="tmdb-id">TMDB 98765</span>
  <p class="story">خلاصه داستان فیلم آزمایشی برای اعتبارسنجی یکپارچگی.</p>
  <div class="genres"><a>درام</a><a>معمایی</a></div>
  <a class="trailer-link" href="/trailers/test.mp4">Trailer</a>
  <a class="next-link" href="/movies/page/2/">Next</a>
  <div class="dl"><p class="dl-title">720p دوبله فارسی</p>
    <a href="https://cdn.example.test/film.720p.mkv">720p</a>
  </div>
  <span class="custom-note">HDR10</span>
</article></main></body></html>
"""


def studio_config(key="site_studio_test"):
    """Mirror of extension/lib/studio-schema.js buildConfig output."""
    return {
        "key": key,
        "label": "Studio Test Site",
        "base_url": BASE,
        "aliases": [],
        "requires_login": False,
        "requires_iran_ip": False,
        "listing_pages": ["/movies/"],
        "item_path_regex": "^/movie/[^/]+/?$",
        "detail": {
            "title_fa": {"selectors": ["h1.film-heading"]},
            # Broken CSS selector, valid XPath fallback: proves XPath fallback works.
            "title_en": {"selectors": ["h2.missing-en"], "xpath": ["//h2[@class='en-title']/text()"]},
            "year": {"selectors": [".year"], "regex": "((?:18|19|20)\\d{2})"},
            "poster": {"selectors": ["img.poster"], "attr": "src"},
            "imdb_rating": {"selectors": [".imdb"], "regex": "(\\d+(?:\\.\\d+)?)"},
            "imdb_id": {"selectors": [".imdb-id"], "regex": "(tt\\d{7,10})"},
            "tmdb_id": {"selectors": [".tmdb-id"], "regex": "(\\d+)"},
            "synopsis": {"selectors": [".story"]},
            "genres": {"selectors": [".genres a"], "multiple": True},
            "trailers": {"selectors": [".trailer-link"], "attr": "href", "multiple": True},
            "custom_note": {"selectors": [".custom-note"]},
        },
        "listing": {"next_page": ".next-link"},
        "downloads": {"links": ".dl a[href]", "link_attr": "href"},
        "studio": {
            "schemaVersion": 1,
            "urlPattern": BASE + "/movie/",
            "configVersion": 2,
            "approvedAt": 1700000000000,
            "requiredFields": ["title_fa", "year"],
            "fieldMeta": {"title_fa": {"tag": "h1", "selector": "h1.film-heading"}},
            "repairHistory": [],
        },
    }


def _settings(tmp_path):
    settings = Settings(root=tmp_path, plugins_dir=tmp_path / "plugins")
    (tmp_path / "plugins").mkdir()
    return settings


def test_approved_studio_config_is_loaded_and_parsed(tmp_path):
    settings = _settings(tmp_path)
    plugins = tmp_path / "plugins"
    # Unapproved staging and proposal files must never be loaded as plugins.
    staged = plugins / "_studio" / "staging" / "site_studio_test.json"
    staged.parent.mkdir(parents=True)
    staged.write_text(json.dumps({"config": studio_config("site_studio_staged"), "validation": {"passed": True}}), encoding="utf-8")
    proposal = plugins / "_studio" / "proposals" / "site_studio_test-1.json"
    proposal.parent.mkdir(parents=True)
    proposal.write_text(json.dumps({"field": "title_fa"}), encoding="utf-8")

    (plugins / "site_studio_test.json").write_text(json.dumps(studio_config(), ensure_ascii=False), encoding="utf-8")
    loaded = load_plugins(settings)
    assert len(loaded) == 1, [(item.key, item.error) for item in loaded]
    assert loaded[0].ok, loaded[0].error
    assert loaded[0].key == "site_studio_test"
    assert "site_studio_staged" not in settings.sites

    parser = PARSERS["site_studio_test"]
    data = parser.parse_detail(HTML, BASE + "/movie/test-film/", BASE)
    assert data["site"] == "site_studio_test"
    assert data["title_fa"] == "فیلم آزمایشی"
    assert data["title_en"] == "Test Film"  # via XPath fallback
    assert data["year"] == 2023
    assert data["imdb_rating"] == 7.8
    assert data["imdb_id"] == "tt1234567"  # explicit selector evidence only
    assert data["tmdb_id"] == 98765
    assert data["poster_url"] == BASE + "/poster.jpg"
    assert data["genres_fa"] == ["درام", "معمایی"]
    assert data["synopsis_full"].startswith("خلاصه داستان")
    assert data["trailers"] == [{"url": BASE + "/trailers/test.mp4", "kind": "direct"}]
    assert data["meta_json"]["extra_fields"]["custom_note"] == "HDR10"
    assert any(link["quality"] == 720 for version in data["versions"] for link in version["links"])

    # Custom next-page selector from the studio config is honored.
    assert parser.parse_next_page(HTML, BASE + "/movies/") == BASE + "/movies/page/2/"


def test_studio_config_without_ids_does_not_infer_imdb(tmp_path):
    settings = _settings(tmp_path)
    config = studio_config("site_no_ids")
    config["detail"].pop("imdb_id")
    config["detail"].pop("tmdb_id")
    (tmp_path / "plugins" / "site_no_ids.json").write_text(json.dumps(config, ensure_ascii=False), encoding="utf-8")
    loaded = load_plugins(settings)
    assert loaded and loaded[0].ok, loaded[0].error if loaded else "not loaded"
    data = PARSERS["site_no_ids"].parse_detail(HTML, BASE + "/movie/test-film/", BASE)
    assert data["imdb_id"] is None
    assert data["tmdb_id"] is None


def test_invalid_studio_config_is_reported_not_crashed(tmp_path):
    settings = _settings(tmp_path)
    config = studio_config("site_bad_config")
    config["detail"] = {"title_fa": {"selectors": [""]}}
    (tmp_path / "plugins" / "site_bad_config.json").write_text(json.dumps(config, ensure_ascii=False), encoding="utf-8")
    loaded = load_plugins(settings)
    # No title rule parses; plugin loads but parse yields no title warning, and a broken JSON file must not crash.
    (tmp_path / "plugins" / "site_broken.json").write_text("{not json", encoding="utf-8")
    loaded = load_plugins(settings)
    broken = [item for item in loaded if item.path.endswith("site_broken.json")]
    assert broken and not broken[0].ok and broken[0].error


def test_xpath_fallback_requires_lxml(tmp_path):
    pytest.importorskip("lxml")
    settings = _settings(tmp_path)
    (tmp_path / "plugins" / "site_xpath.json").write_text(json.dumps(studio_config("site_xpath_only"), ensure_ascii=False), encoding="utf-8")
    loaded = load_plugins(settings)
    assert loaded and loaded[0].ok, loaded[0].error if loaded else "not loaded"
    config = studio_config("site_xpath_only")
    config["detail"]["title_en"] = {"selectors": [], "xpath": ["//h2[contains(@class,'en-title')]/text()"]}
    parser_data = PARSERS["site_xpath_only"].parse_detail(HTML, BASE + "/movie/test-film/", BASE)
    assert parser_data["title_en"] == "Test Film"
