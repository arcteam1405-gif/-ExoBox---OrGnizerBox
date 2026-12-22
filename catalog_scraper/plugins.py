"""Scraper plugins: manual import of site scrapers (Python or YAML/JSON).

A plugin lives in a plugins folder (``--plugins-dir``, ``CATALOG_PLUGINS_DIR``,
``<root>/plugins`` or ``catalog_scraper/plugins``). Two formats are supported:

* ``*.py``   - a Python module with ``PLUGIN = {...}`` and ``parse_detail(...)``
* ``*.yaml`` / ``*.json`` - a declarative scraper definition (CSS selectors + regex)

Every loaded plugin is registered as a normal site: it gets a ``SiteConfig``,
a parser in ``PARSERS`` and its own queue in ``items_state``. The full contract
is documented in ``SCRAPER_PLUGIN_GUIDE.md``.
"""

from __future__ import annotations

import importlib.util
import json
import logging
import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any
from urllib.parse import urljoin, urlparse

from .config import PACKAGE_DIR, Settings, SiteConfig
from .parsers import PARSERS, register_parser
from .utils import (
    clean_text,
    country_to_iso,
    dedupe,
    filename_norm,
    host_of,
    language_fa,
    normalize_digits,
    parse_release_name,
    slugify,
    title_norm,
    unify_persian,
)

PLUGIN_EXTENSIONS = (".py", ".yaml", ".yml", ".json")
RESERVED_KEYS = {"f2m", "zard"}
KEY_RE = re.compile(r"^[a-z][a-z0-9_]{1,30}$")
_FILE_RE = re.compile(r"\.(mkv|mp4|avi|m4v|mov|webm)(\?|$)", re.I)

DEFAULT_DUB_PATTERNS = ["دوبله", "dubbed", "farsi.dub", "dual.audio", "dual"]
DEFAULT_HARDSUB_PATTERNS = ["زیرنویس", "subbed", "hardsub", "farsi.sub"]
DEFAULT_SERIES_KEYWORDS = [r"سریال", r"قسمت\s*\d+", r"فصل\s*\d+", r"S\d{1,2}E\d{1,3}"]
DEFAULT_SUBTITLE_KEYWORDS = ["زیرنویس فارسی", "زیرنویس چسبیده", "softsub", "subbed"]
DEFAULT_DUB_KEYWORDS = ["دوبله فارسی", "دوبله"]
DEFAULT_HARDSUB_KEYWORDS = ["زیرنویس چسبیده"]
DEFAULT_DUAL_KEYWORDS = ["دو زبانه", "dual audio"]
DEFAULT_UNCUT_KEYWORDS = ["بدون حذف", "unrated"]
DEFAULT_ANIMATION_KEYWORDS = ["انیمیشن", "انیمه", "animation", "anime"]
DEFAULT_DOCUMENTARY_KEYWORDS = ["مستند", "documentary"]


@dataclass
class LoadedPlugin:
    key: str = ""
    label: str = ""
    path: str = ""
    format: str = ""
    ok: bool = False
    error: str = ""
    fields: list[str] = field(default_factory=list)

    def as_dict(self) -> dict[str, Any]:
        return {
            "key": self.key, "label": self.label, "path": self.path,
            "format": self.format, "ok": self.ok, "error": self.error,
            "fields": self.fields,
        }


# ---------------------------------------------------------------------------
# plugin folders
# ---------------------------------------------------------------------------
def plugin_dirs(settings: Settings) -> list[Path]:
    """All existing plugin folders, in priority order (first one wins on key clash)."""
    raw: list[Path] = []
    env = os.environ.get("CATALOG_PLUGINS_DIR", "")
    for part in env.split(os.pathsep):
        if part.strip():
            raw.append(Path(part.strip()).expanduser())
    raw.append(PACKAGE_DIR / "plugins")
    if settings.plugins_dir:
        raw.append(Path(settings.plugins_dir).expanduser())
    raw.append(settings.root / "plugins")
    seen: set[str] = set()
    out: list[Path] = []
    for folder in raw:
        try:
            key = str(folder.resolve()).lower()
        except OSError:
            key = str(folder).lower()
        if key in seen:
            continue
        seen.add(key)
        if folder.is_dir():
            out.append(folder)
    return out


# ---------------------------------------------------------------------------
# declarative engine (YAML / JSON)
# ---------------------------------------------------------------------------
def _soup(html: str):
    from .parsers.common import soup_of

    return soup_of(html)


def _node_value(node, attr: str, base_url: str) -> str:
    if node is None:
        return ""
    if attr == "text":
        return clean_text(node.get_text(" "))
    if attr == "html":
        return str(node)
    value = node.get(attr) or ""
    if attr in ("href", "src", "data-src", "poster", "content") and value:
        if not value.startswith(("http://", "https://", "//", "data:")):
            value = urljoin(base_url, value)
    return clean_text(value)


def _apply_regex(value: str, pattern: str | None) -> str:
    if not pattern or not value:
        return value
    match = re.search(pattern, value, re.I)
    if not match:
        return ""
    return clean_text(match.group(1) if match.groups() else match.group(0))


def _xpath_nodes(soup, expression: str) -> list:
    """Evaluate an XPath fallback with lxml when CSS selectors found nothing."""
    if not expression:
        return []
    try:
        from lxml import html as lxml_html
    except ImportError:
        return []
    try:
        tree = lxml_html.fromstring(str(soup))
        result = tree.xpath(expression)
    except Exception:
        return []
    if isinstance(result, list):
        return result
    return [result]


def _xpath_value(node: Any, attr: str, base_url: str) -> str:
    if node is None:
        return ""
    if isinstance(node, (str, int, float)):
        value = clean_text(str(node))
        if attr in ("href", "src", "data-src", "poster", "content") and value:
            if not value.startswith(("http://", "https://", "//", "data:")):
                value = urljoin(base_url, value)
        return value
    tag = getattr(node, "tag", None)
    if not isinstance(tag, str):
        return clean_text(str(node))
    if attr == "text":
        return clean_text(node.text_content())
    if attr == "html":
        try:
            from lxml import etree
            return etree.tostring(node, encoding="unicode", method="html")
        except Exception:
            return ""
    value = node.get(attr) or ""
    if attr in ("href", "src", "data-src", "poster", "content") and value:
        if not value.startswith(("http://", "https://", "//", "data:")):
            value = urljoin(base_url, value)
    return clean_text(value)


def _extract(soup, rule: Any, base_url: str, default_attr: str = "text") -> Any:
    """Run one field rule: {selectors: [...], xpath: [...], attr, regex, multiple}."""
    if isinstance(rule, str):
        rule = {"selectors": [rule]}
    if not isinstance(rule, dict):
        return None
    selectors = rule.get("selectors") or rule.get("selector") or []
    if isinstance(selectors, str):
        selectors = [selectors]
    xpaths = rule.get("xpath") or rule.get("xpaths") or []
    if isinstance(xpaths, str):
        xpaths = [xpaths]
    attr = rule.get("attr") or default_attr
    regex = rule.get("regex")
    multiple = bool(rule.get("multiple"))
    values: list[str] = []
    for selector in selectors:
        try:
            nodes = soup.select(selector)
        except Exception:
            nodes = []
        for node in nodes:
            value = _node_value(node, attr, base_url)
            if regex:
                value = _apply_regex(value, regex)
            value = clean_text(value)
            if value:
                values.append(value)
                if not multiple:
                    return value
    if not values:
        for expression in xpaths:
            for node in _xpath_nodes(soup, expression):
                value = _xpath_value(node, attr, base_url)
                if regex:
                    value = _apply_regex(value, regex)
                value = clean_text(value)
                if value:
                    values.append(value)
                    if not multiple:
                        return value
            if not multiple and values:
                break
    if multiple:
        return dedupe(values)
    return values[0] if values else None


def _keywords_hit(text: str, keywords: list[str]) -> bool:
    low = (text or "").lower()
    for keyword in keywords or []:
        try:
            if re.search(keyword, text or "", re.I):
                return True
        except re.error:
            if keyword.lower() in low:
                return True
    return False


def _first_int(value: str | None) -> int | None:
    if not value:
        return None
    match = re.search(r"\d+", normalize_digits(str(value)))
    return int(match.group(0)) if match else None


def _first_float(value: str | None) -> float | None:
    if not value:
        return None
    match = re.search(r"\d+(?:\.\d+)?", normalize_digits(str(value)))
    return float(match.group(0)) if match else None


def _as_list(value: Any) -> list[Any]:
    if value in (None, "", []):
        return []
    if isinstance(value, (list, tuple)):
        return list(value)
    return [value]


def _parse_people_names(values: Any) -> list[str]:
    if not values:
        return []
    if isinstance(values, str):
        values = [values]
    names: list[str] = []
    for value in values:
        for part in re.split(r"[,،/]| و ", str(value)):
            part = clean_text(part)
            if 2 < len(part) < 70:
                names.append(part)
    return dedupe(names)


def _build_declarative_parser(spec: dict[str, Any]):
    """Turn a YAML/JSON spec into a module-like parser object."""
    detail = spec.get("detail") or {}
    listing = spec.get("listing") or {}
    flags = detail.get("flags") or {}
    type_rule = detail.get("type") or {}
    downloads = detail.get("downloads") or {}
    base_url = str(spec.get("base_url") or "").rstrip("/")
    item_regex = str(spec.get("item_path_regex") or r"/[^/]+/?$")
    series_url_regex = type_rule.get("series_url_regex") or r"/series/"
    series_keywords = type_rule.get("series_keywords") or DEFAULT_SERIES_KEYWORDS
    movie_keywords = type_rule.get("movie_keywords") or []
    dub_keywords = flags.get("dub_keywords") or DEFAULT_DUB_KEYWORDS
    hardsub_keywords = flags.get("hardsub_keywords") or DEFAULT_HARDSUB_KEYWORDS
    dual_keywords = flags.get("dual_audio_keywords") or DEFAULT_DUAL_KEYWORDS
    uncut_keywords = flags.get("uncut_keywords") or DEFAULT_UNCUT_KEYWORDS
    animation_keywords = flags.get("animation_keywords") or DEFAULT_ANIMATION_KEYWORDS
    documentary_keywords = flags.get("documentary_keywords") or DEFAULT_DOCUMENTARY_KEYWORDS
    subtitle_keywords = flags.get("subtitle_keywords") or DEFAULT_SUBTITLE_KEYWORDS
    dub_patterns = downloads.get("dub_patterns") or DEFAULT_DUB_PATTERNS
    hardsub_patterns = downloads.get("hardsub_patterns") or DEFAULT_HARDSUB_PATTERNS
    quality_regex = downloads.get("quality_regex") or r"(\d{3,4})\s*[pP]"
    season_regex = downloads.get("season_regex") or r"فصل\s*(\d+)"
    episode_regex = downloads.get("episode_regex") or r"(?:قسمت\s*(\d+)|S(\d{1,2})[.\s_-]?E(\d{1,3}))"

    def parse_listing(html: str, page_url: str, item_regex_arg: str = "") -> list[dict[str, Any]]:
        soup = _soup(html)
        pattern = re.compile(item_regex_arg or item_regex, re.I)
        card_selector = listing.get("card") or ""
        link_selector = listing.get("link") or "a[href]"
        title_selector = listing.get("title") or ""
        poster_selector = listing.get("poster") or "img"
        cards = []
        if card_selector:
            try:
                cards = soup.select(card_selector)
            except Exception:
                cards = []
        if not cards:
            cards = soup.find_all("a", href=True)
        found: dict[str, dict[str, Any]] = {}
        for card in cards:
            link = card if card.name == "a" and card.get("href") else None
            if link is None:
                try:
                    link = card.select_one(link_selector)
                except Exception:
                    link = None
            if link is None or not link.get("href"):
                continue
            url = urljoin(page_url, link["href"])
            if not pattern.search(urlparse(url).path):
                continue
            if url in found:
                continue
            title = ""
            if title_selector:
                title_node = card.select_one(title_selector) if hasattr(card, "select_one") else None
                title = clean_text(title_node.get_text(" ")) if title_node else ""
            if not title:
                title = clean_text(link.get_text(" ") or link.get("title") or "")
            poster = ""
            img = card.select_one(poster_selector) if hasattr(card, "select_one") else None
            if img is not None:
                poster = _node_value(img, "src", page_url) or _node_value(img, "data-src", page_url)
            block_text = unify_persian(normalize_digits(clean_text(card.get_text(" "))))
            found[url] = {
                "url": url,
                "title": title[:200],
                "type": "series" if re.search(series_url_regex, url, re.I) else "movie",
                "year": _first_int(_apply_regex(block_text, listing.get("year_regex") or r"(19|20)\d{2}")),
                "poster_url": poster,
            }
        return list(found.values())

    def parse_next_page(html: str, page_url: str) -> str | None:
        soup = _soup(html)
        custom = listing.get("next_page") or listing.get("pagination")
        if custom:
            try:
                for anchor in soup.select(str(custom)):
                    href = anchor.get("href") if hasattr(anchor, "get") else None
                    if href:
                        return urljoin(page_url, href)
            except Exception:
                pass
        for anchor in soup.select("a.next, a[rel=next], .pagination a, .page-numbers a"):
            text = clean_text(anchor.get_text(" "))
            classes = " ".join(anchor.get("class") or []).lower()
            if "next" in classes or text in {"بعدی", "»", ">", "Next"}:
                href = anchor.get("href")
                if href:
                    return urljoin(page_url, href)
        return None

    def parse_detail(html: str, url: str, base: str = "") -> dict[str, Any]:
        base = base or base_url
        soup = _soup(html)
        for tag in soup(["script", "style", "noscript"]):
            tag.decompose()
        text = unify_persian(normalize_digits(clean_text(soup.get_text(" "))))
        warnings: list[str] = []

        title_fa = _extract(soup, detail.get("title_fa"), url) or ""
        title_en = _extract(soup, detail.get("title_en"), url) or ""
        if not title_en:
            latin = re.search(r"[A-Za-z][A-Za-z0-9'’: \-&!.]{2,}", title_fa or "")
            title_en = clean_text(latin.group(0)) if latin else ""
        if not title_en and not title_fa:
            warnings.append("title missing")
        year = _first_int(_extract(soup, detail.get("year"), url))
        if year is None:
            year = _first_int(_apply_regex(text[:4000], r"(19|20)\d{2}"))

        # --- type: URL first, then page keywords, then download structure ---
        kind = "movie"
        if re.search(series_url_regex, url, re.I):
            kind = "series"
        elif _keywords_hit(text[:8000], series_keywords):
            kind = "series"
        elif movie_keywords and _keywords_hit(text[:8000], movie_keywords):
            kind = "movie"

        # --- downloads ---
        group_selector = downloads.get("groups") or ""
        link_selector = downloads.get("links") or "a[href]"
        link_attr = downloads.get("link_attr") or "href"
        groups = []
        if group_selector:
            try:
                groups = soup.select(group_selector)
            except Exception:
                groups = []
        if not groups:
            groups = [soup]
        group_title_selector = downloads.get("group_title") or ""
        links: list[dict[str, Any]] = []
        seen_links: set[str] = set()
        has_1080 = False
        for group in groups:
            group_title = ""
            if group_title_selector and hasattr(group, "select_one"):
                node = group.select_one(group_title_selector)
                group_title = clean_text(node.get_text(" ")) if node else ""
            try:
                anchors = group.select(link_selector)
            except Exception:
                anchors = []
            for anchor in anchors:
                href = anchor.get(link_attr) or ""
                if not href or href.startswith(("javascript:", "#", "mailto:")):
                    continue
                href = urljoin(url, href)
                if not href.startswith(("http://", "https://")):
                    continue
                anchor_text = unify_persian(normalize_digits(clean_text(anchor.get_text(" "))))
                context = f"{group_title} {anchor_text} {href}"
                quality = _first_int(_apply_regex(anchor_text, quality_regex)) or _first_int(
                    _apply_regex(href, quality_regex))
                if quality is None:
                    parsed_name = parse_release_name(href.rsplit("/", 1)[-1])
                    quality = parsed_name.get("quality")
                if quality == 1080:
                    has_1080 = True
                    continue
                if quality not in (480, 720):
                    continue
                if href in seen_links:
                    continue
                seen_links.add(href)
                audio = "dubbed_dual" if _keywords_hit(context, dub_patterns) else "hardsub"
                season = _first_int(_apply_regex(context, season_regex))
                episode = None
                ep_match = re.search(episode_regex, context, re.I)
                if ep_match:
                    episode = _first_int(next((g for g in ep_match.groups() if g), ""))
                file_name = href.rsplit("/", 1)[-1].split("?")[0] or slugify(href)
                links.append({
                    "quality": quality,
                    "url": href,
                    "season": season if kind == "series" else None,
                    "episode": episode if kind == "series" else None,
                    "filename_norm": filename_norm(file_name),
                    "host": host_of(href),
                    "ext": (file_name.rsplit(".", 1)[-1] if "." in file_name else "mkv").lower(),
                    "audio": audio,
                    "label": group_title,
                })
        if kind == "movie" and any(link.get("season") or link.get("episode") for link in links):
            kind = "series"
        versions: list[dict[str, Any]] = []
        grouped: dict[tuple[str, int | None], list[dict[str, Any]]] = {}
        for link in links:
            grouped.setdefault((link["audio"], link.get("season")), []).append(link)
        for (audio, season), rows in grouped.items():
            versions.append({
                "audio": audio,
                "label": rows[0].get("label") or ("دوبله فارسی" if audio == "dubbed_dual" else "زیرنویس فارسی"),
                "season": season,
                "episodes_count": len({row["episode"] for row in rows if row.get("episode")}) or None,
                "quality": "/".join(f"{q}p" for q in sorted({r["quality"] for r in rows}, reverse=True)),
                "encoder": "",
                "avg_size": "",
                "airing": False,
                "links": rows,
            })
        if not links:
            warnings.append("no download links on the page")

        # --- subtitles ---
        subtitles: list[dict[str, str]] = []
        for value in _as_list(_extract(soup, detail.get("subtitle_links"), url, default_attr="href")):
            if value:
                subtitles.append({"url": value, "lang": "fa"})
        for anchor in soup.find_all("a", href=True):
            href = anchor["href"]
            if re.search(r"\.(srt|ass|sub|vtt)(\?|$)", href, re.I):
                full = urljoin(url, href)
                if not any(item["url"] == full for item in subtitles):
                    subtitles.append({"url": full, "lang": "fa"})

        # --- trailers ---
        trailers: list[dict[str, str]] = []
        for value in _as_list(_extract(soup, detail.get("trailers"), url, default_attr="src")):
            if not value:
                continue
            low = value.lower()
            if "aparat" in low:
                trailers.append({"url": value, "kind": "aparat"})
            elif "youtube" in low or "youtu.be" in low:
                trailers.append({"url": value, "kind": "youtube"})
            elif _FILE_RE.search(low):
                trailers.append({"url": value, "kind": "direct"})
            else:
                trailers.append({"url": value, "kind": "embed"})

        # --- flags ---
        has_dub = int(any(v["audio"] == "dubbed_dual" for v in versions) or _keywords_hit(text, dub_keywords))
        has_hardsub = int(any(v["audio"] == "hardsub" for v in versions)
                          or _keywords_hit(text, hardsub_keywords))
        has_sub = int(bool(subtitles) or _keywords_hit(text, subtitle_keywords))
        dual_audio = int(_keywords_hit(text, dual_keywords))
        uncut = int(_keywords_hit(text, uncut_keywords))
        is_animation = int(_keywords_hit(text[:8000], animation_keywords))
        audio_langs: list[str] = []
        if has_dub:
            audio_langs.append("fa-dub")
        if has_hardsub:
            audio_langs.append("fa-sub")
        subtitle_langs = ["fa"] if has_sub else []

        synopsis = _extract(soup, detail.get("synopsis"), url) or ""
        if not synopsis:
            from .parsers.common import meta

            synopsis = meta(soup, "og:description") or ""
        genres = _as_list(_extract(soup, detail.get("genres"), url))
        from .metadata import is_documentary_genres
        is_documentary = is_documentary_genres(genres)
        countries_raw = _as_list(_extract(soup, detail.get("countries"), url))
        countries = [{"fa": part, "iso": country_to_iso(part)} for part in countries_raw if part]
        languages_raw = _as_list(_extract(soup, detail.get("languages"), url))
        languages = dedupe(language_fa(part) for part in languages_raw if part)
        directors = _parse_people_names(_extract(soup, detail.get("directors"), url))
        writers = _parse_people_names(_extract(soup, detail.get("writers"), url))
        studios = _parse_people_names(_extract(soup, detail.get("studios"), url))
        cast_names = _parse_people_names(_extract(soup, detail.get("cast"), url))
        cast = [{"name_en": name, "name_fa": "", "role_type": "actor",
                 "character_name": "", "billing_order": index}
                for index, name in enumerate(cast_names, start=1)]
        poster = _extract(soup, detail.get("poster"), url, default_attr="src") or ""
        if not poster:
            from .parsers.common import meta

            poster = meta(soup, "og:image") or ""
        banner = _extract(soup, detail.get("banner"), url, default_attr="content") or ""
        if not banner:
            from .parsers.common import meta

            banner = meta(soup, "og:image") or ""
        info_text = _extract(soup, detail.get("info_text"), url) or ""
        imdb_rating = _first_float(_extract(soup, detail.get("imdb_rating"), url))
        if imdb_rating is not None and imdb_rating > 10:
            imdb_rating = None
        imdb_id_raw = _extract(soup, detail.get("imdb_id"), url) or ""
        imdb_id_match = re.search(r"(tt\d{7,10})", str(imdb_id_raw), re.I)
        imdb_id = imdb_id_match.group(1).lower() if imdb_id_match else None
        tmdb_id_raw = _extract(soup, detail.get("tmdb_id"), url) or ""
        tmdb_id_match = re.search(r"(\d{1,10})", str(tmdb_id_raw))
        tmdb_id = int(tmdb_id_match.group(1)) if tmdb_id_match else None
        runtime_min = _first_int(_extract(soup, detail.get("runtime_min"), url))
        aka = _as_list(_extract(soup, detail.get("aka"), url))
        release_dates = _extract(soup, detail.get("release_dates"), url) or {}
        if not isinstance(release_dates, dict):
            release_dates = {"raw": str(release_dates)}
        status = "completed"
        if _keywords_hit(text[:6000], [r"در حال پخش"]):
            status = "airing"
        elif _keywords_hit(text[:6000], [r"به\s*زودی\s*(منتشر|عرضه|پخش)", r"بزودی\s*(منتشر|عرضه|پخش)"]):
            status = "upcoming"

        known_detail = {
            "title_fa", "title_en", "year", "aka", "synopsis", "genres", "countries",
            "languages", "directors", "writers", "studios", "cast", "imdb_rating",
            "runtime_min", "poster", "banner", "trailers", "subtitle_links", "info_text",
            "imdb_id", "tmdb_id", "type", "flags", "downloads", "release_dates",
        }
        extra_fields: dict[str, Any] = {}
        for extra_key, extra_rule in detail.items():
            if extra_key in known_detail or not isinstance(extra_rule, (dict, str)):
                continue
            extra_rule = {"selectors": [extra_rule]} if isinstance(extra_rule, str) else extra_rule
            extra_value = _extract(soup, extra_rule, url)
            if extra_value not in (None, "", []):
                extra_fields[extra_key] = extra_value
        meta_json = {
            "page_text": text[:8000],
            "info_text": info_text,
            "extra_fields": extra_fields,
            "fields": {
                "title_fa": title_fa, "title_en": title_en, "year": year,
                "genres": genres, "countries": countries_raw, "languages": languages_raw,
                "directors": directors, "writers": writers, "studios": studios,
                "cast": cast_names, "aka": aka, "synopsis": synopsis,
            },
        }
        result: dict[str, Any] = {
            "site": spec.get("key", ""),
            "url": url,
            "slug": url.rstrip("/").rsplit("/", 1)[-1],
            "type": kind,
            "is_animation": is_animation,
            "animation_kind": "anime" if "انیمه" in text[:8000] or "anime" in url.lower() else (
                "cartoon" if is_animation else None),
            "is_documentary": is_documentary,
            "title_fa": title_fa,
            "title_en": title_en,
            "year": year,
            "aka": aka,
            "countries": countries,
            "country_inferred": 0,
            "languages": languages,
            "genres_fa": genres[:12],
            "genres_slug": [slugify(genre) for genre in genres[:12]],
            "imdb_rating": imdb_rating,
            "imdb_id": imdb_id,
            "tmdb_id": tmdb_id,
            "runtime_min": runtime_min,
            "age_badge_site": "",
            "mpaa_rating": "",
            "synopsis_short": synopsis[:500],
            "synopsis_full": synopsis,
            "directors": directors,
            "writers": writers,
            "studios": studios,
            "status": status,
            "latest_season": max((v["season"] or 0 for v in versions), default=0) or None,
            "latest_episode": max((link["episode"] or 0 for v in versions for link in v["links"]),
                                  default=0) or None,
            "has_dub": has_dub,
            "has_hardsub": has_hardsub,
            "has_sub": has_sub,
            "dual_audio": dual_audio,
            "uncut": uncut,
            "has_1080": int(has_1080),
            "audio_langs": audio_langs,
            "subtitle_langs": subtitle_langs,
            "release_dates": release_dates,
            "site_published_at": "",
            "site_updated_note": "",
            "poster_url": poster,
            "banner_url": banner,
            "trailers": trailers,
            "subtitles": subtitles,
            "cast": cast,
            "versions": versions,
            "meta_json": meta_json,
            "parser_version": "plugin",
            "warnings": warnings,
        }
        from .metadata import enrich_result

        enrich_result(result)
        return result

    class _DeclarativeParser:
        PLUGIN = spec

        @staticmethod
        def parse_listing(html: str, page_url: str, item_regex_arg: str = "") -> list[dict[str, Any]]:
            return parse_listing(html, page_url, item_regex_arg)

        @staticmethod
        def parse_next_page(html: str, page_url: str) -> str | None:
            return parse_next_page(html, page_url)

        @staticmethod
        def parse_detail(html: str, url: str, base: str = "") -> dict[str, Any]:
            return parse_detail(html, url, base)

    return _DeclarativeParser


# ---------------------------------------------------------------------------
# loading
# ---------------------------------------------------------------------------
def _read_spec(path: Path) -> dict[str, Any]:
    suffix = path.suffix.lower()
    raw = path.read_text(encoding="utf-8")
    if suffix == ".json":
        data = json.loads(raw)
    else:
        try:
            import yaml
        except ImportError as exc:  # pragma: no cover
            raise RuntimeError("PyYAML is required for YAML plugins") from exc
        data = yaml.safe_load(raw)
    if not isinstance(data, dict):
        raise ValueError("plugin file must contain a mapping/object")
    return data


def _load_python(path: Path):
    module_name = f"catalog_plugin_{re.sub(r'[^a-zA-Z0-9_]', '_', path.stem)}"
    spec = importlib.util.spec_from_file_location(module_name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError("cannot load python file")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    meta = getattr(module, "PLUGIN", None)
    if not isinstance(meta, dict):
        raise ValueError("python plugin must define PLUGIN = {...}")
    if not callable(getattr(module, "parse_detail", None)):
        raise ValueError("python plugin must define parse_detail(html, url, base_url)")
    return meta, module


def _validate_meta(meta: dict[str, Any]) -> str:
    key = str(meta.get("key") or "").strip().lower()
    if not KEY_RE.match(key):
        return "key must be 2-31 lowercase latin letters, digits or _ (start with a letter)"
    if key in RESERVED_KEYS:
        return f"key '{key}' is reserved for a built-in site"
    base_url = str(meta.get("base_url") or "").strip()
    if not base_url.startswith(("http://", "https://")):
        return "base_url must start with http:// or https://"
    return ""


def _site_config_from_meta(meta: dict[str, Any]) -> SiteConfig:
    allowed = {
        "label", "base_url", "aliases", "requires_login", "login_optional",
        "requires_iran_ip", "login_url", "profile_url", "login_markers", "proxy",
        "proxy_env", "listing_pages", "pagination", "persons_listing",
        "item_path_regex", "skip_path_regex", "gateway_quality", "trailer_search",
        "sitemap_url",
    }
    config = {key: value for key, value in meta.items() if key in allowed}
    config.setdefault("label", meta.get("key", ""))
    config.setdefault("item_path_regex", r"/[^/]+/?$")
    return SiteConfig(key=str(meta["key"]).strip().lower(), **config)


def load_plugins(settings: Settings, logger: logging.Logger | None = None) -> list[LoadedPlugin]:
    """Load every plugin file and register it as a site + parser."""
    loaded: list[LoadedPlugin] = []
    seen_keys: set[str] = set(settings.sites.keys())
    builtin_dir = (PACKAGE_DIR / "plugins").resolve()
    for folder in plugin_dirs(settings):
        is_builtin = False
        try:
            is_builtin = folder.resolve() == builtin_dir
        except OSError:
            pass
        for path in sorted(folder.iterdir()):
            if not path.is_file() or path.suffix.lower() not in PLUGIN_EXTENSIONS:
                continue
            if path.name.startswith("_"):
                continue
            item = LoadedPlugin(path=str(path), format=path.suffix.lower().lstrip("."))
            try:
                if path.suffix.lower() == ".py":
                    meta, module = _load_python(path)
                else:
                    meta = _read_spec(path)
                    module = _build_declarative_parser(meta)
                error = _validate_meta(meta)
                if error:
                    raise ValueError(error)
                key = str(meta["key"]).strip().lower()
                item.key = key
                item.label = str(meta.get("label") or key)
                resolved = str(path.resolve())
                if key in seen_keys:
                    existing = PARSERS.get(key)
                    if existing is not None and getattr(existing, "_plugin_path", "") == resolved:
                        item.ok = True
                        item.fields = sorted(k for k in meta.keys()
                                             if k not in {"key", "label", "base_url"})
                        if not is_builtin:
                            loaded.append(item)
                        continue
                    raise ValueError(f"duplicate site key '{key}'")
                try:
                    module._plugin_path = resolved
                except Exception:
                    pass
                site = _site_config_from_meta(meta)
                register_parser(key, module)
                settings.sites[key] = site
                seen_keys.add(key)
                item.ok = True
                item.fields = sorted(k for k in meta.keys() if k not in {"key", "label", "base_url"})
                if logger:
                    logger.info("plugin loaded: %s (%s) from %s", key, item.label, path.name)
            except Exception as exc:  # a broken plugin must not stop the app
                item.error = str(exc)[:400]
                if logger:
                    logger.warning("plugin failed: %s - %s", path.name, item.error)
            # Built-in plugins (zarfilm, hexdl) are always registered but are
            # not reported as user-imported plugins.
            if not is_builtin:
                loaded.append(item)
    return loaded


def plugin_report(settings: Settings) -> list[dict[str, Any]]:
    """Load plugins and return a JSON-friendly report (used by CLI and desktop app)."""
    return [item.as_dict() for item in load_plugins(settings)]
