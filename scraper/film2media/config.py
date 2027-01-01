"""Configuration for the Film2Media scraper.

All values can be overridden with environment variables (``.env`` file)
or command line arguments (see ``__main__.py``).

تنظیمات اسکرپر؛ مقادیر پیش‌فرض از متغیرهای محیطی یا آرگومان‌های خط فرمان
قابل تغییر هستند.
"""

from __future__ import annotations

import os
from dataclasses import dataclass, field
from pathlib import Path

# scraper/  (پوشه‌ی این پکیج)
PROJECT_ROOT = Path(__file__).resolve().parent.parent


def _bool(value: str | None, default: bool = False) -> bool:
    if value is None or value == "":
        return default
    return value.strip().lower() in {"1", "true", "yes", "y", "on"}


def _int(value: str | None, default: int) -> int:
    try:
        return int(str(value).strip())
    except (TypeError, ValueError):
        return default


def _float(value: str | None, default: float) -> float:
    try:
        return float(str(value).strip())
    except (TypeError, ValueError):
        return default


class CredentialsMissing(RuntimeError):
    """Raised when the Film2Media login credentials were not configured."""


def _env(env, *names: str, default: str = "") -> str:
    """Return the first non-empty value among ``names``."""
    for name in names:
        value = env.get(name)
        if value:
            return value
    return default


@dataclass
class Settings:
    """Runtime settings.

    Credentials are never hard-coded: ``FILM2MEDIA_USERNAME`` and
    ``FILM2MEDIA_PASSWORD`` are read from the environment (the legacy
    ``F2M_*`` aliases still work) or passed on the command line.
    """

    # --- site / auth -------------------------------------------------
    # دامنه‌ی اصلی محتوا (rayanvand.top بعد از ورود به همین دامنه می‌رود).
    base_url: str = "https://www.behnegar.top"
    # Start page of the movie listing. ``{base}`` and ``{page}`` may be used.
    start_url: str = "{base}/movies"
    # Login page (form #authform). Empty means ``{base}/login``.
    login_url: str = ""
    profile_url: str = "{base}/profile/"
    username: str = ""
    password: str = ""
    # Number of captcha attempts before giving up.
    captcha_retries: int = 5
    # How many times a single HTTP request is retried.
    max_retries: int = 4

    # --- crawling ----------------------------------------------------
    max_pages: int = 3
    max_items: int = 0  # 0 = no limit
    request_timeout: float = 30.0
    # Minimum seconds between two requests + random jitter (anti rate-limit).
    min_request_interval: float = 1.5
    jitter: float = 0.8
    user_agent: str = (
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
        "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
    )

    # --- browser (optional Playwright engine) ------------------------
    engine: str = "requests"  # "requests" or "playwright"
    headless: bool = True
    browser_timeout_ms: int = 45_000

    # --- storage -----------------------------------------------------
    output_dir: Path = field(default_factory=lambda: PROJECT_ROOT / "output")
    library_name: str = "library.json"
    # Path given with ``--json``: overrides ``output_dir/library_name``.
    library_override: Path | None = None
    save_every: int = 1  # save JSON after every N processed items

    # --- trailer compression ----------------------------------------
    ffmpeg_bin: str = "ffmpeg"
    ffprobe_bin: str = "ffprobe"
    ffmpeg_preset: str = "veryfast"
    max_trailer_height: int = 720
    audio_bitrate: str = "64k"
    ffmpeg_timeout: int = 1800

    # --- behaviour ---------------------------------------------------
    force: bool = False  # re-download everything
    retry_failed: bool = False  # retry items previously marked failed
    dry_run: bool = False  # parse only, never download media
    open_captcha_image: bool = True
    # Update mode: stop paging as soon as a page brings no new item.
    update_only_new: bool = False
    # Seconds to wait for a captcha code file (GUI flow).
    captcha_wait: float = 300.0

    # ---------------------------------------------------------------
    @property
    def images_dir(self) -> Path:
        return self.output_dir / "media" / "images"

    @property
    def trailers_dir(self) -> Path:
        return self.output_dir / "media" / "trailers"

    @property
    def cache_dir(self) -> Path:
        return self.output_dir / "cache"

    @property
    def captcha_dir(self) -> Path:
        return self.output_dir / "captcha"

    @property
    def library_path(self) -> Path:
        if self.library_override is not None:
            return self.library_override
        return self.output_dir / self.library_name

    @property
    def metadata_dir(self) -> Path:
        """One small JSON file per movie, easy to read from other apps."""
        return self.output_dir / "metadata"

    @property
    def status_path(self) -> Path:
        """Live run state, polled by the desktop app."""
        return self.output_dir / "run_status.json"

    @property
    def captcha_code_path(self) -> Path:
        """File where the desktop app writes the typed captcha code."""
        return self.captcha_dir / "code.txt"

    @property
    def log_path(self) -> Path:
        return self.output_dir / "scraper.log"

    @property
    def cookie_path(self) -> Path:
        return self.cache_dir / "cookies.json"

    # ---------------------------------------------------------------
    def resolve(self) -> "Settings":
        """Fill templated URLs and create output folders."""
        self.base_url = self.base_url.rstrip("/")
        self.start_url = self.start_url.format(base=self.base_url, page=1)
        if not self.login_url:
            self.login_url = f"{self.base_url}/login"
        self.login_url = self.login_url.format(base=self.base_url)
        self.profile_url = self.profile_url.format(base=self.base_url)
        if self.library_override is not None:
            self.library_override.parent.mkdir(parents=True, exist_ok=True)
        for folder in (
            self.output_dir,
            self.images_dir,
            self.trailers_dir,
            self.cache_dir,
            self.captcha_dir,
            self.metadata_dir,
        ):
            folder.mkdir(parents=True, exist_ok=True)
        return self

    def require_credentials(self) -> None:
        """Fail fast (naming the variables, never their values) when login is impossible."""
        missing = [
            name
            for name, value in (
                ("FILM2MEDIA_USERNAME", self.username),
                ("FILM2MEDIA_PASSWORD", self.password),
            )
            if not (value or "").strip()
        ]
        if missing:
            raise CredentialsMissing(
                "Missing Film2Media credentials: set "
                + " and ".join(missing)
                + " (environment variables or .env, or pass --username/--password)"
            )

    # ---------------------------------------------------------------
    @classmethod
    def from_env(cls) -> "Settings":
        """Build settings from environment variables (optionally .env)."""
        try:  # python-dotenv is optional
            from dotenv import load_dotenv

            load_dotenv(PROJECT_ROOT / ".env")
        except Exception:  # pragma: no cover - dotenv is optional
            pass

        env = os.environ
        settings = cls()
        settings.base_url = _env(
            env, "FILM2MEDIA_BASE_URL", "F2M_BASE_URL", default=settings.base_url
        )
        settings.start_url = env.get("F2M_START_URL", settings.start_url)
        settings.login_url = _env(
            env, "FILM2MEDIA_LOGIN_URL", "F2M_LOGIN_URL", default=settings.login_url
        )
        settings.profile_url = env.get("F2M_PROFILE_URL", settings.profile_url)
        settings.username = _env(env, "FILM2MEDIA_USERNAME", "F2M_USERNAME")
        settings.password = _env(env, "FILM2MEDIA_PASSWORD", "F2M_PASSWORD")
        settings.captcha_retries = _int(env.get("F2M_CAPTCHA_RETRIES"), settings.captcha_retries)
        settings.max_retries = _int(env.get("F2M_MAX_RETRIES"), settings.max_retries)
        settings.max_pages = _int(env.get("F2M_MAX_PAGES"), settings.max_pages)
        settings.max_items = _int(env.get("F2M_MAX_ITEMS"), settings.max_items)
        settings.request_timeout = _float(env.get("F2M_TIMEOUT"), settings.request_timeout)
        settings.min_request_interval = _float(
            env.get("F2M_MIN_INTERVAL"), settings.min_request_interval
        )
        settings.jitter = _float(env.get("F2M_JITTER"), settings.jitter)
        settings.engine = env.get("F2M_ENGINE", settings.engine)
        settings.headless = _bool(env.get("F2M_HEADLESS"), settings.headless)
        settings.ffmpeg_bin = env.get("F2M_FFMPEG", settings.ffmpeg_bin)
        settings.ffprobe_bin = env.get("F2M_FFPROBE", settings.ffprobe_bin)
        settings.ffmpeg_preset = env.get("F2M_FFMPEG_PRESET", settings.ffmpeg_preset)
        settings.max_trailer_height = _int(
            env.get("F2M_TRAILER_MAX_HEIGHT"), settings.max_trailer_height
        )
        settings.audio_bitrate = env.get("F2M_AUDIO_BITRATE", settings.audio_bitrate)
        settings.update_only_new = _bool(
            env.get("F2M_UPDATE_ONLY_NEW"), settings.update_only_new
        )
        if env.get("F2M_OUTPUT_DIR"):
            settings.output_dir = Path(env["F2M_OUTPUT_DIR"]).expanduser()
        return settings.resolve()
