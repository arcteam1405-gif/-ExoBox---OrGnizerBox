"""M1 - HTTP layer: stable session, retries, geo/WAF detection, download guard.

گارد ضد‌دانلود فیلم: هر URL که شبیه لینک فیلم/قسمت باشد رد می‌شود و
فقط تریلر اجازه‌ی دانلود دارد.
"""

from __future__ import annotations

import hashlib
import json
import logging
import random
import re
import threading
import time
from dataclasses import dataclass, field
from email.utils import parsedate_to_datetime
from pathlib import Path
from typing import Any
from urllib.parse import urljoin, urlparse

import requests

from .config import Settings, SiteConfig
from .utils import backoff_delay, human_size, normalize_url, read_json, write_json_atomic
from .integrity import FileReplacementError, atomic_replace, unique_temp_path

BLOCK_MARKERS = (
    "just a moment", "cf-chl", "challenge-platform", "attention required",
    "checking your browser", "cf-error-details", "access denied",
    "دسترسی به این سایت مسدود",
)
GEO_MARKERS = (
    "451", "در دسترس نیست", "در دسترس نمی باشد", "not available in your country",
    "unavailable for legal reasons", "این محتوا در",
)
LOGIN_MARKERS = ('id="authform"', "id='authform'", 'name="challenge_captcha"')
# سایت فیلم‌تو‌مدیا پشت Anubis است: صفحه‌ی «بررسی مرورگر» با اثبات‌کار JS.
ANUBIS_MARKER = 'anubis_challenge'
_ANUBIS_JSON = re.compile(r'id="anubis_challenge"[^>]*>(.*?)</script>', re.S)

# Filenames that mean "this is the film/episode itself".
_MOVIE_FILE = re.compile(
    r"\.(mkv|mp4|avi|m4v|mov|webm|flv|ts|m3u8)$|"
    r"/pnot/(Movie|Series)/|"
    r"gapfilm\.ir/download/|"
    r"\bS\d{1,2}[.\s]?E\d{1,3}\b",
    re.IGNORECASE,
)
_TRAILER_HINT = re.compile(
    r"([._\-\s](?:ttt|tt|t|trailer|trailar|trailor|teaser|fragman|preview)"
    r"\.(?:mp4|webm|m3u8|mkv)$|/trailer/|trailer|trailar|teaser|fragman)",
    re.I,
)
# Image URLs are never film/episode files, even when the filename contains
# an episode marker such as ``s01e07``.
_IMAGE_FILE = re.compile(r"\.(?:jpe?g|png|webp|gif|avif|bmp|ico|svg)$", re.I)


class HttpError(RuntimeError):
    def __init__(self, message: str, status: int = 0, url: str = "") -> None:
        super().__init__(message)
        self.status = status
        self.url = url
        self.retry_count = 0


class TrailerHostCoolingDown(HttpError):
    """The host is paused and no request was sent to it."""


class TrailerHostCooldown:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.failures: dict[str, tuple[int, float]] = {}

    @staticmethod
    def host(url: str) -> str:
        try:
            return urlparse(url or "").netloc.lower()
        except ValueError:
            return ""

    def available(self, url: str) -> bool:
        with self.lock:
            return self.failures.get(self.host(url), (0, 0.0))[1] <= time.monotonic()

    def pause(self, url: str, retry_after: str) -> None:
        try:
            wait = int(retry_after)
        except (ValueError, TypeError):
            try:
                wait = parsedate_to_datetime(retry_after).timestamp() - time.time()
            except (ValueError, TypeError, OverflowError):
                wait = 0
        with self.lock:
            host = self.host(url)
            attempts, until = self.failures.get(host, (0, 0.0))
            now = time.monotonic()
            if now - until > 3600:
                attempts = 0
            delay = backoff_delay(min(attempts + 1, 8), base=30, cap=1800)
            self.failures[host] = (attempts + 1, max(until, now + max(wait, delay)))

    def recovered(self, url: str) -> None:
        with self.lock:
            host = self.host(url)
            if self.failures.get(host, (0, 0.0))[1] <= time.monotonic():
                self.failures.pop(host, None)


class AuthExpired(RuntimeError):
    """Server answered with the login form."""


class Blocked(RuntimeError):
    """WAF / rate limit / repeated 5xx."""


class GeoBlocked(RuntimeError):
    """HTTP 451 or the site's "not available" page: Iranian IP is required."""


class DownloadRefused(RuntimeError):
    """The guard blocked a download (film instead of trailer, or size cap)."""


@dataclass
class Response:
    url: str
    status: int
    text: str = ""
    content: bytes = b""
    headers: dict[str, str] = field(default_factory=dict)

    @property
    def content_type(self) -> str:
        return self.headers.get("Content-Type", "")


def is_movie_download(url: str) -> bool:
    """True when the URL looks like a film/episode file (never allowed)."""
    if not url:
        return False
    path = urlparse(url).path
    if _IMAGE_FILE.search(path):
        return False
    if _TRAILER_HINT.search(path) and not re.search(r"S\d{1,2}[.\s]?E\d{1,3}", path):
        return False
    if re.search(r"/pnot/(Movie|Series)/|gapfilm\.ir/download/", url, re.I):
        return True
    return bool(_MOVIE_FILE.search(path))


def _solve_anubis(session: requests.Session, url: str, html: str,
                 logger: logging.Logger, timeout: float = 40.0) -> bool:
    """اثبات‌کار Anubis را حل می‌کند و کوکی عبور را روی همان نشست می‌گذارد."""
    match = _ANUBIS_JSON.search(html or "")
    if not match:
        return False
    try:
        data = json.loads(match.group(1))
        rules = data.get("rules") or {}
        challenge = data.get("challenge") or {}
        difficulty = int(rules.get("difficulty") or challenge.get("difficulty") or 4)
        random_data = str(challenge.get("randomData") or "")
        challenge_id = str(challenge.get("id") or "")
    except (ValueError, TypeError):
        return False
    if not random_data or not challenge_id:
        return False
    difficulty = max(1, min(8, difficulty))
    target = "0" * difficulty
    started = time.time()
    nonce = 0
    digest = ""
    while nonce < 5_000_000:
        digest = hashlib.sha256((random_data + str(nonce)).encode("utf-8")).hexdigest()
        if digest.startswith(target):
            break
        nonce += 1
    else:
        return False
    parsed = urlparse(url)
    origin = f"{parsed.scheme}://{parsed.netloc}"
    try:
        passed = session.get(
            f"{origin}/.within.website/x/cmd/anubis/api/pass-challenge",
            params={
                "id": challenge_id,
                "response": digest,
                "nonce": nonce,
                "redir": url,
                "elapsedTime": str(int((time.time() - started) * 1000)),
            },
            timeout=timeout,
            allow_redirects=True,
        )
    except requests.RequestException as exc:
        logger.warning("anubis pass-challenge failed: %s", exc)
        return False
    if passed.status_code >= 400:
        logger.warning("anubis pass-challenge HTTP %s", passed.status_code)
        return False
    logger.info("anubis challenge solved (difficulty %s, nonce %s)", difficulty, nonce)
    return True


class HttpClient:
    trailer_hosts = TrailerHostCooldown()

    @classmethod
    def trailer_host_available(cls, url: str) -> bool:
        return cls.trailer_hosts.available(url)

    def _public_trailer_response(self, session, url, referer):
        for _ in range(8):
            parsed = urlparse(url)
            if parsed.scheme not in ("http", "https") or not parsed.hostname or parsed.username is not None:
                raise DownloadRefused("invalid public trailer redirect")
            if is_movie_download(url):
                raise DownloadRefused("redirect resolved to a film/episode file")
            if not self.trailer_host_available(url):
                raise TrailerHostCoolingDown(f"trailer host cooling down: {parsed.hostname}", url=url)
            proxy = self.proxy_url or self.site.proxy or self.settings.proxy
            proxies = {"http": proxy, "https": proxy} if proxy else requests.utils.get_environ_proxies(url)
            session.cookies.clear()
            response = session.get(url, headers={"Referer": referer} if referer else {},
                                   proxies=proxies, stream=True, timeout=self.settings.timeout,
                                   allow_redirects=False)
            if response.is_redirect:
                url = urljoin(response.url, response.headers["Location"])
                response.close()
                continue
            status = response.status_code
            if status == 429 or 500 <= status < 600:
                self.trailer_hosts.pause(response.url, response.headers.get("Retry-After", ""))
            elif status == 200:
                self.trailer_hosts.recovered(response.url)
            return response
        raise HttpError("too many public trailer redirects", url=url)

    def public_trailer_page(self, url: str) -> tuple[str, str] | None:
        """Read a small public detail page without source cookies or challenge handling."""
        self._throttle()
        try:
            with requests.Session() as session:
                session.trust_env = False
                with self._public_trailer_response(session, url, None) as response:
                    if (response.status_code != 200
                            or self.trailer_hosts.host(response.url) != self.trailer_hosts.host(url)
                            or "html" not in response.headers.get("Content-Type", "").lower()):
                        return None
                    body = bytearray()
                    for chunk in response.iter_content(chunk_size=65536):
                        body.extend(chunk)
                        if len(body) > 2 * 1024 * 1024:
                            return None
                    html = body.decode(response.encoding or "utf-8", errors="replace")
                    low = html[:32768].lower()
                    if any(marker in low for marker in (*BLOCK_MARKERS, ANUBIS_MARKER)) or self.is_login_form_for(html):
                        return None
                    return response.url, html
        except (HttpError, DownloadRefused, requests.RequestException, OSError, ValueError, LookupError):
            return None
    """One session per site, polite delay, retries and cookie persistence."""

    def __init__(self, site: SiteConfig, settings: Settings, logger: logging.Logger,
                 proxy_url: str = "", load_cookies: bool = True) -> None:
        self.site = site
        self.settings = settings
        self.logger = logger
        self.proxy_url = proxy_url
        self.session = requests.Session()
        self.session.headers.update({
            "User-Agent": settings.user_agent,
            "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
            "Accept-Language": "fa-IR,fa;q=0.9,en-US;q=0.8,en;q=0.7",
            "Upgrade-Insecure-Requests": "1",
        })
        proxy = proxy_url or self.site.proxy or settings.proxy
        if proxy:
            self.session.proxies = {"http": proxy, "https": proxy}
        self._last = 0.0
        if load_cookies:
            self._load_cookies()

    # -- cookies -------------------------------------------------------
    def _cookie_file(self) -> Path:
        return self.settings.state / f"cookies_{self.site.key}.json"

    def _load_cookies(self) -> None:
        data = read_json(self._cookie_file(), default={})
        if isinstance(data, dict):
            for name, value in data.items():
                try:
                    self.session.cookies.set(name, value)
                except Exception:
                    pass

    def persist_cookies(self) -> None:
        try:
            write_json_atomic(
                self._cookie_file(), requests.utils.dict_from_cookiejar(self.session.cookies)
            )
        except OSError:
            pass

    def has_session_cookie(self) -> bool:
        return any("logged_in" in cookie.name.lower() for cookie in self.session.cookies)

    # -- helpers -------------------------------------------------------
    def _throttle(self) -> None:
        # هر درخواست مستقل (هر thread) throttle خودش را دارد.
        import threading
        lock = getattr(self, "_throttle_lock", None)
        if lock is None:
            lock = threading.Lock()
            self._throttle_lock = lock
        with lock:
            elapsed = time.monotonic() - self._last
            wait = random.uniform(self.settings.delay_min, self.settings.delay_max) - elapsed
            if wait > 0:
                time.sleep(wait)
            self._last = time.monotonic()

    def _classify(self, response: requests.Response, body: str) -> None:
        status = response.status_code
        if status == 451:
            raise GeoBlocked(
                f"HTTP 451 from {response.url}: the site needs an Iranian IP "
                "(turn off the VPN and run again)"
            )
        if status in (429, 500, 502, 503, 504, 520, 521, 522, 523, 524):
            raise Blocked(f"HTTP {status} on {response.url}")
        low = (body or "")[:30000].lower()
        if status in (200, 403) and (
            ANUBIS_MARKER in (body or "")
            or any(marker in low for marker in BLOCK_MARKERS)
        ):
            raise Blocked(f"WAF/Cloudflare/Anubis challenge on {response.url} (HTTP {status})")
        if any(marker in low for marker in GEO_MARKERS) and status != 200:
            raise GeoBlocked(f"geo/legal block page on {response.url} (HTTP {status})")

    def _request(
        self,
        method: str,
        url: str,
        *,
        data: dict[str, str] | None = None,
        stream: bool = False,
        referer: str | None = None,
    ) -> requests.Response:
        headers: dict[str, str] = {}
        if referer:
            headers["Referer"] = referer
            headers["Sec-Fetch-Site"] = "same-origin"
        if method == "POST":
            headers["Origin"] = self.site.base_url
            headers["Sec-Fetch-Mode"] = "navigate"
        last_error: Exception | None = None
        solved_challenges = 0
        for attempt in range(1, self.settings.max_retries + 1):
            self._throttle()
            try:
                response = self.session.request(
                    method, url, data=data, headers=headers,
                    timeout=self.settings.timeout, allow_redirects=True, stream=stream,
                )
            except requests.RequestException as exc:
                last_error = exc
                wait = backoff_delay(attempt)
                self.logger.warning("network error %s on %s (try %s/%s, %.1fs)",
                                    exc.__class__.__name__, url, attempt,
                                    self.settings.max_retries, wait)
                if attempt < self.settings.max_retries:
                    time.sleep(wait)
                    continue
                raise HttpError(f"network error: {exc}", url=url) from exc

            challenged = response.status_code in (401, 403, 503) or (
                response.status_code == 200 and ANUBIS_MARKER in (response.text or "")
                and not stream
            )
            body = response.text if (challenged or not stream) else ""
            if challenged and ANUBIS_MARKER in body and solved_challenges < 2:
                if _solve_anubis(self.session, url, body, self.logger, self.settings.timeout):
                    solved_challenges += 1
                    response.close()
                    self.persist_cookies()
                    continue
                self.logger.warning("anubis challenge could not be solved on %s", url)
            if response.status_code in (429, 500, 502, 503, 504, 520, 523, 524) or (
                response.status_code in (200, 403) and self._blocked(body)
            ) or (response.status_code == 200 and ANUBIS_MARKER in (body or "")):
                wait = backoff_delay(attempt)
                retry_after = response.headers.get("Retry-After", "")
                if retry_after.isdigit():
                    wait = max(wait, float(retry_after))
                self.logger.warning("HTTP %s on %s (try %s/%s, %.1fs)", response.status_code,
                                    url, attempt, self.settings.max_retries, wait)
                response.close()
                if attempt < self.settings.max_retries:
                    time.sleep(wait)
                    continue
                self._classify(response, body)
            self._classify(response, body)
            if not stream and (not response.encoding or response.encoding.lower() == "iso-8859-1"):
                response.encoding = response.apparent_encoding or "utf-8"
            return response
        raise HttpError(f"request failed: {last_error}", url=url)

    @staticmethod
    def _blocked(body: str) -> bool:
        low = (body or "")[:30000].lower()
        return any(marker in low for marker in BLOCK_MARKERS)

    def get(self, url: str, *, allow_login_form: bool = True, referer: str | None = None) -> Response:
        response = self._request("GET", url, referer=referer)
        text = response.text
        if response.status_code >= 400 and response.status_code != 451:
            raise HttpError(f"HTTP {response.status_code} for {url}",
                            response.status_code, url)
        if not allow_login_form and self.is_login_form_for(text):
            raise AuthExpired(f"login form returned for {url} (redirect {response.url})")
        return Response(url=response.url, status=response.status_code, text=text,
                        content=response.content, headers=dict(response.headers))

    def get_bytes(self, url: str, *, referer: str | None = None) -> Response:
        response = self._request("GET", url, referer=referer)
        return Response(url=response.url, status=response.status_code,
                        content=response.content, headers=dict(response.headers))

    def post_form(self, url: str, data: dict[str, str], *, referer: str = "") -> Response:
        response = self._request("POST", url, data=data, referer=referer or self.site.base_url)
        return Response(url=response.url, status=response.status_code, text=response.text,
                        content=response.content, headers=dict(response.headers))

    # -- probes --------------------------------------------------------
    def probe(self, url: str) -> dict[str, Any]:
        """HEAD, or a 1-byte ranged GET. Never reads the body."""
        if is_movie_download(url):
            raise DownloadRefused(f"refusing to probe a film file: {url}")
        self._throttle()
        try:
            head = self.session.head(url, timeout=self.settings.timeout, allow_redirects=True)
            status = head.status_code
            headers = head.headers
        except requests.RequestException:
            status, headers = 0, {}
        if status in (405, 501, 403, 400, 0):
            self._throttle()
            try:
                ranged = self.session.get(
                    url, headers={"Range": "bytes=0-0"}, stream=True,
                    timeout=self.settings.timeout, allow_redirects=True,
                )
                status = ranged.status_code
                headers = ranged.headers
                ranged.close()
            except requests.RequestException as exc:
                return {"status": 0, "error": str(exc), "url": url}
        size = headers.get("Content-Length", "")
        return {
            "status": status,
            "size": int(size) if size.isdigit() else None,
            "content_type": headers.get("Content-Type", ""),
            "url": url,
        }

    # -- download (trailer / image only) --------------------------------
    def download(
        self,
        url: str,
        dest: Path,
        *,
        referer: str | None = None,
        max_bytes: int = 300 * 1024 * 1024,
        allow_movie_file: bool = False,
        public_trailer: bool = False,
    ) -> dict[str, Any]:
        if is_movie_download(url) and not allow_movie_file:
            raise DownloadRefused(f"refusing to download a film/episode file: {url}")
        dest = Path(dest)
        dest.parent.mkdir(parents=True, exist_ok=True)
        part = unique_temp_path(dest.parent, prefix=f".{dest.name}-", suffix=".part")

        for attempt in range(1, self.settings.max_retries + 1):
            written = 0
            response = None
            try:
                if public_trailer:
                    # Use a fresh request without source session cookies or challenge handling.
                    self._throttle()
                    with requests.Session() as public_session:
                        public_session.trust_env = False
                        response = self._public_trailer_response(public_session, url, referer)
                else:
                    response = self._request("GET", url, stream=True, referer=referer)
                if response.status_code != 200:
                    raise HttpError(f"HTTP {response.status_code} from {response.url}",
                                    response.status_code, response.url)
                if public_trailer and response.headers.get("Content-Type", "").split(";", 1)[0].strip().lower() in (
                    "text/html", "application/xhtml+xml", "application/json",
                ):
                    raise DownloadRefused("public trailer response contains HTML or JSON instead of video")
                declared = response.headers.get("Content-Length", "")
                if declared.isdigit() and int(declared) > max_bytes:
                    response.close()
                    raise DownloadRefused(
                        f"file too large ({human_size(int(declared))} > {human_size(max_bytes)}): {url}"
                    )
                with open(part, "wb") as handle:
                    try:
                        for chunk in response.iter_content(chunk_size=256 * 1024):
                            if not chunk:
                                continue
                            written += len(chunk)
                            if written > max_bytes:
                                raise DownloadRefused(
                                    f"download crossed the size cap ({human_size(max_bytes)}): {url}"
                                )
                            handle.write(chunk)
                    finally:
                        if response is not None:
                            response.close()
                content_type = response.headers.get("Content-Type", "") if response else ""
                if written == 0:
                    raise HttpError("empty body", url=url)
                encoding = response.headers.get("Content-Encoding", "").lower()
                if declared.isdigit() and encoding in ("", "identity") and written != int(declared):
                    raise HttpError(f"incomplete download ({written}/{declared} bytes)", url=url)
                atomic_replace(part, dest)
                return {"bytes": written, "content_type": content_type, "url": response.url,
                        "retry_count": attempt - 1}
            except DownloadRefused:
                if response is not None:
                    response.close()
                _unlink(part)
                raise
            except (HttpError, requests.RequestException, FileReplacementError, OSError) as exc:
                if response is not None:
                    try:
                        response.close()
                    except Exception:
                        pass
                _unlink(part)
                if isinstance(exc, HttpError):
                    exc.retry_count = attempt - 1
                if public_trailer and (isinstance(exc, TrailerHostCoolingDown)
                                       or isinstance(exc, HttpError) and (exc.status == 429 or exc.status >= 500)):
                    raise
                if isinstance(exc, HttpError) and 400 <= exc.status < 500 and exc.status not in (408, 429):
                    raise
                if attempt >= self.settings.max_retries:
                    if isinstance(exc, HttpError) and exc.status:
                        raise
                    error = HttpError(f"download failed: {url} ({exc})", url=url)
                    error.retry_count = attempt - 1
                    raise error from exc
                wait = backoff_delay(attempt)
                self.logger.warning("download failed (%s), retry %s/%s in %.1fs: %s",
                                    exc, attempt, self.settings.max_retries, wait, url)
                time.sleep(wait)
        raise HttpError(f"download failed: {url}", url=url)

    # -- session detection ---------------------------------------------
    @staticmethod
    def is_login_form(html: str) -> bool:
        low = (html or "").lower()
        return any(marker in low for marker in LOGIN_MARKERS)

    def is_login_form_for(self, html: str) -> bool:
        low = (html or "").lower()
        markers = tuple(getattr(self.site, "login_markers", ()) or ())
        return any(marker in low for marker in (*LOGIN_MARKERS, *markers))

    def close(self) -> None:
        self.persist_cookies()
        try:
            self.session.close()
        except Exception:
            pass


def classify_error(message: str, status: int = 0) -> str:
    """دسته خطا: permanent یعنی تکرار بی‌فایده است، temporary یعنی بعداً دوباره تلاش شود."""
    low = (message or "").lower()
    if status in (404, 410):
        return "permanent"
    # Storage/host hiccups can look like encode errors; retry those later.
    if any(marker in low for marker in (
            "no space left", "disk full", "not enough space", "winerror", "permission denied",
            "device or resource busy", "database is locked", "no such file", "write error",
            "i/o error")):
        return "temporary"
    permanent_markers = (
        "refused: looks like a film", "refusing", "no valid video stream",
        "probably not a trailer", "http 404", "http 410", "http error 404", "http error 410",
        "dead link", "private video", "video unavailable", "removed by the uploader",
        "not available in your country forever", "unsupported url",
        "no trailer", "does not exist", "invalid url", "invalid trailer url",
        "moov atom not found", "invalid data found",
        # deterministic ffmpeg conversion failure on a video that ffprobe accepted
        "ffmpeg error:", "conversion failed",
        # deterministic image validation failures (HTML page instead of image, corrupt bytes)
        "cannot identify image file", "downloaded image is invalid", "written image is invalid",
        "stored image is invalid", "unsupported image format", "image is too small",
        "not an image (text/html/json content)",
    )
    if any(marker in low for marker in permanent_markers):
        return "permanent"
    if status in (451, 429, 500, 502, 503, 504, 520, 521, 522, 523, 524, 0):
        return "temporary"
    if any(marker in low for marker in ("451", "geo", "429", "timeout", "timed out",
                                         "network", "connection", "temporary failure",
                                         "proxyerror", "ffmpeg/ffprobe not installed",
                                         "ffmpeg not found", "ffprobe not found",
                                         "empty body", "remotedisconnected",
                                         "could not replace", "winerror 32", "permission denied",
                                         "no such file", "disk full", "no space left")):
        return "temporary"
    return "temporary"


def _unlink(path: Path) -> None:
    try:
        if path.exists():
            path.unlink()
    except OSError:
        pass


def absolute_url(site: SiteConfig, base: str, href: str | None) -> str | None:
    url = normalize_url(base, href)
    return site.canonical(url) if url else None
