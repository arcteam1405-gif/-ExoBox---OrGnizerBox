"""Login flow for Film2Media (#authform + image captcha).

جریان ورود:
1. صفحه‌ی ورود دریافت می‌شود و همه‌ی فیلدهای فرم (از جمله توکن مخفی و
   مقدار دکمه‌ی submit) استخراج می‌شوند.
2. تصویر کپچا با همان Session دانلود و به کاربر نشان داده می‌شود.
3. کد کپچا دریافت و POST لاگین ارسال می‌شود.
4. موفقیت با نبود فرم لاگین و وجود نشانه‌های حساب کاربری بررسی می‌شود.
"""

from __future__ import annotations

import logging
import re
import time
from dataclasses import dataclass, field
from pathlib import Path
from urllib.parse import urljoin

from bs4 import BeautifulSoup

from .captcha import CaptchaAborted, CaptchaChallenge, CaptchaSolver
from .config import Settings
from .http_client import AuthExpired, HttpClient
from .utils import backoff_delay, clean_text, normalize_digits, normalize_url, write_json_atomic


class LoginError(RuntimeError):
    """Login could not be completed."""


class FatalLoginError(LoginError):
    """The page is not the login page; retrying cannot help."""


# A parked/expired domain or a for-sale page - retrying is pointless.
_PARKED_MARKERS = (
    "this domain may be for sale",
    "above.com/marketplace",
    "domain is for sale",
    "abovedomains.com",
    "buy this domain",
)


@dataclass
class LoginForm:
    action: str
    method: str = "POST"
    fields: dict[str, str] = field(default_factory=dict)
    username_field: str = "username"
    password_field: str = "password"
    captcha_field: str = "challenge_captcha"
    captcha_image_url: str = ""
    submit_field: str | None = None
    submit_value: str | None = None


# ---------------------------------------------------------------------------
# parsing
# ---------------------------------------------------------------------------
def _find_login_form(soup: BeautifulSoup) -> BeautifulSoup | None:
    form = soup.find("form", id="authform")
    if form:
        return form
    form = soup.find("form", id=lambda value: value and "auth" in str(value).lower())
    if form:
        return form
    for candidate in soup.find_all("form"):
        names = {
            (inp.get("name") or "").lower()
            for inp in candidate.find_all(["input", "textarea", "select"])
        }
        if "password" in names and ("challenge_captcha" in names or "captcha" in names):
            return candidate
    return None


def _find_captcha_image(form: BeautifulSoup | None, soup: BeautifulSoup) -> str:
    scopes = [form] if form else []
    scopes.append(soup)
    for scope in scopes:
        for img in scope.find_all("img"):
            ident = " ".join(
                str(img.get(attr) or "")
                for attr in ("id", "name", "class", "alt", "src")
            ).lower()
            if "captcha" in ident:
                src = img.get("src") or img.get("data-src")
                if src:
                    return src
        for inp in scope.find_all("input"):
            ident = f"{inp.get('id', '')} {inp.get('name', '')}".lower()
            if "captcha" in ident and inp.get("src"):
                return inp["src"]
    return ""


def parse_login_form(html: str, page_url: str, base_url: str) -> LoginForm:
    soup = BeautifulSoup(html, "lxml" if _has_lxml() else "html.parser")
    low = (html or "").lower()
    parked_host = re.match(r"^https?://ww\d+\.", page_url or "", re.I)
    if parked_host or any(marker in low for marker in _PARKED_MARKERS):
        raise FatalLoginError(
            f"the domain shows a parked/for-sale page ({page_url}), not the site; "
            "check --base-url (the domain may have changed)"
        )
    form = _find_login_form(soup)
    if form is None:
        # شاید فرم داخل iframe یا صفحه‌ی متفاوت است.
        raise FatalLoginError(
            "no login form (#authform) on the login page; the page is probably a "
            "challenge or a login URL that changed (check --login-url)"
        )

    action = normalize_url(page_url, form.get("action") or page_url) or page_url
    method = (form.get("method") or "post").upper()

    fields: dict[str, str] = {}
    username_field = "username"
    password_field = "password"
    captcha_field = "challenge_captcha"
    submit_field: str | None = None
    submit_value: str | None = None

    for inp in form.find_all(["input", "textarea"]):
        name = (inp.get("name") or "").strip()
        if not name:
            continue
        input_type = (inp.get("type") or "text").lower()
        value = inp.get("value") or ""
        lowered = name.lower()

        if input_type in {"submit", "button", "image"}:
            if input_type == "submit" or not submit_field:
                submit_field = name
                submit_value = value or "1"
            continue
        if input_type in {"checkbox", "radio"}:
            # فقط تیک‌خورده‌ها ارسال می‌شوند (مثل remember me).
            if inp.has_attr("checked"):
                fields[name] = value or "1"
            continue

        if input_type == "password" or "pass" in lowered:
            password_field = name
            continue
        if input_type in {"text", "email", "tel"} and (
            "user" in lowered or "email" in lowered or "login" in lowered
        ):
            username_field = name
            continue
        if "captcha" in lowered:
            if input_type == "hidden":
                fields[name] = value
            captcha_field = name
            continue

        fields[name] = value

    # بعضی فرم‌ها دکمه‌ی ارسال را به‌شکل <button name="submit" value="nonce"> می‌سازند؛
    # بدون این مقدار سرور ورود را رد می‌کند.
    if submit_field is None:
        for button in form.find_all("button"):
            name = (button.get("name") or "").strip()
            if not name:
                continue
            button_type = (button.get("type") or "submit").lower()
            if button_type not in {"submit", ""}:
                continue
            submit_field = name
            submit_value = button.get("value") or "1"
            break

    captcha_image = _find_captcha_image(form, soup)
    if not captcha_image:
        raise LoginError("captcha image not found on the login page")

    return LoginForm(
        action=action,
        method=method,
        fields=fields,
        username_field=username_field,
        password_field=password_field,
        captcha_field=captcha_field,
        captcha_image_url=normalize_url(page_url, captcha_image) or captcha_image,
        submit_field=submit_field,
        submit_value=submit_value,
    )


def _has_lxml() -> bool:
    try:
        import lxml  # noqa: F401

        return True
    except Exception:
        return False


def _page_message(html: str) -> str:
    """Extract a short error message shown after a failed login."""
    soup = BeautifulSoup(html, "lxml" if _has_lxml() else "html.parser")
    for selector in (
        ".alert",
        ".alert-danger",
        ".error",
        ".message",
        ".notice",
        ".toast",
        "#message",
    ):
        node = soup.select_one(selector)
        if node:
            text = clean_text(node.get_text(" "))
            if text:
                return text[:300]
    for keyword in ("کد امنیتی", "کپچا", "نام کاربری", "رمز عبور", "اشتباه"):
        index = html.find(keyword)
        if index != -1:
            snippet = clean_text(BeautifulSoup(html[index - 120 : index + 160], "html.parser").get_text(" "))
            if snippet:
                return snippet[:300]
    return ""


# ---------------------------------------------------------------------------
# manager
# ---------------------------------------------------------------------------
class LoginManager:
    def __init__(
        self,
        client: HttpClient,
        settings: Settings,
        solver: CaptchaSolver,
        logger: logging.Logger,
    ) -> None:
        self.client = client
        self.settings = settings
        self.solver = solver
        self.logger = logger
        self.logged_in = False

    # -- session checks ----------------------------------------------------
    def is_logged_in(self) -> bool:
        try:
            response = self.client.get(self.settings.profile_url)
        except AuthExpired:
            return False
        except Exception as exc:  # شبکه/سرور
            self.logger.warning("Could not verify session: %s", exc)
            return self.logged_in
        return not self._shows_login_form(response.text)

    @staticmethod
    def _shows_login_form(html: str) -> bool:
        low = (html or "").lower()
        return 'id="authform"' in low or "id='authform'" in low or "challenge_captcha" in low

    @staticmethod
    def _has_account_markers(html: str, username: str) -> bool:
        low = html.lower()
        markers = ["logout", "خروج از حساب", "خروج", "profile", "پنل کاربری", "حساب کاربری"]
        return any(marker in low for marker in markers) or username.lower() in low

    # -- login -------------------------------------------------------------
    def ensure_login(self, *, force: bool = False) -> bool:
        if not force and self.is_logged_in():
            self.logged_in = True
            self.logger.info("Session is valid (no login needed).")
            return True
        return self.login()

    def login(self) -> bool:
        if not (self.settings.username or "").strip() or not self.settings.password:
            raise FatalLoginError(
                "Set FILM2MEDIA_USERNAME and FILM2MEDIA_PASSWORD (environment variables "
                "or .env) or pass --username/--password before signing in"
            )
        attempts = max(1, self.settings.captcha_retries)
        last_message = ""

        for attempt in range(1, attempts + 1):
            try:
                page = self.client.get(self.settings.login_url, allow_auth_form=True)
                try:
                    form = parse_login_form(page.text, page.url, self.settings.base_url)
                except FatalLoginError:
                    # Already logged in (no form, but account markers are there)?
                    if not self._shows_login_form(page.text) and self._has_account_markers(
                        page.text, self.settings.username
                    ):
                        self.logged_in = True
                        self.logger.info("Login page has no form but the session looks valid.")
                        return True
                    raise
            except FatalLoginError:
                raise
            except Exception as exc:
                self.logger.warning("Login page parse failed (%s/%s): %s", attempt, attempts, exc)
                time.sleep(backoff_delay(attempt))
                continue

            # --- تصویر کپچا با همان Session دانلود می‌شود ---
            try:
                image = self.client.get_bytes(form.captcha_image_url)
            except Exception as exc:
                self.logger.warning("Captcha download failed (%s/%s): %s", attempt, attempts, exc)
                time.sleep(backoff_delay(attempt))
                continue

            image_path = self.settings.captcha_dir / f"captcha_{int(time.time())}_{attempt}.png"
            try:
                image_path.write_bytes(image.content)
                write_json_atomic(
                    self.settings.captcha_dir / "last_captcha.json",
                    {
                        "image_path": str(image_path),
                        "image_url": form.captcha_image_url,
                        "page_url": page.url,
                        "attempt": attempt,
                        "bytes": len(image.content),
                    },
                )
            except OSError as exc:
                self.logger.warning("Could not save captcha image: %s", exc)

            challenge = CaptchaChallenge(
                image_path=image_path,
                image_url=form.captcha_image_url,
                page_url=page.url,
                attempt=attempt,
                max_attempts=attempts,
                file_bytes=len(image.content),
            )

            try:
                code = self.solver.solve(challenge)
            except CaptchaAborted as exc:
                raise LoginError(f"captcha solving cancelled: {exc}") from None

            payload: dict[str, str] = dict(form.fields)
            payload[form.username_field] = self.settings.username
            payload[form.password_field] = self.settings.password
            payload[form.captcha_field] = normalize_digits(code)
            if form.submit_field:
                payload[form.submit_field] = form.submit_value or "1"

            self.logger.info("Submitting login for user '%s' (attempt %s/%s)",
                             self.settings.username, attempt, attempts)
            try:
                response = self.client.post_form(form.action, payload)
            except Exception as exc:
                self.logger.warning("Login POST failed (%s/%s): %s", attempt, attempts, exc)
                time.sleep(backoff_delay(attempt))
                continue

            # --- بررسی موفقیت ---
            if self._login_succeeded(response.text):
                self.logged_in = True
                self.logger.info("Login successful.")
                if hasattr(self.client, "persist_cookies"):
                    self.client.persist_cookies()  # type: ignore[attr-defined]
                return True

            last_message = _page_message(response.text)
            self.logger.warning(
                "Login rejected (wrong or expired captcha?) attempt %s/%s %s",
                attempt,
                attempts,
                f"- server says: {last_message}" if last_message else "",
            )
            # کپچای جدید در تکرار بعدی از صفحه‌ی تازه گرفته می‌شود.
            time.sleep(backoff_delay(attempt, base=1.0, cap=10.0))

        raise LoginError(
            "login failed after %s attempts%s"
            % (attempts, f" - last server message: {last_message}" if last_message else "")
        )

    def _login_succeeded(self, html: str) -> bool:
        if self._shows_login_form(html):
            return False
        if self._has_account_markers(html, self.settings.username):
            return True
        # فرم رفته است: با یک درخواست به پروفایل تأیید کن.
        try:
            probe = self.client.get(self.settings.profile_url)
        except AuthExpired:
            return False
        except Exception:
            return True
        return not self._shows_login_form(probe.text)
