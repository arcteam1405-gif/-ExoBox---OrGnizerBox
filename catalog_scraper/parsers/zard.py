"""M4 - ZardFilm parser (zardfilm.in).

Selectors below were verified on real pages saved on 2026-12-14
(``tests/fixtures/zard-movie.html``, ``zard-series.html``): the 2026 theme uses
a ``.zdl`` download box with ``.zdl-season[data-zdl-season]`` groups and
``a.zdl-qs[data-zdl-q]`` quality buttons. Older pages still use the base64
``player.php`` payload and the ``gapfilm`` dubbing gateway, so both are parsed.
"""

from __future__ import annotations

import re
from typing import Any
from urllib.parse import parse_qs, unquote, urlparse

from ..utils import (
    clean_text,
    country_to_iso,
    dedupe,
    filename_norm,
    host_of,
    language_fa,
    normalize_digits,
    parse_release_name,
    slugify,
    unify_persian,
)
from .common import (
    b64decode,
    clean_trailer_url,
    extract_age_label,
    find_trailers,
    first_text,
    is_age_code,
    largest_image,
    meta,
    parse_health,
    parse_quality,
    parse_year,
    safe_int,
    soup_of,
    split_title,
)

PARSER_VERSION = "2026-12-14"
# Quality codes used by the old gapfilm gateway (5=1080 is stored only as a flag).
GATEWAY_QUALITY = {"5": 1080, "4": 720, "3": 480}
_FILE = re.compile(r"\.(mkv|mp4|avi|m4v|mov|webm)(\?|$)", re.I)


# ---------------------------------------------------------------------------
# listing
# ---------------------------------------------------------------------------
def parse_listing(html: str, page_url: str, item_regex: str) -> list[dict[str, Any]]:
    from ..utils import normalize_url

    soup = soup_of(html)
    pattern = re.compile(item_regex or r"/movie/[^/]+/?$", re.I)
    cards: dict[str, dict[str, Any]] = {}
    for anchor in soup.find_all("a", href=True):
        href = anchor["href"]
        if not pattern.search(urlparse(href).path):
            continue
        url = normalize_url(page_url, href)
        if not url or url in cards:
            continue
        img = anchor.select_one("img") or (anchor.parent.select_one("img") if anchor.parent else None)
        block_text = unify_persian(normalize_digits(clean_text(anchor.get_text(" "))))
        rating_match = re.search(r"IMDb\s*([\d.]+)", block_text)
        cards[url] = {
            "url": url,
            "title": clean_text(block_text.split("IMDb")[0])[:160],
            "type": "series" if re.search(r"سریال|series", block_text) else "movie",
            "year": parse_year(block_text),
            "imdb_rating": float(rating_match.group(1)) if rating_match else None,
            "poster_url": largest_image(img, page_url),
        }
    return list(cards.values())


def parse_next_page(html: str, page_url: str) -> str | None:
    from ..utils import normalize_url

    soup = soup_of(html)
    for anchor in soup.select("a.next.page-numbers, a.next, .pagination a[rel=next]"):
        url = normalize_url(page_url, anchor.get("href"))
        if url:
            return url
    return None


# ---------------------------------------------------------------------------
# detail
# ---------------------------------------------------------------------------
def parse_detail(html: str, url: str, base_url: str) -> dict[str, Any]:
    soup = soup_of(html)
    for tag in soup(["script", "style", "noscript"]):
        tag.decompose()
    text = unify_persian(normalize_digits(clean_text(soup.get_text(" "))))
    warnings: list[str] = []

    title_fa_node = first_text(soup, ".zh-fa")
    title_en_node = first_text(soup, ".zh-en")
    h1_text = first_text(soup, "h1.zh-title", "h1")
    og_title = meta(soup, "og:title", "twitter:title")
    split_fa, split_en, year = split_title(og_title or h1_text, title_en_node or h1_text)
    title_fa = clean_text(re.sub(r"\s*\(.*?\)\s*", " ", title_fa_node)) or split_fa
    title_en = split_en or title_en_node
    if not title_en:
        latin = re.search(r"[A-Za-z][A-Za-z0-9'’: \-&!.]{2,}", h1_text or og_title)
        title_en = clean_text(latin.group(0)) if latin else ""
    if not title_en:
        warnings.append("title_en missing")

    info = soup.select_one(".zh-info, .zn-info")
    info_text = unify_persian(normalize_digits(clean_text(info.get_text(" ")))) if info else ""

    # --- type: from the page UI, never from the URL ---
    season_blocks = soup.select(".zdl-season")
    episode_labels = soup.select(".zdl-ep .zdl-et")
    is_series = bool(season_blocks and episode_labels) or bool(
        re.search(r"قسمت\s*\d+|فصل\s*(?:\d|اول|دوم|سوم)", text[:6000]))
    kind = "series" if is_series else "movie"

    # --- ratings ---
    imdb_rating = None
    imdb_node = soup.select_one(".zh-imdb-v")
    imdb_value = normalize_digits(imdb_node.get_text(" ")) if imdb_node else ""
    imdb_match = (
        re.search(r"(\d{1,2}(?:\.\d{1,2})?)", imdb_value)
        or re.search(r"\bIMDb\s*[:：]?\s*(\d{1,2}(?:\.\d{1,2})?)\b", info_text)
    )
    if imdb_match:
        try:
            value = float(imdb_match.group(1))
            imdb_rating = value if 0 < value <= 10 else None
        except ValueError:
            imdb_rating = None
    user_rating = None
    pct_match = re.search(r"(\d{1,3})\s*٪", info_text or text)
    if pct_match:
        user_rating = float(pct_match.group(1))
    votes = None
    votes_match = re.search(r"([\d,]{1,9})\s*(?:رأی|رای|نظر)", info_text or text)
    if votes_match:
        votes = safe_int(votes_match.group(1))

    # --- genres / country / language / year ---
    genres = dedupe(clean_text(node.get_text(" ")) for node in soup.select(".zh-genre a"))
    if not genres:
        # قالب فعلی زردفیلم ژانر را به صورت برچسب متنی می‌دهد: «فیلم اکشن درام <عنوان> ...»
        from ..metadata import extract_genres_from_text
        genres = extract_genres_from_text(info_text or text[:600])
    url_animated = bool(re.search(r"/(?:anime|animation)(?:/|$)", urlparse(url).path.lower()))
    is_anime_genre = "انیمه" in genres or url_animated
    is_animation_genre = is_anime_genre or "انیمیشن" in genres
    country_labels = ("کشور سازنده", "محصول کشور", "کشور", "محصول")
    country_raw = _value_after(info_text, country_labels)
    if not country_raw:
        country_raw = _value_after(text, country_labels)
    countries = [
        {"fa": clean_text(part), "iso": country_to_iso(clean_text(part))}
        for part in re.split(r"[,،/]| و ", country_raw)
        if clean_text(part) and len(clean_text(part)) <= 40
    ]
    if not countries and info_text:
        warnings.append("country label missing")
    languages = [
        language_fa(clean_text(part))
        for part in re.split(r"[,،/]| و ", _value_after(info_text, ("زبان",)))
        if clean_text(part)
    ]
    year_node = soup.select_one(".zh-year")
    if year_node:
        year = parse_year(year_node.get_text(" ")) or year
    if not year:
        year = parse_year(_value_after(info_text, ("سال",))) or None

    # --- age / MPAA / runtime ---
    age_badge = first_text(soup, ".zn-age", ".zh-age")[:40]
    if not age_badge:
        icon = soup.select_one(".zh-age-i")
        if icon is not None:
            row = icon.find_parent("li") or icon.parent
            if row is not None:
                age_badge = first_text(row, ".zh-fv")
                if not age_badge:
                    match = re.search(r"(بالای\s*\d{1,2}\s*سال|مناسب\s*همه\s*سنین|\+?\d{1,2}\+?)",
                                      clean_text(row.get_text(" ")))
                    age_badge = match.group(1) if match else ""
    age_label = extract_age_label(info_text or text)
    if not age_badge and age_label:
        age_badge = age_label
    mpaa = ""
    if age_label and is_age_code(age_label):
        mpaa = age_label
    elif age_badge and is_age_code(age_badge) and re.search(r"^[A-Za-z]|\+", age_badge.strip()):
        # A badge like +18 is a site badge, not an MPAA/TV code; keep it separate.
        mpaa = ""
    runtime = None
    duration_text = first_text(soup, ".zh-dur")
    runtime_match = re.search(r"(\d{1,3})\s*دقیقه", duration_text or info_text) or \
        re.search(r"مدت[^\d]{0,20}(\d{1,3})\s*دقیقه", text)
    if runtime_match:
        runtime = int(runtime_match.group(1))
    elif re.search(r"(\d)\s*ساعت", duration_text or ""):
        runtime = int(re.search(r"(\d)\s*ساعت", duration_text).group(1)) * 60

    synopsis = first_text(soup, ".zh-story", ".entry-content", "#story")
    if not synopsis:
        warnings.append("synopsis missing")

    # --- cast ---
    cast: list[dict[str, Any]] = []
    for order, anchor in enumerate(soup.select(
            ".zh-cast a[href*='/person/'], .zn-cast a[href*='/person/']"), start=1):
        block = anchor if anchor.name == "a" else anchor.parent
        row_text = clean_text(block.get_text(" ")) if block else ""
        name_fa, name_en = _split_person(row_text)
        if not name_en:
            continue
        character = ""
        char_match = re.search(r"در نقش\s*([^,،]+)", row_text)
        if char_match:
            character = clean_text(char_match.group(1))
        cast.append({"name_en": name_en, "name_fa": name_fa, "role_type": "actor",
                     "character_name": character, "billing_order": order})
    cast = _dedupe_people(cast)

    directors = _crew(soup, "کارگردان")
    writers = _crew(soup, "نویسنده")
    studios = _crew(soup, "استودیو") or _crew(soup, "کمپانی")

    # --- links ---
    links, has_1080, subtitles = _collect_links(soup, kind)
    if not links:
        warnings.append("no download links on the page")
    player = _player_payload(soup)
    if player.get("sub"):
        subtitles.append({"url": player["sub"], "lang": "fa"})
    for anchor in soup.find_all("a", href=True):
        if anchor["href"].lower().endswith(".srt"):
            subtitles.append({"url": anchor["href"], "lang": "fa"})

    versions = _group_versions(links)
    has_dub = int(any(v["audio"] == "dubbed_dual" for v in versions)
                  or "دوبله فارسی" in text[:8000] or "دوبله" in info_text)
    has_hardsub = int(any(v["audio"] == "hardsub" for v in versions)
                       or "زیرنویس چسبیده" in text[:8000])
    has_sub = int(bool(subtitles) or "زیرنویس فارسی" in text[:8000]
                  or "زیرنویس چسبیده" in text[:8000])
    audio_langs = dedupe([
        *("fa-dub" for v in versions if v["audio"] == "dubbed_dual"),
        *("fa-sub" for v in versions if v["audio"] == "hardsub"),
        *(["fa-dub"] if "دوبله فارسی" in text[:8000] else []),
    ])
    subtitle_langs = ["fa"] if has_sub else []

    # --- media ---
    poster = largest_image(soup.select_one(".zh-poster img, .zh-poster picture img"), url, base_url)
    if not poster:
        og_image = meta(soup, "og:image")
        poster = og_image or ""
        if poster:
            full = re.sub(r"-\d{2,4}x\d{2,4}(\.\w+)$", r"\1", poster)
            poster = full
    banner = meta(soup, "og:image", "twitter:image")
    if banner:
        banner = re.sub(r"-\d{2,4}x\d{2,4}(\.\w+)$", r"\1", banner)
    if player.get("poster") and (not banner or "poster" in banner):
        banner = player["poster"]
    for node in soup.select("img.zh-backdrop, .zh-poster img, article img"):
        if node.get("data-src") and not banner:
            banner = node.get("data-src")
    if not banner:
        banner = poster
    if not poster and banner:
        poster = banner
    if not banner:
        warnings.append("banner missing")

    from ..utils import normalize_url as _norm_url

    trailer_urls = find_trailers(soup, html, url, base_url)
    if not trailer_urls:
        warnings.append("no trailer found")
    from ..age_rating import extract_content_warnings
    content_warnings = extract_content_warnings(soup, text)

    result: dict[str, Any] = {
        "site": "zard",
        "url": url,
        "slug": url.rstrip("/").rsplit("/", 1)[-1],
        "type": kind,
        "is_animation": int(is_animation_genre),
        "animation_kind": "anime" if is_anime_genre else (
            "cartoon" if is_animation_genre else None),
        "is_documentary": 0,
        "title_fa": title_fa,
        "title_en": title_en,
        "year": year,
        "aka": [],
        "countries": countries,
        "country_inferred": 0,
        "languages": languages,
        "genres_fa": genres[:10],
        "genres_slug": [],
        "imdb_rating": imdb_rating,
        "imdb_id": _external_id(soup, r"imdb\.com/title/(tt\d{7,10})"),
        "content_warnings": content_warnings,
        "tmdb_id": _external_id(soup, r"themoviedb\.org/(?:movie|tv)/(\d+)"),
        "runtime_min": runtime,
        "age_badge_site": age_badge,
        "mpaa_rating": mpaa,
        "synopsis_short": synopsis[:500],
        "synopsis_full": synopsis,
        "directors": directors,
        "writers": writers,
        "studios": studios,
        "budget_usd": _money(text, "بودجه"),
        "box_office_usd": _money(text, "فروش"),
        "user_rating_pct": user_rating,
        "votes": votes,
        "status": ("airing" if "در حال پخش" in text else
                   "upcoming" if re.search(r"(?:به\s*زودی|بزودی)\s*(?:منتشر|عرضه|پخش)", text)
                   else "completed"),
        "latest_season": max((v["season"] or 0 for v in versions), default=0) or None,
        "latest_episode": max((link["episode"] or 0 for version in versions
                               for link in version["links"]), default=0) or None,
        "has_dub": has_dub,
        "has_hardsub": has_hardsub,
        "has_sub": has_sub,
        "audio_langs": audio_langs,
        "subtitle_langs": subtitle_langs,
        "meta_json": {
            "page_text": text[:8000],
            "info_text": info_text[:4000],
            "fields": {
                "title_fa": title_fa, "title_en": title_en, "year": year,
                "countries": [part.get("fa") for part in countries],
                "languages": languages, "genres": genres[:12],
                "directors": directors, "writers": writers, "studios": studios,
                "cast": [person["name_en"] for person in cast],
                "synopsis": synopsis, "imdb_rating": imdb_rating,
                "user_rating_pct": user_rating, "votes": votes,
                "runtime_min": runtime, "age_badge": age_badge, "mpaa": mpaa,
                "release_dates": {"gregorian": meta(soup, "article:published_time")[:10]}
                if meta(soup, "article:published_time") else {},
            },
        },
        "dual_audio": int("دو زبانه" in text or "dual audio" in text.lower()),
        "uncut": int("بدون حذف" in text or "unrated" in text.lower()),
        "has_1080": int(has_1080),
        "release_dates": {
            "gregorian": meta(soup, "article:published_time")[:10],
        } if meta(soup, "article:published_time") else {},
        "site_published_at": meta(soup, "article:published_time")[:19],
        "site_updated_note": "",
        "poster_url": poster,
        "banner_url": banner,
        "trailers": trailer_urls,
        "subtitles": subtitles,
        "cast": cast,
        "versions": versions,
        "parser_version": PARSER_VERSION,
        "needs_live_review": bool([w for w in warnings if w in {
            "title_en missing", "no download links on the page", "banner missing"}]),
        "warnings": warnings,
    }
    from ..metadata import enrich_result, is_documentary_genres

    result["is_documentary"] = is_documentary_genres(genres)
    enrich_result(result)
    result["parse_health"] = parse_health(result)
    return result


# ---------------------------------------------------------------------------
# links
# ---------------------------------------------------------------------------
def _collect_links(soup, kind: str) -> tuple[list[dict[str, Any]], bool, list[dict[str, str]]]:
    links: list[dict[str, Any]] = []
    subtitles: list[dict[str, str]] = []
    seen: set[str] = set()
    has_1080 = False

    def add(href: str, quality: int | None, season: int | None, episode: int | None,
            gateway: bool = False, audio: str = "") -> None:
        nonlocal has_1080
        if quality == 1080:
            has_1080 = True
            return
        if quality not in (480, 720) or href in seen:
            return
        seen.add(href)
        file_name = unquote(urlparse(href).path).rsplit("/", 1)[-1] or slugify(href.split("?")[0])
        links.append({
            "quality": quality,
            "_quality": quality,
            "url": href,
            "season": None if kind == "movie" else season,
            "episode": None if kind == "movie" else episode,
            "filename_norm": filename_norm(file_name),
            "host": host_of(href),
            "ext": (file_name.rsplit(".", 1)[-1] if "." in file_name else "mp4").lower(),
            "gateway": gateway,
            "audio": audio,
        })

    # 2026 theme: each .zdl-box (.zdl-v-sub / .zdl-v-dub) holds its own
    # .zdl-season blocks; audio comes from the box, never from the filename.
    for season_block in soup.select(".zdl-season"):
        box = season_block.find_parent(class_="zdl-box") or season_block
        classes = box.get("class") or []
        audio = "dubbed_dual" if "zdl-v-dub" in classes else "hardsub"
        season = safe_int(season_block.get("data-zdl-season"))
        for episode_row in season_block.select(".zdl-ep"):
            label = episode_row.select_one(".zdl-et")
            episode = safe_int(label.get_text(" ")) if label else None
            for anchor in episode_row.select("a[data-zdl-q][href]"):
                href = anchor["href"]
                if not href.startswith("http"):
                    continue
                code = safe_int(anchor.get("data-zdl-q"))
                quality = code or parse_quality(anchor.get_text(" ")) or parse_quality(href)
                add(href, quality, season, episode, audio=audio)

    # older pages: base64 player + gapfilm gateway + direct files.
    # Links inside the 2026 .zdl box are already handled above.
    for anchor in soup.find_all("a", href=True):
        if anchor.find_parent(class_="zdl") is not None:
            continue
        href = anchor["href"]
        if "gapfilm.ir/download" in href:
            query = parse_qs(urlparse(href).query)
            code = (query.get("quality") or [""])[0]
            add(href, GATEWAY_QUALITY.get(str(code)) or parse_quality(href), None, None, True)
        elif _FILE.search(href) and "gapfilm" not in href:
            name = unquote(urlparse(href).path).rsplit("/", 1)[-1]
            parsed = parse_release_name(name)
            add(href, parse_quality(name), parsed["season"], parsed["episode"])

    for anchor in soup.find_all("a", href=True):
        if anchor["href"].lower().endswith(".srt"):
            subtitles.append({"url": anchor["href"], "lang": "fa"})
    return links, has_1080, subtitles


def _group_versions(links: list[dict[str, Any]]) -> list[dict[str, Any]]:
    groups: dict[str, list[dict[str, Any]]] = {"hardsub": [], "dubbed_dual": []}
    for link in links:
        low = link["filename_norm"]
        audio = link.get("audio") or (
            "dubbed_dual" if ("dubbed" in low or link.get("gateway")
                              or re.search(r"farsi\.dub|farsi\.dubbed", low)) else "hardsub"
        )
        groups[audio].append(link)
    versions = []
    for audio, rows in groups.items():
        if not rows:
            continue
        seasons = sorted({row["season"] for row in rows if row["season"]})
        qualities = sorted({row["quality"] for row in rows}, reverse=True)
        versions.append({
            "audio": audio,
            "label": "دوبله فارسی" if audio == "dubbed_dual" else "زیرنویس فارسی",
            "season": max(seasons) if seasons else None,
            "episodes_count": len({row["episode"] for row in rows if row["episode"]}) or None,
            "quality": "/".join(f"{quality}p" for quality in qualities),
            "encoder": "",
            "avg_size": "",
            "airing": False,
            "links": rows,
        })
    return versions


def _player_payload(soup) -> dict[str, str]:
    for anchor in soup.find_all("a", href=True):
        if "player.php" in anchor["href"]:
            query = parse_qs(urlparse(anchor["href"]).query)
            return {key: b64decode(query[key][0]) for key in ("url", "poster", "title", "sub")
                    if key in query}
    return {}


# ---------------------------------------------------------------------------
# helpers
# ---------------------------------------------------------------------------
def _split_person(row_text: str) -> tuple[str, str]:
    persian = re.findall(r"[\u0600-\u06FF][\u0600-\u06FF\s\.\-']{1,40}", row_text)
    latin = re.search(r"[A-Za-z][A-Za-z0-9'’.\- ]{2,40}", row_text)
    name_en = clean_text(latin.group(0)) if latin else ""
    name_fa = clean_text(persian[0]) if persian else ""
    if name_fa and name_en.startswith(name_fa):
        name_en = name_en[len(name_fa):].strip()
    return name_fa, name_en


def _crew(soup, label: str) -> list[str]:
    names: list[str] = []
    for heading in soup.find_all(class_=re.compile("zh-(crew|facts|names)")):
        text = clean_text(heading.get_text(" "))
        if label in text:
            names.extend(
                clean_text(part) for part in re.split(r"[,،/]| و ", text.split(label, 1)[-1])
            )
    if not names:
        for anchor in soup.find_all("a", href=re.compile(r"/person/")):
            parent_text = clean_text(anchor.parent.get_text(" ")) if anchor.parent else ""
            if label in parent_text:
                _, name_en = _split_person(clean_text(anchor.get_text(" ")))
                if name_en:
                    names.append(name_en)
    if not names:
        # Plain labeled lines such as "<p>کارگردان: Name</p>" in compact layouts.
        for node in soup.select("p, li, .zn-info > *, .zh-info > *"):
            text = clean_text(node.get_text(" "))
            if not text or len(text) > 200 or not text.startswith(label):
                continue
            value = text.split(label, 1)[-1].lstrip(" :：")
            for part in re.split(r"[,،/]| و ", value):
                name = clean_text(part).strip(" :")
                if 2 < len(name) < 60:
                    names.append(name)
    return dedupe(name.strip(" :") for name in names if 2 < len(name.strip(" :")) < 60)[:10]


def _dedupe_people(people: list[dict[str, Any]]) -> list[dict[str, Any]]:
    seen: set[str] = set()
    out = []
    for person in people:
        key = person["name_en"].lower()
        if key in seen:
            continue
        seen.add(key)
        out.append(person)
    return out


def _value_after(text: str, labels: tuple[str, ...]) -> str:
    stop = ("کشور سازنده", "محصول کشور", "محصول", "کشور", "زبان", "سال", "مدت",
            "رده سنی", "ژانر", "امتیاز", "IMDb", "بازیگران", "کارگردان", "نویسنده",
            "زیرنویس", "دوبله", "خلاصه")
    stop_pattern = "|".join(re.escape(word) for word in sorted(stop, key=len, reverse=True))
    for label in sorted(labels, key=len, reverse=True):
        match = re.search(
            rf"{re.escape(label)}(?![\w\u200c])\s*[:：]?\s*(.+?)"
            rf"(?=[\s–—|,·-]*(?:{stop_pattern})\s*[:：]|[\s–—|·]+(?:{stop_pattern})\b|\s*[|–—·]|$)",
            text)
        if match:
            value = clean_text(match.group(1)).strip(" .،,|-–—·")
            if value and value not in {"--", "—", "-"}:
                return value[:80]
    return ""


def _money(text: str, label: str) -> int | None:
    match = re.search(rf"{label}[^\d]{{0,15}}(\d[\d.,]*)\s*(میلیون|میلیارد|million|billion)?", text)
    if not match:
        return None
    try:
        number = float(match.group(1).replace(",", "").replace("٬", "").rstrip("."))
    except ValueError:
        return None
    unit = (match.group(2) or "").lower()
    if unit in {"میلیون", "million"}:
        number *= 1_000_000
    elif unit in {"میلیارد", "billion"}:
        number *= 1_000_000_000
    return int(number)


def _external_id(soup, pattern: str) -> str | None:
    for anchor in soup.find_all("a", href=True):
        match = re.search(pattern, anchor["href"])
        if match:
            return match.group(1)
    return None
