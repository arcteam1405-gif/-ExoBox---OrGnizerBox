import logging
import sqlite3

from catalog_scraper.config import Settings
from catalog_scraper.parsers import PARSERS
from catalog_scraper.plugins import load_plugins
from catalog_scraper.store import Store

YAML_PLUGIN = """
key: testsite
label: "سایت تست"
base_url: "https://example.test"
listing_pages: ["/movies/"]
item_path_regex: "^/movie/[^/]+/?$"
detail:
  title_fa: {selectors: ["h1.fa"]}
  title_en: {selectors: ["h1.en"]}
  year: {selectors: [".year"], regex: "(\\\\d{4})"}
  synopsis: {selectors: [".story"]}
  genres: {selectors: [".genres a"], multiple: true}
  poster: {selectors: ["img.poster"], attr: "src"}
  banner: {selectors: ["meta[property='og:image']"], attr: "content"}
  imdb_rating: {selectors: [".imdb"], regex: "([\\\\d.]+)"}
  runtime_min: {selectors: [".runtime"], regex: "(\\\\d+)"}
  info_text: {selectors: [".info"]}
  subtitle_links: {selectors: ["a.sub"], attr: "href"}
  type:
    series_keywords: ["سریال", "قسمت\\\\s*\\\\d+"]
  downloads:
    groups: ".dl"
    group_title: ".dl-title"
    links: "a[href]"
    quality_regex: "(\\\\d{3,4})p"
    season_regex: "فصل\\\\s*(\\\\d+)"
    episode_regex: "قسمت\\\\s*(\\\\d+)"
"""

HTML = """
<html><head><meta property="og:image" content="/banner.jpg"></head><body>
<h1 class="fa">سریال تست</h1><h1 class="en">Test Show</h1>
<span class="year">2025</span><span class="imdb">8.4/10</span><span class="runtime">45 دقیقه</span>
<div class="genres"><a>درام</a><a>معمایی</a></div>
<img class="poster" src="/poster.jpg">
<div class="story">خلاصه داستان کامل.</div>
<div class="info">دوبله فارسی و زیرنویس فارسی موجود است.</div>
<a class="sub" href="/sub/test.srt">زیرنویس</a>
<div class="dl"><p class="dl-title">فصل 1 دوبله فارسی</p>
  <a href="https://cdn.example.test/S01E01.720p.Dubbed.mkv">قسمت 1 720p</a>
  <a href="https://cdn.example.test/S01E02.1080p.Dubbed.mkv">قسمت 2 1080p</a>
</div>
<div class="dl"><p class="dl-title">فصل 1 زیرنویس</p>
  <a href="https://cdn.example.test/S01E01.480p.Subbed.mkv">قسمت 1 480p</a>
</div>
</body></html>
"""


def _settings(tmp_path):
    settings = Settings(root=tmp_path, plugins_dir=tmp_path / "plugins")
    (tmp_path / "plugins").mkdir()
    return settings


def test_yaml_plugin_registers_and_parses(tmp_path):
    settings = _settings(tmp_path)
    (tmp_path / "plugins" / "testsite.yaml").write_text(YAML_PLUGIN, encoding="utf-8")
    loaded = load_plugins(settings)
    assert len(loaded) == 1 and loaded[0].ok, loaded[0].error
    assert "testsite" in settings.sites
    assert "testsite" in PARSERS
    data = PARSERS["testsite"].parse_detail(HTML, "https://example.test/movie/test-show/",
                                            "https://example.test")
    assert data["type"] == "series"
    assert data["title_en"] == "Test Show"
    assert data["title_fa"] == "سریال تست"
    assert data["year"] == 2025
    assert data["imdb_rating"] == 8.4
    assert data["runtime_min"] == 45
    assert data["genres_fa"] == ["درام", "معمایی"]
    assert data["poster_url"] == "https://example.test/poster.jpg"
    assert data["banner_url"] == "https://example.test/banner.jpg"
    assert data["has_dub"] == 1 and data["has_hardsub"] == 1 and data["has_sub"] == 1
    assert "fa-dub" in data["audio_langs"]
    assert data["has_1080"] == 1
    assert data["subtitles"] and data["subtitles"][0]["url"].endswith("/sub/test.srt")
    qualities = sorted(link["quality"] for v in data["versions"] for link in v["links"])
    assert qualities == [480, 720]
    assert any(v["audio"] == "dubbed_dual" for v in data["versions"])
    assert any(v["audio"] == "hardsub" for v in data["versions"])
    assert data["meta_json"]["page_text"]
    assert data["meta_json"]["fields"]["title_en"] == "Test Show"


def test_python_plugin_and_broken_plugin(tmp_path):
    settings = _settings(tmp_path)
    (tmp_path / "plugins" / "pysite.py").write_text(
        "PLUGIN = {'key': 'pysite', 'label': 'Py', 'base_url': 'https://py.test'}\n"
        "def parse_detail(html, url, base_url):\n"
        "    return {'site': 'pysite', 'url': url, 'title_en': 'Py Movie', 'type': 'movie'}\n",
        encoding="utf-8",
    )
    (tmp_path / "plugins" / "broken.py").write_text("PLUGIN = {'key': 'f2m'}\n", encoding="utf-8")
    loaded = {item.path.rsplit("/", 1)[-1].rsplit("\\", 1)[-1]: item
              for item in load_plugins(settings)}
    assert loaded["pysite.py"].ok
    assert not loaded["broken.py"].ok and loaded["broken.py"].error
    assert "pysite" in PARSERS and "f2m" in PARSERS
    assert PARSERS["f2m"].__name__ == "catalog_scraper.parsers.f2m"


def test_store_migrates_old_sources_table(tmp_path):
    settings = _settings(tmp_path)
    db_path = settings.db_path
    db_path.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(db_path)
    conn.executescript(
        "CREATE TABLE sources (id TEXT PRIMARY KEY, site TEXT NOT NULL CHECK (site IN ('f2m','zard')),"
        " title_id TEXT, url TEXT NOT NULL, slug TEXT, last_crawled TEXT, etag TEXT,"
        " last_modified TEXT, parser_version TEXT, item_status TEXT, UNIQUE (site, url));"
        "INSERT INTO sources(id, site, url) VALUES('s1', 'f2m', 'https://a/1');"
    )
    conn.commit()
    conn.close()
    store = Store(settings, logging.getLogger("test"))
    assert store.get_meta("schema_version") == "5"
    store.upsert_source("testsite", "t1", "https://example.test/movie/x/")
    sites = {row["site"] for row in store.conn.execute("SELECT site FROM sources")}
    assert sites == {"f2m", "testsite"}
    columns = {row["name"] for row in store.conn.execute("PRAGMA table_info(titles)")}
    assert {"has_sub", "audio_langs", "subtitle_langs", "meta_json"} <= columns
    store.close()
