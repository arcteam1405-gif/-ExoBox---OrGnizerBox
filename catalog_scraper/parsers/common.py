"""Helpers shared by the site parsers."""

from __future__ import annotations

import base64
from html import unescape
import re
from typing import Any
from urllib.parse import unquote, urljoin, urlsplit

from bs4 import BeautifulSoup, Tag

from ..utils import clean_text, normalize_digits, unify_persian

_YEAR = re.compile(r"\b(18[2-9]\d|19\d{2}|20\d{2})\b")
_QUALITY = re.compile(r"\b(480|720|1080|2160)\s*p\b", re.IGNORECASE)
_LATIN = re.compile(r"[A-Za-z][A-Za-z0-9'’:\-&!,. ]{2,}")


def soup_of(html: str) -> BeautifulSoup:
    for parser in ("lxml", "html.parser"):
        try:
            return BeautifulSoup(html, parser)
        except Exception:
            continue
    return BeautifulSoup(html or "", "html.parser")


def meta(soup: BeautifulSoup, *names: str) -> str:
    for name in names:
        for attr in ("property", "name", "itemprop"):
            node = soup.find("meta", attrs={attr: name})
            if node and node.get("content"):
                return clean_text(node["content"])
    return ""


def first_text(soup: BeautifulSoup | Tag, *selectors: str) -> str:
    for selector in selectors:
        node = soup.select_one(selector) if soup else None
        if node:
            text = clean_text(node.get_text(" "))
            if text:
                return text
    return ""


def largest_image(img: Tag | None, page_url: str = "", site_base: str = "") -> str:
    """Pick the biggest candidate from srcset/data-src/src, then un-shrink it."""
    if img is None:
        return ""
    candidates: list[tuple[int, str]] = []
    srcset = img.get("srcset") or img.get("data-srcset") or ""
    for part in str(srcset).split(","):
        bits = part.strip().split(" ")
        if len(bits) == 2 and bits[1].endswith("w") and bits[1][:-1].isdigit():
            candidates.append((int(bits[1][:-1]), bits[0]))
    for attr in ("data-src", "data-original", "data-lazy-src", "src"):
        value = img.get(attr)
        if value:
            candidates.append((0, value))
    if not candidates:
        return ""
    candidates.sort(key=lambda item: item[0], reverse=True)
    return full_image_url(candidates[0][1], page_url, site_base)


def valid_imdb_id(value: str | None) -> str:
    text = clean_text(value or "")
    return text if re.match(r"^tt\d{7,10}$", text) else ""


def clean_trailer_url(raw_src: str) -> str:
    """Pick one valid http(s) trailer URL from a dirty attribute value.

    Some pages put the whole download list in one attribute as
    ``ftp://...mkv%20ftp://...mkv%20ftp://...Trailer.mp4``.  FTP film links are
    never trailers and a joined multi-URL value breaks requests (InvalidSchema).
    """
    raw = unescape(raw_src or "").replace(r"\/", "/").replace(r"\u0026", "&").strip().strip('"\'')
    if not raw:
        return ""
    if "://" not in raw:
        return raw  # relative path; the caller resolves it
    decoded = raw
    if re.search(r"%20(?:https?|ftp)://", raw, re.I):
        decoded = unquote(raw)
    urls = [u.rstrip(").,;") for u in re.findall(r"https?://[^\s\"'<>]+", decoded, re.I)]
    if not urls:
        return ""
    if len(urls) == 1 and decoded == raw:
        return raw

    def score(value: str) -> int:
        low = value.lower()
        points = 0
        if re.search(r"\.(mp4|webm|m3u8)(\?|$)", low):
            points += 2
        if re.search(r"trailer|teaser|/t\.|_t\.|\.t\.|-t\.", low):
            points += 3
        if "youtube" in low or "youtu.be" in low or "aparat" in low:
            points += 2
        return points

    ranked = sorted(urls, key=score)
    return ranked[-1] if score(ranked[-1]) >= 2 else urls[0]


_TRAILER_CONTEXT_RE = re.compile(
    r"trailer|teaser|پیش[\s\-]*نمایش|تریلر|official\s+video|video\s+trailer", re.I)
_TRAILER_SELECTOR = (
    "#trailerModal video, #trailerModal iframe, #trailerModal source, "
    ".trailer video, .trailer iframe, .trailer source, "
    "[data-trailer] video, [data-trailer] iframe, [data-trailer] source, "
    "[id*='trailer'] video, [id*='trailer'] iframe, [id*='trailer'] source, "
    "[class*='trailer'] video, [class*='trailer'] iframe, [class*='trailer'] source, "
    "video[title*='تریلر'], video[title*='trailer' i], video[title*='teaser' i], "
    "a[href*='trailer'], a[href*='teaser'], a[data-trailer-url], a[data-video-url]"
)


def _trailer_kind(url: str, *, from_anchor: bool = False) -> str:
    parsed = urlsplit(url)
    host = (parsed.hostname or "").lower()
    path = parsed.path.lower()
    if host == "aparat.com" or host.endswith(".aparat.com"):
        return "aparat"
    if host in ("youtube.com", "youtu.be") or host.endswith(".youtube.com"):
        return "youtube"
    if path.endswith((".mp4", ".webm", ".m3u8")):
        return "direct"
    if from_anchor:
        return ""
    if "embed" in path or "/player" in path:
        return "embed"
    return ""


def find_trailers(soup: BeautifulSoup, html: str, page_url: str, base_url: str = "") -> list[dict[str, str]]:
    """Find trailer candidates only from explicit trailer context.

    A bare ``.mp4`` URL or a generic ``<video>`` element is not enough. The URL
    must come from trailer-scoped markup/text or from a page area whose label
    explicitly says trailer/teaser; ambiguous videos stay unclassified.
    """
    from ..http import is_movie_download

    trailers: list[dict[str, str]] = []
    seen: set[str] = set()

    def _context(node: Tag) -> str:
        parts = []
        current: Tag | None = node
        for _ in range(3):
            if current is None:
                break
            for attr in ("title", "aria-label", "alt", "class", "id", "data-trailer"):
                value = current.get(attr)
                if value:
                    parts.append(" ".join(value) if isinstance(value, list) else str(value))
            current = current.parent if isinstance(current.parent, Tag) else None
        return " ".join(parts) + " " + clean_text(node.get_text(" "))

    def _add(raw_value: str, context: str, *, from_anchor: bool = False) -> None:
        raw_value = clean_trailer_url(raw_value)
        if not raw_value or raw_value.startswith(("data:", "javascript:", "#")):
            return
        try:
            full = urljoin(page_url or base_url, raw_value).split("#", 1)[0]
            if not urlsplit(full).hostname:
                return
        except ValueError:
            return
        if not full.startswith(("http://", "https://")) or full in seen:
            return
        if not _TRAILER_CONTEXT_RE.search(context or "") and not _TRAILER_CONTEXT_RE.search(full):
            return
        if is_movie_download(full):
            return
        kind = _trailer_kind(full, from_anchor=from_anchor)
        if not kind:
            return
        seen.add(full)
        trailers.append({"url": full, "kind": kind})

    for node in soup.select(_TRAILER_SELECTOR):
        context = _context(node)
        for attr in ("src", "data-src", "data-video", "data-url", "data-trailer",
                     "data-trailer-url", "data-video-url", "href"):
            value = node.get(attr)
            if value:
                _add(str(value), context, from_anchor=(node.name == "a"))
    # Generic video elements need an explicit trailer label/title nearby.
    for node in soup.select("video, video source, iframe"):
        context = _context(node)
        if not _TRAILER_CONTEXT_RE.search(context):
            continue
        for attr in ("src", "data-src", "data-video", "data-url"):
            value = node.get(attr)
            if value:
                _add(str(value), context, from_anchor=False)
    # Raw HTML fallback for JS/modal data: require trailer keyword in nearby markup.
    raw = (html or "").replace(r"\/", "/").replace(r"\u0026", "&")
    for match in re.finditer(
            r"https?://[^\s\"'<>]+\.(?:mp4|webm|m3u8)(?:\?[^\s\"'<>]*)?", raw, re.I):
        window = raw[max(0, match.start() - 320): min(len(raw), match.end() + 120)]
        if not _TRAILER_CONTEXT_RE.search(window):
            continue
        _add(match.group(0), window, from_anchor=False)
    for match in re.finditer(
            r"https?://(?:www\.)?(?:youtube\.com/(?:watch\?v=|embed/|shorts/)|youtu\.be/|"
            r"aparat\.com/video/)[^\s\"'<>]+", raw, re.I):
        window = raw[max(0, match.start() - 320): min(len(raw), match.end() + 120)]
        if _TRAILER_CONTEXT_RE.search(window):
            _add(match.group(0), window, from_anchor=False)
    return trailers


def full_image_url(url: str, page_url: str = "", site_base: str = "") -> str:
    """Turn a WordPress thumbnail (-360x480) back into the full image."""
    from ..utils import normalize_url

    absolute = normalize_url(page_url or site_base, url) or url
    return re.sub(r"-\d{2,4}x\d{2,4}(\.(?:jpe?g|png|webp|gif|avif))$", r"\1", absolute, flags=re.I)


def parse_quality(text: str) -> int | None:
    match = _QUALITY.search(normalize_digits(text or ""))
    return int(match.group(1)) if match else None


def parse_qualities(text: str) -> list[int]:
    found = sorted({int(value) for value in _QUALITY.findall(normalize_digits(text or ""))},
                   reverse=True)
    return found


def parse_year(text: str) -> int | None:
    match = _YEAR.search(normalize_digits(text or ""))
    return int(match.group(1)) if match else None


def has_latin(text: str) -> bool:
    return bool(re.search(r"[A-Za-z]{2,}", text or ""))


def split_title(raw_fa: str, raw_en: str = "") -> tuple[str, str, int | None]:
    """Return (title_fa, title_en, year) from the site's long Persian headline."""
    fa = clean_text(raw_fa)
    fa = re.sub(r"^دانلود\s+(فیلم|سریال|انیمیشن|انیمه|مستند|مجموعه)\s+", "", fa)
    fa = re.split(r"بدون سانسور|با زیرنویس|زیرنویس چسبیده|دانلود|دوبله فارسی|قسمت", fa)[0]
    year = parse_year(fa)
    if year:
        fa = re.split(r"\b" + str(year) + r"\b", fa)[0]
    fa = re.sub(r"\s+", " ", fa).strip(" -–|,")
    # the site puts the Latin title at the end of the Persian headline
    latin_tail = re.search(r"[A-Za-z][A-Za-z0-9'’:\-&!., ]*$", fa)
    if latin_tail and len(fa) > len(latin_tail.group(0)):
        fa = fa[: latin_tail.start()].strip(" -–|,")
    en = clean_text(raw_en)
    if not en:
        match = _LATIN.search(raw_fa or "")
        en = clean_text(match.group(0)) if match else ""
        en = re.split(r"\b(?:19|20)\d{2}\b", en)[0].strip(" -–|,")
    if en:
        year = year or parse_year(en)
        en = re.sub(r"\s*\b(?:18|19|20)\d{2}\b.*$", "", en).strip(" -–|,")
    # a Persian title must not be the Latin name repeated
    if not re.search(r"[\u0600-\u06FF]", fa):
        fa = ""
    return fa[:200], en[:200], year


def b64decode(value: str) -> str:
    """Decode the base64 values the Zard player puts in its query string."""
    if not value:
        return ""
    text = value.strip().replace(" ", "+")
    text += "=" * (-len(text) % 4)
    for decoder in (base64.b64decode, base64.urlsafe_b64decode):
        try:
            decoded = decoder(text).decode("utf-8", errors="strict")
            if decoded:
                return decoded
        except Exception:
            continue
    return ""


def labelled_value(text: str, labels: tuple[str, ...], limit: int = 90) -> str:
    """'کشور سازنده : United States زبان' -> 'United States'."""
    flat = unify_persian(clean_text(text))
    for label in labels:
        pattern = re.escape(label) + r"\s*[:：]\s*(.+?)(?:\s+(?:زبان|کشور|اکران|انتشار|مدت|کیفیت|انکودر|"
        pattern += r"تعداد قسمت‌ها|میانگین حجم|IMDb|امتیاز|بازیگران|کارگردان|نویسنده)\s*[:：]|$)"
        match = re.search(pattern, flat)
        if match:
            return match.group(1).strip()[:limit]
    return ""


def safe_int(value: Any) -> int | None:
    match = re.search(r"\d+", normalize_digits(str(value or "")).replace(",", ""))
    return int(match.group(0)) if match else None


_AGE_LABEL_RE = re.compile(
    r"(?:رده\s*سنی|رتبه\s*بندی(?:\s*سنی)?|age\s*rating|certification)\s*[:：]\s*"
    r"(NC-17|PG-13|TV-MA|TV-14|TV-PG|TV-G|TV-Y7|TV-Y|PG|G|R|U|12A|15|12|"
    r"Not\s*Rated|Unrated|بالای\s*\d{1,2}\s*سال|مناسب\s*همه\s*سنین|\+?\d{1,2}\+?)",
    re.I,
)
_AGE_CODE_RE = re.compile(
    r"^(?:NC-17|PG-13|TV-MA|TV-14|TV-PG|TV-G|TV-Y7|TV-Y|PG|G|R|U|12A|12|15|16\+|18\+|"
    r"Not\s*Rated|Unrated|\+?\d{1,2}\+?)$",
    re.I,
)


def extract_age_label(text: str) -> str:
    """Read the value after an explicit age-rating label; never scan blindly."""
    match = _AGE_LABEL_RE.search(clean_text(text or ""))
    if not match:
        return ""
    value = clean_text(match.group(1))
    return value[:40]


def is_age_code(value: str) -> bool:
    return bool(_AGE_CODE_RE.match(clean_text(value or "")))


def parse_health(result: dict[str, Any]) -> dict[str, Any]:
    """Basic completeness signals used to poison-proof the database."""
    problems: list[str] = []
    if not result.get("title_en"):
        problems.append("no title_en")
    if not result.get("year"):
        problems.append("no year")
    if not result.get("poster_url"):
        problems.append("no poster")
    filled = sum(1 for key in ("title_fa", "title_en", "year", "poster_url", "synopsis_short",
                               "countries", "genres_fa", "type")
                 if result.get(key))
    return {"ok": not problems, "problems": problems, "filled": filled}
