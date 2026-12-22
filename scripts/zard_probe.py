"""Fetch one real Zard detail page (if the site allows it) and parse it."""

from __future__ import annotations

import json
import re
from pathlib import Path

import requests
from bs4 import BeautifulSoup

from catalog_scraper.parsers import zard

s = requests.Session()
s.headers.update({
    "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/131.0.0.0 Safari/537.36",
    "Accept-Language": "fa-IR,fa;q=0.9",
})
r = s.get("https://zardfilm.in/post-sitemap.xml", timeout=40)
urls = re.findall(r"<loc>([^<]+)</loc>", r.text)
movie = [u for u in urls if "/movie/" in u]
print("sitemap:", r.status_code, "urls:", len(urls), "movie:", len(movie), movie[:3])
if not movie:
    raise SystemExit("no movie urls")

for url in movie[:3]:
    d = s.get(url, timeout=40)
    print("\nDETAIL", url, d.status_code, len(d.text))
    if d.status_code != 200:
        print(re.sub(r"\s+", " ", d.text)[:200])
        continue
    Path("catalog_scraper/tests/fixtures/zard-detail.html").write_text(d.text, encoding="utf-8")
    soup = BeautifulSoup(d.text, "lxml")
    print("h1:", [h.get_text(" ", strip=True) for h in soup.select("h1")][:2])
    print("og:title:", (soup.find("meta", property="og:title") or {}).get("content"))
    print("player links:", [a["href"][:150] for a in soup.select("a[href*=player]")][:2])
    print("gapfilm:", [a["href"][:120] for a in soup.select("a[href*=gapfilm]")][:3])
    print("mkv:", len(re.findall(r"\.mkv", d.text)), "srt:", len(re.findall(r"\.srt", d.text)))
    print("classes:", sorted({c for a in soup.select("a[href]") for c in (a.get("class") or [])})[:12])
    data = zard.parse_detail(d.text, url, "https://zardfilm.in")
    print("PARSED:", json.dumps({k: data[k] for k in
        ("title_fa", "title_en", "year", "type", "countries", "genres_fa", "runtime_min",
         "mpaa_rating", "age_badge_site", "has_dub", "has_hardsub", "has_1080",
         "poster_url", "banner_url", "warnings")}, ensure_ascii=False)[:1200])
    print("versions:", [(v["audio"], v["season"], len(v["links"])) for v in data["versions"]])
    break
