"""Example Python scraper plugin for a fictional site (example.test).

Copy this file into the plugins folder (in the app: «افزونه‌های اسکرپر → افزودن افزونه»)
or run it from CLI with ``--plugins-dir``. Everything below is the full contract:
``PLUGIN`` describes the site and ``parse_detail`` returns one title dictionary.
See ``SCRAPER_PLUGIN_GUIDE.md`` for every field and rule.
"""

from __future__ import annotations

import re
from typing import Any
from urllib.parse import urljoin

from catalog_scraper.parsers.common import clean_text, meta, soup_of
from catalog_scraper.utils import (
    dedupe,
    filename_norm,
    host_of,
    normalize_digits,
    parse_release_name,
    unify_persian,
)

PLUGIN = {
    "key": "example",                       # 2-31 lowercase latin chars; must be unique
    "label": "سایت نمونه",
    "base_url": "https://example.test",
    "aliases": ["www.example.test"],
    "requires_login": False,
    "requires_iran_ip": False,
    "listing_pages": ["/movies/", "/series/"],
    "pagination": "{path}page/{page}/",
    "item_path_regex": r"^/(movie|series)/[^/]+/?$",
    "skip_path_regex": r"^/(tag|genre|about|contact)/",
    "sitemap_url": "/sitemap.xml",
}


def parse_listing(html: str, page_url: str, item_regex: str) -> list[dict[str, Any]]:
    """Optional: cards -> [{url, title, type, year, poster_url}]. Used when sitemap is missing."""
    soup = soup_of(html)
    pattern = re.compile(item_regex or r"/[^/]+/?$", re.I)
    found: dict[str, dict[str, Any]] = {}
    for card in soup.select("article.card"):
        link = card.select_one("a[href]")
        if link is None:
            continue
        url = urljoin(page_url, link["href"])
        if not pattern.search(url):
            continue
        year = re.search(r"(19|20)\d{2}", clean_text(card.get_text(" ")))
        img = card.select_one("img")
        found[url] = {
            "url": url,
            "title": clean_text(link.get_text(" ")),
            "type": "series" if "/series/" in url else "movie",
            "year": int(year.group(0)) if year else None,
            "poster_url": urljoin(page_url, img.get("src", "")) if img else "",
        }
    return list(found.values())


def parse_detail(html: str, url: str, base_url: str) -> dict[str, Any]:
    """Required: return one standard title dictionary (all keys below are expected)."""
    soup = soup_of(html)
    for tag in soup(["script", "style", "noscript"]):
        tag.decompose()
    text = unify_persian(normalize_digits(clean_text(soup.get_text(" "))))

    title_fa = clean_text((soup.select_one("h1.fa") or soup.find("h1") or soup).get_text(" "))
    title_en = clean_text((soup.select_one("h1.en") or soup).get_text(" "))
    og_title = meta(soup, "og:title")
    if not title_en:
        title_en = clean_text(og_title)
    year_match = re.search(r"(19|20)\d{2}", clean_text((soup.select_one(".year") or soup).get_text(" ")))
    year = int(year_match.group(0)) if year_match else None

    # --- movie or series: use page signals, not only the URL ---
    is_series = bool(
        re.search(r"/series/", url, re.I)
        or soup.select(".episode, .season")
        or re.search(r"سریال|قسمت\s*\d+|فصل\s*\d+|S\d{1,2}E\d{1,3}", text[:8000])
    )
    kind = "series" if is_series else "movie"

    # --- download links + audio type (dubbed vs hardsub) ---
    links: list[dict[str, Any]] = []
    for anchor in soup.select("a[href]"):
        href = urljoin(url, anchor["href"])
        if not re.search(r"\.(mkv|mp4)(\?|$)", href, re.I):
            continue
        row = unify_persian(normalize_digits(clean_text(anchor.get_text(" "))))
        name = href.rsplit("/", 1)[-1].split("?")[0]
        quality = parse_release_name(name).get("quality")
        if quality not in (480, 720):
            continue
        context = f"{row} {href}"
        audio = "dubbed_dual" if re.search(r"دوبله|dubbed|farsi\.dub|dual", context, re.I) \
            else "hardsub"
        parsed = parse_release_name(name)
        links.append({
            "quality": quality,
            "url": href,
            "season": parsed.get("season") if kind == "series" else None,
            "episode": parsed.get("episode") if kind == "series" else None,
            "filename_norm": filename_norm(name),
            "host": host_of(href),
            "ext": name.rsplit(".", 1)[-1].lower(),
        })

    versions: list[dict[str, Any]] = []
    for audio, label in (("dubbed_dual", "دوبله فارسی"), ("hardsub", "زیرنویس فارسی")):
        rows = [link for link in links if (
            audio == "dubbed_dual") == bool(re.search(
                r"دوبله|dubbed|farsi\.dub|dual",
                link["url"] + " " + link["filename_norm"], re.I))]
        if rows:
            versions.append({
                "audio": audio, "label": label, "season": None, "episodes_count": None,
                "quality": "/".join(f"{q}p" for q in sorted({r["quality"] for r in rows}, reverse=True)),
                "encoder": "", "avg_size": "", "airing": False, "links": rows,
            })

    subtitles = [{"url": urljoin(url, a["href"]), "lang": "fa"}
                 for a in soup.select("a[href$='.srt'], a[href$='.ass']")]

    synopsis = clean_text((soup.select_one(".story") or soup).get_text(" "))[:3000]
    genres = dedupe(clean_text(a.get_text(" ")) for a in soup.select(".genres a"))
    directors = [clean_text(a.get_text(" ")) for a in soup.select(".director a")]
    writers = [clean_text(a.get_text(" ")) for a in soup.select(".writer a")]
    cast_names = [clean_text(a.get_text(" ")) for a in soup.select(".cast a")]
    poster = meta(soup, "og:image")
    banner = meta(soup, "og:image")

    has_dub = any(v["audio"] == "dubbed_dual" for v in versions) or "دوبله فارسی" in text
    has_hardsub = any(v["audio"] == "hardsub" for v in versions) or "زیرنویس چسبیده" in text
    has_sub = bool(subtitles) or "زیرنویس فارسی" in text

    result: dict[str, Any] = {
        "site": PLUGIN["key"],
        "url": url,
        "slug": url.rstrip("/").rsplit("/", 1)[-1],
        "type": kind,                                # movie | series
        "is_animation": int("انیمیشن" in text or "انیمه" in text),
        "animation_kind": "anime" if "انیمه" in text else ("cartoon" if "انیمیشن" in text else None),
        "is_documentary": int("مستند" in text),
        "title_fa": title_fa,
        "title_en": title_en,
        "year": year,
        "aka": [],                                   # other names (list of str)
        "countries": [{"fa": "آمریکا", "iso": "US"}],
        "country_inferred": 0,
        "languages": ["انگلیسی"],
        "genres_fa": genres,
        "genres_slug": [],
        "imdb_rating": 8.1,                          # float or None
        "imdb_id": None,                             # tt1234567 or None
        "tmdb_id": None,
        "runtime_min": 120,
        "age_badge_site": "",
        "mpaa_rating": "",
        "synopsis_short": synopsis[:500],
        "synopsis_full": synopsis,
        "directors": directors,
        "writers": writers,
        "studios": [],
        "status": "completed",                       # completed | airing | upcoming
        "latest_season": 1 if kind == "series" else None,
        "latest_episode": 8 if kind == "series" else None,
        "has_dub": int(has_dub),
        "has_hardsub": int(has_hardsub),
        "has_sub": int(has_sub),
        "dual_audio": int("دو زبانه" in text or "dual audio" in text.lower()),
        "uncut": int("بدون حذف" in text),
        "has_1080": 0,
        "audio_langs": ["fa-dub"] if has_dub else [],
        "subtitle_langs": ["fa"] if has_sub else [],
        "release_dates": {},                         # {"release": "2025-01-01", ...}
        "site_published_at": "",
        "site_updated_note": "",
        "poster_url": poster,
        "banner_url": banner,
        "trailers": [{"url": "https://www.youtube.com/watch?v=...", "kind": "youtube"}],
        "subtitles": subtitles,
        "cast": [{"name_en": name, "name_fa": "", "role_type": "actor",
                  "character_name": "", "billing_order": i}
                 for i, name in enumerate(cast_names, 1)],
        "versions": versions,
        "meta_json": {"page_text": text[:8000], "fields": {"title_en": title_en}},
    }
    return result
