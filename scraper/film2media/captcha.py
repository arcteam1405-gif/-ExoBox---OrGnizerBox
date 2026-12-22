"""Captcha delivery and answer collection.

تصویر کپچا با همان Session دانلود می‌شود، در پوشه‌ی
``output/captcha`` ذخیره می‌شود، با نمایشگر پیش‌فرض باز می‌شود و
کد ۴ تا ۶ رقمی از کاربر گرفته می‌شود.

Solvers can be swapped (terminal, callback, static code, file) so the
same login flow works in a CLI, a GUI or a bot.
"""

from __future__ import annotations

import logging
import os
import re
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Protocol

_CODE_RE = re.compile(r"^\d{4,6}$")


@dataclass
class CaptchaChallenge:
    """One captcha image plus context for the person solving it."""

    image_path: Path
    image_url: str
    page_url: str
    attempt: int
    max_attempts: int
    file_bytes: int = 0


class CaptchaSolver(Protocol):
    def solve(self, challenge: CaptchaChallenge) -> str:  # pragma: no cover
        ...


class CaptchaAborted(Exception):
    """The user cancelled captcha entry."""


# ---------------------------------------------------------------------------
# helpers
# ---------------------------------------------------------------------------
def open_image(path: Path) -> bool:
    """Open the image with the OS default viewer (best effort)."""
    try:
        if sys.platform.startswith("win"):
            os.startfile(str(path))  # type: ignore[attr-defined]
        elif sys.platform == "darwin":
            subprocess.Popen(["open", str(path)])
        else:
            subprocess.Popen(
                ["xdg-open", str(path)],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        return True
    except Exception:
        return False


class TerminalCaptchaSolver:
    """Show the captcha in a viewer (and print its path), read the code."""

    def __init__(self, *, open_viewer: bool = True, logger: logging.Logger | None = None) -> None:
        self.open_viewer = open_viewer
        self.logger = logger or logging.getLogger("film2media")

    def solve(self, challenge: CaptchaChallenge) -> str:
        path = challenge.image_path
        print()
        print("=" * 64)
        print(f"  کد کپچا را وارد کنید  (تلاش {challenge.attempt}/{challenge.max_attempts})")
        print(f"  تصویر کپچا: {path}")
        print(f"  حجم فایل : {challenge.file_bytes} بایت")
        print("  برای انصراف عبارت q را وارد کنید.")
        print("=" * 64)
        if self.open_viewer:
            if not open_image(path):
                print("  (نمایشگر خودکار باز نشد؛ فایل را دستی باز کنید.)")

        while True:
            try:
                raw = input("  کد کپچا > ").strip()
            except (EOFError, KeyboardInterrupt):
                raise CaptchaAborted("captcha entry cancelled") from None
            if raw.lower() in {"q", "quit", "exit"}:
                raise CaptchaAborted("captcha entry cancelled by user")
            raw = raw.translate(str.maketrans("۰۱۲۳۴۵۶۷۸۹٠١٢٣٤٥٦٧٨٩", "01234567890123456789"))
            raw = re.sub(r"\D", "", raw)
            if _CODE_RE.match(raw):
                return raw
            print("  کد باید ۴ تا ۶ رقم باشد. دوباره تلاش کنید.")


class StaticCaptchaSolver:
    """Return a code given once (useful with ``--captcha-code``)."""

    def __init__(self, code: str) -> None:
        self.code = re.sub(r"\D", "", code or "")

    def solve(self, challenge: CaptchaChallenge) -> str:
        if not _CODE_RE.match(self.code):
            raise CaptchaAborted(f"invalid captcha code: {self.code!r}")
        return self.code


class FileCaptchaSolver:
    """Read the code from a file, waiting for a fresh edit if needed.

    The old file is removed first, so a stale code from a previous run is
    never sent again. The desktop app writes the typed code to this file.
    """

    def __init__(
        self,
        path: Path,
        *,
        timeout: float = 600.0,
        poll: float = 1.0,
    ) -> None:
        self.path = Path(path)
        self.timeout = timeout
        self.poll = poll

    def solve(self, challenge: CaptchaChallenge) -> str:
        print(f"  کد کپچا را در فایل زیر بنویسید: {self.path}")
        print(f"  (تصویر: {challenge.image_path})")
        try:
            if self.path.exists():
                self.path.unlink()
        except OSError:
            pass
        start = time.monotonic()
        while time.monotonic() - start < self.timeout:
            if self.path.exists():
                try:
                    raw = self.path.read_text(encoding="utf-8").strip()
                    code = re.sub(r"\D", "", raw)
                except OSError:
                    code = ""
                if code and _CODE_RE.match(code):
                    return code
            time.sleep(self.poll)
        raise CaptchaAborted("timed out waiting for captcha code file")


class CallbackCaptchaSolver:
    """Use an application callback: ``fn(challenge) -> code``.

    این حل‌کننده برای رابط گرافیکی، ربات یا وب‌هوک مناسب است.
    """

    def __init__(self, callback: Callable[[CaptchaChallenge], str]) -> None:
        self.callback = callback

    def solve(self, challenge: CaptchaChallenge) -> str:
        code = self.callback(challenge)
        code = re.sub(r"\D", "", str(code or ""))
        if not _CODE_RE.match(code):
            raise CaptchaAborted(f"callback returned an invalid code: {code!r}")
        return code


def build_solver(
    *,
    code: str | None = None,
    code_file: str | None = None,
    open_viewer: bool = True,
    wait: float | None = None,
) -> CaptchaSolver:
    """Pick a solver from CLI options."""
    if code:
        return StaticCaptchaSolver(code)
    if code_file:
        return FileCaptchaSolver(Path(code_file), timeout=wait or 300.0)
    return TerminalCaptchaSolver(open_viewer=open_viewer)
