# -*- coding: utf-8 -*-
"""HexDL documentary scraper plugin for the Cinematec catalog engine.

Adapted from ``scripts/plugins/hexdl_documentary.py`` and aligned with the
``catalog_scraper`` plugin contract.  Registration key is ``hexdl`` (an
independent source; never mixed with Zarfilm).  Discovery is scoped to the
documentary archive, while detail parsing supports HexDL movie and series
pages because documentaries can use either WordPress content type.
"""

from __future__ import annotations

import json
import re
from html import unescape
from urllib.parse import parse_qs, urljoin, urlparse

from bs4 import BeautifulSoup

PLUGIN = {
    "key": "hexdl",
    "label": "هکس‌دانلود",
    "base_url": "https://hexdl.com",
    "aliases": ["www.hexdl.com"],
    "requires_login": False,
    "requires_iran_ip": False,
    "listing_pages": ["/genre-movies/documentary-movie/"],
    "pagination": "{path}page/{page}/",
    # HexDL uses ordinary one-segment post permalinks for movie/series detail pages.
    "item_path_regex": r"^/[^/?#]+/?$",
    "skip_path_regex": (
        r"^/(?:genre-movies|genre-series|category|tag|page|author|actor|director|"
        r"wp-|feed|search|player|about|contact|privacy-policy)(?:/|$)"
    ),
    "sitemap_url": "/sitemap_index.xml",
}

PARSER_VERSION = "2026-12-21.2"

_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩يك", "01234567890123456789یک")
_COUNTRY_ISO = {
    "آمریکا": "US", "ایالات متحده": "US", "انگلستان": "GB", "بریتانیا": "GB",
    "ایران": "IR", "کانادا": "CA", "فرانسه": "FR", "آلمان": "DE", "ژاپن": "JP",
    "کره جنوبی": "KR", "استرالیا": "AU", "هند": "IN", "چین": "CN",
    "ایتالیا": "IT", "اسپانیا": "ES", "ترکیه": "TR", "روسیه": "RU",
    "مکزیک": "MX", "برزیل": "BR", "سوئد": "SE", "نروژ": "NO",
}


def _clean(value):
    if value is None:
        return ""
    if isinstance(value, (int, float)):
        return value
    value = str(value).replace("\xa0", " ").translate(_DIGITS)
    value = re.sub(r"[\t\r\n ]+", " ", value)
    return value.strip(" \t\r\n|،,؛;:-")


def _text(node):
    return _clean(node.get_text(" ", strip=True)) if node else ""


def _absolute(url, base):
    if not url:
        return ""
    url = unescape(str(url)).replace(r"\/", "/").replace(r"\u0026", "&").strip()
    if url.startswith("data:") or url.startswith("javascript:"):
        return ""
    # Ctrl+S copies point to a local *_files directory, not to the public asset URL.
    if re.match(r"^\.?/?[^/]*_files/", url):
        return ""
    return urljoin(base, url)


def _json_objects(soup):
    """Yield all JSON-LD dicts, including objects nested in @graph/lists."""
    def walk(obj):
        if isinstance(obj, dict):
            yield obj
            for value in obj.values():
                yield from walk(value)
        elif isinstance(obj, list):
            for value in obj:
                yield from walk(value)

    for script in soup.select('script[type="application/ld+json"]'):
        raw = script.string or script.get_text()
        if not raw:
            continue
        try:
            yield from walk(json.loads(raw.strip()))
        except Exception:
            continue


def _type_name(obj):
    typ = obj.get("@type", "")
    if isinstance(typ, list):
        return " ".join(str(x) for x in typ)
    return str(typ)


def _find_schema(objects, wanted):
    wanted = set(wanted)
    for obj in objects:
        if _type_name(obj).lower() in {x.lower() for x in wanted}:
            return obj
    return {}


def _names(value):
    result = []
    if isinstance(value, list):
        for item in value:
            result.extend(_names(item))
    elif isinstance(value, dict):
        name = _clean(value.get("name") or value.get("alternateName"))
        if name:
            result.append(name)
    elif value:
        for part in re.split(r"[,،؛;|]", str(value)):
            part = _clean(part)
            if part:
                result.append(part)
    seen, out = set(), []
    for name in result:
        key = name.casefold()
        if key not in seen:
            seen.add(key)
            out.append(name)
    return out


def _image_url(soup, selector, base):
    node = soup.select_one(selector)
    if not node:
        return ""
    for attr in ("srcset", "data-srcset", "data-src", "data-lazy-src", "src"):
        value = node.get(attr)
        if value:
            if attr.endswith("srcset"):
                parts = [part.strip().split() for part in value.split(",")]
                parts = [p for p in parts if p]
                if parts:
                    value = parts[-1][0]
            return _absolute(value, base)
    return ""


def _best_picture_url(soup, selector, base):
    """Prefer the largest public URL from picture/source/srcset, then img attributes."""
    node = soup.select_one(selector)
    if not node:
        return ""
    picture = node.find_parent("picture")
    if picture:
        for source in picture.select("source[srcset]"):
            candidates = []
            for part in source.get("srcset", "").split(","):
                token = part.strip().split()
                if token:
                    candidates.append(token[0])
            for candidate in reversed(candidates):
                absolute = _absolute(candidate, base)
                if absolute and "_files/" not in absolute:
                    return absolute
    for attr in ("data-src", "data-lazy-src", "srcset", "src"):
        value = node.get(attr)
        if value:
            if attr == "srcset":
                parts = [part.strip().split() for part in value.split(",")]
                parts = [p for p in parts if p]
                if parts:
                    value = parts[-1][0]
            absolute = _absolute(value, base)
            if absolute:
                return absolute
    return ""


def _labeled_info(soup):
    """Read HexDL's label/value facts without assuming a fixed set of labels."""
    result = {}
    for item in soup.select(".hc-info-box .item, .hc-article .item, .hc-info-item, .hc-fact-item"):
        label = _text(item.select_one(".l, .label, dt"))
        value = _text(item.select_one(".v, .value, dd"))
        if label and value:
            result[label.rstrip(":： ")] = value
    return result


def _people_from_cards(soup):
    """Return people separated by HexDL role classes, preserving page order."""
    buckets = {"actors": [], "directors": [], "writers": [], "producers": []}
    for card in soup.select(".hc-person-card"):
        classes = " ".join(card.get("class", [])).lower()
        name = _text(card.select_one(".hc-person-title")) or _text(card)
        if not name:
            continue
        role = _text(card.select_one(".hex-people-role"))
        img = card.select_one("img")
        person = {
            "name": name,
            "role": role,
            "url": _absolute((card.select_one("a[href]") or {}).get("href"), PLUGIN["base_url"]),
            "image_url": _absolute(
                (img or {}).get("src") or (img or {}).get("data-src"), PLUGIN["base_url"]
            ),
        }
        if "--director" in classes or "کارگردان" in role:
            key = "directors"
        elif "--writer" in classes or "نویسنده" in role:
            key = "writers"
        elif "--producer" in classes or "تهیه" in role:
            key = "producers"
        else:
            key = "actors"
        if not any(x["name"].casefold() == name.casefold() for x in buckets[key]):
            buckets[key].append(person)
    return buckets


def _meta(soup, *keys):
    for key in keys:
        node = soup.find("meta", attrs={"property": key}) or soup.find("meta", attrs={"name": key})
        if node and node.get("content"):
            return _clean(node["content"])
    return ""


def _extract_year(text, schema):
    for candidate in (text, schema.get("releaseDate"), schema.get("datePublished")):
        if not candidate:
            continue
        match = re.search(
            r"(?<!\d)((?:19|20)\d{2})(?:\s*[-–/]\s*((?:19|20)\d{2}))?", _clean(candidate)
        )
        if match:
            return int(match.group(1))
    return None


def _extract_runtime(value, page_text):
    if value:
        if isinstance(value, (int, float)):
            return int(value)
        raw = str(value)
        m = re.search(r"PT(?:(\d+)H)?(?:(\d+)M)?", raw, re.I)
        if m and (m.group(1) or m.group(2)):
            return int(m.group(1) or 0) * 60 + int(m.group(2) or 0)
        m = re.search(r"(\d+)\s*(?:دقیقه|min)", raw, re.I)
        if m:
            return int(m.group(1))
    m = re.search(r"(?:مدت زمان|مدت فیلم|زمان فیلم)\s*[:：]?\s*(\d{2,3})\s*(?:دقیقه|min)", page_text, re.I)
    return int(m.group(1)) if m else None


def _get_downloads(soup, base, is_series):
    versions = []
    has_dub = has_hardsub = has_1080 = False
    subtitles = []
    grouped = {}

    cards = soup.select(".hc-download-area .hexbox-card")
    for card in cards:
        classes = " ".join(card.get("class", []))
        if "collection" in classes:
            continue
        card_text = _text(card)
        if not card_text:
            continue
        data_variant = _clean(card.get("data-variant", "")).lower()
        for a in card.select("a[href]"):
            href = _absolute(a.get("href"), base)
            if not href:
                continue
            label = _text(a)
            combined = (card_text + " " + label + " " + href).lower()
            if re.search(r"\.(?:srt|ass|ssa|sub|vtt)(?:\?|$)", href, re.I):
                lang = "fa" if re.search(r"fa|persian|فارسی", combined, re.I) else "und"
                subtitles.append({"url": href, "lang": lang})
                continue
            if "hex-chip" not in (a.get("class") or []):
                continue
            qmatch = re.search(r"(?<!\d)(480|720|1080)\s*p?(?!\d)", label + " " + href, re.I)
            if not qmatch:
                continue
            quality = int(qmatch.group(1))
            if quality == 1080:
                has_1080 = True
                continue
            season = episode = None
            for key in ("season", "episode"):
                vals = parse_qs(urlparse(href).query).get(key)
                if vals and vals[0].isdigit():
                    if key == "season":
                        season = int(vals[0])
                    else:
                        episode = int(vals[0])
            if season is None:
                m = re.search(r"S(\d{1,2})[ ._-]*E(\d{1,3})", href, re.I)
                if m:
                    season, episode = int(m.group(1)), int(m.group(2))
            if season is None:
                m = re.search(r"فصل\s*(\d+)", card_text)
                if m:
                    season = int(m.group(1))
            if episode is None:
                m = re.search(r"قسمت\s*(\d+)", card_text)
                if m:
                    episode = int(m.group(1))
            is_dub = bool(data_variant == "dub" or re.search(r"dub|دوبله|farsi\.dub|dual", combined, re.I))
            is_sub = bool(
                data_variant == "sub"
                or re.search(r"subbed|farsi\.sub|زیرنویس چسبیده|زیرنویس فارسی", combined, re.I)
            )
            audio = "dubbed_dual" if is_dub else "hardsub"
            if is_dub:
                has_dub = True
            elif is_sub:
                has_hardsub = True
            group_key = (audio, season)
            group = grouped.setdefault(group_key, {
                "audio": audio,
                "label": ("دوبله فارسی" if audio == "dubbed_dual" else "زیرنویس چسبیده")
                + (f" فصل {season}" if season else ""),
                "season": season,
                "episodes_count": None,
                "quality": f"{quality}p",
                "encoder": "",
                "avg_size": "",
                "airing": False,
                "links": [],
            })
            group["links"].append({
                "quality": quality,
                "url": href,
                "season": season,
                "episode": episode,
                "filename_norm": re.sub(
                    r"[^a-z0-9]+", "_", urlparse(href).path.rsplit("/", 1)[-1].lower()
                ).strip("_"),
                "host": urlparse(href).netloc,
                "ext": urlparse(href).path.rsplit(".", 1)[-1].lower()
                if "." in urlparse(href).path else "",
            })
    for group in grouped.values():
        group["episodes_count"] = len(
            {link["episode"] for link in group["links"] if link.get("episode")}
        ) or None
        group["quality"] = "/".join(
            f"{q}p" for q in sorted({link["quality"] for link in group["links"]}, reverse=True)
        )
    versions.extend(grouped.values())

    for episode in soup.select(".hex-cinema-play-selector__episode"):
        for a in episode.select("a[href]"):
            label = _text(a)
            variant = _clean(a.get("data-variant", "")).lower()
            if variant == "dub" or "دوبله" in label:
                has_dub = True
            elif variant == "sub" or "زیرنویس" in label:
                has_hardsub = True

    body_text = _text(soup.select_one(".hc-download-area") or soup.body)
    if re.search(r"دوبله\s*فارسی|نسخه\s*دوبله", body_text):
        has_dub = True
    if re.search(r"زیرنویس\s*چسبیده|نسخه\s*زیرنویس", body_text):
        has_hardsub = True
    if re.search(r"\b1080p\b|کیفیت\s*۱۰۸۰", body_text, re.I):
        has_1080 = True

    for a in soup.select("a[href]"):
        href = _absolute(a.get("href"), base)
        if href and re.search(r"\.(?:srt|ass|ssa|sub|vtt)(?:\?|$)", href, re.I):
            subtitles.append({
                "url": href,
                "lang": "fa" if re.search(r"fa|persian|فارسی", href + " " + _text(a), re.I) else "und",
            })
    unique_subs, seen_subs = [], set()
    for item in subtitles:
        if item["url"] not in seen_subs:
            seen_subs.add(item["url"])
            unique_subs.append(item)
    return versions, has_dub, has_hardsub, bool(unique_subs), has_1080, unique_subs


def parse_listing(html: str, page_url: str, item_regex: str = None):
    """Return standard listing dicts from HexDL archive cards."""
    soup = BeautifulSoup(html, "html.parser")
    pattern = re.compile(item_regex or PLUGIN["item_path_regex"], re.I)
    found, seen = [], set()
    selectors = [
        ".hexbox-card--collection a.hexbox-card__link[href]",
        "article a[href]",
        ".hc-post-card a[href]",
        ".post-card a[href]",
        ".movie-item a[href]",
        ".archive-item a[href]",
    ]
    candidates = []
    for selector in selectors:
        candidates.extend(soup.select(selector))
    if not candidates:
        candidates = soup.select("a[href]")
    host = urlparse(PLUGIN["base_url"]).netloc
    for a in candidates:
        href = _absolute(a.get("href"), page_url)
        parsed = urlparse(href)
        if parsed.netloc.lower() not in (host, "www." + host):
            continue
        path = parsed.path or "/"
        if not pattern.match(path):
            continue
        if re.search(PLUGIN["skip_path_regex"], path, re.I):
            continue
        if path.rstrip("/") == "/genre-movies/documentary-movie":
            continue
        if re.search(r"/page/\d+/?$", path):
            continue
        clean_url = parsed.scheme + "://" + parsed.netloc + path
        if clean_url not in seen:
            seen.add(clean_url)
            title = _text(a.select_one(".hexbox-card__title, .hcPostTitle, h2, h3")) or _text(a)
            img = a.select_one("img")
            poster = _absolute(
                (img.get("src") or img.get("data-src")) if img else "", page_url
            )
            found.append({
                "site": PLUGIN["key"],
                "url": clean_url,
                "title": title[:200],
                "type": "movie",
                "poster_url": poster,
            })
    return found


def parse_next_page(html: str, page_url: str):
    soup = BeautifulSoup(html, "html.parser")
    node = soup.find("link", rel="next")
    if node and node.get("href"):
        return _absolute(node["href"], page_url)
    for a in soup.select("a.next, a.next.page-numbers, .pagination a[rel='next'], a[aria-label*='بعدی']"):
        if a.get("href"):
            return _absolute(a["href"], page_url)
    return None


def _extract_imdb_rating(soup, objects):
    """Return an IMDb rating only when the page has explicit IMDb evidence."""
    def valid(value):
        try:
            number = float(str(value).replace("٫", ".").replace(",", ".").translate(_DIGITS))
        except (TypeError, ValueError):
            return None
        return number if 0 < number <= 10 else None

    page_text = _clean(soup.get_text(" ", strip=True) or "").translate(_DIGITS)
    for match in re.finditer(r"IMDb[^0-9]{0,16}(\d+(?:[.,٫]\d+)?)", page_text, re.I):
        value = valid(match.group(1))
        if value is not None:
            return value
    for node in soup.select("[class*='imdb' i], [id*='imdb' i], [data-imdb-rating]"):
        raw = node.get("data-imdb-rating") or _text(node)
        match = re.search(r"\d+(?:[.,٫]\d+)?", str(raw).translate(_DIGITS))
        if match:
            value = valid(match.group(0))
            if value is not None:
                return value
    for obj in objects:
        if not isinstance(obj, dict):
            continue
        aggregate = obj.get("aggregateRating")
        if not isinstance(aggregate, dict) or aggregate.get("ratingValue") is None:
            continue
        marker = " ".join(
            str(x) for x in (
                obj.get("@id"), obj.get("url"), obj.get("sameAs"), obj.get("@type"),
                aggregate.get("url"), aggregate.get("author"),
            ) if x
        ).lower()
        if "imdb" in marker:
            value = valid(aggregate.get("ratingValue"))
            if value is not None:
                return value
    return None


def parse_detail(html: str, url: str, base_url: str) -> dict:
    soup = BeautifulSoup(html, "html.parser")
    page_url = _absolute(url, base_url)
    objects = list(_json_objects(soup))
    schema = _find_schema(objects, {"Movie", "TVSeries", "VideoObject"})
    article_schema = _find_schema(objects, {"Article", "NewsArticle", "BlogPosting"})

    hex_schema = {}
    for obj in objects:
        if obj.get("@id", "").endswith("#title") or _type_name(obj).lower() in {"movie", "tvseries"}:
            hex_schema = obj
            if _type_name(obj).lower() in {"movie", "tvseries"}:
                break
    if hex_schema:
        schema = hex_schema

    h1 = soup.select_one("h1.hc-main-title") or soup.find("h1")
    fa_node = h1.select_one(".hc-title-fa") if h1 else None
    en_node = h1.select_one(".hc-sub-title") if h1 else None
    raw_title_fa = _text(fa_node)
    raw_title_en = _text(en_node)
    title_fa = raw_title_fa or _meta(soup, "og:title") or _text(h1)
    title_en = raw_title_en
    title_fa = re.sub(r"^(?:دانلود\s*)?(?:فیلم|سریال)\s*", "", title_fa).strip()
    visible_year = re.search(r"\s+((?:19|20)\d{2})(?:\s*[-?]\s*(?:19|20)\d{2})?$", title_en)
    release_year = _extract_year("", {"releaseDate": schema.get("releaseDate")})
    if visible_year and (release_year is None or int(visible_year.group(1)) == release_year):
        title_en = title_en[: visible_year.start()].strip()
    title_fa = title_fa or _clean(schema.get("name"))
    title_en = title_en or _clean(schema.get("alternateName"))
    if not title_en:
        title_en = _clean(schema.get("name")) if title_fa != _clean(schema.get("name")) else ""

    classes = " ".join(soup.body.get("class", [])) if soup.body else ""
    content_type = _clean(
        (soup.select_one(".hc-access-download") or {}).get("data-content-type", "")
    ).lower()
    schema_type = _type_name(schema).lower()
    is_series = (
        content_type == "series"
        or "hex-cinema-content-series" in classes
        or schema_type == "tvseries"
        or bool(soup.select_one(".hex-cinema-play-selector__episode"))
    )
    media_type = "series" if is_series else "movie"

    article = soup.select_one(".hc-article") or soup.select_one("article") or soup.body
    article_text = _text(article)
    body_text = _text(soup.body)
    synopsis = _clean(schema.get("description"))
    if not synopsis:
        for selector in (".hc-plot", ".hc-synopsis", ".hc-description", ".hc-story", ".hc-summary"):
            node = soup.select_one(selector)
            if node and _text(node):
                synopsis = _text(node)
                break
    if not synopsis:
        for p in (article.select("p") if article else []):
            candidate = _text(p)
            if len(candidate) > 70:
                synopsis = candidate
                break
    synopsis = synopsis[:12000]

    genres = _names(schema.get("genre"))
    if not genres:
        genres = [_text(a) for a in soup.select(".hc-genres a, .hc-genre a, a[rel='tag']") if _text(a)]
    countries = _names(schema.get("countryOfOrigin") or schema.get("country"))
    if not countries:
        countries = [_text(a) for a in soup.select(".hc-country a, .hc-meta-country a") if _text(a)]
    people_cards = _people_from_cards(soup)
    directors = [x["name"] for x in people_cards["directors"]] or _names(schema.get("director"))
    writers = (
        [x["name"] for x in people_cards["writers"]]
        or _names(schema.get("creator"))
        or _names(schema.get("writer"))
    )
    producers = [x["name"] for x in people_cards["producers"]]
    cast = []
    card_cast = people_cards["actors"]
    if card_cast:
        for person in card_cast:
            cast.append({
                "name_en": person["name"], "name_fa": "", "character_name": "",
                "billing_order": len(cast) + 1,
                "profile_url": person["url"], "image_url": person["image_url"],
            })
    else:
        for person in (schema.get("actor") or []):
            if isinstance(person, dict) and _clean(person.get("name")):
                cast.append({
                    "name_en": _clean(person.get("name")), "name_fa": "", "character_name": "",
                    "billing_order": len(cast) + 1,
                    "profile_url": _clean(person.get("url")), "image_url": "",
                })

    poster = _meta(soup, "og:image", "twitter:image") or _best_picture_url(
        soup, ".hc-poster-img", page_url
    )
    banner = _best_picture_url(soup, ".hc-backdrop-img", page_url)
    if not banner:
        banner = _meta(soup, "hexdl:backdrop")
    if not banner:
        for node in soup.select(".hex-cinematic-ambient-bg[style], .hc-hero-backdrop[style]"):
            match = re.search(r"url\([\"']?(https?://[^\"')]+)", node.get("style", ""), re.I)
            if match:
                banner = match.group(1)
                break
    if banner == poster:
        banner = ""

    imdb_id = ""
    for obj in objects:
        same = obj.get("sameAs") or []
        if isinstance(same, str):
            same = [same]
        for item in same:
            m = re.search(r"imdb\.com/title/(tt\d+)", str(item), re.I)
            if m:
                imdb_id = m.group(1)
                break
        if imdb_id:
            break
    tmdb_id = None
    for obj in objects:
        same = obj.get("sameAs") or []
        if not isinstance(same, list):
            same = [same]
        for item in same:
            m = re.search(r"themoviedb\.org/(?:movie|tv)/(\d+)", str(item), re.I)
            if m:
                tmdb_id = m.group(1)
                break
        if tmdb_id:
            break

    aggregate = schema.get("aggregateRating") or {}
    rating = _extract_imdb_rating(soup, objects)

    runtime = _extract_runtime(schema.get("duration") or schema.get("timeRequired"), body_text)
    year = release_year or (int(visible_year.group(1)) if visible_year else None)
    if not year:
        year = _extract_year(raw_title_fa, schema)
    versions, has_dub, has_hardsub, has_sub, has_1080, subtitles = _get_downloads(
        soup, page_url, is_series
    )

    full_lower = (article_text + " " + body_text[:12000]).lower()
    if re.search(r"بدون\s*دوبله|فاقد\s*دوبله", full_lower):
        has_dub = False
    if re.search(r"بدون\s*زیرنویس|زیرنویس\s*ندارد", full_lower):
        has_hardsub = False
    audio_langs = []
    if has_dub:
        audio_langs.append("fa-dub")
    if has_hardsub:
        audio_langs.append("fa-sub")

    labeled_info = _labeled_info(soup)
    labeled_genres = " ".join(
        value for key, value in labeled_info.items() if "ژانر" in key or "دسته" in key
    )
    # Documentary is a real fact from genres or article section, never from
    # the site URL alone.  The archive listing is only a discovery scope.
    is_documentary = int(
        any("مستند" in g.lower() or "documentary" in g.lower() for g in genres)
        or any(
            "مستند" in x.lower() or "documentary" in x.lower()
            for x in _names(article_schema.get("articleSection"))
        )
        or "مستند" in labeled_genres
        or "documentary" in labeled_genres.lower()
    )

    published = _clean(article_schema.get("datePublished") or _meta(soup, "article:published_time"))
    modified = _clean(article_schema.get("dateModified") or _meta(soup, "article:modified_time"))
    trailer_list = []
    trailer = schema.get("trailer")
    if isinstance(trailer, dict):
        turl = _absolute(trailer.get("contentUrl") or trailer.get("embedUrl"), page_url)
        if turl:
            kind = "direct" if urlparse(turl).path.lower().endswith((".mp4", ".m3u8", ".webm")) else "embed"
            trailer_list.append({"url": turl, "kind": kind})
    for iframe in soup.select(".hc-trailer iframe, iframe[src*='youtube'], iframe[src*='aparat']"):
        src = _absolute(iframe.get("src"), page_url)
        if src:
            kind = "youtube" if "youtube" in src else "aparat" if "aparat" in src else "embed"
            trailer_list.append({"url": src, "kind": kind})
    for video in soup.select("video source[src], video[src]"):
        src = _absolute(video.get("src"), page_url)
        if src:
            trailer_list.append({"url": src, "kind": "direct"})

    info_text = "\n".join(
        _text(x)
        for x in soup.select(".hc-info, .hc-meta, .hc-facts, .hc-details, .hc-hero-meta, .hc-article .item")
        if _text(x)
    )
    if not writers:
        writers = _names(labeled_info.get("نویسنده", ""))
    runtime = runtime or _extract_runtime(
        labeled_info.get("مدت زمان") or labeled_info.get("مدت فیلم") or labeled_info.get("زمان فیلم"),
        body_text,
    )
    status = "completed"
    if re.search(r"در\s*حال\s*پخش", body_text[:6000]):
        status = "airing"
    elif re.search(r"به\s*زودی|بزودی", body_text[:6000]):
        status = "upcoming"

    season_values = [
        link["season"] for version in versions for link in version.get("links") or []
        if link.get("season")
    ] or [int(x) for x in re.findall(r"فصل\s*(\d+)", body_text)]
    episode_values = [
        link["episode"] for version in versions for link in version.get("links") or []
        if link.get("episode")
    ] or [int(x) for x in re.findall(r"قسمت\s*(\d+)", body_text)]
    fields = {
        "title_fa": title_fa, "title_en": title_en, "year": year,
        "countries": countries, "languages": _names(schema.get("inLanguage")),
        "genres": genres, "directors": directors, "writers": writers,
        "studios": _names(schema.get("productionCompany")), "producers": producers,
        "cast": cast, "people_cards": people_cards, "labeled_info": labeled_info,
        "aka": _names(schema.get("alternateName")), "synopsis": synopsis,
        "release_dates": {"published": published, "modified": modified},
        "imdb_rating": rating, "runtime_min": runtime,
        "content_rating": _clean(schema.get("contentRating")),
        "imdb_id": imdb_id, "tmdb_id": tmdb_id,
    }
    page_text = _clean(soup.body.get_text(" ", strip=True) if soup.body else "")[:8000]
    info_text = (info_text or article_text)[:4000]

    if not title_en and not year and not genres and not versions:
        raise ValueError("not a title page (no title, year, genre or download links)")

    languages = _names(schema.get("inLanguage"))
    countries_clean = [{"fa": c, "iso": _COUNTRY_ISO.get(c, "")} for c in countries]
    return {
        "site": PLUGIN["key"],
        "url": page_url,
        "slug": urlparse(page_url).path.strip("/").split("/")[-1],
        "type": media_type,
        "title_fa": title_fa or title_en,
        "title_en": title_en or None,
        "aka": _names(schema.get("alternateName")),
        "year": year,
        "is_animation": 1 if any(x in " ".join(genres).lower() for x in ("انیمیشن", "animation", "anime")) else 0,
        "animation_kind": "anime" if "anime" in " ".join(genres).lower() else (
            "cartoon" if "انیمیشن" in " ".join(genres) else None
        ),
        "is_documentary": is_documentary,
        "countries": countries_clean,
        "languages": languages,
        "genres_fa": genres,
        "genres_slug": [],
        "imdb_rating": rating,
        "imdb_id": imdb_id or None,
        "tmdb_id": tmdb_id,
        "runtime_min": runtime,
        "age_badge_site": _clean(schema.get("contentRating")),
        "mpaa_rating": _clean(schema.get("contentRating")),
        "synopsis_short": synopsis[:500],
        "synopsis_full": synopsis,
        "directors": directors,
        "writers": writers,
        "studios": _names(schema.get("productionCompany")),
        "producers": producers,
        "status": status,
        "latest_season": max(season_values) if season_values else None,
        "latest_episode": max(episode_values) if episode_values else None,
        "budget_usd": None,
        "box_office_usd": None,
        "like_pct": None,
        "likes": None,
        "dislikes": None,
        "user_rating_pct": None,
        "votes": int(aggregate.get("ratingCount"))
        if isinstance(aggregate, dict) and str(aggregate.get("ratingCount", "")).isdigit()
        else None,
        "has_dub": int(has_dub),
        "has_hardsub": int(has_hardsub),
        "has_sub": int(has_sub),
        "dual_audio": int(has_dub),
        "uncut": 1 if re.search(r"بدون\s*حذفیات|نسخه\s*کامل|uncut", full_lower, re.I) else 0,
        "has_1080": int(has_1080),
        "audio_langs": audio_langs,
        "subtitle_langs": ["fa"] if has_hardsub or has_sub else [],
        "release_dates": {"published": published, "modified": modified},
        "site_published_at": published,
        "site_updated_note": modified,
        "poster_url": poster,
        "banner_url": banner,
        "trailers": trailer_list,
        "subtitles": subtitles,
        "cast": cast,
        "versions": versions,
        "meta_json": {
            "page_text": page_text,
            "info_text": info_text,
            "fields": fields,
        },
        "warnings": [],
        "parser_version": PARSER_VERSION,
    }
