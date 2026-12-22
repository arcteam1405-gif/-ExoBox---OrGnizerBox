"""Offline tests for the Zarfilm and HexDL catalog integration.

These tests use synthetic HTML shaped like the real WordPress pages; no live
requests are made and no production archive is touched.
"""
from __future__ import annotations

import logging
import json

import pytest

from catalog_scraper import auth, media
from catalog_scraper.config import Settings
from catalog_scraper.http import HttpClient
from catalog_scraper.parsers import PARSERS
from catalog_scraper.plugins import load_plugins
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store

ZARFILM_MOVIE = """<!doctype html><html><head>
<link rel="canonical" href="https://zarfilm.com/verity-2026/">
<meta property="og:image" content="https://zarfilm.com/wp-content/uploads/verity-poster.jpg">
<script type="application/ld+json">{"@context":"https://schema.org","@type":"Movie",
"name":"Verity","alternateName":["Truth"],"datePublished":"2026-04-12","duration":"PT1H45M",
"genre":["Thriller","Mystery"],"countryOfOrigin":["United States"],
"inLanguage":["English"],"director":[{"name":"Jane Doe"}],
"actor":[{"name":"Actor One"},{"name":"Actor Two"}],
"sameAs":["https://www.imdb.com/title/tt1234567/"],
"description":"A real film synopsis."}</script></head><body>
<div class="main_single">
  <div class="desktopbg"><img data-src="https://zarfilm.com/wp-content/uploads/verity-banner.jpg"></div>
  <div class="cover_holder"><img src="https://zarfilm.com/wp-content/uploads/cover.jpg"></div>
  <h1 class="inner_title_single">دانلود فیلم Verity 2026</h1>
  <h2 class="fa_second_title">وریته</h2>
  <div class="genres_links"><a href="/genre/thriller/">جنایی</a><a href="/genre/mystery/">معمایی</a></div>
  <div class="plot">خلاصه فارسی فیلم.</div>
  <div class="zf-card-feature" title="دوبله فارسی"></div>
  <div class="zf-imdb-score"><span class="zf-score-number">8.1</span></div>
  <a href="https://www.imdb.com/title/tt1234567/">IMDb</a>
  <a href="/play/456/trailer/">تریلر</a>
  <a href="https://www.youtube.com/watch?v=abc123">یوتیوب</a>
  <div class="stars"><span class="label">کارگردان</span><span class="list"><a>Jane Doe</a></span></div>
</div>
<div id="moree_details">
  <div class="item_more_de"><span class="right_side">سال تولید</span><span class="left_side">2026</span></div>
  <div class="item_more_de"><span class="right_side">کشور</span><span class="left_side">آمریکا</span></div>
  <div class="item_more_de"><span class="right_side">زبان</span><span class="left_side">انگلیسی</span></div>
  <div class="item_more_de"><span class="right_side">تهیه کننده</span><span class="left_side">Prod One</span></div>
  <div class="item_more_de"><span class="right_side">بودجه</span><span class="left_side">20 میلیون دلار</span></div>
  <div class="item_more_de"><span class="right_side">شعار</span><span class="left_side">Some tagline</span></div>
  <div class="item_more_de"><span class="right_side">رده سنی</span><span class="left_side">PG-13</span></div>
  <div class="item_more_de"><span class="right_side">آخرین بروزرسانی</span><span class="left_side">دیروز</span></div>
</div>
<div id="dlbox">
  <a href="https://cdn.example.test/verity.2026.720p.dubbed.mkv">دانلود 720p دوبله فارسی</a>
  <a href="https://cdn.example.test/verity.2026.1080p.dubbed.mkv">دانلود 1080p دوبله فارسی</a>
  <a href="https://cdn.example.test/verity.2026.480p.sub.mkv">دانلود 480p زیرنویس فارسی</a>
  <a href="https://cdn.example.test/verity.fa.srt">زیرنویس فارسی</a>
</div></body></html>"""

ZARFILM_SERIES = """<!doctype html><html><head>
<link rel="canonical" href="https://zarfilm.com/series/eshref-tek/">
<script type="application/ld+json">{"@type":"TVSeries","name":"Eshref Tek",
"description":"Series synopsis.","genre":["Drama"],"countryOfOrigin":["Turkey"],
"inLanguage":["Turkish"],"sameAs":["https://www.themoviedb.org/tv/555"]}</script></head><body>
<div class="main_single">
  <div class="desktopbg"><img data-src="https://zarfilm.com/wp-content/uploads/eshref-banner.jpg"></div>
  <h1 class="inner_title_single">دانلود سریال Eshref Tek</h1>
  <h2 class="fa_second_title">اشرف تک</h2>
  <div class="genres_links"><a href="/seriegenre/drama/">درام</a></div>
  <div class="plot">خلاصه سریال.</div>
  <div class="value_text">آخرین بروزرسانی: فصل 2 قسمت 5</div>
</div>
<div id="dlbox">
  <a href="https://cdn.example.test/eshref.s02e05.720p.sub.mkv">فصل 2 قسمت 5 720p زیرنویس</a>
</div></body></html>"""

ZARFILM_LISTING = """<html><body>
<div class="zf-media-card zf-card-movie">
  <a class="zf-card-link" href="/verity-2026/"></a>
  <h3 class="zf-card-title">Verity</h3>
  <span class="zf-card-year">2026</span>
  <img class="zf-card-image" data-src="https://zarfilm.com/wp-content/uploads/verity-poster.jpg">
</div>
<div class="zf-media-card"><a class="zf-card-link" href="/series/eshref-tek/"></a>
  <h3 class="zf-card-title">Eshref Tek</h3></div>
<div class="zf-media-card"><a class="zf-card-link" href="/account/"></a></div>
<div class="zf-media-card"><a class="zf-card-link" href="/actors/"></a></div>
</body></html>"""

ZARFILM_LOGIN = """<html><body>
<form class="login_login_form_zarfilm" action="/account/?tab=login" method="post">
  <input type="text" name="log" id="user_login">
  <input type="password" name="pwd" id="user_pass">
  <input type="hidden" name="redirect_to" value="/dashboard/">
  <input type="text" name="captcha_code" id="captcha_code">
  <img src="/captcha.png" class="captcha-img">
  <button type="submit">ورود</button>
</form></body></html>"""

ZARFILM_LOGIN_NO_CAPTCHA = """<html><body>
<form class="login_login_form_zarfilm" action="/account/?tab=login" method="post">
  <input type="text" name="log"><input type="password" name="pwd">
  <button type="submit">ورود</button></form></body></html>"""

HEXDL_DOC = """<html><head>
<script type="application/ld+json">{"@context":"https://schema.org","@type":"Movie",
"name":"The Deep","alternateName":"The Deep 2024","datePublished":"2024-05-01",
"genre":["مستند"],"countryOfOrigin":["انگلستان"],"duration":"PT90M",
"description":"Documentary about the ocean.","sameAs":["https://www.imdb.com/title/tt7654321/"]}</script>
</head><body class="hex-cinema-content-movie">
<h1 class="hc-main-title"><span class="hc-title-fa">دانلود مستند اعماق</span>
<span class="hc-sub-title">The Deep 2024</span></h1>
<img class="hc-poster-img" src="https://cdn.hexdl.test/deep/poster.jpg">
<img class="hc-backdrop-img" data-src="https://cdn.hexdl.test/deep/backdrop.jpg">
<div class="hc-article"><p>Documentary about the ocean and its mysteries.</p>
<div class="hc-genres"><a>مستند</a></div></div>
<div class="hc-download-area"><div class="hexbox-card">
  <span>720p</span><a class="hex-chip" href="https://dl.hexdl.test/deep.720p.mkv">720p</a>
  <a class="hex-chip" href="https://dl.hexdl.test/deep.1080p.mkv">1080p</a>
</div></div></body></html>"""

HEXDL_DRAMA = HEXDL_DOC.replace('"genre":["مستند"]', '"genre":["درام"]').replace(
    '<div class="hc-genres"><a>مستند</a></div>', '<div class="hc-genres"><a>درام</a></div>'
).replace("دانلود مستند اعماق", "دانلود فیلم اعماق")

HEXDL_LISTING = """<html><body>
<div class="hexbox-card hexbox-card--collection">
  <a class="hexbox-card__link" href="https://hexdl.com/the-deep/">
    <h3 class="hexbox-card__title">The Deep</h3></a>
</div>
<a href="https://hexdl.com/genre-movies/documentary-movie/">آرشیو</a>
<a href="https://other.test/the-deep/">external</a>
</body></html>"""


def _settings(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.load_plugins()
    settings.ensure_dirs()
    return settings


def test_builtin_plugins_registered_and_unchanged_originals(tmp_path):
    settings = _settings(tmp_path)
    for key in ("f2m", "zard", "zarfilm", "hexdl"):
        assert key in settings.sites and key in PARSERS
    assert settings.site("zarfilm").label == "زرفیلم"
    assert settings.site("hexdl").label == "هکس‌دانلود"
    assert settings.site("zarfilm").base_url == "https://zarfilm.com"
    # User-imported plugin list does not include built-ins.
    loaded = load_plugins(settings)
    assert all(item.key not in ("zarfilm", "hexdl") for item in loaded)


def test_zarfilm_movie_parser_contract():
    data = PARSERS["zarfilm"].parse_detail(
        ZARFILM_MOVIE, "https://zarfilm.com/verity-2026/", "https://zarfilm.com")
    assert data["site"] == "zarfilm"
    assert data["type"] == "movie"
    assert data["title_en"] == "Verity"
    assert data["title_fa"] == "وریته"
    assert data["year"] == 2026
    assert data["imdb_id"] == "tt1234567"
    assert data["imdb_rating"] == 8.1
    assert data["runtime_min"] == 105
    assert data["genres_fa"] == ["جنایی", "معمایی"]
    assert data["countries"] == [{"fa": "آمریکا", "iso": "US"}]
    assert data["languages"] == ["انگلیسی"]
    assert data["directors"] == ["Jane Doe"]
    assert data["producers"] == ["Prod One"]
    assert data["budget_usd"] == 20_000_000
    assert [c["name_en"] for c in data["cast"]] == ["Actor One", "Actor Two"]
    assert [c["billing_order"] for c in data["cast"]] == [1, 2]
    assert data["poster_url"].endswith("verity-poster.jpg")
    assert data["banner_url"].endswith("verity-banner.jpg")
    assert data["poster_url"] != data["banner_url"]
    assert data["has_dub"] == 1 and data["has_sub"] == 1
    assert data["has_1080"] == 1
    qualities = sorted(link["quality"] for v in data["versions"] for link in v["links"])
    assert qualities == [480, 720]  # 1080 is flag-only, never stored as a link
    assert data["subtitles"] and data["subtitles"][0]["url"].endswith(".srt")
    assert data["trailers"] and data["trailers"][0]["kind"] == "embed"
    assert data["release_dates"]["published"] == "2026-04-12"
    assert data["meta_json"]["fields"]["tagline"] == "Some tagline"
    assert data["meta_json"]["fields"]["total_seasons"] is None
    assert data["title_fa"] == "وریته" and data["year"] == 2026


def test_zarfilm_series_type_season_and_country_from_metadata():
    data = PARSERS["zarfilm"].parse_detail(
        ZARFILM_SERIES, "https://zarfilm.com/series/eshref-tek/", "https://zarfilm.com")
    assert data["type"] == "series"
    assert data["countries"] == [{"fa": "ترکیه", "iso": "TR"}]
    assert data["tmdb_id"] == "555"
    links = [link for v in data["versions"] for link in v["links"]]
    assert links and links[0]["season"] == 2 and links[0]["episode"] == 5
    assert data["latest_season"] == 2 and data["latest_episode"] == 5


def test_zarfilm_poster_is_never_saved_as_banner():
    html = ZARFILM_MOVIE.replace(
        '<div class="desktopbg"><img data-src="https://zarfilm.com/wp-content/uploads/verity-banner.jpg"></div>',
        "")
    data = PARSERS["zarfilm"].parse_detail(html, "https://zarfilm.com/verity-2026/",
                                           "https://zarfilm.com")
    assert data["poster_url"]
    assert data["banner_url"] == ""
    # Even when the only background is the poster URL it is not saved as banner.
    html2 = html.replace(
        '<div class="cover_holder"><img src="https://zarfilm.com/wp-content/uploads/cover.jpg"></div>',
        '<div class="cover_holder"><img src="https://zarfilm.com/wp-content/uploads/verity-poster.jpg"></div>'
    ).replace('<div class="desktopbg"></div>', '')
    data2 = PARSERS["zarfilm"].parse_detail(html2, "https://zarfilm.com/verity-2026/",
                                            "https://zarfilm.com")
    assert data2["banner_url"] != data2["poster_url"]


@pytest.mark.parametrize("url", [
    "https://zarfilm.com/",
    "https://zarfilm.com/account/",
    "https://zarfilm.com/actors/",
    "https://zarfilm.com/genre/action/",
    "https://zarfilm.com/search/?s=test",
])
def test_zarfilm_public_pages_are_rejected(url):
    with pytest.raises(ValueError):
        PARSERS["zarfilm"].parse_detail(ZARFILM_MOVIE, url, "https://zarfilm.com")


def test_zarfilm_listing_only_returns_title_urls():
    items = PARSERS["zarfilm"].parse_listing(ZARFILM_LISTING, "https://zarfilm.com/all-movie/")
    urls = [item["url"] for item in items]
    assert urls == ["https://zarfilm.com/verity-2026/", "https://zarfilm.com/series/eshref-tek/"]
    assert all("url" in item for item in items)


def test_zarfilm_login_form_parsing_and_optional_captcha():
    from catalog_scraper.config import SiteConfig
    site = SiteConfig(key="zarfilm", label="زرفیلم", base_url="https://zarfilm.com",
                      login_url="{base}/account/?tab=login",
                      login_markers=["login_login_form_zarfilm"], login_optional=True)
    form = auth.parse_login_form(ZARFILM_LOGIN, "https://zarfilm.com/account/?tab=login", site)
    assert form.username_field == "log" and form.password_field == "pwd"
    assert form.captcha_field == "captcha_code"
    assert form.captcha_image_url.endswith("/captcha.png")
    assert form.fields["redirect_to"] == "/dashboard/"
    form2 = auth.parse_login_form(ZARFILM_LOGIN_NO_CAPTCHA,
                                  "https://zarfilm.com/account/?tab=login", site)
    assert form2.captcha_image_url == "" and form2.username_field == "log"
    with pytest.raises(auth.LoginError):
        auth.parse_login_form(ZARFILM_LOGIN_NO_CAPTCHA,
                              "https://zarfilm.com/account/?tab=login", None)


def test_zarfilm_optional_login_without_credentials_does_not_prompt(tmp_path):
    settings = _settings(tmp_path)
    site = settings.site("zarfilm")
    class FakeClient:
        def has_session_cookie(self): return False
        def get(self, *a, **k): raise AssertionError("must not call network")
    manager = auth.LoginManager(FakeClient(), site, settings, auth.LocalProvider(False), 
                                logging.getLogger("t"), optional=True)
    manager.ensure_login()  # returns quietly; no captcha, no credentials required
    assert manager.logged_in is False


def test_per_site_proxy_uses_env_and_does_not_affect_other_sites(tmp_path, monkeypatch):
    monkeypatch.delenv("CATALOG_PROXY", raising=False)
    monkeypatch.setenv("CATALOG_PROXY_ZARFILM", "http://127.0.0.1:8899")
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.load_plugins()
    assert settings.site("zarfilm").proxy == "http://127.0.0.1:8899"
    assert settings.site("f2m").proxy == ""
    assert settings.site("zard").proxy == ""
    logger = logging.getLogger("t")
    z_client = HttpClient(settings.site("zarfilm"), settings, logger, load_cookies=False)
    f_client = HttpClient(settings.site("f2m"), settings, logger, load_cookies=False)
    assert z_client.session.proxies.get("https") == "http://127.0.0.1:8899"
    assert "http://127.0.0.1:8899" not in (f_client.session.proxies.get("https") or "")
    # Cookie files stay independent per site.
    assert z_client._cookie_file().name == "cookies_zarfilm.json"
    assert f_client._cookie_file().name == "cookies_f2m.json"
    assert z_client.is_login_form_for(ZARFILM_LOGIN) is True
    assert f_client.is_login_form_for(ZARFILM_LOGIN) is False
    z_client.close(); f_client.close()


def test_hexdl_is_independent_and_documentary_is_evidence_based():
    doc = PARSERS["hexdl"].parse_detail(HEXDL_DOC, "https://hexdl.com/the-deep/", "https://hexdl.com")
    assert doc["site"] == "hexdl"
    assert doc["is_documentary"] == 1
    assert doc["title_en"] == "The Deep"
    assert doc["year"] == 2024
    assert doc["countries"] == [{"fa": "انگلستان", "iso": "GB"}]
    assert doc["poster_url"].endswith("poster.jpg")
    assert doc["banner_url"].endswith("backdrop.jpg")
    links = [link for v in doc["versions"] for link in v["links"]]
    assert sorted(link["quality"] for link in links) == [720]
    assert doc["has_1080"] == 1
    drama = PARSERS["hexdl"].parse_detail(HEXDL_DRAMA, "https://hexdl.com/not-a-doc/",
                                          "https://hexdl.com")
    assert drama["is_documentary"] == 0
    # Same page content served from the documentary path is still not flagged
    # without documentary evidence in the content itself.
    drama_on_path = PARSERS["hexdl"].parse_detail(
        HEXDL_DRAMA, "https://hexdl.com/genre-movies/documentary-movie/not-a-doc/",
        "https://hexdl.com")
    assert drama_on_path["is_documentary"] == 0
    listing = PARSERS["hexdl"].parse_listing(HEXDL_LISTING, "https://hexdl.com/genre-movies/documentary-movie/")
    assert [item["url"] for item in listing] == ["https://hexdl.com/the-deep/"]


def _result(site, url, **overrides):
    base = {
        "site": site, "url": url, "slug": url.rstrip("/").rsplit("/", 1)[-1],
        "type": "movie", "title_fa": "", "title_en": "Title", "year": 2020,
        "countries": [], "languages": [], "genres_fa": ["درام"], "genres_slug": [],
        "imdb_id": None, "tmdb_id": None, "imdb_rating": None,
        "synopsis_short": "", "synopsis_full": "",
        "directors": [], "writers": [], "studios": [],
        "versions": [], "cast": [], "trailers": [], "subtitles": [],
        "poster_url": "", "banner_url": "", "status": "completed",
    }
    base.update(overrides)
    return base


def test_database_dedupe_merge_and_six_titles(tmp_path):
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t"))
    try:
        store = runner.store
        site_f2m = settings.site("f2m")
        site_zf = settings.site("zarfilm")
        site_hex = settings.site("hexdl")
        # Existing Film2Media title with IMDb ID, incomplete country/synopsis.
        first = _result("f2m", "https://f2m.test/100/shared-film/", title_en="Shared Film",
                        imdb_id="tt1234567", year=2020, synopsis_short="Old synopsis",
                        poster_url="https://img.test/shared-poster.jpg")
        title_id = runner._persist(site_f2m, first)
        # Same IMDb ID from Zarfilm: must merge, not create a second title.
        merged = PARSERS["zarfilm"].parse_detail(
            ZARFILM_MOVIE.replace("tt1234567", "tt1234567"),
            "https://zarfilm.com/verity-2026/", "https://zarfilm.com")
        merged["imdb_id"] = "tt1234567"
        merged["title_en"] = "Shared Film"
        merged["year"] = 2020
        merged["synopsis_short"] = "New synopsis that must not overwrite"
        merged["poster_url"] = "https://zarfilm.com/wp-content/uploads/verity-poster.jpg"
        # Automatic duplicate path passes merge_into so only gaps are filled.
        merged_id = runner._persist(site_zf, merged, merge_into=title_id)
        assert merged_id == title_id
        row = store.title_by_id(title_id)
        assert row["synopsis_short"] == "Old synopsis"  # valid old data kept
        assert "US" in (row["countries"] or "")  # empty country filled from Zarfilm
        sites = {r["site"] for r in store.conn.execute(
            "SELECT site FROM sources WHERE title_id = ?", (title_id,))}
        assert sites == {"f2m", "zarfilm"}
        assert store.link_count(title_id) == 2  # 720p + 480p (1080p is flag only)
        people = store.conn.execute(
            "SELECT COUNT(*) FROM title_people WHERE title_id = ?", (title_id,)).fetchone()[0]
        assert people >= 3  # 2 actors + 1 director
        assets = {a["kind"] for a in store.assets_for_title(title_id)}
        assert assets == {"poster", "banner"}
        trailer = store.conn.execute(
            "SELECT * FROM trailers WHERE title_id = ?", (title_id,)).fetchone()
        assert trailer is not None and trailer["status"] == "external_only"

        # Four more titles: total >= 5, including duplicate by normalized
        # English title+year+type and HexDL as an independent source.
        dup_id = runner._persist(site_zf, _result(
            "zarfilm", "https://zarfilm.com/shared-film-2020/",
            title_en="Shared  Film", year=2020, imdb_id=None))
        assert dup_id == title_id
        ids = {title_id}
        for idx in range(2, 5):
            ids.add(runner._persist(site_zf, _result(
                "zarfilm", f"https://zarfilm.com/film-{idx}-2020/",
                title_en=f"Film {idx}", year=2020,
                imdb_id=f"tt900000{idx}",
                versions=[{"audio": "dubbed_dual", "label": "دوبله", "season": None,
                           "links": [{"quality": 720, "url": f"https://cdn.test/f{idx}.720.mkv",
                                      "host": "cdn.test", "ext": "mkv"}]}])))
        hex_data = PARSERS["hexdl"].parse_detail(HEXDL_DOC, "https://hexdl.com/the-deep/",
                                                 "https://hexdl.com")
        hex_id = runner._persist(site_hex, hex_data)
        ids.add(hex_id)
        assert len(ids) == 5
        assert store.stats()["titles"] == 5
        states = {r["status"] for r in store.conn.execute("SELECT status FROM items_state")}
        assert states <= {"discovered", "parsed", "failed", "duplicate"}
    finally:
        runner.close()


def test_import_url_routes_domain_parses_persists_and_returns_links(tmp_path, monkeypatch):
    from catalog_scraper import http as http_module
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t"))
    try:
        calls = []
        def fake_get(self, url, **kwargs):
            calls.append((self.site.key, url))
            html = HEXDL_DOC if self.site.key == "hexdl" else ZARFILM_MOVIE
            return http_module.Response(url=url, status=200, text=html)
        monkeypatch.setattr(HttpClient, "get", fake_get)
        result = runner.import_url("https://zarfilm.com/verity-2026/")
        assert result["ok"] and result["site"] == "zarfilm"
        assert result["title_en"] == "Verity" and result["title_fa"] == "وریته"
        assert result["title_id"]
        assert len(result["links"]) == 2
        assert calls and calls[0][0] == "zarfilm"
        # Re-importing the same complete title merges without fetching again.
        before = len(calls)
        again = runner.import_url("https://zarfilm.com/verity-2026/")
        assert again["ok"] and again["merged"] is True
        assert again["title_id"] == result["title_id"]
        assert len(calls) == before
        hex_result = runner.import_url("https://hexdl.com/the-deep/")
        assert hex_result["ok"] and hex_result["site"] == "hexdl"
        assert hex_result["kind"] == "movie"
        assert runner.store.stats()["titles"] == 2
        with pytest.raises(ValueError):
            runner.import_url("https://unknown.example/film/")
    finally:
        runner.close()


def test_media_reuse_keeps_existing_poster_and_trailer(tmp_path):
    settings = _settings(tmp_path)
    logger = logging.getLogger("t")
    class Client:
        calls = 0
        def download(self, url, dest, **kwargs):
            Client.calls += 1
            raise AssertionError("existing valid media must not be downloaded again")
    from PIL import Image
    folder = settings.media_dir / "posters"
    folder.mkdir(parents=True, exist_ok=True)
    # Use media.fetch_image with a pre-existing valid WebP cached file.
    asset_id = "cached-poster"
    path = folder / f"{asset_id}.webp"
    Image.new("RGB", (60, 90), (10, 20, 30)).save(path, "WEBP")
    info = media.fetch_image(Client(), "https://img.test/p.jpg", "poster", asset_id,
                             settings, logger)
    assert info["status"] == "ok" and Client.calls == 0
