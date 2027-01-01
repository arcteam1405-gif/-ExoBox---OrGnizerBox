"""M4 - Film2Media parser (rayanvand.top / behnegar.top).

Every selector here was checked against a saved live page on 2026-12-14
(see SELECTORS.md). Unknown fields stay ``None`` - never invented.
"""

from __future__ import annotations

import re
from typing import Any
from urllib.parse import unquote, urlparse

from ..utils import (
    clean_text,
    country_to_iso,
    dedupe,
    filename_norm,
    host_of,
    jalali_to_gregorian,
    language_fa,
    normalize_digits,
    parse_release_name,
    slugify,
    unify_persian,
)
from .common import (
    clean_trailer_url,
    extract_age_label,
    find_trailers,
    first_text,
    full_image_url,
    is_age_code,
    largest_image,
    meta,
    parse_health,
    parse_quality,
    parse_qualities,
    parse_year,
    safe_int,
    soup_of,
    split_title,
)

PARSER_VERSION = "2026-12-14"
SEASON_WORDS = {
    "اول": 1, "دوم": 2, "سوم": 3, "چهارم": 4, "پنجم": 5,
    "ششم": 6, "هفتم": 7, "هشتم": 8, "نهم": 9, "دهم": 10,
    "یازدهم": 11, "دوازدهم": 12,
}
_ITEM_EXT = re.compile(r"\.(mkv|mp4|avi|m4v|mov|webm)(\?|$)", re.I)
_SXXEXX = re.compile(r"[.\s_-]S(\d{1,2})[.\s_-]?E(\d{1,3})[.\s_-]", re.I)


# ---------------------------------------------------------------------------
# listing
# ---------------------------------------------------------------------------
def parse_listing(html: str, page_url: str, item_regex: str) -> list[dict[str, Any]]:
    """Cards -> [{url, title, type, year, poster_url, genres}]."""
    soup = soup_of(html)
    pattern = re.compile(item_regex or r"/\d+/[^/]+/?$", re.I)
    found: dict[str, dict[str, Any]] = {}

    for card in soup.select("article.entry, article, .movie-item, .post-item"):
        title_node = card.select_one("h2.entry-title, h3.entry-title, .entry-title")
        title = clean_text(title_node.get_text(" ")) if title_node else ""
        from urllib.parse import urlparse

        link = card.select_one("a.stretched-link[href]") or card.select_one("h2 a[href], h3 a[href]")
        if link is None:
            for anchor in card.find_all("a", href=True):
                if pattern.search(urlparse(anchor["href"]).path):
                    link = anchor
                    break
        if link is None:
            continue
        from ..utils import normalize_url

        url = normalize_url(page_url, link["href"])
        if not url or not pattern.search(urlparse(url).path):
            continue
        if url in found:
            continue
        img = card.select_one("img.wp-post-image") or card.select_one("img")
        genres = dedupe(
            clean_text(anchor.get_text(" "))
            for anchor in card.select(".entry-ganers a, .entry-genres a")
        )
        found[url] = {
            "url": url,
            "title": title or clean_text(link.get_text(" ")),
            "type": "series" if "/series/" in url else "movie",
            "year": parse_year(title),
            "poster_url": largest_image(img, page_url),
            "genres": genres,
        }
    return list(found.values())


def parse_next_page(html: str, page_url: str) -> str | None:
    from ..utils import normalize_url

    soup = soup_of(html)
    for anchor in soup.select("a.next.page-numbers, a.next, .pagination a, a.page-numbers"):
        text = clean_text(anchor.get_text(" "))
        classes = " ".join(anchor.get("class") or []).lower()
        if "next" in classes or text in {"بعدی", "»", ">"}:
            return normalize_url(page_url, anchor.get("href"))
    return None


# ---------------------------------------------------------------------------
# detail
# ---------------------------------------------------------------------------
def parse_detail(html: str, url: str, base_url: str) -> dict[str, Any]:
    soup = soup_of(html)
    for tag in soup(["script", "style", "noscript"]):
        tag.decompose()
    text = unify_persian(normalize_digits(clean_text(soup.get_text(" "))))

    h1 = soup.select_one("h1.entry-title") or soup.find("h1")
    h1_text = clean_text(h1.get_text(" ")) if h1 else ""
    og_title = meta(soup, "og:title", "twitter:title")
    title_fa, title_en, year = split_title(og_title or h1_text, h1_text)

    path_series = bool(re.search(r"/series/", url, re.I))
    kind = "series" if path_series else "movie"
    # نوع اثر فقط از URL نیست: جعبه دانلود هم نشانه‌های سریال دارد (فصل/قسمت/SxxExx).
    if kind == "movie":
        downloads_node = soup.select_one("#downloads")
        box_text = unify_persian(normalize_digits(clean_text(downloads_node.get_text(" ")))) \
            if downloads_node else ""
        group_titles = [first_text(group, "p.title", ".title")
                        for group in soup.select("#downloads .download-list")]
        if (re.search(r"تعداد\s*قسمت‌ها|S\d{1,2}[.\s_-]?E\d{1,3}", box_text)
                or any(re.search(r"فصل\s*\S+", title or "") for title in group_titles)):
            kind = "series"
    genres_fa = dedupe(
        clean_text(anchor.get_text(" "))
        for anchor in soup.select("#post-intro .entry-genres a, .entry-genres a")
    )
    # صفحه هم برچسب فارسی و هم برچسب لاتین ژانر دارد؛ وقتی فارسی هست لاتین را کنار بگذار.
    if any(re.search(r"[\u0600-\u06FF]", genre) for genre in genres_fa):
        genres_fa = [genre for genre in genres_fa if re.search(r"[\u0600-\u06FF]", genre)]
    genres_slug = dedupe(
        slugify(anchor["href"].rstrip("/").rsplit("/", 1)[-1])
        for anchor in soup.select("#post-intro .entry-genres a, .entry-genres a")
        if anchor.get("href")
    )
    url_animated = bool(re.search(r"/(?:anime|animation)(?:/|$)", url.split("?", 1)[0].lower()))
    is_anime = "انیمه" in genres_fa or url_animated
    is_animation = is_anime or any(value in {"انیمیشن", "animation"} for value in genres_fa)
    animation_kind = "anime" if is_anime else ("cartoon" if is_animation else None)

    intro = soup.select_one("#post-intro") or soup
    intro_text = unify_persian(normalize_digits(clean_text(intro.get_text(" "))))

    # like / dislike (real markup: "<id> : 71% : -- : -- دوست داشتم ( 939 )")
    like_pct = None
    percent = re.search(r":\s*(\d{1,3})\s*%", intro_text)
    if percent:
        like_pct = float(percent.group(1))
    likes = dislikes = None
    like_match = re.search(r"دوست داشتم\s*\(\s*(\d+)\s*\)", intro_text)
    dislike_match = re.search(r"دوست نداشتم\s*\(\s*(\d+)\s*\)", intro_text)
    if like_match:
        likes = int(like_match.group(1))
    if dislike_match:
        dislikes = int(dislike_match.group(1))

    imdb_rating = None
    imdb_text = ""
    imdb_icon = soup.select_one("use[href='#icon-imdb']")
    if imdb_icon is not None:
        holder = imdb_icon.find_parent("span") or imdb_icon.parent
        if holder is not None and holder.parent is not None:
            imdb_text = unify_persian(normalize_digits(clean_text(holder.parent.get_text(" "))))
    rating_match = re.search(r"(\d{1,2}(?:\.\d{1,2})?)\s*(?:/|از)\s*10", imdb_text)
    if rating_match is None:
        rating_match = re.search(
            r"\bIMDb\s*[:：]?\s*(\d{1,2}(?:\.\d{1,2})?)\b", intro_text)
    if rating_match:
        try:
            value = float(rating_match.group(1))
            imdb_rating = value if 0 < value <= 10 else None
        except ValueError:
            imdb_rating = None

    country_raw = _field(intro_text, ("کشور سازنده", "محصول کشور", "کشور", "محصول"))
    countries = []
    for part in re.split(r"[,،/]| و ", country_raw):
        part = clean_text(part)
        if part and part not in {"--", "—", "-"}:
            countries.append({"fa": language_fa(part) if False else part, "iso": country_to_iso(part)})
    language_raw = _field(intro_text, ("زبان",))
    languages = dedupe(
        language_fa(part) for part in re.split(r"[,،/]| و ", language_raw) if clean_text(part)
    )

    # Persian release dates (جلالی) -> both raw and Gregorian.
    release_dates: dict[str, str] = {}
    for label, key in (("اکران", "release"), ("انتشار", "publish")):
        raw = _field(intro_text, (label,))
        converted = jalali_to_gregorian(raw) if raw else None
        if converted:
            release_dates[key] = converted[0]
            release_dates[f"{key}_g"] = converted[1]
    runtime = None
    duration_match = re.search(r"مدت\s*[:：]?\s*(\d{1,3})\s*دقیقه", intro_text)
    if duration_match:
        runtime = int(duration_match.group(1))

    update_note = ""
    note_match = re.search(r"آپدیت\s*[:：]\s*(.{3,120}?)(?:\s+(?:دوبله|زیرنویس|اطلاعات|باکس|نظرات|پخش)|$)",
                           text or intro_text)
    if note_match:
        update_note = clean_text(note_match.group(1))

    # «بزودی» همه‌جا در سایت هست (پیام «مشکل دانلود بزودی حل خواهد شد»)، پس
    # فقط مسیر «بزودی» یا عبارت صریح انتشار را قبول می‌کنیم.
    status = "upcoming" if ("/coming-soon/" in url or re.search(
        r"(?:به\s*زودی|بزودی)\s*(?:منتشر|عرضه|پخش)\s*می", text[:6000])) else "completed"
    if kind == "series" and re.search(r"در حال پخش", text):
        status = "airing"

    synopsis = first_text(soup, ".entry-excerpt", "#post-intro .entry-excerpt", ".story")
    if not synopsis:
        synopsis = meta(soup, "og:description")

    poster = ""
    poster_node = soup.select_one("figure.entry-poster img, #post-intro .entry-poster img")
    if poster_node:
        poster = largest_image(poster_node, url, base_url)
    banner_node = soup.select_one("img.coverimg")
    banner_raw = ""
    if banner_node:
        banner_raw = (banner_node.get("src") or banner_node.get("data-src")
                      or banner_node.get("data-lazy-src") or "")
    banner = full_image_url(banner_raw, url, base_url) if banner_raw else ""
    if not banner:
        og_image = meta(soup, "og:image")
        banner = full_image_url(og_image, url, base_url) if og_image else ""
    if not poster:
        og_image = meta(soup, "og:image")
        poster = full_image_url(og_image, url, base_url) if og_image else ""
    if not banner:
        banner = poster

    # --- trailer: contextual evidence only (see parsers.common.find_trailers) ---
    trailer_urls = find_trailers(soup, html, url, base_url)

    age_label = extract_age_label(text)
    if not age_label:
        age_label = extract_age_label(intro_text)
    mpaa_rating = age_label if age_label and is_age_code(age_label) else ""
    age_badge_site = age_label if age_label and not is_age_code(age_label) else ""
    from ..age_rating import extract_content_warnings
    content_warnings = extract_content_warnings(soup, text)

    versions = _parse_download_box(soup, url, kind)
    season_pages = _parse_season_pages(soup, url)
    cast_names = _people_list(soup, ("بازیگران", "ستارگان"))
    cast = [{"name_en": name, "name_fa": "", "role_type": "actor",
             "character_name": "", "billing_order": index}
            for index, name in enumerate(cast_names, start=1)]
    subtitles: list[dict[str, str]] = []
    seen_subs: set[str] = set()
    for anchor in soup.find_all("a", href=True):
        href = anchor["href"]
        label = clean_text(anchor.get_text(" "))
        is_sub_file = bool(re.search(r"\.(srt|ass|sub|vtt)(\?|$)", href, re.I))
        is_sub_link = bool(re.search(r"زیرنویس", label)) and href.startswith("http")
        if not (is_sub_file or is_sub_link):
            continue
        full = href if href.startswith("http") else f"{base_url}{href}" if href.startswith("/") else href
        if full in seen_subs:
            continue
        seen_subs.add(full)
        subtitles.append({"url": full, "lang": "fa"})
    latest_season = max((v["season"] or 0) for v in versions) if versions else None
    latest_episode = 0
    for version in versions:
        for link in version["links"]:
            if link.get("episode"):
                latest_episode = max(latest_episode, link["episode"])
    has_1080 = any(link.get("_quality") == 1080 for v in versions for link in v["links"])

    # drop helper keys and keep only 480/720 links
    clean_versions = []
    for version in versions:
        links = []
        for link in version["links"]:
            quality = link.pop("_quality", None)
            if quality in (480, 720):
                links.append(link)
            elif quality is None and link.get("quality") in (480, 720):
                links.append(link)
        clean_versions.append({**version, "links": links})

    result: dict[str, Any] = {
        "site": "f2m",
        "url": url,
        "slug": url.rstrip("/").rsplit("/", 1)[-1],
        "type": kind,
        "is_animation": int(is_animation),
        "animation_kind": animation_kind,
        "is_documentary": int("مستند" in genres_fa),
        "title_fa": title_fa,
        "title_en": title_en,
        "year": year,
        "aka": [],
        "countries": countries,
        "country_inferred": 0,
        "languages": languages,
        "genres_fa": genres_fa,
        "genres_slug": genres_slug,
        "imdb_rating": imdb_rating,
        "imdb_id": _external_id(soup, r"imdb\.com/title/(tt\d{7,10})"),
        "tmdb_id": _external_id(soup, r"themoviedb\.org/(?:movie|tv)/(\d+)"),
        "runtime_min": runtime,
        "age_badge_site": age_badge_site,
        "mpaa_rating": mpaa_rating,
        "content_warnings": content_warnings,
        "synopsis_short": synopsis[:500],
        "synopsis_full": synopsis,
        "directors": _people_list(soup, ("کارگردان",)),
        "writers": _people_list(soup, ("نویسنده",)),
        "studios": [],
        "like_pct": like_pct,
        "likes": likes,
        "dislikes": dislikes,
        "status": status,
        "latest_season": latest_season or None,
        "latest_episode": latest_episode or None,
        "has_dub": int(any(v["audio"] == "dubbed_dual" for v in versions)
                       or bool(re.search(r"دوبله\s*فارسی|دوبله", intro_text))),
        "has_hardsub": int(any(v["audio"] == "hardsub" for v in versions)
                           or "زیرنویس چسبیده" in text[:8000]),
        "has_sub": int(bool(subtitles) or bool(re.search(
            r"زیرنویس\s*فارسی|زیرنویس\s*چسبیده|دانلود\s*زیرنویس", text[:8000]))),
        "dual_audio": int(any("دو زبانه" in (v["label"] or "") for v in versions)
                          or "دو زبانه" in intro_text),
        "uncut": int(any("بدون حذفیات" in (v["label"] or "") for v in versions)
                     or "بدون حذفیات" in intro_text),
        "has_1080": int(has_1080),
        "audio_langs": dedupe([
            *("fa-dub" for v in versions if v["audio"] == "dubbed_dual"),
            *("fa-sub" for v in versions if v["audio"] == "hardsub"),
            *(["fa-dub"] if re.search(r"دوبله\s*فارسی", intro_text) else []),
        ]),
        "subtitle_langs": ["fa"] if (subtitles or re.search(
            r"زیرنویس\s*فارسی|زیرنویس\s*چسبیده", text[:8000])) else [],
        "meta_json": {
            "page_text": intro_text[:8000],
            "info_text": intro_text[:4000],
            "fields": {
                "title_fa": title_fa, "title_en": title_en, "year": year,
                "countries": [part.get("fa") for part in countries],
                "languages": languages, "genres": genres_fa,
                "directors": _people_list(soup, ("کارگردان",)),
                "writers": _people_list(soup, ("نویسنده",)),
                "cast": cast_names, "synopsis": synopsis,
                "release_dates": release_dates, "update_note": update_note,
                "imdb_rating": imdb_rating, "runtime_min": runtime,
                "like_pct": like_pct, "likes": likes, "dislikes": dislikes,
                "status": status,
            },
        },
        "cast": cast,
        "subtitles": subtitles,
        "release_dates": release_dates,
        "site_published_at": "",
        "site_updated_note": update_note,
        "poster_url": poster,
        "banner_url": banner,
        "trailers": trailer_urls,
        "versions": clean_versions,
        "season_pages": season_pages,
        "parser_version": PARSER_VERSION,
    }
    from ..metadata import enrich_result

    enrich_result(result)
    result["parse_health"] = parse_health(result)
    return result


# ---------------------------------------------------------------------------
# internals
# ---------------------------------------------------------------------------
_CUT = ("دوست داشتم", "دوست نداشتم", "پخش تریلر", "باکس دانلود", "آپدیت", "اطلاعات",
        "نظرات", "دانلود زیرنویس", "مشاهده لینک", "عضویت", "ورود به حساب")


def _field(text: str, labels: tuple[str, ...]) -> str:
    stop = ("زبان", "کشور سازنده", "محصول کشور", "اکران", "انتشار", "مدت", "کیفیت", "انکودر",
            "تعداد قسمت‌ها", "میانگین حجم", "IMDb", "امتیاز", "بازیگران", "کارگردان",
            "نویسنده", "ژانر") + _CUT
    for label in labels:
        pattern = rf"{re.escape(label)}\s*[:：]\s*(.+?)(?=\s+(?:{'|'.join(stop)})\s*[:：]?|$)"
        match = re.search(pattern, text)
        if match:
            value = clean_text(match.group(1))
            value = clean_text(re.split(r"(?:%s)" % "|".join(re.escape(m) for m in _CUT), value)[0])
            value = value.strip(" ·-—,")[:80]
            if value and not value.startswith((":", "：")) and value not in {"--", "—"}:
                return value
    return ""


def _external_id(soup, pattern: str) -> str | None:
    for anchor in soup.find_all("a", href=True):
        match = re.search(pattern, anchor["href"])
        if match:
            return match.group(1)
    return None


def _people_list(soup, labels: tuple[str, ...]) -> list[str]:
    names: list[str] = []
    for label in labels:
        node = soup.find(string=re.compile(label))
        if not node:
            continue
        parent = node.parent
        for _ in range(3):
            if parent is None:
                break
            anchors = parent.select("a[href*='/persons/']")
            if anchors:
                names.extend(clean_text(anchor.get_text(" ")) for anchor in anchors)
                break
            parent = parent.parent
        if names:
            break
    return dedupe(name for name in names if 2 < len(name) < 60)[:15]


def _parse_season_pages(soup, page_url: str) -> list[dict[str, Any]]:
    """Old series pages link to a host directory per season ("دانلود فصل 3")."""
    pages: list[dict[str, Any]] = []
    seen: set[str] = set()
    for anchor in soup.select("#downloads a[href]"):
        href = anchor["href"]
        if not href.startswith("http") or href in seen:
            continue
        text = clean_text(anchor.get_text(" "))
        if not re.search(r"(?:دانلود\s*)?فصل\s*\S+", text):
            continue
        seen.add(href)
        pages.append({"season": _season_from_label(text), "url": href})
    return pages


def parse_season_directory(html: str, page_url: str) -> list[dict[str, Any]]:
    """Parse an Apache index page (old download box) into episode links."""
    soup = soup_of(html)
    files: list[dict[str, Any]] = []
    seen: set[str] = set()
    for anchor in soup.find_all("a", href=True):
        href = anchor["href"].strip()
        if not _ITEM_EXT.search(href) or href.startswith(".."):
            continue
        from ..utils import normalize_url

        url = normalize_url(page_url, href)
        if not url or url in seen:
            continue
        seen.add(url)
        name = url.rsplit("/", 1)[-1]
        parsed = parse_release_name(name)
        if parsed["episode"] is None and not parsed["year"]:
            continue
        # /S01/Farsi/ = دوبله، /S01/ = زیرنویس
        audio = "dubbed_dual" if re.search(r"/S\d{1,2}[.\s_-]?(?:Farsi|Dubbed)/", url, re.I) \
            or "Dubbed" in name else "hardsub"
        files.append({
            "quality": parsed["quality"],
            "url": url,
            "season": parsed["season"],
            "episode": parsed["episode"],
            "filename_norm": filename_norm(name),
            "host": host_of(url),
            "audio": audio,
            "ext": name.rsplit(".", 1)[-1].lower(),
        })
    return files


def _season_from_label(label: str) -> int | None:
    match = re.search(r"فصل\s+(\S+)", label or "")
    if match:
        return SEASON_WORDS.get(match.group(1)) or safe_int(match.group(1))
    return None


def _parse_download_box(soup, page_url: str, kind: str) -> list[dict[str, Any]]:
    """Parse ``#downloads .download-list`` groups into versions with links."""
    versions: list[dict[str, Any]] = []
    seen_links: set[str] = set()
    for group in soup.select("#downloads .download-list"):
        classes = " ".join(group.get("class") or []).lower()
        audio = "dubbed_dual" if "dubbled" in classes or "dubbed" in classes else "hardsub"
        label = first_text(group, "p.title", ".title")
        row_text = unify_persian(normalize_digits(clean_text(group.get_text(" "))))
        declared = None
        count_match = re.search(r"تعداد قسمت‌ها\s*[:：]?\s*(\d+)", row_text)
        if count_match:
            declared = int(count_match.group(1))
        quality_text = _field(row_text, ("کیفیت",))
        encoder = _field(row_text, ("انکودر",))
        avg_size = _field(row_text, ("میانگین حجم",))
        group_quality = parse_quality(quality_text)
        airing = bool(re.search(r"در حال پخش", label or ""))

        links: list[dict[str, Any]] = []
        for anchor in group.select("a[href]"):
            href = anchor["href"]
            if not _ITEM_EXT.search(href):
                continue
            if host_of(href).startswith("www." + host_of(page_url).removeprefix("www.")):
                continue
            if href in seen_links:
                continue
            seen_links.add(href)
            file_name = unquote(urlparse(href).path).rsplit("/", 1)[-1]
            parsed = parse_release_name(file_name)
            quality = parse_quality(href.rsplit("/", 1)[-1]) or group_quality
            season, episode = parsed["season"], parsed["episode"]
            if kind == "series" and season is None:
                season = _season_from_label(label)
            links.append({
                "quality": quality,
                "_quality": quality,
                "url": href,
                "season": season,
                "episode": episode,
                "filename_norm": filename_norm(file_name),
                "host": host_of(href),
                "ext": file_name.rsplit(".", 1)[-1].lower(),
            })
        if not links:
            continue
        season = _season_from_label(label)
        if season is None:
            season = next((link["season"] for link in links if link.get("season")), None)
        versions.append({
            "audio": audio,
            "label": label,
            "season": season,
            "episodes_count": declared or (
                len([l for l in links if l.get("episode")]) if kind == "series" else None),
            "quality": quality_text,
            "encoder": encoder,
            "avg_size": avg_size,
            "airing": airing,
            "links": links,
        })
    return versions
