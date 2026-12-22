"""M2 - Film2Media login (#authform + numeric captcha).

The captcha is *shown* to a human through a ``CaptchaProvider``. The default
provider opens the image with the OS viewer and reads the 5-digit code from
stdin. A file-based provider exists for the desktop app (it writes the code
into ``state/captcha/code.txt``). A Telegram provider can be added later
without touching the login flow.
"""

from __future__ import annotations

import logging
import os
import platform
import re
import subprocess
import tempfile
import threading
import time
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from pathlib import Path

from bs4 import BeautifulSoup

from .config import Settings, SiteConfig
from .http import AuthExpired, GeoBlocked, HttpClient
from .utils import clean_text, normalize_digits, normalize_url, write_json_atomic


class LoginError(RuntimeError):
    """Login could not be completed."""


class FatalLoginError(LoginError):
    """Retrying cannot help (wrong password, parked domain, no form)."""


class CaptchaAborted(RuntimeError):
    pass


@dataclass
class CaptchaChallenge:
    image_path: Path
    image_url: str
    attempt: int
    max_attempts: int
    page_url: str = ""


class CaptchaProvider(ABC):
    """Interface: give the user an image, get the code back."""

    @abstractmethod
    def show(self, challenge: CaptchaChallenge) -> str: ...


class LocalProvider(CaptchaProvider):
    """Open the image with the system viewer and read the code from stdin."""

    def __init__(self, open_viewer: bool = True, timeout: float = 300.0) -> None:
        self.open_viewer = open_viewer
        self.timeout = timeout

    @staticmethod
    def _open(path: Path) -> None:
        try:
            system = platform.system()
            if system == "Windows":
                os.startfile(str(path))  # type: ignore[attr-defined]
            elif system == "Darwin":
                subprocess.Popen(["open", str(path)])
            else:
                subprocess.Popen(["xdg-open", str(path)])
        except Exception:
            pass

    def show(self, challenge: CaptchaChallenge) -> str:
        if self.open_viewer:
            self._open(challenge.image_path)
        print(f"\n[captcha] image: {challenge.image_path}")
        print(f"[captcha] attempt {challenge.attempt}/{challenge.max_attempts} - type the 5 digits:")
        try:
            code = input("captcha > ").strip()
        except EOFError as exc:
            raise CaptchaAborted("no stdin available for the captcha code") from exc
        code = normalize_digits(re.sub(r"\D", "", code))
        if not code:
            raise CaptchaAborted("empty captcha code")
        return code


class FileCodeProvider(CaptchaProvider):
    """Wait for another process (the desktop app) to write the code to a file."""

    def __init__(self, code_path: Path, timeout: float = 300.0) -> None:
        self.code_path = Path(code_path)
        self.timeout = float(timeout)

    def show(self, challenge: CaptchaChallenge) -> str:
        self.code_path.parent.mkdir(parents=True, exist_ok=True)
        try:
            self.code_path.unlink()
        except OSError:
            pass
        deadline = time.monotonic() + self.timeout
        while time.monotonic() < deadline:
            if self.code_path.exists():
                code = normalize_digits(re.sub(r"\D", "", self.code_path.read_text("utf-8", "ignore")))
                if code:
                    return code
                try:
                    self.code_path.unlink()
                except OSError:
                    pass
            time.sleep(1.0)
        raise CaptchaAborted(f"no captcha code in {self.code_path} after {self.timeout:.0f}s")


@dataclass
class LoginForm:
    action: str
    fields: dict[str, str] = field(default_factory=dict)
    username_field: str = "username"
    password_field: str = "password"
    captcha_field: str = "challenge_captcha"
    submit_field: str | None = None
    submit_value: str | None = None
    captcha_image_url: str = ""


def parse_login_form(html: str, page_url: str, site: SiteConfig | None = None) -> LoginForm:
    soup = BeautifulSoup(html, "lxml")
    form = soup.find("form", id="authform")
    markers = tuple(getattr(site, "login_markers", ()) or ()) if site is not None else ()
    if form is None and markers:
        for candidate in soup.find_all("form"):
            blob = (" ".join(candidate.get("class") or []) + " " + (candidate.get("id") or "")).lower()
            if any(marker in blob for marker in markers):
                form = candidate
                break
    if form is None:
        for candidate in soup.find_all("form"):
            names = {(inp.get("name") or "").lower() for inp in candidate.find_all("input")}
            if "password" in names:
                form = candidate
                break
    if form is None:
        raise FatalLoginError("no login form on the page (already logged in, or the domain changed)")

    fields: dict[str, str] = {}
    username_field = "username"
    password_field = "password"
    captcha_field = ""
    for inp in form.find_all("input"):
        name = (inp.get("name") or "").strip()
        if not name:
            continue
        kind = (inp.get("type") or "text").lower()
        lowered = name.lower()
        ident = (inp.get("id") or "").lower()
        value = inp.get("value") or ""
        if kind in {"submit", "button", "image"} or kind in {"checkbox", "radio"}:
            continue
        if kind == "password" or "pass" in lowered:
            password_field = name
        elif "captcha" in lowered or "captcha" in ident or "security_code" in lowered:
            captcha_field = name
        elif kind in {"text", "email", "tel"} and (
                lowered in {"log", "user", "username", "login", "email"}
                or "user" in lowered or "login" in lowered or "user" in ident
                or "login" in ident or kind == "email"):
            username_field = name
        else:
            fields[name] = value

    submit_field = submit_value = None
    button = form.find("button", attrs={"name": True}) or form.find("input", attrs={"type": "submit"})
    if button is not None:
        submit_field = button.get("name")
        submit_value = button.get("value") or "1"

    captcha_url = ""
    candidates = list(soup.find_all("img"))
    candidates += [node for node in form.find_all(True)
                   if "captcha" in " ".join(node.get("class") or []).lower()
                   or "captcha" in (node.get("id") or "").lower()]
    for img in candidates:
        src = img.get("src") or img.get("data-src") or ""
        marker = " ".join(img.get("class") or []).lower() + " " + (img.get("id") or "").lower()
        if "captcha" in src.lower() or (img.name == "img" and "captcha" in marker):
            captcha_url = normalize_url(page_url, src) or src if src else ""
            if captcha_url:
                break
    # The captcha step is required for Film2Media (site is None or f2m); other
    # sites may use a captcha only when the form actually contains one.
    if not captcha_url and (site is None or site.key == "f2m"):
        raise LoginError("captcha image not found on the login page")

    return LoginForm(
        action=normalize_url(page_url, form.get("action") or page_url) or page_url,
        fields=fields,
        username_field=username_field,
        password_field=password_field,
        captcha_field=captcha_field,
        submit_field=submit_field,
        submit_value=submit_value,
        captcha_image_url=captcha_url,
    )


class LoginManager:
    """Login + session reuse + single-flight re-login for the worker pool."""

    def __init__(self, client: HttpClient, site: SiteConfig, settings: Settings,
                 provider: CaptchaProvider, logger: logging.Logger,
                 optional: bool = False) -> None:
        self.client = client
        self.site = site
        self.settings = settings
        self.provider = provider
        self.logger = logger
        self.optional = bool(optional)
        self.logged_in = False
        self._lock = threading.Lock()

    # -- session -------------------------------------------------------
    def session_is_valid(self) -> bool:
        try:
            response = self.client.get(self.site.profile_url, allow_login_form=True)
        except GeoBlocked:
            raise
        except Exception as exc:
            self.logger.warning("session probe failed: %s", exc)
            return self.logged_in
        return not self.client.is_login_form_for(response.text)

    def ensure_login(self) -> None:
        """Log in once, even when several workers call at the same time."""
        with self._lock:
            has_credentials = self.settings.has_credentials(self.site.key)
            if self.optional and not has_credentials and not self.client.has_session_cookie():
                self.logger.info("[%s] no session/credentials; using public pages without captcha",
                                 self.site.key)
                return
            if self.logged_in and self.session_is_valid():
                return
            if self.session_is_valid():
                self.logged_in = True
                self.logger.info("[%s] existing session is valid", self.site.key)
                return
            if self.optional and not has_credentials:
                self.logger.warning(
                    "[%s] stored session expired and no credentials are configured; continuing with public pages",
                    self.site.key)
                return
            self._login()

    # -- login ---------------------------------------------------------
    def _login(self) -> None:
        site_key = self.site.key if isinstance(getattr(self.site, "key", None), str) and self.site.key else "f2m"
        username, password = self.settings.credentials_for(site_key)
        if not username.strip() or not password:
            raise FatalLoginError(
                f"Set {site_key.upper()}_USERNAME and {site_key.upper()}_PASSWORD before signing in")
        attempts = self.settings.captcha_retries if hasattr(self.settings, "captcha_retries") else 5
        attempts = max(1, attempts)
        last_message = ""
        for attempt in range(1, attempts + 1):
            page = self.client.get(self.site.login_url, allow_login_form=True)
            try:
                form = parse_login_form(page.text, page.url, self.site)
            except FatalLoginError:
                if not self.client.is_login_form_for(page.text):
                    self.logged_in = True
                    self.logger.info("[%s] no login form on login page - session accepted",
                                     self.site.key)
                    return
                raise

            code = ""
            if form.captcha_image_url:
                image = self.client.get_bytes(form.captcha_image_url, referer=page.url)
                # سرور ممکن است به‌جای عکس، صفحه‌ی خطا برگرداند؛ عکس نامعتبر را نشان نده.
                if not looks_like_image(image.content):
                    self.logger.warning(
                        "[%s] captcha image from the server is not an image (HTTP %s, %s bytes)",
                        self.site.key, image.status, len(image.content))
                    last_message = "captcha image is not an image"
                    time.sleep(1.5)
                    continue
                image_path = self.settings.state / "captcha" / f"captcha_{attempt}.png"
                image_path.parent.mkdir(parents=True, exist_ok=True)
                image_path.write_bytes(image.content)
                write_json_atomic(self.settings.state / "captcha" / "last.json", {
                    "image_path": str(image_path), "site": self.site.key,
                    "attempt": attempt, "page_url": page.url,
                    "captcha_url": form.captcha_image_url,
                })
                challenge = CaptchaChallenge(image_path=image_path, image_url=form.captcha_image_url,
                                             attempt=attempt, max_attempts=attempts,
                                             page_url=page.url)
                self.logger.info("[%s] captcha needed (attempt %s/%s)", self.site.key,
                                 attempt, attempts)
                if self.settings.captcha_notify:
                    notify_captcha(challenge, self.site.key, self.logger)
                code = self.provider.show(challenge)
                if not code:
                    raise CaptchaAborted("empty captcha")

            payload = dict(form.fields)
            payload[form.username_field] = username
            payload[form.password_field] = password
            if form.captcha_field and form.captcha_image_url:
                payload[form.captcha_field] = normalize_digits(code)
            if form.submit_field:
                payload[form.submit_field] = form.submit_value or "1"

            self.logger.info("[%s] submitting login (attempt %s/%s)", self.site.key, attempt, attempts)
            response = self.client.post_form(form.action, payload, referer=page.url)
            if not self.client.is_login_form_for(response.text):
                self.logged_in = True
                self.client.persist_cookies()
                self.logger.info("[%s] login OK", self.site.key)
                return

            last_message = _page_message(response.text)
            self.logger.warning("[%s] login rejected (%s)", self.site.key,
                                last_message or "wrong captcha?")
            if "ثبت نشده" in last_message or "رمز" in last_message:
                raise FatalLoginError(f"login rejected: {last_message}")
            time.sleep(1.5)
        raise LoginError(f"login failed after {attempts} attempts: {last_message}")

    def relogin_on_expiry(self) -> None:
        with self._lock:
            if self.session_is_valid():
                return
            self.logged_in = False
            self.logger.warning("[%s] session expired - logging in again", self.site.key)
            self._login()


def _page_message(html: str) -> str:
    soup = BeautifulSoup(html, "lxml")
    for selector in (".alert", ".alert-danger", ".error", ".message", "#message", ".notice"):
        node = soup.select_one(selector)
        if node:
            text = clean_text(node.get_text(" "))
            if text:
                return text[:200]
    for keyword in ("کد امنیتی", "نام کاربری", "رمز عبور", "اشتباه"):
        index = html.find(keyword)
        if index >= 0:
            return clean_text(BeautifulSoup(html[max(0, index - 80): index + 120], "html.parser")
                              .get_text(" "))[:200]
    return ""


def looks_like_image(data: bytes) -> bool:
    """PNG/JPEG/GIF/WEBP magic bytes; صفحه‌ی HTML یا پاسخ خالی رد می‌شود."""
    if not data or len(data) < 64:
        return False
    return (
        data.startswith(b"\x89PNG")
        or data.startswith(b"\xff\xd8\xff")
        or data.startswith(b"GIF8")
        or (len(data) > 12 and data[8:12] == b"WEBP")
        or data.startswith(b"BM")
    )


def _play_alert_sound() -> None:
    try:
        if platform.system() == "Windows":
            import winsound

            winsound.PlaySound("SystemExclamation",
                               winsound.SND_ALIAS | winsound.SND_ASYNC | winsound.SND_NODEFAULT)
        elif platform.system() == "Darwin":
            subprocess.Popen(["afplay", "/System/Library/Sounds/Glass.aiff"])
    except Exception:
        pass


def _windows_toast(title: str, body: str) -> None:
    """نوتیف ویندوز بدون وابستگی خارجی؛ اگر سیستم پشتیبانی نکند فقط صدا می‌ماند."""
    if platform.system() != "Windows":
        return
    script = _TOAST_SCRIPT.replace("@@TITLE@@", _ps_escape(title)).replace("@@BODY@@", _ps_escape(body))
    path = Path(tempfile.gettempdir()) / "cinematec_captcha_toast.ps1"
    try:
        path.write_text(script, encoding="utf-8-sig")
        flags = 0x08000000 if platform.system() == "Windows" else 0
        subprocess.run(
            ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(path)],
            timeout=25, creationflags=flags,
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False,
        )
    except Exception:
        pass


_TOAST_SCRIPT = """$ErrorActionPreference = 'Stop'
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$payload = @'
<toast><visual><binding template="ToastGeneric"><text>@@TITLE@@</text><text>@@BODY@@</text></binding></visual></toast>
'@
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml($payload)
$toast = New-Object Windows.UI.Notifications.ToastNotification $xml
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Cinematec').Show($toast)
"""


def _ps_escape(text: str) -> str:
    return (text or "").replace("'", "''").replace("\r", " ").replace("\n", " ")[:200]


def notify_captcha(challenge: CaptchaChallenge, site_key: str, logger: logging.Logger) -> None:
    """صدا + نوتیف ویندوز تا کاربر بفهمد کد امنیتی لازم است."""
    _play_alert_sound()

    def _toast() -> None:
        try:
            _windows_toast(
                "Cinematec: کد امنیتی لازم است",
                f"{site_key} - تلاش {challenge.attempt}/{challenge.max_attempts}: تصویر کد امنیتی آماده است.",
            )
        except Exception as exc:
            logger.debug("captcha toast failed: %s", exc)

    threading.Thread(target=_toast, name="captcha-toast", daemon=True).start()


def build_provider(settings: Settings, mode: str = "local") -> CaptchaProvider:
    if mode == "file":
        return FileCodeProvider(settings.state / "captcha" / "code.txt", timeout=settings.captcha_timeout)
    return LocalProvider(open_viewer=settings.captcha_open, timeout=settings.captcha_timeout)


__all__ = ["CaptchaProvider", "LocalProvider", "FileCodeProvider", "CaptchaChallenge",
           "LoginManager", "LoginError", "FatalLoginError", "CaptchaAborted",
           "parse_login_form", "build_provider", "notify_captcha", "looks_like_image"]
