"""Shared helpers: text/URL normalisation, ids, sizes, retries, logging.

توابع مشترک: نرمال‌سازی متن و آدرس، شناسه‌ی یکتا، حجم، تلاش مجدد و لاگ.
"""

from __future__ import annotations

import hashlib
import json
import logging
import os
import random
import re
import sys
import tempfile
import threading
import time
import unicodedata
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable
from urllib.parse import parse_qsl, unquote, urlencode, urljoin, urlparse, urlunparse

NAMESPACE = uuid.UUID("2de1a4a2-6b1b-5a52-9a3e-0d2a0b7c1f77")
PERSIAN_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789")
_TRACKING = re.compile(r"^(utm_.*|fbclid|gclid|ref|referrer|_ga)$", re.I)


# ---------------------------------------------------------------------------
# text
# ---------------------------------------------------------------------------
def clean_text(value: str | None) -> str:
    import html

    text = html.unescape(str(value or ""))
    text = re.sub(r"<[^>]+>", " ", text)
    text = unicodedata.normalize("NFC", text)
    text = text.replace("\u200c", " ").replace("\xa0", " ")
    return re.sub(r"\s+", " ", text).strip()


def normalize_digits(text: str | None) -> str:
    return (text or "").translate(PERSIAN_DIGITS)


def unify_persian(text: str | None) -> str:
    """Unify ي/ك and remove zero-width characters."""
    text = (text or "").replace("ي", "ی").replace("ك", "ک")
    text = re.sub(r"[\u200c\u200d\u200e\u200f]", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def normalize_search_text(value: str | None) -> str:
    """Normalize text for search without changing stored display values.

    Unifies Arabic/Persian yeh/kaf, converts Persian/Arabic digits to ASCII,
    lowercases English, turns ZWNJ and common punctuation into spaces, and
    collapses whitespace. The original database value is never modified.
    """
    import unicodedata

    text = unicodedata.normalize("NFKC", str(value or "")).lower()
    text = text.translate(PERSIAN_DIGITS)
    text = (text.replace("ي", "ی").replace("ك", "ک").replace("ى", "ی")
            .replace("\u0640", ""))
    text = re.sub(r"[\u200c\u200d\u200e\u200f]", " ", text)
    # Common punctuation differences (hyphen, dot, apostrophe, brackets...).
    text = re.sub(r"[_\-–—.,،؛;:'\"`()\[\]{}!?؟/\\|]+", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def normalize_search_compact(value: str | None) -> str:
    return normalize_search_text(value).replace(" ", "")


def slugify(value: str, max_length: int = 70) -> str:
    value = normalize_digits(clean_text(value)).lower()
    value = re.sub(r"[^\w\u0600-\u06FF]+", "-", value, flags=re.UNICODE)
    return (value.strip("-") or "item")[:max_length]


def title_norm(value: str | None) -> str:
    """Canonical comparison key for a title (case/punctuation insensitive)."""
    text = unify_persian(value or "").lower()
    text = normalize_digits(text)
    text = text.replace("&", " and ")
    text = re.sub(r"^(the|a|an)\s+", "", text)
    text = re.sub(r"[^\w\u0600-\u06FF]+", " ", text)
    return re.sub(r"\s+", " ", text).strip()


RELEASE_TOKENS = re.compile(
    r"\b("
    r"480p|720p|1080p|2160p|4k|8k|full ?hd|web[- ]?dl|webrip|bluray|bdrip|brrip|hdrip|"
    r"dvdrip|hdtv|hdcam|remux|hevc|x264|x265|h264|h265|10bit|8bit|aac|ac3|dts|ddp?5 ?1|"
    r"farsi|dubbed|dual|sub|subbed|hardsub|softsub|film2media|zf|zardfilm|abrtech|"
    r"byndr|pahe|galaxyrg|psa|yts|rarbg|sample"
    r")\b",
    re.I,
)


def filename_norm(name: str | None) -> str:
    """Normalise a release filename: drop extension, quality/codec tokens.

    Used as the join key between the user's hard-disk files and ``links``.
    """
    text = unicodedata.normalize("NFKC", name or "")
    text = re.sub(r"\.[a-z0-9]{2,4}$", "", text.strip(), flags=re.I)
    text = normalize_digits(text).lower()
    text = re.sub(r"[\[\](){}_]+", ".", text)
    text = RELEASE_TOKENS.sub(".", text)
    text = re.sub(r"\.{2,}", ".", text).strip(".- ")
    text = re.sub(r"[\s]+", ".", text)
    return text


def parse_release_name(name: str) -> dict[str, Any]:
    """Very small release-name parser (INTEGRATION strategy #2)."""
    stem = re.sub(r"\.[a-z0-9]{2,4}$", "", (name or "").strip(), flags=re.I)
    cleaned = normalize_digits(stem).replace("_", ".")
    season = episode = None
    episode_match = re.search(r"(?:^|[.\s])S(\d{1,2})[.\s]?E(\d{1,3})(?:[.\s]|$)", cleaned, re.I)
    if not episode_match:
        episode_match = re.search(r"(?:^|[.\s])(\d{1,2})x(\d{1,3})(?:[.\s]|$)", cleaned)
    if episode_match:
        season, episode = int(episode_match.group(1)), int(episode_match.group(2))
    year_match = re.search(r"(?:^|[.\s(])((?:18|19|20)\d{2})(?:[.\s)]|$)", cleaned)
    year = int(year_match.group(1)) if year_match else None
    quality_match = re.search(r"\b(480|720|1080|2160)p\b", cleaned, re.I)
    quality = int(quality_match.group(1)) if quality_match else None
    audio = None
    low = cleaned.lower()
    if re.search(r"\b(dubbed|dual|dublaj|دوبله)", low):
        audio = "dubbed_dual"
    elif re.search(r"\b(sub|subbed|hardsub|zirnevis|زیرنویس)", low):
        audio = "hardsub"
    cut_at = min(
        [i for i in (cleaned.find(".", 0),) if i >= 0] or [None] or [len(cleaned)]
    )
    head = re.split(r"\b(?:S\d{1,2}[.\s]?E\d{1,3}|18\d{2}|19\d{2}|20\d{2})\b", cleaned, maxsplit=1)[0]
    return {
        "title": clean_text(head.replace(".", " ")),
        "year": year,
        "season": season,
        "episode": episode,
        "quality": quality,
        "audio": audio,
        "filename_norm": filename_norm(name),
    }


# ---------------------------------------------------------------------------
# urls
# ---------------------------------------------------------------------------
def normalize_url(base: str, href: str | None) -> str | None:
    if not href:
        return None
    href = href.strip()
    if href.startswith(("javascript:", "mailto:", "tel:", "#", "data:")):
        return None
    if href.startswith("//"):
        href = "https:" + href
    absolute = urljoin(base or "", href)
    parsed = urlparse(absolute)
    if parsed.scheme not in ("http", "https") or not parsed.netloc:
        return None
    netloc = parsed.netloc.lower()
    path = re.sub(r"/{2,}", "/", parsed.path or "/")
    query = [(k, v) for k, v in parse_qsl(parsed.query, keep_blank_values=True)
             if not _TRACKING.match(k)]
    return urlunparse((parsed.scheme, netloc, path, "", urlencode(query), ""))


def host_of(url: str) -> str:
    return urlparse(url or "").netloc.lower()


def same_site(url: str, base_url: str) -> bool:
    host = host_of(url).removeprefix("www.")
    base = host_of(base_url).removeprefix("www.")
    return host == base or host.endswith("." + base)


def url_key(url: str) -> str:
    """Stable key for the frontier (drops query noise and trailing slash)."""
    parsed = urlparse(url)
    path = parsed.path.rstrip("/") or "/"
    return f"{parsed.netloc.lower().removeprefix('www.')}{path}"


def lookup_candidates(raw: str) -> list[tuple[str, str]]:
    """Build normalized lookup keys from a manual download/page link or filename.

    Returns ``(kind, value)`` pairs ordered from most to least specific:
    ``slug`` (page slug), ``filename`` (release filename norm), ``url``
    (path fragment) and ``norm`` (plain title norm).
    """
    value = (raw or "").strip()
    if not value:
        return []
    out: list[tuple[str, str]] = []
    if value.startswith(("http://", "https://")) or "://" in value:
        parsed = urlparse(value)
        path = unquote(parsed.path or "")
        parts = [part for part in path.split("/") if part]
        name = parts[-1] if parts else ""
        if name:
            stem = re.sub(r"\.[a-z0-9]{2,4}$", "", name, flags=re.I)
            out.append(("filename", filename_norm(name)))
            out.append(("slug", stem.lower()))
            if stem.isdigit() and len(parts) > 1:
                out.append(("slug", parts[-2].lower()))
            out.append(("norm", title_norm(stem.replace("-", " ").replace("_", " "))))
        if path:
            out.append(("url", path.rstrip("/").lower()))
    else:
        name = value.rsplit("/", 1)[-1]
        out.append(("filename", filename_norm(name)))
        stem = re.sub(r"\.[a-z0-9]{2,4}$", "", name, flags=re.I)
        parsed_name = parse_release_name(name)
        if parsed_name.get("title"):
            out.append(("norm", title_norm(parsed_name["title"])))
        out.append(("slug", stem.lower()))
        out.append(("norm", title_norm(stem.replace("-", " ").replace("_", " "))))
    seen: set[tuple[str, str]] = set()
    result: list[tuple[str, str]] = []
    for item in out:
        if item[1] and item not in seen:
            seen.add(item)
            result.append(item)
    return result


# ---------------------------------------------------------------------------
# ids / files
# ---------------------------------------------------------------------------
def stable_id(*parts: Any) -> str:
    raw = "|".join(str(part).strip() for part in parts)
    return str(uuid.uuid5(NAMESPACE, raw))


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def human_size(num: int | None) -> str:
    size = float(num or 0)
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if size < 1024 or unit == "TB":
            return f"{size:.1f} {unit}"
        size /= 1024
    return f"{size:.1f} TB"


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def write_json_atomic(path: Path, data: Any) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=str(path.parent), prefix=path.name, suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            json.dump(data, handle, ensure_ascii=False, indent=2)
            handle.write("\n")
        os.replace(tmp, path)
    except BaseException:
        if os.path.exists(tmp):
            os.unlink(tmp)
        raise


def read_json(path: Path, default: Any = None) -> Any:
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return json.load(handle)
    except (FileNotFoundError, json.JSONDecodeError, OSError):
        return default


def write_text_atomic(path: Path, text: str) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(text, encoding="utf-8")
    os.replace(tmp, path)


# ---------------------------------------------------------------------------
# time / retries
# ---------------------------------------------------------------------------
def backoff_delay(attempt: int, base: float = 1.5, cap: float = 60.0) -> float:
    raw = min(cap, base * (2 ** max(0, attempt - 1)))
    return random.uniform(raw * 0.5, raw)


def jitter(last: float, delay_min: float, delay_max: float) -> float:
    return max(0.0, random.uniform(delay_min, delay_max) - (time.monotonic() - last))


def jalali_to_gregorian(value: str) -> tuple[str, str] | None:
    """'1405/09/23' -> ('1405/09/23', '2026-12-14'). Returns (raw, iso) or None."""
    raw = normalize_digits(value or "").strip()
    match = re.match(r"(\d{4})[/-](\d{1,2})[/-](\d{1,2})", raw)
    if not match:
        return None
    year, month, day = (int(part) for part in match.groups())
    if not (1200 <= year <= 1600):
        return None
    try:
        import jdatetime

        gregorian = jdatetime.date(year, month, day).togregorian()
        return raw, gregorian.isoformat()
    except Exception:
        return None


# ---------------------------------------------------------------------------
# logging
# ---------------------------------------------------------------------------
class RepeatFilter(logging.Filter):
    """یک پیام تکراری را در یک بازه خفه می‌کند تا لاگ پر از خطای یکسان نشود."""

    def __init__(self, window: float = 180.0, repeat_every: int = 25) -> None:
        super().__init__()
        self.window = float(window)
        self.repeat_every = max(1, int(repeat_every))
        self._lock = threading.Lock()
        self._seen: dict[str, list[float]] = {}

    def filter(self, record: logging.LogRecord) -> bool:
        try:
            key = record.getMessage()
        except Exception:
            return True
        now = time.monotonic()
        with self._lock:
            entry = self._seen.get(key)
            if entry is not None and now - entry[0] < self.window:
                entry[1] = entry[1] + 1
                count = int(entry[1])
                if count < self.repeat_every or count % self.repeat_every:
                    return False
                record.msg = "%s (تکرار %s بار)"
                record.args = (key, count + 1)
                return True
            if len(self._seen) > 400:
                self._seen.clear()
            self._seen[key] = [now, 0.0]
            return True


_SENSITIVE_KEY = re.compile(
    r"([?&](?:token|access_token|refresh_token|api_key|apikey|key|password|pass|pwd|"
    r"auth|authorization|cookie|session|sessionid|sid|secret|signature|sig|code)=)([^&#\s]+)",
    re.I)
_SENSITIVE_HEADER = re.compile(
    r"((?:cookie|set-cookie|authorization|x-api-key|x-auth-token)\s*[:=]\s*)([^\r\n]+)", re.I)
_SENSITIVE_BEARER = re.compile(r"(Bearer\s+)[A-Za-z0-9._~+/=-]+", re.I)
_URL_USERINFO = re.compile(r"(https?://)([^/@\s:]+):([^/@\s]+)@")


def sanitize_sensitive(text: str | None) -> str:
    """Remove credentials, cookies, tokens and sensitive query values from text."""
    value = str(text or "")
    value = _SENSITIVE_HEADER.sub(r"\1***", value)
    value = _SENSITIVE_BEARER.sub(r"\1***", value)
    value = _SENSITIVE_KEY.sub(r"\1***", value)
    value = _URL_USERINFO.sub(r"\1***:***@", value)
    return value


def log_operation(logger: logging.Logger, operation: str, *, status: str,
                  source: str = "", title_id: str = "", version_id: str = "",
                  asset_category: str = "", retry_count: int = 0,
                  error_category: str = "", final_outcome: str = "",
                  details: str = "") -> str:
    """Log one sanitized structured operation record with all required fields."""
    line = (
        f"ts={datetime.now(timezone.utc).isoformat(timespec='seconds')} "
        f"op={operation or '-'} source={source or '-'} title_id={title_id or '-'} "
        f"version_id={version_id or '-'} asset={asset_category or '-'} "
        f"status={status or '-'} retry={int(retry_count or 0)} "
        f"error_category={error_category or '-'} outcome={final_outcome or '-'} "
        f"details={details or '-'}"
    )
    line = sanitize_sensitive(line)
    if status in ("failed", "error"):
        logger.warning(line)
    else:
        logger.info(line)
    return line


class SensitiveFilter(logging.Filter):
    """Mask secrets in every log line before it reaches a handler."""

    def filter(self, record: logging.LogRecord) -> bool:
        try:
            message = record.getMessage()
        except Exception:
            return True
        cleaned = sanitize_sensitive(message)
        if cleaned != message:
            record.msg = cleaned
            record.args = ()
        return True


def setup_logging(log_file: Path | None = None, verbose: bool = False) -> logging.Logger:
    logger = logging.getLogger("catalog")
    logger.setLevel(logging.DEBUG if verbose else logging.INFO)
    logger.propagate = False
    for handler in list(logger.handlers):
        logger.removeHandler(handler)
    for existing in list(logger.filters):
        logger.removeFilter(existing)
    # خطاهای یکسان پشت سر هم لاگ را پر نکنند.
    logger.addFilter(RepeatFilter())
    fmt = logging.Formatter("%(asctime)s | %(levelname)-7s | %(name)-18s | %(message)s", "%H:%M:%S")
    stream = logging.StreamHandler(sys.stdout)
    stream.setFormatter(fmt)
    stream.setLevel(logging.DEBUG if verbose else logging.INFO)
    stream.addFilter(SensitiveFilter())
    logger.addHandler(stream)
    if log_file is not None:
        try:
            log_file.parent.mkdir(parents=True, exist_ok=True)
            file_handler = logging.FileHandler(log_file, encoding="utf-8")
            file_handler.setFormatter(fmt)
            file_handler.addFilter(SensitiveFilter())
            logger.addHandler(file_handler)
        except OSError:
            pass
    return logger


def dedupe(items: Iterable[str]) -> list[str]:
    seen: set[str] = set()
    out: list[str] = []
    for item in items:
        if item and item not in seen:
            seen.add(item)
            out.append(item)
    return out


# ---------------------------------------------------------------------------
# countries / languages
# ---------------------------------------------------------------------------
COUNTRY_ISO = {
    "آمریکا": "US", "ایالات متحده": "US", "ایالات متحده آمریکا": "US", "united states": "US",
    "usa": "US", "us": "US", "america": "US",
    "انگلستان": "GB", "انگلیس": "GB", "بریتانیا": "GB", "united kingdom": "GB", "uk": "GB",
    "کره جنوبی": "KR", "کره‌جنوبی": "KR", "کره": "KR", "south korea": "KR", "korea": "KR",
    "ژاپن": "JP", "japan": "JP", "چین": "CN", "china": "CN", "هنگ کنگ": "HK", "hong kong": "HK",
    "تایوان": "TW", "taiwan": "TW", "هند": "IN", "india": "IN", "فرانسه": "FR", "france": "FR",
    "آلمان": "DE", "germany": "DE", "ایتالیا": "IT", "italy": "IT", "اسپانیا": "ES", "spain": "ES",
    "کانادا": "CA", "canada": "CA", "استرالیا": "AU", "australia": "AU", "ایران": "IR", "iran": "IR",
    "ترکیه": "TR", "turkey": "TR", "روسیه": "RU", "russia": "RU", "مکزیک": "MX", "mexico": "MX",
    "برزیل": "BR", "brazil": "BR", "سوئد": "SE", "sweden": "SE", "نروژ": "NO", "norway": "NO",
    "دانمارک": "DK", "denmark": "DK", "هلند": "NL", "netherlands": "NL", "بلژیک": "BE",
    "belgium": "BE", "سوئیس": "CH", "switzerland": "CH", "اتریش": "AT", "austria": "AT",
    "لهستان": "PL", "poland": "PL", "ایرلند": "IE", "ireland": "IE", "نیوزیلند": "NZ",
    "new zealand": "NZ", "آرژانتین": "AR", "argentina": "AR", "تایلند": "TH", "thailand": "TH",
    "اندونزی": "ID", "indonesia": "ID", "فیلیپین": "PH", "philippines": "PH",
    "ویتنام": "VN", "vietnam": "VN", "مصر": "EG", "egypt": "EG", "امارات": "AE",
    "اسرائیل": "IL", "israel": "IL", "پاکستان": "PK", "pakistan": "PK", "افغانستان": "AF",
    "عراق": "IQ", "iraq": "IQ", "قطر": "QA", "qatar": "QA", "عربستان": "SA", "saudi arabia": "SA",
    "چک": "CZ", "czech": "CZ", "مجارستان": "HU", "hungary": "HU", "فنلاند": "FI", "finland": "FI",
    "پرتغال": "PT", "portugal": "PT", "یونان": "GR", "greece": "GR", "اوکراین": "UA",
    "ukraine": "UA", "رومانی": "RO", "romania": "RO", "بلغارستان": "BG", "bulgaria": "BG",
    "مالزی": "MY", "malaysia": "MY", "اندونزی": "ID", "indonesia": "ID",
    "کنیا": "KE", "kenya": "KE", "آفریقای جنوبی": "ZA", "south africa": "ZA",
    "کلمبیا": "CO", "colombia": "CO", "سنگاپور": "SG", "singapore": "SG",
    "لوکزامبورگ": "LU", "luxembourg": "LU", "ایسلند": "IS", "iceland": "IS",
    "شیلی": "CL", "chile": "CL", "صربستان": "RS", "serbia": "RS",
    "مراکش": "MA", "morocco": "MA", "لیتوانی": "LT", "lithuania": "LT",
    "کرواسی": "HR", "croatia": "HR", "مالت": "MT", "malta": "MT",
    "اسلواکی": "SK", "slovakia": "SK", "قبرس": "CY", "cyprus": "CY",
    "لتونی": "LV", "latvia": "LV", "اردن": "JO", "jordan": "JO",
    "استونی": "EE", "estonia": "EE", "اسلوونی": "SI", "slovenia": "SI",
    "گرجستان": "GE", "georgia": "GE", "نیجریه": "NG", "nigeria": "NG",
    "لبنان": "LB", "lebanon": "LB", "تونس": "TN", "tunisia": "TN",
    "پرو": "PE", "peru": "PE", "الجزایر": "DZ", "algeria": "DZ",
    "قزاقستان": "KZ", "kazakhstan": "KZ", "بوسنی و هرزگوین": "BA",
    "bosnia and herzegovina": "BA", "جمهوری دومینیکن": "DO", "dominican republic": "DO",
    "کامبوج": "KH", "cambodia": "KH", "سنگال": "SN", "senegal": "SN",
    "پورتوریکو": "PR", "puerto rico": "PR", "مقدونیه شمالی": "MK",
    "north macedonia": "MK", "اروگوئه": "UY", "uruguay": "UY",
    "فلسطین": "PS", "palestine": "PS", "پاناما": "PA", "panama": "PA",
    "مولداوی": "MD", "moldova": "MD", "اکوادور": "EC", "ecuador": "EC",
    "سوریه": "SY", "syria": "SY", "مغولستان": "MN", "mongolia": "MN",
    "بنگلادش": "BD", "bangladesh": "BD", "بلاروس": "BY", "belarus": "BY",
    "کوسوو": "XK", "kosovo": "XK", "لیبی": "LY", "libya": "LY",
    "باهاما": "BS", "bahamas": "BS", "کره شمالی": "KP", "north korea": "KP",
    "امارات متحده عربی": "AE", "united arab emirates": "AE",
    "جمهوری چک": "CZ", "czech republic": "CZ",
}


def country_to_iso(name: str) -> str | None:
    key = unified_country_key(name)
    return COUNTRY_ISO.get(key)


def unified_country_key(name: str) -> str:
    return clean_text(unify_persian(name)).lower().replace("\u200c", "")


LANGUAGE_FA = {
    "english": "انگلیسی", "فارسی": "فارسی", "persian": "فارسی", "korean": "کره‌ای",
    "japanese": "ژاپنی", "chinese": "چینی", "mandarin": "ماندارین", "turkish": "ترکی",
    "french": "فرانسوی", "german": "آلمانی", "spanish": "اسپانیایی", "italian": "ایتالیایی",
    "hindi": "هندی", "russian": "روسی", "arabic": "عربی", "thai": "تایلندی",
    "portuguese": "پرتغالی", "dutch": "هلندی", "swedish": "سوئدی", "danish": "دانمارکی",
}


def language_fa(value: str) -> str:
    key = clean_text(value).lower()
    return LANGUAGE_FA.get(key, clean_text(value))
