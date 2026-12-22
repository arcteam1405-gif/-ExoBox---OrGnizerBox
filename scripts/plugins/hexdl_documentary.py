# -*- coding: utf-8 -*-
"""HexDL documentary scraper plugin for Cinematec catalog_scraper.

Discovery is intentionally scoped to HexDL's documentary genre archive.
Detail parsing supports HexDL movie and series pages because documentary
entries can be published using either WordPress content type.
"""

import json
from html import unescape
import re
from urllib.parse import urljoin, urlparse, parse_qs
from bs4 import BeautifulSoup

PLUGIN = {
    "key": "hexdl_doc",
    "label": "هکس دانلود - مستندها",
    "base_url": "https://hexdl.com",
    "aliases": ["www.hexdl.com"],
    "requires_login": False,
    "requires_iran_ip": False,
    "listing_pages": ["/genre-movies/documentary-movie/"],
    "pagination": "{path}page/{page}/",
    # HexDL uses ordinary one-segment post permalinks for movie/series detail pages.
    "item_path_regex": r"^/[^/?#]+/?$",
    "skip_path_regex": r"^/(?:genre-movies|genre-series|category|tag|page|author|actor|director|wp-|feed|search|player|about|contact|privacy-policy)(?:/|$)",
    "sitemap_url": "/sitemap_index.xml",
}

PARSER_VERSION = "2026-12-21.1"

_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789")


def _clean(value):
    if value is None:
        return ""
    if isinstance(value, (int, float)):
        return value
    value = str(value).replace("\u200c", " ").replace("\xa0", " ")
    value = value.translate(_DIGITS)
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
    for attr in ("srcset", "data-src", "data-lazy-src", "src"):
        value = node.get(attr)
        if value:
            if attr == "srcset":
                value = value.split(",")[-1].strip().split()[0]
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
                value = value.split(",")[-1].strip().split()[0]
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
        person = {"name": name, "role": role, "url": _absolute((card.select_one("a[href]") or {}).get("href"), PLUGIN["base_url"]),
                  "image_url": _absolute((img or {}).get("src") or (img or {}).get("data-src"), PLUGIN["base_url"])}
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
        match = re.search(r"(?<!\d)((?:19|20)\d{2})(?:\s*[-–/]\s*((?:19|20)\d{2}))?", _clean(candidate))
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

    # HexDL's current download UI: movie cards and series episode cards.
    cards = soup.select(".hc-download-area .hexbox-card")
    for card in cards:
        classes = " ".join(card.get("class", []))
        if "collection" in classes:
            continue
        card_text = _text(card)
        if not card_text:
            continue
        data_variant = _clean(card.get("data-variant", "")).lower()
        # Episode cards contain separate dubbed/subtitled blocks and links.
        anchors = card.select("a[href]")
        for a in anchors:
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
            qmatch = re.search(r"(?<!\d)(480|720|1080)\s*p?", label + " " + href, re.I)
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
                    if key == "season": season = int(vals[0])
                    else: episode = int(vals[0])
            if season is None:
                m = re.search(r"S(\d{1,2})[ ._-]*E(\d{1,3})", href, re.I)
                if m:
                    season, episode = int(m.group(1)), int(m.group(2))
            if season is None:
                m = re.search(r"فصل\s*(\d+)", card_text)
                if m: season = int(m.group(1))
            if episode is None:
                m = re.search(r"قسمت\s*(\d+)", card_text)
                if m: episode = int(m.group(1))
            is_dub = bool(data_variant == "dub" or re.search(r"dub|دوبله|farsi\.dub|dual", combined, re.I))
            is_sub = bool(data_variant == "sub" or re.search(r"subbed|farsi\.sub|زیرنویس چسبیده|زیرنویس فارسی", combined, re.I))
            audio = "dubbed_dual" if is_dub else "hardsub" if is_sub else "hardsub"
            if is_dub: has_dub = True
            elif is_sub: has_hardsub = True
            group_key = (audio, season)
            group = grouped.setdefault(group_key, {
                "audio": audio,
                "label": ("دوبله فارسی" if audio == "dubbed_dual" else "زیرنویس چسبیده") + (f" فصل {season}" if season else ""),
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
                "filename_norm": re.sub(r"[^a-z0-9]+", "_", urlparse(href).path.rsplit("/", 1)[-1].lower()).strip("_"),
                "host": urlparse(href).netloc,
                "ext": urlparse(href).path.rsplit(".", 1)[-1].lower() if "." in urlparse(href).path else "",
            })
    versions.extend(grouped.values())

    # Legacy/alternate episode selector: player URLs are not direct download URLs,
    # but retain their existence as evidence of available audio variants.
    for episode in soup.select(".hex-cinema-play-selector__episode"):
        txt = _text(episode)
        sm = re.search(r"فصل\s*(\d+)", txt)
        em = re.search(r"قسمت\s*(\d+)", txt)
        season = int(sm.group(1)) if sm else 1
        ep = int(em.group(1)) if em else None
        for a in episode.select("a[href]"):
            label = _text(a)
            variant = _clean(a.get("data-variant", "")).lower()
            if variant == "dub" or "دوبله" in label:
                has_dub = True
            elif variant == "sub" or "زیرنویس" in label:
                has_hardsub = True

    # Text fallbacks cover older HexDL download markup and explicit page labels.
    body_text = _text(soup.select_one(".hc-download-area") or soup.body)
    if re.search(r"دوبله\s*فارسی|نسخه\s*دوبله", body_text):
        has_dub = True
    if re.search(r"زیرنویس\s*چسبیده|نسخه\s*زیرنویس", body_text):
        has_hardsub = True
    if re.search(r"\b1080p\b|کیفیت\s*۱۰۸۰", body_text, re.I):
        has_1080 = True

    # A subtitle file is distinct from a hard-subbed video version.
    for a in soup.select('a[href]'):
        href = _absolute(a.get('href'), base)
        if href and re.search(r"\.(?:srt|ass|ssa|sub|vtt)(?:\?|$)", href, re.I):
            subtitles.append({"url": href, "lang": "fa" if re.search(r"fa|persian|فارسی", href + " " + _text(a), re.I) else "und"})
    unique_subs, seen_subs = [], set()
    for item in subtitles:
        if item["url"] not in seen_subs:
            seen_subs.add(item["url"]); unique_subs.append(item)
    return versions, has_dub, has_hardsub, bool(unique_subs), has_1080, unique_subs


def parse_listing(html: str, page_url: str, item_regex: str = None):
    """Return same-site detail URLs from HexDL archive cards; pagination is engine-managed."""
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
        # Do not index pagination, taxonomy archives, or the category page itself.
        if path.rstrip("/") == "/genre-movies/documentary-movie":
            continue
        if re.search(r"/page/\d+/?$", path):
            continue
        clean_url = parsed.scheme + "://" + parsed.netloc + path
        if clean_url not in seen:
            seen.add(clean_url); found.append(clean_url)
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
    """Return an IMDb rating only when the page has explicit IMDb evidence.

    The JSON-LD ``aggregateRating`` on HexDL is the website's own score
    (often a satisfaction percentage) and is NOT an IMDb rating. It is used
    only when the rated object itself points to IMDb. Explicit IMDb text or
    an IMDb-named DOM element is also accepted. Values outside 0 < r <= 10
    are rejected instead of being rescaled or rounded.
    """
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
        marker = " ".join(str(x) for x in (
            obj.get("@id"), obj.get("url"), obj.get("sameAs"), obj.get("@type"),
            aggregate.get("url"), aggregate.get("author"),
        ) if x).lower()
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

    # HexDL's own schema is preferred over generic WordPress Article metadata.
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
    schema_title_en = _clean(schema.get("alternateName"))
    if (visible_year and title_en != schema_title_en
            and (release_year is None or int(visible_year.group(1)) == release_year)):
        title_en = title_en[:visible_year.start()].strip()
    title_fa = title_fa or _clean(schema.get("name"))
    title_en = title_en or _clean(schema.get("alternateName"))
    if not title_en:
        title_en = _clean(schema.get("name")) if title_fa != _clean(schema.get("name")) else ""

    classes = " ".join(soup.body.get("class", [])) if soup.body else ""
    content_type = _clean((soup.select_one(".hc-access-download") or {}).get("data-content-type", "")).lower()
    schema_type = _type_name(schema).lower()
    is_series = content_type == "series" or "hex-cinema-content-series" in classes or schema_type == "tvseries" or bool(soup.select_one(".hex-cinema-play-selector__episode"))
    media_type = "series" if is_series else "movie"

    # Main story and visible info text.
    article = soup.select_one(".hc-article") or soup.select_one("article") or soup.body
    article_text = _text(article)
    body_text = _text(soup.body)
    synopsis = _clean(schema.get("description"))
    if not synopsis:
        for selector in (".hc-plot", ".hc-synopsis", ".hc-description", ".hc-story", ".hc-summary"):
            node = soup.select_one(selector)
            if node and _text(node):
                synopsis = _text(node); break
    if not synopsis:
        # Find a plausible paragraph under hero, excluding metadata labels.
        for p in (article.select("p") if article else []):
            candidate = _text(p)
            if len(candidate) > 70:
                synopsis = candidate; break
    synopsis = synopsis[:12000]

    genres = _names(schema.get("genre"))
    if not genres:
        genres = [_text(a) for a in soup.select(".hc-genres a, .hc-genre a, a[rel='tag']") if _text(a)]
    countries = _names(schema.get("countryOfOrigin") or schema.get("country"))
    if not countries:
        countries = [_text(a) for a in soup.select(".hc-country a, .hc-meta-country a") if _text(a)]
    people_cards = _people_from_cards(soup)
    directors = [x["name"] for x in people_cards["directors"]] or _names(schema.get("director"))
    writers = [x["name"] for x in people_cards["writers"]] or _names(schema.get("creator")) or _names(schema.get("writer"))
    producers = [x["name"] for x in people_cards["producers"]]
    cast = []
    # Prefer HexDL's visible cast cards because they retain the site's actual role list.
    card_cast = people_cards["actors"]
    if card_cast:
        for person in card_cast:
            cast.append({"name_en": person["name"], "name_fa": "", "character_name": "", "billing_order": len(cast) + 1,
                         "profile_url": person["url"], "image_url": person["image_url"]})
    else:
        for person in (schema.get("actor") or []):
            if isinstance(person, dict) and _clean(person.get("name")):
                cast.append({"name_en": _clean(person.get("name")), "name_fa": "", "character_name": "", "billing_order": len(cast) + 1,
                             "profile_url": _clean(person.get("url")), "image_url": ""})

    poster = _meta(soup, "og:image", "twitter:image") or _best_picture_url(soup, ".hc-poster-img", page_url)
    banner = _best_picture_url(soup, ".hc-backdrop-img", page_url)
    if not banner:
        banner = _meta(soup, "hexdl:backdrop")
    if not banner:
        # HexDL also publishes the full-resolution backdrop in an inline CSS background.
        for node in soup.select(".hex-cinematic-ambient-bg[style], .hc-hero-backdrop[style]"):
            match = re.search(r"url\([\"']?(https?://[^\"')]+)", node.get("style", ""), re.I)
            if match:
                banner = match.group(1)
                break

    imdb_id = ""
    for obj in objects:
        same = obj.get("sameAs") or []
        if isinstance(same, str): same = [same]
        for item in same:
            m = re.search(r"imdb\.com/title/(tt\d+)", str(item), re.I)
            if m: imdb_id = m.group(1); break
        if imdb_id: break
    tmdb_id = None
    for obj in objects:
        for item in (obj.get("sameAs") or [] if isinstance(obj.get("sameAs") or [], list) else [obj.get("sameAs")]):
            m = re.search(r"themoviedb\.org/(?:movie|tv)/(\d+)", str(item), re.I)
            if m: tmdb_id = m.group(1); break
        if tmdb_id: break

    aggregate = schema.get("aggregateRating") or {}
    rating = _extract_imdb_rating(soup, objects)

    runtime = _extract_runtime(schema.get("duration") or schema.get("timeRequired"), body_text)
    year = release_year or (int(visible_year.group(1)) if visible_year else None)
    if not year:
        year = _extract_year(raw_title_fa, schema)
    versions, has_dub, has_hardsub, has_sub, has_1080, subtitles = _get_downloads(soup, page_url, is_series)

    # Detect flags from actual page content, with negative phrases taking precedence.
    full_lower = (article_text + " " + body_text[:12000]).lower()
    if re.search(r"بدون\s*دوبله|فاقد\s*دوبله", full_lower):
        has_dub = False
    if re.search(r"بدون\s*زیرنویس|زیرنویس\s*ندارد", full_lower):
        has_hardsub = False
    audio_langs = []
    if has_dub: audio_langs.append("fa-dub")
    if has_hardsub: audio_langs.append("fa-sub")

    # Documentary archive membership is the source of truth for this plugin.
    # A documentary-specific detail page may also expose documentary in genre/category metadata.
    is_documentary = 1 if (
        "documentary-movie" in page_url
        or any("مستند" in g.lower() or "documentary" in g.lower() for g in genres)
        or any("مستند" in x.lower() or "documentary" in x.lower()
               for x in _names(article_schema.get("articleSection")))
    ) else 0

    published = _clean(article_schema.get("datePublished") or _meta(soup, "article:published_time"))
    modified = _clean(article_schema.get("dateModified") or _meta(soup, "article:modified_time"))
    trailer_list = []
    trailer = schema.get("trailer")
    if isinstance(trailer, dict):
        turl = trailer.get("contentUrl") or trailer.get("embedUrl")
        turl = _absolute(turl, page_url)
        if turl:
            kind = "direct" if urlparse(turl).path.lower().endswith((".mp4", ".m3u8", ".webm")) else "embed"
            trailer_list.append({"url": turl, "kind": kind})
    for iframe in soup.select(".hc-trailer iframe, iframe[src*='youtube'], iframe[src*='aparat']"):
        src = _absolute(iframe.get("src"), page_url)
        if src:
            kind = "youtube" if "youtube" in src else "aparat" if "aparat" in src else "embed"
            trailer_list.append({"url": src, "kind": kind})
    for video in soup.select("video source[src]"):
        src = _absolute(video.get("src"), page_url)
        if src: trailer_list.append({"url": src, "kind": "direct"})

    # Collect key-value facts visible on HexDL's hero/info blocks for metadata preservation.
    labeled_info = _labeled_info(soup)
    info_text = "\n".join(_text(x) for x in soup.select(".hc-info, .hc-meta, .hc-facts, .hc-details, .hc-hero-meta, .hc-article .item") if _text(x))
    # Structured label/value facts supplement Schema.org fields (writer, runtime, release, etc.).
    if not writers:
        writers = _names(labeled_info.get("نویسنده", ""))
    runtime = runtime or _extract_runtime(labeled_info.get("مدت زمان") or labeled_info.get("مدت فیلم") or labeled_info.get("زمان فیلم"), body_text)
    fields = {
        "title_fa": title_fa, "title_en": title_en, "year": year,
        "countries": countries, "languages": _names(schema.get("inLanguage")),
        "genres": genres, "directors": directors, "writers": writers,
        "studios": _names(schema.get("productionCompany")), "producers": producers, "cast": cast,
        "people_cards": people_cards, "labeled_info": labeled_info,
        "aka": _names(schema.get("alternateName")), "synopsis": synopsis,
        "release_dates": {"published": published, "modified": modified},
        "imdb_rating": rating, "runtime_min": runtime,
        "content_rating": _clean(schema.get("contentRating")),
        "imdb_id": imdb_id, "tmdb_id": tmdb_id,
    }
    page_text = _clean(soup.body.get_text(" ", strip=True) if soup.body else "")
    page_text = page_text[:8000]
    info_text = (info_text or article_text)[:4000]

    if not title_en and not year and not genres and not versions:
        raise ValueError("not a title page (no title, year, genre or download links)")
    country_iso = {"آمریکا": "US", "ایالات متحده": "US", "انگلستان": "GB", "بریتانیا": "GB", "ایران": "IR", "کانادا": "CA", "فرانسه": "FR", "آلمان": "DE", "ژاپن": "JP", "کره جنوبی": "KR", "استرالیا": "AU", "هند": "IN", "چین": "CN", "ایتالیا": "IT", "اسپانیا": "ES"}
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
        "animation_kind": "anime" if "anime" in " ".join(genres).lower() else ("cartoon" if "انیمیشن" in " ".join(genres) else None),
        "is_documentary": is_documentary,
        "countries": [{"fa": c, "iso": country_iso.get(c, "")} for c in countries],
        "languages": _names(schema.get("inLanguage")),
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
        "status": "completed" if not is_series else "airing",
        "latest_season": max([int(x) for x in re.findall(r"فصل\s*(\d+)", body_text)] or [0]) or None,
        "latest_episode": max([int(x) for x in re.findall(r"قسمت\s*(\d+)", body_text)] or [0]) or None,
        "budget_usd": None,
        "box_office_usd": None,
        "like_pct": None,
        "likes": None,
        "dislikes": None,
        "user_rating_pct": int(round(float(aggregate.get("ratingValue")))) if isinstance(aggregate, dict) and str(aggregate.get("ratingValue", "")).replace(".", "", 1).isdigit() and float(aggregate.get("bestRating", 10) or 10) == 100 else None,
        "votes": int(aggregate.get("ratingCount")) if isinstance(aggregate, dict) and str(aggregate.get("ratingCount", "")).isdigit() else None,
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
        "meta_json": {"page_text": page_text, "info_text": info_text, "fields": fields},
        "warnings": [],
        "parser_version": PARSER_VERSION,
    }
