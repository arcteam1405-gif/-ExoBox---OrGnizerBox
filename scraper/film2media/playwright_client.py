"""Optional Playwright engine (real browser, handles JS/WAF challenges).

هنگام نیاز به مرورگر واقعی (کلاودفلر، ریدایرکت جاوااسکریپتی) با
``--engine playwright`` فعال می‌شود. Playwright را نصب کنید:

    pip install playwright
    playwright install chromium
"""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Any

from .config import Settings
from .http_client import (
    AuthExpired,
    Blocked,
    DownloadError,
    HttpClient,
    HttpError,
    Response,
)
from .utils import backoff_delay

import time


class PlaywrightClient(HttpClient):
    def __init__(self, settings: Settings, logger: logging.Logger) -> None:
        super().__init__(settings, logger)
        try:
            from playwright.sync_api import sync_playwright
        except ImportError as exc:  # pragma: no cover
            raise RuntimeError(
                "Playwright is not installed. Run: pip install playwright && playwright install chromium"
            ) from exc

        self._playwright = sync_playwright().start()
        launch_args: dict[str, Any] = {"headless": settings.headless}
        try:
            self.browser = self._playwright.chromium.launch(**launch_args)
        except Exception as exc:  # pragma: no cover
            self._playwright.stop()
            raise RuntimeError(f"Could not launch Chromium: {exc}") from exc

        self.context = self.browser.new_context(
            user_agent=settings.user_agent,
            locale="fa-IR",
            viewport={"width": 1366, "height": 900},
            ignore_https_errors=True,
        )
        self.context.set_default_timeout(settings.browser_timeout_ms)
        self.page = self.context.new_page()
        # یک بازدید اولیه تا کوکی/challenge کلادفلر حل شود.
        try:
            self.page.goto(settings.base_url, wait_until="domcontentloaded")
        except Exception as exc:  # pragma: no cover
            self.logger.debug("Initial navigation warning: %s", exc)

    # ------------------------------------------------------------------
    def _navigate(self, url: str) -> tuple[str, str, int]:
        response = self.page.goto(url, wait_until="domcontentloaded", timeout=self.settings.browser_timeout_ms)
        try:
            self.page.wait_for_timeout(1200)
        except Exception:
            pass
        html = self.page.content()
        status = response.status if response else 0
        return html, self.page.url, status

    def get(self, url: str, *, allow_auth_form: bool = False) -> Response:
        self._throttle()
        try:
            html, final_url, status = self._navigate(url)
        except Exception as exc:  # pragma: no cover
            raise HttpError(f"browser navigation failed: {exc}", url=url) from exc
        if status >= 400 and self._looks_blocked(html, status):
            raise Blocked(f"WAF challenge on {url} (status {status})")
        if status >= 400:
            raise HttpError(f"HTTP {status} for {url}", status, final_url)
        if not allow_auth_form and self._looks_logged_out(html, final_url):
            raise AuthExpired(f"login form returned for {url} (redirect: {final_url})")
        return Response(url=final_url, status=status, text=html, headers={})

    def post_form(self, url: str, data: dict[str, str]) -> Response:
        """Fill the login form in the page and submit it like a user."""
        self._throttle()
        try:
            form = self.page.query_selector("form#authform") or self.page.query_selector("form")
            if form is None:
                raise HttpError("login form not found in browser page", url=url)
            for name, value in data.items():
                selector = f'[name="{name}"]'
                element = form.query_selector(selector)
                if element is None:
                    continue
                tag = element.evaluate("el => el.tagName.toLowerCase()")
                if tag == "select":
                    try:
                        element.select_option(value)
                    except Exception:
                        pass
                else:
                    element.fill(value)
            action = form.get_attribute("action")
            target = action or self.page.url
            with self.page.expect_navigation(
                wait_until="domcontentloaded", timeout=self.settings.browser_timeout_ms
            ):
                form.evaluate("el => el.submit()")
            html = self.page.content()
            self.logger.debug("Login submitted to %s", target)
            return Response(url=self.page.url, status=200, text=html, headers={})
        except Exception as exc:
            raise HttpError(f"login submit failed: {exc}", url=url) from exc

    def get_bytes(self, url: str, *, referer: str | None = None) -> Response:
        self._throttle()
        try:
            response = self.context.request.get(url, timeout=self.settings.browser_timeout_ms * 1000)
        except Exception as exc:
            raise HttpError(f"request failed: {exc}", url=url) from exc
        if not response.ok:
            raise HttpError(f"HTTP {response.status} for {url}", response.status, url)
        return Response(url=response.url, status=response.status, content=response.body(), headers=dict(response.headers))

    def download(self, url: str, dest: Path, *, referer: str | None = None) -> dict[str, Any]:
        dest = Path(dest)
        dest.parent.mkdir(parents=True, exist_ok=True)
        part = dest.with_suffix(dest.suffix + ".part")
        for attempt in range(1, self.settings.max_retries + 1):
            try:
                self._throttle()
                response = self.context.request.get(
                    url, timeout=self.settings.browser_timeout_ms * 1000
                )
                if not response.ok:
                    raise DownloadError(f"HTTP {response.status}")
                body = response.body()
                with open(part, "wb") as handle:
                    handle.write(body)
                if not body:
                    raise DownloadError("empty file")
                part.replace(dest)
                return {
                    "size": len(body),
                    "content_type": response.headers.get("content-type", ""),
                    "url": url,
                }
            except Exception as exc:
                if part.exists():
                    try:
                        part.unlink()
                    except OSError:
                        pass
                if attempt >= self.settings.max_retries:
                    raise DownloadError(f"download failed: {url} ({exc})") from exc
                time.sleep(backoff_delay(attempt))
        raise DownloadError(f"download failed: {url}")

    def close(self) -> None:
        for closer in (getattr(self, "context", None), getattr(self, "browser", None)):
            try:
                closer.close()  # type: ignore[union-attr]
            except Exception:
                pass
        try:
            self._playwright.stop()
        except Exception:
            pass
