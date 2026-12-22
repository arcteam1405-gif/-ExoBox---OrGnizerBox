"""Small helpers: ids, URLs, retries, JSON writing, logging.

توابع کمکی: ساخت شناسه‌ی یکتا، نرمال‌سازی آدرس، تلاش مجدد و ذخیره‌ی JSON.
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
import time
import uuid
from pathlib import Path
from typing import Any, Iterable
from urllib.parse import parse_qsl, urlencode, urljoin, urlparse, urlunparse

# Namespace ثابت تا شناسه‌ها در اجراهای مختلف یکسان بمانند.
_ID_NAMESPACE = uuid.UUID("6f6d2c2a-6d43-4d4a-9f4f-0b1b7c2f8a11")

_TRACKING_PARAMS = re.compile(r"^(utm_.*|fbclid|gclid|ref|referrer)$", re.IGNORECASE)
_PERSIAN_DIGITS = str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789")


# ---------------------------------------------------------------------------
# ids / text
# ---------------------------------------------------------------------------
def stable_uuid(*parts: Any) -> str:
    """Return a stable UUIDv5 built from the given parts."""
    raw = "|".join(str(part).strip() for part in parts)
    return str(uuid.uuid5(_ID_NAMESPACE, raw))


def short_hash(value: str, length: int = 10) -> str:
    return hashlib.sha1(value.encode("utf-8")).hexdigest()[:length]


def normalize_digits(text: str) -> str:
    """Convert Persian/Arabic digits to ASCII digits."""
    return (text or "").translate(_PERSIAN_DIGITS)


def clean_text(value: str | None) -> str:
    return re.sub(r"\s+", " ", value or "").strip()


def slugify(value: str, max_length: int = 60) -> str:
    value = normalize_digits(clean_text(value)).lower()
    value = re.sub(r"[^\w\u0600-\u06FF]+", "-", value, flags=re.UNICODE)
    value = value.strip("-_") or "item"
    return value[:max_length].strip("-_")


def safe_filename(value: str, max_length: int = 90) -> str:
    """Filesystem-safe name (keeps Persian letters)."""
    value = normalize_digits(value)
    value = re.sub(r'[<>:"/\\|?*\x00-\x1f]+', "_", value)
    value = re.sub(r"\s+", "_", value).strip("._ ")
    return (value or "file")[:max_length]


def human_size(num_bytes: int | None) -> str:
    if not num_bytes:
        return "0 B"
    size = float(num_bytes)
    for unit in ("B", "KB", "MB", "GB"):
        if size < 1024 or unit == "GB":
            return f"{size:.1f} {unit}"
        size /= 1024
    return f"{size:.1f} GB"


# ---------------------------------------------------------------------------
# URLs
# ---------------------------------------------------------------------------
def normalize_url(base: str, href: str | None) -> str | None:
    """Resolve a (possibly relative) link and remove noise.

    Handles scheme-relative links, duplicate slashes, fragments and
    tracking query parameters. Returns ``None`` for unusable schemes.
    """
    if not href:
        return None
    href = href.strip()
    if href.startswith(("javascript:", "mailto:", "tel:", "#", "data:")):
        return None
    if href.startswith("//"):
        href = "https:" + href
    absolute = urljoin(base, href)
    parsed = urlparse(absolute)
    if parsed.scheme not in ("http", "https") or not parsed.netloc:
        return None
    netloc = parsed.netloc.lower()
    path = re.sub(r"/{2,}", "/", parsed.path or "/")
    query = [
        (key, val)
        for key, val in parse_qsl(parsed.query, keep_blank_values=True)
        if not _TRACKING_PARAMS.match(key)
    ]
    return urlunparse((parsed.scheme, netloc, path, "", urlencode(query), ""))


def same_site(url: str, base_url: str) -> bool:
    host = urlparse(url).netloc.lower().removeprefix("www.")
    base_host = urlparse(base_url).netloc.lower().removeprefix("www.")
    return host == base_host or host.endswith("." + base_host)


def url_for_page(start_url: str, page: int) -> str:
    """Apply ``{page}`` to the start URL, else use ``?page=N``."""
    if "{page}" in start_url:
        return start_url.format(page=page)
    if page == 1:
        return start_url
    sep = "&" if "?" in start_url else "?"
    return f"{start_url}{sep}page={page}"


# ---------------------------------------------------------------------------
# retries
# ---------------------------------------------------------------------------
def backoff_delay(attempt: int, base: float = 1.5, cap: float = 60.0) -> float:
    """Exponential backoff with full jitter (attempt starts at 1)."""
    raw = min(cap, base * (2 ** max(0, attempt - 1)))
    return random.uniform(raw * 0.5, raw)


def sleep_jitter(seconds: float, jitter: float) -> None:
    if seconds <= 0 and jitter <= 0:
        return
    time.sleep(max(0.0, seconds) + random.uniform(0.0, max(0.0, jitter)))


def dedupe(items: Iterable[str]) -> list[str]:
    seen: set[str] = set()
    result: list[str] = []
    for item in items:
        if item and item not in seen:
            seen.add(item)
            result.append(item)
    return result


# ---------------------------------------------------------------------------
# files / JSON
# ---------------------------------------------------------------------------
def write_json_atomic(path: Path, data: Any) -> None:
    """Write JSON to a temp file, then atomically replace the target.

    This keeps the previous good file if the process is killed mid-write.
    """
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=str(path.parent), prefix=path.name, suffix=".tmp")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            json.dump(data, handle, ensure_ascii=False, indent=2)
            handle.write("\n")
        os.replace(tmp_name, path)
    except BaseException:
        if os.path.exists(tmp_name):
            os.unlink(tmp_name)
        raise


def read_json(path: Path, default: Any = None) -> Any:
    try:
        with open(path, "r", encoding="utf-8") as handle:
            return json.load(handle)
    except FileNotFoundError:
        return default
    except (json.JSONDecodeError, OSError):
        # Filer خراب: از نسخه‌ی پشتیبان استفاده کن.
        backup = Path(str(path) + ".bak")
        if backup.exists():
            try:
                with open(backup, "r", encoding="utf-8") as handle:
                    return json.load(handle)
            except Exception:
                pass
        return default


def file_sha1(path: Path) -> str:
    digest = hashlib.sha1()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def sniff_image_ext(data: bytes) -> str | None:
    """Return an extension based on magic bytes, or None."""
    if not data:
        return None
    if data[:3] == b"\xff\xd8\xff":
        return ".jpg"
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        return ".png"
    if data[:6] in (b"GIF87a", b"GIF89a"):
        return ".gif"
    if data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return ".webp"
    if data[:4] == b"%PDF":
        return ".pdf"
    head = data[:512].lstrip().lower()
    if head.startswith(b"<svg") or b"<svg" in head:
        return ".svg"
    return None


def is_video_path(path: Path) -> bool:
    return path.suffix.lower() in {".mp4", ".mkv", ".webm", ".mov", ".flv", ".m4v"}


# ---------------------------------------------------------------------------
# logging
# ---------------------------------------------------------------------------
def setup_logging(log_file: Path | None = None, verbose: bool = False) -> logging.Logger:
    logger = logging.getLogger("film2media")
    logger.setLevel(logging.DEBUG if verbose else logging.INFO)
    logger.propagate = False
    if logger.handlers:
        return logger

    fmt = logging.Formatter("%(asctime)s | %(levelname)-7s | %(message)s", "%H:%M:%S")
    stream = logging.StreamHandler(sys.stdout)
    stream.setFormatter(fmt)
    stream.setLevel(logging.DEBUG if verbose else logging.INFO)
    logger.addHandler(stream)

    if log_file is not None:
        try:
            log_file.parent.mkdir(parents=True, exist_ok=True)
            file_handler = logging.FileHandler(log_file, encoding="utf-8")
            file_handler.setFormatter(fmt)
            file_handler.setLevel(logging.DEBUG)
            logger.addHandler(file_handler)
        except OSError:
            pass
    return logger
