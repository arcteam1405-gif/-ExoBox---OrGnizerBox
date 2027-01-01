"""M0 - configuration: .env + sites.yaml + CLI overrides.

All paths, limits and delays live here. Nothing else hard-codes them.
"""

from __future__ import annotations

import os
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

PROJECT_ROOT = Path(__file__).resolve().parent.parent
PACKAGE_DIR = Path(__file__).resolve().parent

DEFAULT_USER_AGENT = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)


class ConfigError(RuntimeError):
    """Bad or missing configuration."""


def _bool(value: str | None, default: bool = False) -> bool:
    if value is None or value == "":
        return default
    return value.strip().lower() in {"1", "true", "yes", "y", "on"}


def _int(value: Any, default: int) -> int:
    try:
        return int(str(value).strip())
    except (TypeError, ValueError):
        return default


def _float(value: Any, default: float) -> float:
    try:
        return float(str(value).strip())
    except (TypeError, ValueError):
        return default


@dataclass
class SiteConfig:
    """One site from ``sites.yaml``."""

    key: str
    label: str
    base_url: str
    aliases: list[str] = field(default_factory=list)
    requires_login: bool = False
    login_optional: bool = False
    requires_iran_ip: bool = False
    login_url: str = ""
    profile_url: str = ""
    login_markers: list[str] = field(default_factory=list)
    proxy: str = ""
    proxy_env: str = ""
    listing_pages: list[str] = field(default_factory=list)
    pagination: str = "{path}page/{page}/"
    persons_listing: str = ""
    item_path_regex: str = ""
    skip_path_regex: str = ""
    gateway_quality: dict[str, int] = field(default_factory=dict)
    trailer_search: bool = True
    sitemap_url: str = "/sitemap.xml"
    counters: dict[str, int] = field(default_factory=dict)

    def __post_init__(self) -> None:
        self.base_url = self.base_url.rstrip("/")
        self.login_url = (self.login_url or f"{self.base_url}/").format(base=self.base_url)
        self.profile_url = (self.profile_url or f"{self.base_url}/").format(base=self.base_url)
        self.aliases = [alias.lower().removeprefix("www.") for alias in self.aliases]
        self.login_markers = [str(m).strip().lower() for m in (self.login_markers or []) if str(m).strip()]
        self.gateway_quality = {str(k): int(v) for k, v in (self.gateway_quality or {}).items()}

    def absolute(self, path: str) -> str:
        return f"{self.base_url}{path if path.startswith('/') else '/' + path}"

    def canonical(self, url: str) -> str:
        """Rewrite alias domains to the current base URL."""
        from urllib.parse import urlparse

        parsed = urlparse(url)
        host = parsed.netloc.lower().removeprefix("www.")
        if host in self.aliases or host == urlparse(self.base_url).netloc.lower().removeprefix("www."):
            base = urlparse(self.base_url)
            return parsed._replace(scheme=base.scheme, netloc=base.netloc).geturl()
        return url


@dataclass
class Settings:
    """Runtime settings for one process."""

    # --- paths -------------------------------------------------------
    root: Path = field(default_factory=lambda: PROJECT_ROOT)
    catalog_dir: Path | None = None
    state_dir: Path | None = None
    sites_file: Path | None = None
    plugins_dir: Path | None = None

    # --- sites -------------------------------------------------------
    sites: dict[str, SiteConfig] = field(default_factory=dict)
    only_sites: list[str] = field(default_factory=list)

    # --- credentials ------------------------------------------------
    f2m_username: str = ""
    f2m_password: str = ""

    # --- http -------------------------------------------------------
    delay_min: float = 1.2
    delay_max: float = 2.8
    max_retries: int = 4
    timeout: float = 40.0
    user_agent: str = DEFAULT_USER_AGENT
    proxy: str = ""

    # --- crawl limits -----------------------------------------------
    max_pages: int = 0          # 0 = all pages
    per_site: int = 0           # 0 = unlimited (pilot uses 25)
    since_hours: int = 0
    budget_hours: float = 0.0
    max_items: int = 0
    # صف کامل: هر دسته چند URL برداشته شود و هر آیتم ناموفق چند بار تلاش شود.
    fetch_batch: int = 100
    max_item_attempts: int = 3
    # اجرای بی‌وقفه: بعد از هر دور دوباره از ابتدا اسکرپ می‌کند تا کاربر متوقف کند.
    continuous: bool = False
    cycle_sleep_s: float = 15.0
    cycle_images: int = 0      # 0 = تا خالی شدن صف
    cycle_trailers: int = 0    # 0 = تا خالی شدن صف
    fetch_workers: int = 1     # هر منبع یک worker موازی
    image_workers: int = 8
    trailer_workers: int = 4
    lease_seconds: int = 900
    # فقط متادیتا و لینک‌ها (بدون دانلود پوستر/بنر/تریلر) برای ایندکس سریع کل سایت.
    metadata_only: bool = False

    # --- media ------------------------------------------------------
    skip_trailers: bool = False
    trailers_movies_only: bool = False
    fetch_srt: bool = False
    allow_ytdlp: bool = False
    ytdlp_bin: str = ""
    tmdb_api_key: str = ""
    tmdb_proxy: str = ""       # پراکسی لوکال فقط برای TMDB و تریلرهای embed
    tmdb_enabled: bool = True
    trailer_max_mb: int = 300
    trailer_max_duration_s: int = 300
    trailer_target_mb: int = 8
    # قانون تریلر: خروجی حداکثر 480p و کمتر از این حجم؛ زیر این حجم دست نخورد.
    trailer_max_output_mb: float = 20.0
    ffmpeg_bin: str = "ffmpeg"
    ffprobe_bin: str = "ffprobe"

    # --- misc -------------------------------------------------------
    save_html: bool = False
    verbose: bool = False
    captcha_retries: int = 5
    captcha_mode: str = "local"
    captcha_timeout: float = 300.0
    captcha_open: bool = True
    # نوتیف ویندوز + صدا وقتی کد امنیتی لازم است.
    captcha_notify: bool = True
    dry_run: bool = False
    refresh_title_id: str = ""
    refresh_url: str = ""

    # ------------------------------------------------------------------
    @property
    def db_path(self) -> Path:
        return (self.catalog_dir or self.root / "catalog") / "catalog.sqlite3"

    @property
    def catalog(self) -> Path:
        return self.catalog_dir or self.root / "catalog"

    @property
    def state(self) -> Path:
        return self.state_dir or self.root / "state"

    @property
    def media_dir(self) -> Path:
        return self.catalog / "media"

    def media_subdir(self, kind: str) -> Path:
        return self.media_dir / kind

    @property
    def log_path(self) -> Path:
        return self.state / "logs" / "catalog.log"

    @property
    def cookies_path(self) -> Path:
        return self.state / "cookies.json"

    @property
    def captcha_path(self) -> Path:
        return self.state / "captcha.png"

    def site(self, key: str) -> SiteConfig:
        if key not in self.sites:
            raise ConfigError(f"unknown site '{key}' (known: {', '.join(self.sites)})")
        return self.sites[key]

    def active_sites(self) -> list[SiteConfig]:
        keys = self.only_sites or list(self.sites)
        return [self.site(key) for key in keys]

    def apply_site_env(self) -> "Settings":
        """Per-site proxy overrides from env (CATALOG_PROXY_<SITE> or site.proxy_env)."""
        env = os.environ
        for key, site in self.sites.items():
            value = env.get(f"CATALOG_PROXY_{key.upper()}", "").strip()
            if site.proxy_env:
                value = env.get(site.proxy_env, "").strip() or value
            site.proxy = value or (site.proxy or "").strip()
        return self

    def credentials_for(self, site_key: str) -> tuple[str, str]:
        """Read credentials from env only; never hard-code or log them."""
        if site_key == "f2m" and (self.f2m_username or self.f2m_password):
            return self.f2m_username, self.f2m_password
        prefix = site_key.upper()
        prefixes = ["FILM2MEDIA", prefix] if site_key == "f2m" else [prefix]
        for name in prefixes:
            username = os.environ.get(f"{name}_USERNAME", "")
            password = os.environ.get(f"{name}_PASSWORD", "")
            if username or password:
                return username, password
        return (
            getattr(self, f"{site_key}_username", ""),
            getattr(self, f"{site_key}_password", ""),
        )

    def has_credentials(self, site_key: str) -> bool:
        username, password = self.credentials_for(site_key)
        return bool(username.strip() and password)

    def ensure_dirs(self) -> "Settings":
        for folder in (
            self.catalog,
            self.state,
            self.state / "logs",
            self.media_dir / "posters",
            self.media_dir / "banners",
            self.media_dir / "people",
            self.media_dir / "trailers",
            self.state / "captcha",
        ):
            folder.mkdir(parents=True, exist_ok=True)
        return self

    # ------------------------------------------------------------------
    @classmethod
    def from_env(cls) -> "Settings":
        try:
            from dotenv import load_dotenv

            load_dotenv(PROJECT_ROOT / ".env")
            load_dotenv(PACKAGE_DIR / ".env")
        except Exception:  # pragma: no cover - dotenv optional
            pass
        env = os.environ
        settings = cls()
        settings.root = Path(env.get("CATALOG_ROOT", str(PROJECT_ROOT))).expanduser()
        if env.get("CATALOG_DIR"):
            settings.catalog_dir = Path(env["CATALOG_DIR"]).expanduser()
        if env.get("STATE_DIR"):
            settings.state_dir = Path(env["STATE_DIR"]).expanduser()
        settings.sites_file = Path(env.get("CATALOG_SITES", str(PACKAGE_DIR / "sites.yaml")))
        settings.f2m_username = env.get("FILM2MEDIA_USERNAME") or env.get(
            "F2M_USERNAME", settings.f2m_username
        )
        settings.f2m_password = env.get("FILM2MEDIA_PASSWORD") or env.get(
            "F2M_PASSWORD", settings.f2m_password
        )
        settings.delay_min = _float(env.get("CATALOG_DELAY_MIN"), settings.delay_min)
        settings.delay_max = _float(env.get("CATALOG_DELAY_MAX"), settings.delay_max)
        settings.max_retries = _int(env.get("CATALOG_MAX_RETRIES"), settings.max_retries)
        settings.timeout = _float(env.get("CATALOG_TIMEOUT"), settings.timeout)
        settings.proxy = env.get("CATALOG_PROXY", settings.proxy)
        settings.tmdb_proxy = env.get("CATALOG_TMDB_PROXY", settings.tmdb_proxy)
        settings.tmdb_api_key = env.get("TMDB_API_KEY", settings.tmdb_api_key)
        settings.ytdlp_bin = env.get("YTDLP_PATH", settings.ytdlp_bin)
        settings.ffmpeg_bin = env.get("FFMPEG_BIN", settings.ffmpeg_bin)
        settings.ffprobe_bin = env.get("FFPROBE_BIN", settings.ffprobe_bin)
        settings.verbose = _bool(env.get("CATALOG_VERBOSE"), settings.verbose)
        settings.captcha_notify = _bool(env.get("CATALOG_CAPTCHA_NOTIFY"), settings.captcha_notify)
        settings.load_sites()
        settings.load_plugins()
        return settings

    # ------------------------------------------------------------------
    def load_sites(self) -> "Settings":
        """Read sites.yaml (defaults applied to every site)."""
        path = Path(self.sites_file or PACKAGE_DIR / "sites.yaml")
        try:
            import yaml
        except ImportError as exc:  # pragma: no cover
            raise ConfigError("PyYAML is required: pip install pyyaml") from exc
        if not path.exists():
            raise ConfigError(f"sites file not found: {path}")
        data = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
        defaults = data.get("defaults") or {}
        for option in ("delay_min", "delay_max", "max_retries", "timeout",
                       "trailer_max_mb", "trailer_max_duration_s"):
            if option in defaults:
                setattr(self, option, type(getattr(self, option))(defaults[option]))
        self.timeout = float(self.timeout)

        loaded: dict[str, SiteConfig] = {}
        for key, raw in (data.get("sites") or {}).items():
            config = dict(raw or {})
            config.pop("counters", None)
            loaded[key] = SiteConfig(key=key, **config)
        self.sites = loaded
        self.apply_site_env()
        return self

    def load_plugins(self) -> "Settings":
        """Register manually imported scrapers (Python or YAML/JSON plugins)."""
        from .plugins import load_plugins

        load_plugins(self)
        self.apply_site_env()
        return self

    # ------------------------------------------------------------------
    def apply_cli(self, args: Any) -> "Settings":
        """Apply argparse namespace values (only the ones that were set)."""
        for attr in (
            "max_pages", "per_site", "since_hours", "budget_hours", "max_items",
            "skip_trailers", "trailers_movies_only", "fetch_srt", "allow_ytdlp",
            "save_html", "verbose", "dry_run", "proxy", "refresh_title_id", "refresh_url",
            "metadata_only", "continuous", "cycle_sleep_s", "cycle_images", "cycle_trailers",
            "tmdb_api_key", "tmdb_proxy", "ytdlp_bin", "tmdb_enabled",
            "trailer_workers", "image_workers",
        ):
            value = getattr(args, attr, None)
            if value not in (None, "", False):
                setattr(self, attr, value)
        plugins_dir = getattr(args, "plugins_dir", None)
        if plugins_dir:
            self.plugins_dir = Path(plugins_dir).expanduser()
        if getattr(args, "sites", None):
            self.only_sites = [part.strip() for part in str(args.sites).split(",") if part.strip()]
        return self

    def describe(self) -> dict[str, Any]:
        return {
            "catalog_dir": str(self.catalog),
            "state_dir": str(self.state),
            "db": str(self.db_path),
            "sites": [site.key for site in self.active_sites()],
            "delay": [self.delay_min, self.delay_max],
            "per_site": self.per_site,
            "skip_trailers": self.skip_trailers,
            "continuous": self.continuous,
            "tmdb": bool(self.tmdb_api_key),
            "tmdb_proxy": self.tmdb_proxy,
        }
