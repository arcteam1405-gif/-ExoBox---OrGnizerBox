"""HTTP client with retries, rate limiting, cookie handling and
login/session detection.

کلاینت HTTP با تلاش مجدد، محدودیت نرخ، نگه‌داری کوکی و تشخیص
خروج از حساب. دو پیاده‌سازی وجود دارد: ``requests`` (پیش‌فرض) و
``playwright`` (اختیاری، برای عبور از چالش‌های جاوااسکریپت).
"""

from __future__ import annotations

import logging
import random
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import requests

from .config import Settings
from .utils import backoff_delay, read_json, write_json_atomic

DEFAULT_HEADERS = {
    "User-Agent": (
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
        "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
    ),
    "Accept": (
        "text/html,application/xhtml+xml,application/xml;q=0.9,"
        "image/avif,image/webp,*/*;q=0.8"
    ),
    "Accept-Language": "fa-IR,fa;q=0.9,en-US;q=0.8,en;q=0.7",
    "Cache-Control": "no-cache",
    "Pragma": "no-cache",
    "Sec-Fetch-Dest": "document",
    "Sec-Fetch-Mode": "navigate",
    "Sec-Fetch-Site": "none",
    "Upgrade-Insecure-Requests": "1",
}

_BLOCK_MARKERS = (
    "just a moment",
    "cf-chl",
    "challenge-platform",
    "attention required",
    "checking your browser",
    "cf-error-details",
    "access denied",
    "دسترسی به این سایت مسدود",
)
_LOGIN_MARKERS = ("id=\"authform\"", "id='authform'", 'name="challenge_captcha"')


# ---------------------------------------------------------------------------
# errors
# ---------------------------------------------------------------------------
class ScraperError(RuntimeError):
    """Base error for the scraper."""


class HttpError(ScraperError):
    def __init__(self, message: str, status: int = 0, url: str = "") -> None:
        super().__init__(message)
        self.status = status
        self.url = url


class AuthExpired(ScraperError):
    """The server answered with the login form: session is not valid."""


class Blocked(ScraperError):
    """WAF / Cloudflare / rate limit blocked the request."""


class DownloadError(ScraperError):
    pass


@dataclass
class Response:
    url: str
    status: int
    text: str = ""
    content: bytes = b""
    headers: dict[str, str] = field(default_factory=dict)


# ---------------------------------------------------------------------------
# base class
# ---------------------------------------------------------------------------
class HttpClient:
    """Interface shared by the requests and Playwright engines."""

    def __init__(self, settings: Settings, logger: logging.Logger) -> None:
        self.settings = settings
        self.logger = logger
        self._last_request = 0.0

    # -- to implement -------------------------------------------------------
    def get(self, url: str, *, allow_auth_form: bool = False) -> Response:
        raise NotImplementedError

    def post_form(self, url: str, data: dict[str, str]) -> Response:
        raise NotImplementedError

    def download(self, url: str, dest: Path, *, referer: str | None = None) -> dict[str, Any]:
        raise NotImplementedError

    def close(self) -> None:
        raise NotImplementedError

    # -- shared helpers -----------------------------------------------------
    def _throttle(self) -> None:
        """Keep a minimum delay + jitter between requests."""
        interval = self.settings.min_request_interval
        jitter = self.settings.jitter
        elapsed = time.monotonic() - self._last_request
        wait = max(0.0, interval - elapsed) + random.uniform(0.0, max(0.0, jitter))
        if wait > 0:
            time.sleep(wait)
        self._last_request = time.monotonic()

    def _looks_blocked(self, body: str, status: int) -> bool:
        if status in (429, 503, 520, 521, 522, 523, 524):
            return True
        low = (body or "")[:20000].lower()
        return any(marker in low for marker in _BLOCK_MARKERS) and status >= 400

    def _looks_logged_out(self, body: str, url: str) -> bool:
        login_url = self.settings.login_url.rstrip("/")
        if url.rstrip("/") == login_url:
            return True
        low = (body or "").lower()
        if any(marker in low for marker in _LOGIN_MARKERS):
            return True
        return False

    def _save_cookies(self, cookies: dict[str, str]) -> None:
        try:
            write_json_atomic(self.settings.cookie_path, cookies)
        except OSError:
            pass

    def _load_cookies(self) -> dict[str, str]:
        data = read_json(self.settings.cookie_path, default={})
        return data if isinstance(data, dict) else {}


# ---------------------------------------------------------------------------
# requests engine
# ---------------------------------------------------------------------------
class RequestsClient(HttpClient):
    def __init__(self, settings: Settings, logger: logging.Logger) -> None:
        super().__init__(settings, logger)
        self.session = requests.Session()
        headers = dict(DEFAULT_HEADERS)
        headers["User-Agent"] = settings.user_agent
        self.session.headers.update(headers)
        adapter = requests.adapters.HTTPAdapter(pool_connections=8, pool_maxsize=8)
        self.session.mount("https://", adapter)
        self.session.mount("http://", adapter)
        self._restore_cookies()

    # -- cookies -----------------------------------------------------------
    def _restore_cookies(self) -> None:
        for name, value in self._load_cookies().items():
            try:
                self.session.cookies.set(name, value)
            except Exception:
                continue

    def persist_cookies(self) -> None:
        self._save_cookies(requests.utils.dict_from_cookiejar(self.session.cookies))

    # -- core request ------------------------------------------------------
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
            headers["Sec-Fetch-Mode"] = "navigate"
            headers["Sec-Fetch-User"] = "?1"
            headers["Origin"] = self.settings.base_url

        last_error: Exception | None = None
        for attempt in range(1, self.settings.max_retries + 1):
            self._throttle()
            try:
                response = self.session.request(
                    method,
                    url,
                    data=data,
                    headers=headers,
                    timeout=self.settings.request_timeout,
                    allow_redirects=True,
                    stream=stream,
                )
            except requests.RequestException as exc:
                # شبکه قطع شد یا تایم‌اوت: با backoff دوباره تلاش کن.
                last_error = exc
                wait = backoff_delay(attempt)
                self.logger.warning(
                    "Network error (%s) on %s - retry %s/%s in %.1fs",
                    exc.__class__.__name__,
                    url,
                    attempt,
                    self.settings.max_retries,
                    wait,
                )
                if attempt < self.settings.max_retries:
                    time.sleep(wait)
                    continue
                raise HttpError(f"network error: {exc}", url=url) from exc

            body_peek = ""
            if not stream:
                body_peek = response.text[:20000]

            if response.status_code in (429, 500, 502, 503, 504, 520, 521, 522, 523, 524):
                retry_after = response.headers.get("Retry-After")
                wait = backoff_delay(attempt)
                if retry_after and retry_after.isdigit():
                    wait = max(wait, float(retry_after))
                self.logger.warning(
                    "HTTP %s on %s - retry %s/%s in %.1fs",
                    response.status_code,
                    url,
                    attempt,
                    self.settings.max_retries,
                    wait,
                )
                response.close()
                if attempt < self.settings.max_retries:
                    time.sleep(wait)
                    continue
                raise Blocked(f"HTTP {response.status_code} after retries: {url}")

            if response.status_code == 403 and self._looks_blocked(body_peek, 403):
                response.close()
                raise Blocked(f"WAF/Cloudflare challenge on {url}")

            if response.status_code >= 400 and not stream:
                raise HttpError(
                    f"HTTP {response.status_code} for {url}",
                    status=response.status_code,
                    url=url,
                )

            if not response.encoding or response.encoding.lower() == "iso-8859-1":
                response.encoding = response.apparent_encoding or "utf-8"
            return response

        raise HttpError(f"request failed: {last_error}", url=url)

    # -- public API --------------------------------------------------------
    def get(self, url: str, *, allow_auth_form: bool = False) -> Response:
        response = self._request("GET", url)
        text = response.text
        final_url = response.url
        if response.status_code >= 400:
            raise HttpError(f"HTTP {response.status_code} for {url}", response.status_code, url)
        if not allow_auth_form and self._looks_logged_out(text, final_url):
            raise AuthExpired(f"login form returned for {url} (redirect: {final_url})")
        return Response(
            url=final_url,
            status=response.status_code,
            text=text,
            content=response.content,
            headers=dict(response.headers),
        )

    def post_form(self, url: str, data: dict[str, str]) -> Response:
        referer = self.settings.login_url
        response = self._request("POST", url, data=data, referer=referer)
        return Response(
            url=response.url,
            status=response.status_code,
            text=response.text,
            content=response.content,
            headers=dict(response.headers),
        )

    def get_bytes(self, url: str, *, referer: str | None = None) -> Response:
        response = self._request("GET", url, referer=referer)
        return Response(
            url=response.url,
            status=response.status_code,
            content=response.content,
            headers=dict(response.headers),
        )

    def download(self, url: str, dest: Path, *, referer: str | None = None) -> dict[str, Any]:
        dest = Path(dest)
        dest.parent.mkdir(parents=True, exist_ok=True)
        part = dest.with_suffix(dest.suffix + ".part")

        for attempt in range(1, self.settings.max_retries + 1):
            try:
                response = self._request("GET", url, stream=True, referer=referer)
                expected = response.headers.get("Content-Length")
                expected_size = int(expected) if expected and expected.isdigit() else None
                written = 0
                with open(part, "wb") as handle:
                    for chunk in response.iter_content(chunk_size=256 * 1024):
                        if chunk:
                            handle.write(chunk)
                            written += len(chunk)
                content_type = response.headers.get("Content-Type", "")
                response.close()

                if expected_size is not None and written != expected_size:
                    raise DownloadError(
                        f"incomplete download ({written}/{expected_size} bytes)"
                    )
                if written == 0:
                    raise DownloadError("empty file")

                part.replace(dest)
                return {
                    "size": written,
                    "content_type": content_type,
                    "url": url,
                }
            except (DownloadError, HttpError, requests.RequestException, OSError) as exc:
                if part.exists():
                    try:
                        part.unlink()
                    except OSError:
                        pass
                if attempt >= self.settings.max_retries:
                    raise DownloadError(f"download failed: {url} ({exc})") from exc
                wait = backoff_delay(attempt)
                self.logger.warning(
                    "Download failed (%s) - retry %s/%s in %.1fs: %s",
                    exc,
                    attempt,
                    self.settings.max_retries,
                    wait,
                    url,
                )
                time.sleep(wait)

        raise DownloadError(f"download failed: {url}")

    def close(self) -> None:
        self.persist_cookies()
        try:
            self.session.close()
        except Exception:
            pass


# ---------------------------------------------------------------------------
# factory
# ---------------------------------------------------------------------------
def create_client(settings: Settings, logger: logging.Logger) -> HttpClient:
    """Create the HTTP engine requested in settings."""
    if settings.engine.lower() == "playwright":
        from .playwright_client import PlaywrightClient

        return PlaywrightClient(settings, logger)
    return RequestsClient(settings, logger)


__all__ = [
    "HttpClient",
    "HttpError",
    "AuthExpired",
    "Blocked",
    "DownloadError",
    "ScraperError",
    "Response",
    "RequestsClient",
    "create_client",
]
