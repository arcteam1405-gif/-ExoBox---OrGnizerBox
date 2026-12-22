"""No network access, real credentials or paid content required."""
from pathlib import Path
import io
import json
import os
import re
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch, MagicMock

import httpx
from PIL import Image

from plugins import zarfilm as zf
from main import options
from media import convert_clip, media_queue, trailer_url
from network import (Reader, Policy, StopRun, Skip, parse_map, validate_target, crawl, discover,
                     check_content, validate_status)
from storage import Store, import_zip
from tmdb import TMDB

B = zf.BASE
U = B + "/short-film-2021/"
V = B + "/series/first/"
T = B + "/play/456/trailer/"
ROBOTS = """User-agent: *
Disallow: /dashboard/*
Disallow: /series/page/*
Disallow: /all-movie/page/*
Disallow: /wp-content/uploads/*
Disallow: /?s=
Allow: /wp-content/uploads/public/
"""
INDEX = f"""<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
<sitemap><loc>{B}/post-sitemap32.xml</loc><lastmod>2026-01-03</lastmod></sitemap>
<sitemap><loc>{B}/series-sitemap.xml</loc></sitemap>
<sitemap><loc>{B}/actor-sitemap.xml</loc></sitemap>
<sitemap><loc>https://unrelated.example/post-sitemap.xml</loc></sitemap></sitemapindex>"""
MOVIES = f"""<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="https://example.test/">
<url><loc>{B}/</loc></url><url><loc>{U}</loc><lastmod>2026-01-02</lastmod>
<image:image><image:loc>{B}/hidden-2022/</image:loc></image:image></url>
<url><loc>{U}</loc><lastmod>2026-01-02</lastmod></url>
<url><loc>{B}/dashboard/</loc></url><url><loc>{B}/series/other/</loc></url></urlset>"""
SHOWS = f"<urlset><url><loc>{V}</loc><lastmod>2025-01-01</lastmod></url></urlset>"
MOVIE = """
<html><head><script type="application/ld+json">{"@graph":[{"@type":"Movie","name":"Short Film",
"duration":"PT1H34M","actor":[{"name":"K."}],"datePublished":"2025-01-01"}]}</script></head>
<body><header>PRIVATE_HEADER</header><div class="main_single zf-single-hero">
<img class="desktopbg" src="/wp-content/uploads/a-cover.jpg">
<div class="cover_holder"><img src="low.jpg" srcset="/wp-content/uploads/a.jpg 200w, /wp-content/uploads/b.jpg 900w"></div>
<h1 class="inner_title_single">دانلود انیمیشن Short Film 2021</h1>
<h2 class="fa_second_title">فیلم کوتاه</h2><div class="genres_links"><a href="/genre/animation/">انیمیشن</a></div>
<div class="stars"><div class="label">کشور:</div><a>آمریکا</a></div>
<a class="zf-imdb-score" href="https://www.imdb.com/title/tt1234567/">۷٫۴/۱۰</a>
<div class="plot">داستان اصلی</div><a href="/play/456">پخش آنلاین</a>
<a href="/play/456/trailer/">مشاهده تریلر</a><a href="/play/456/trailer/">Trailer</a>
<span class="zf-card-feature" title="زیرنویس فارسی"></span></div>
<div id="moree_details"><div class="item_more_de"><div class="right_side">سال تولید :</div>
<div class="left_side">۲۰۲۱</div></div></div>
<div id="dlbox"><h3>نسخه زیرنویس فارسی چسبیده</h3>SoftSub 1080p</div>
<section id="comments">PRIVATE_COMMENT دوبله فارسی فصل 4 قسمت 9</section></body></html>"""
SHOW = """<html><div class="main_single"><h1>دانلود سریال First</h1><div class="value_text">فصل ۲ قسمت ۳</div>
<span class="zf-card-feature" title="دوبله فارسی"></span></div>
<div id="dlbox">بدون زیرنویس 1080p</div></html>"""
CARD = """<article class="zf-media-card zf-card-movie"><a class="zf-card-link" href="/short-film-2021/"></a>
<h3 class="zf-card-title">Short Film</h3><span class="zf-card-year">2021</span></article>"""


def picture():
    out = io.BytesIO()
    Image.new("RGB", (800, 1200), "navy").save(out, "JPEG")
    return out.getvalue()


class ParserTests(unittest.TestCase):
    def test_movie(self):
        data = zf.parse_detail(MOVIE, U)
        self.assertEqual((data["title_en"], data["title_fa"], data["type"]), ("Short Film", "فیلم کوتاه", "movie"))
        self.assertEqual((data["year"], data["runtime_min"], data["imdb_rating"]), (2021, 94, 7.4))
        self.assertEqual(data["countries"], [{"fa": "آمریکا", "iso": "US"}])
        self.assertEqual(data["animation_kind"], "cartoon")
        self.assertTrue(data["poster_url"].endswith("/b.jpg"))
        self.assertEqual(data["has_hardsub"], 0)
        self.assertEqual(data["has_dub"], 0)
        self.assertEqual(data["has_1080"], 1)
        self.assertEqual(data["trailers"], [{"url": T, "kind": "embed"}])
        self.assertNotIn("PRIVATE", json.dumps(data))

    def test_series(self):
        data = zf.parse_detail(SHOW, V)
        self.assertEqual((data["type"], data["latest_season"], data["latest_episode"]), ("series", 2, 3))
        self.assertEqual((data["has_dub"], data["has_sub"]), (1, 0))
        self.assertEqual(data["versions"], [])

    def test_no_fake_urls(self):
        self.assertEqual(zf.absolute("./movie_files/bg.jpg", U), "")
        self.assertEqual(zf.absolute("file:///C:/image.jpg"), "")
        self.assertEqual(zf.absolute("/trailer.mp4?token=SECRET"), "")
        self.assertEqual(zf.title_url("https://example.org/title-2026/"), "")
        self.assertEqual(zf.title_url("/series/page/"), "")
        self.assertEqual(zf.title_url("/account/", "https://zarfilm.com/", True), "")

    def test_reject_other_pages(self):
        for val in ("", "<div>Sign in</div>", CARD):
            with self.assertRaises(ValueError):
                zf.parse_detail(val, U)

    def test_broken_jsonld(self):
        result = zf.parse_detail(SHOW.replace("<html>", '<html><script type="application/ld+json">{bad}</script>'), V)
        self.assertEqual(result["title_en"], "First")

    def test_unique_listing(self):
        self.assertEqual(zf.parse_listing(CARD * 2 + B, B, re.compile(zf.ITEM)), [U])
        self.assertEqual(zf.parse_listing(CARD.replace("/short-film-2021/", "/members/"), B), [])
        self.assertIsNone(zf.parse_next_page('<a rel="next" href="/all-movie/page/2/">next</a>', B))

    def test_policy(self):
        rules = Policy(ROBOTS + "Crawl-delay: 9\n")
        self.assertFalse(rules.allows(B + "/series/page/2/"))
        self.assertFalse(rules.allows(B + "/wp-content/uploads/image.jpg"))
        self.assertFalse(rules.allows(B + "/?s=search"))
        self.assertTrue(rules.allows(B + "/wp-content/uploads/public/image.jpg"))
        self.assertEqual(rules.delay, 9)
        self.assertTrue(rules.allows(U))
        self.assertTrue(Policy("User-agent: *\nDisallow: /foo$").allows(B + "/foo2"))

    def test_no_player_or_offsite_media(self):
        for url, mode in [(B + "/play/1", "player"), (B + "/playtvshow/2/", "player"),
                          (B + "/downloads/movie.mp4", "clip"), ("https://example.org/trailers/a.mp4", "clip"),
                          (B + "/trailer/../movie.mp4", "clip"), (B + "/dashboard/", "html")]:
            with self.assertRaises(Skip):
                validate_target(url, mode)

    def test_reject_xml_dtd_and_wrong_content(self):
        for raw in (b"<html></html>", b'<!DOCTYPE urlset [<!ENTITY x "x">]><urlset/>', b"bad"):
            with self.assertRaises(Skip):
                list(parse_map(raw))
        self.assertNotIn(B + "/hidden-2022/", dict(parse_map(MOVIES.encode())))

    def test_challenge_and_errors(self):
        for code in (401, 403, 429, 451, 503):
            with self.assertRaises(StopRun):
                validate_status(code)
        for markup in (b"<html><title>Just a moment</title>", b'<form id="login_login_form_zarfilm"></form>'):
            with self.assertRaises(StopRun):
                check_content(markup, "html")
        with self.assertRaises(StopRun):
            check_content(b"<!DOCTYPE html>", "robots")

    def test_options_default(self):
        args = options(["crawl"])
        self.assertFalse(args.all or args.login)
        self.assertEqual(args.limit, 5)


class StorageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.store = Store(self.temp.name)
        self.calls = []
        self.table = {"/robots.txt": ROBOTS, "/sitemap_index.xml": INDEX,
                      "/post-sitemap32.xml": MOVIES, "/series-sitemap.xml": SHOWS,
                      "/short-film-2021/": MOVIE, "/series/first/": SHOW,
                      "/play/456/trailer/": "<html><p>برای پخش تریلر باید اشتراک تهیه کنید</p></html>"}
        def handler(req):
            self.calls.append(req.url.path)
            self.assertEqual(req.url.host, "zarfilm.com")
            self.assertIn("ExoboxCatalog", req.headers["user-agent"])
            value = self.table[req.url.path]
            if isinstance(value, int):
                return httpx.Response(value)
            return httpx.Response(200, content=value)
        self.reader = Reader(transport=httpx.MockTransport(handler))
        self.reader.pace = lambda: None
        self.reader.read_policy()

    def tearDown(self):
        self.reader.close()
        self.store.close()
        self.temp.cleanup()

    def test_resume_and_incremental_update(self):
        crawl(self.store, self.reader, "both", 1)
        self.assertEqual(self.store.export()["queue"], {"parsed": 1, "pending": 1})
        self.assertEqual(crawl(self.store, self.reader, "both", -1), 1)
        self.assertEqual(crawl(self.store, self.reader, "both", -1), 0)
        self.assertEqual(self.calls.count("/short-film-2021/"), 1)
        self.assertEqual(self.calls.count("/post-sitemap32.xml"), 1)
        self.table["/post-sitemap32.xml"] = MOVIES.replace("2026-01-02", "2026-02-01")
        self.assertEqual(crawl(self.store, self.reader, "movie", -1, refresh=True), 1)
        self.assertEqual(self.calls.count("/short-film-2021/"), 2)
        self.assertNotIn("/actor-sitemap.xml", self.calls)
        self.assertFalse(any("/uploads/" in x for x in self.calls))
        self.assertEqual(self.store.export()["assets"]["zarfilm / trailer / link_only"], 1)

    def test_rate_limit_keeps_pending(self):
        self.table["/short-film-2021/"] = 429
        with self.assertRaises(StopRun):
            crawl(self.store, self.reader, "movie", -1)
        self.assertEqual(self.store.export()["queue"], {"pending": 1})

    def test_failed_map(self):
        self.table["/post-sitemap32.xml"] = "<html/>"
        discover(self.store, self.reader, "movie")
        self.assertEqual(self.store.export()["sitemaps"], {"failed": 1})
        self.assertEqual(self.store.export()["titles"], {})

    def test_stale_session(self):
        self.reader.browser_context = MagicMock()
        self.reader.browser_error = RuntimeError
        response = self.reader.browser_context.request.get.return_value
        response.status = 200
        response.headers = {"content-type": "text/html"}
        response.body.return_value = MOVIE.encode()
        with self.assertRaisesRegex(StopRun, "signed_in_marker_missing"):
            self.reader.fetch(U, "html")
        response.dispose.assert_called_once()

    def test_interactive_flow_with_fake_browser(self):
        with patch("playwright.sync_api.sync_playwright") as driver, patch("builtins.input", return_value=""):
            browser = driver.return_value.__enter__.return_value.chromium.launch.return_value
            context = browser.new_context.return_value
            tab = context.new_page.return_value
            tab.goto.return_value.status = 200
            tab.url = B + "/"
            tab.locator.return_value.count.return_value = 1
            self.reader.login()
            self.assertIs(self.reader.browser_context, context)
            context.storage_state.assert_not_called()
            context.cookies.assert_not_called()
            tab.fill.assert_not_called()

    def test_player(self):
        with self.assertRaisesRegex(Skip, "subscription"):
            trailer_url(self.reader, T)
        self.table["/play/456/trailer/"] = '<html><video src="/videos/movie.mp4"></video></html>'
        with self.assertRaisesRegex(Skip, "no_explicit"):
            trailer_url(self.reader, T)
        self.table["/play/456/trailer/"] = '<html><video><source src="/trailers/demo.mp4"></video></html>'
        self.assertEqual(trailer_url(self.reader, T), B + "/trailers/demo.mp4")

    def test_file_validation(self):
        crawl(self.store, self.reader, "movie", -1, media=False)
        with self.store.db:
            self.store.image(U, "poster", "zip", "", picture())
        self.store.audit()
        file = self.store.root / self.store.filename(U, "poster", "zip")
        with Image.open(file) as img:
            self.assertEqual(img.size, (600, 900))
        file.unlink()
        self.store.audit()
        self.assertIn("zip / poster / failed", self.store.export()["assets"])
        with self.assertRaises(OSError):
            self.store.image(U, "poster", "zip", "", b"not an image")

    def test_download_policy_and_repair(self):
        self.table["/robots.txt"] = "User-agent: *\nAllow: /"
        self.reader.read_policy()
        self.table["/wp-content/uploads/b.jpg"] = picture()
        self.table["/wp-content/uploads/a-cover.jpg"] = b"bad"
        crawl(self.store, self.reader, "movie", 1, media=False)
        media_queue(self.store, self.reader, "movie", 1)
        self.assertEqual(self.store.export()["assets"]["zarfilm / banner / failed"], 1)
        self.table["/wp-content/uploads/a-cover.jpg"] = picture()
        media_queue(self.store, self.reader, "movie", 1, True)
        self.assertIn("zarfilm / banner / ok", self.store.export()["assets"])
        self.assertEqual(self.calls.count("/wp-content/uploads/b.jpg"), 1)

    def test_detail_cannot_be_downgraded(self):
        row = zf.parse_detail(MOVIE, U)
        with self.store.db:
            self.store.put(row, "detail")
            self.store.put({"url": U, "type": "movie", "title_en": "Incomplete"}, "card")
        self.assertEqual(self.store.export()["titles"], {"detail / movie": 1})
        self.assertEqual(json.loads((self.store.root / "catalog.jsonl").read_text(encoding="utf-8"))["title_en"], "Short Film")

    def test_tmdb_separate_token(self):
        def handler(req):
            if req.url.host == "image.tmdb.org":
                self.assertNotIn("Authorization", req.headers)
                return httpx.Response(200, content=picture())
            self.assertEqual(req.url.host, "api.themoviedb.org")
            self.assertEqual(req.headers.get("Authorization"), "Bearer example")
            if "/find/" in req.url.path:
                return httpx.Response(200, json={"movie_results": [{"id": 123, "poster_path": "/a.jpg"}]})
            return httpx.Response(200, json={"results": [{"official": True, "type": "Trailer", "site": "YouTube", "key": "abcdefghijk"}]})
        client = TMDB("example", httpx.MockTransport(handler))
        self.addCleanup(client.client.close)
        row = zf.parse_detail(MOVIE, U)
        with self.store.db:
            self.store.put(row, "detail")
        with patch("tmdb.time.sleep"):
            result = client.enrich(self.store, row)
        self.assertEqual(result, ("matched", 123, "https://www.youtube.com/watch?v=abcdefghijk"))
        self.assertIn("tmdb / poster / ok", self.store.export()["assets"])

    @unittest.skipUnless(shutil.which("ffmpeg") and shutil.which("ffprobe"), "FFmpeg unavailable")
    def test_local_mp4_and_invalid_payload(self):
        file = self.store.root / "fixture.mp4"
        subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "color=blue:size=160x90:rate=5",
                        "-t", "1", "-c:v", "libx264", str(file)], check=True)
        self.table["/play/456/trailer/"] = '<html><video src="/trailers/abc.mp4"></video></html>'
        self.table["/trailers/abc.mp4"] = file.read_bytes()
        crawl(self.store, self.reader, "movie", -1)
        self.store.audit()
        self.assertIn("zarfilm / trailer / ok", self.store.export()["assets"])
        with self.assertRaises(ValueError):
            convert_clip(b"<html>not an mp4</html>")

    def test_denial_stops_without_reading_next_title(self):
        self.table["/short-film-2021/"] = 403
        with self.assertRaises(StopRun):
            crawl(self.store, self.reader, "both", -1)
        self.assertNotIn("/series/first/", self.calls)
        self.assertEqual(self.store.export()["queue"], {"pending": 2})

    def test_media_progress_not_double_counted(self):
        crawl(self.store, self.reader, "movie", -1, media=False)
        with self.store.db:
            for origin in ("zip", "tmdb"):
                self.store.image(U, "poster", origin, "", picture())
        report = self.store.export()
        self.assertEqual(report["coverage"]["local_posters"], 1)
        self.assertEqual(report["coverage"]["with_trailer_link"], 1)
        self.assertEqual(report["coverage"]["local_trailers"], 0)

    def test_robots_error_prevents_crawl(self):
        self.table["/robots.txt"] = 404
        with self.assertRaises(StopRun):
            self.reader.read_policy()
        self.assertEqual(set(self.calls), {"/robots.txt"})

    def test_structured_data_fallback(self):
        doc = '<script type="application/ld+json">{"@type":"Movie","name":"Beta","sameAs":"https://www.imdb.com/title/tt7654321/","duration":"PT2H"}</script>'
        record = zf.parse_detail(doc, U)
        self.assertEqual((record["title_en"], record["imdb_id"], record["runtime_min"]), ("Beta", "tt7654321", 120))

    @unittest.skipUnless(os.environ.get("ZARFILM_SAMPLE_ZIP"), "optional original ZIP")
    def test_original_zip(self):
        summary = import_zip(self.store, Path(os.environ["ZARFILM_SAMPLE_ZIP"]))
        self.assertEqual(summary, {"html": 7, "ignored": 4, "detail": 2, "image_errors": 0})
        report = self.store.export()
        self.assertEqual(report["titles"], {"card / movie": 15, "card / series": 30, "detail / series": 2})
        self.assertEqual(report["assets"]["zip / poster / ok"], 2)
        self.assertEqual(report["assets"]["zip / banner / ok"], 2)
        data = [json.loads(line) for line in (self.store.root / "catalog.jsonl").read_text(encoding="utf-8").splitlines()]
        self.assertEqual([(t["imdb_id"], t["year"], t["latest_episode"], t["has_dub"], t["has_sub"])
                          for t in data], [("tt47723123", 2026, 1, 1, 0), ("tt26006612", 2025, 7, 0, 1)])
        self.assertTrue(all(len(t["trailers"]) == 1 and not t["versions"] for t in data))
        self.assertIsNone(data[1]["status"])
        self.assertTrue(data[1]["meta_json"]["fields"]["soft_subtitle"])
        self.assertNotRegex(json.dumps(data), r"(?i)password|captcha_key|nonce|cookie|/dashboard/|/member/|_files/")


if __name__ == "__main__":
    unittest.main()
