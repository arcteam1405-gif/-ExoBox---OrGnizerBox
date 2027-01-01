"""Command line entry point.

اجرا:
    python -m film2media --max-pages 2
    python -m film2media --captcha-code 12345 --dry-run
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from urllib.parse import urlparse

from .auth import LoginError
from .captcha import build_solver
from .compressor import check_environment as check_toolchain
from .config import CredentialsMissing, Settings
from .http_client import HttpClient, RequestsClient
from .scraper import Film2MediaScraper, ScrapeAborted
from .utils import setup_logging


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="python -m film2media",
        description="Film2Media scraper: metadata + images + compressed trailers -> JSON",
        formatter_class=argparse.ArgumentDefaultsHelpFormatter,
    )
    auth = parser.add_argument_group("login")
    auth.add_argument("--username", help="site username (default: env FILM2MEDIA_USERNAME)")
    auth.add_argument("--password", help="site password (default: env FILM2MEDIA_PASSWORD)")
    auth.add_argument("--base-url", help="site base URL")
    auth.add_argument("--login-url", help="login page URL")
    auth.add_argument("--captcha-code", help="solve the first captcha with this code (non-interactive)")
    auth.add_argument("--captcha-file", help="read the captcha code from this file (for automation)")
    auth.add_argument("--no-open-captcha", action="store_true", help="do not open the captcha image")
    auth.add_argument("--captcha-retries", type=int, help="max captcha attempts")

    crawl = parser.add_argument_group("crawling")
    crawl.add_argument("--start-url", help="first listing page")
    crawl.add_argument("--max-pages", type=int, help="max listing pages")
    crawl.add_argument("--max-items", type=int, help="max items to process (0 = all)")
    crawl.add_argument("--min-interval", type=float, help="min seconds between requests")
    crawl.add_argument("--jitter", type=float, help="random extra delay in seconds")
    crawl.add_argument("--retries", type=int, help="HTTP retries per request")
    crawl.add_argument("--timeout", type=float, help="request timeout in seconds")
    crawl.add_argument("--engine", choices=["requests", "playwright"], help="HTTP engine")
    crawl.add_argument("--headless", dest="headless", action="store_true", help="run the browser headless")
    crawl.add_argument("--no-headless", dest="headless", action="store_false", help="show the browser window")
    parser.set_defaults(headless=None)

    output = parser.add_argument_group("output")
    output.add_argument("--output-dir", help="root output folder (default: scraper/output)")
    output.add_argument("--json", help="path of the JSON file (overrides --output-dir + name)")
    output.add_argument("--ffmpeg", help="ffmpeg executable path")
    output.add_argument("--max-height", type=int, help="max trailer height (default 720)")
    output.add_argument("--preset", help="x264 preset (veryfast, fast, ...)")
    output.add_argument("--audio-bitrate", help="AAC bitrate (64k, 96k, ...)")

    behaviour = parser.add_argument_group("behaviour")
    behaviour.add_argument("--force", action="store_true", help="re-download and re-process everything")
    behaviour.add_argument("--retry-failed", action="store_true", help="retry items that failed before")
    behaviour.add_argument("--dry-run", action="store_true", help="parse only, download no media")
    behaviour.add_argument(
        "--update",
        action="store_true",
        help="incremental update: stop when a listing page has no new item",
    )
    behaviour.add_argument(
        "--captcha-wait",
        type=float,
        help="seconds to wait for the captcha code file (default 300)",
    )
    behaviour.add_argument("--check-env", action="store_true", help="check ffmpeg/Playwright and exit")
    behaviour.add_argument("-v", "--verbose", action="store_true", help="debug logging")
    return parser


def apply_args(settings: Settings, args: argparse.Namespace) -> Settings:
    if args.username:
        settings.username = args.username
    if args.password:
        settings.password = args.password
    if args.base_url:
        settings.base_url = args.base_url
        settings.start_url = "{base}/movies"
        settings.login_url = ""
    if args.login_url:
        settings.login_url = args.login_url
    if args.captcha_retries:
        settings.captcha_retries = args.captcha_retries
    if args.start_url:
        settings.start_url = args.start_url
    if args.max_pages is not None:
        settings.max_pages = args.max_pages
    if args.max_items is not None:
        settings.max_items = args.max_items
    if args.min_interval is not None:
        settings.min_request_interval = args.min_interval
    if args.jitter is not None:
        settings.jitter = args.jitter
    if args.retries is not None:
        settings.max_retries = args.retries
    if args.timeout is not None:
        settings.request_timeout = args.timeout
    if args.engine:
        settings.engine = args.engine
    if args.headless is not None:
        settings.headless = args.headless
    if args.output_dir:
        settings.output_dir = Path(args.output_dir).expanduser()
    if args.json:
        settings.library_override = Path(args.json).expanduser()
    if args.ffmpeg:
        settings.ffmpeg_bin = args.ffmpeg
    if args.max_height:
        settings.max_trailer_height = args.max_height
    if args.preset:
        settings.ffmpeg_preset = args.preset
    if args.audio_bitrate:
        settings.audio_bitrate = args.audio_bitrate
    settings.force = args.force
    settings.retry_failed = args.retry_failed
    settings.dry_run = args.dry_run
    settings.update_only_new = args.update
    if args.captcha_wait:
        settings.captcha_wait = args.captcha_wait
    settings.open_captcha_image = not args.no_open_captcha
    return settings.resolve()


def check_environment(settings: Settings, args: argparse.Namespace) -> int:
    env = check_toolchain(settings)
    print("Environment check")
    print(f"  ffmpeg : {'OK' if env['ffmpeg'] else 'MISSING'} {env['version']}")
    print(f"  ffprobe: {'OK' if env['ffprobe'] else 'MISSING'}")
    try:
        import playwright  # noqa: F401

        print("  playwright: installed")
    except ImportError:
        print("  playwright: not installed (optional; needed for --engine playwright)")
    try:
        client: HttpClient = RequestsClient(settings, setup_logging(settings.log_path))
        response = client.get(settings.base_url, allow_auth_form=True)
        print(f"  site   : HTTP {response.status} ({len(response.text)} bytes)")
        base_host = urlparse(settings.base_url).hostname or ""
        final_host = urlparse(response.url).hostname or ""
        if final_host and final_host != base_host:
            print(f"  redirect: {response.url}")
            print(
                "  warning : the site redirects to another host; "
                "the domain may have changed"
            )
        client.close()
    except Exception as exc:
        print(f"  site   : unreachable ({exc})")
        return 1
    return 0


def _force_utf8_console() -> None:
    """جلوگیری از خطای UnicodeEncodeError وقتی خروجی به pipe یا cp1252 می‌رود."""
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8", errors="replace")  # type: ignore[attr-defined]
        except Exception:
            pass


def main(argv: list[str] | None = None) -> int:
    _force_utf8_console()
    parser = build_parser()
    args = parser.parse_args(argv)

    settings = Settings.from_env()
    settings = apply_args(settings, args)
    logger = setup_logging(settings.log_path, verbose=args.verbose)

    if args.check_env:
        return check_environment(settings, args)

    try:
        settings.require_credentials()
    except CredentialsMissing as exc:
        logger.error("%s", exc)
        return 1

    logger.info("Output folder : %s", settings.output_dir)
    logger.info("JSON library : %s", settings.library_path)
    logger.info("Pages        : %s | engine: %s | ffmpeg preset: %s",
                settings.max_pages, settings.engine, settings.ffmpeg_preset)

    solver = build_solver(
        code=args.captcha_code,
        code_file=args.captcha_file or (
            str(settings.captcha_code_path) if args.update else None
        ),
        open_viewer=settings.open_captcha_image,
        wait=settings.captcha_wait,
    )

    scraper = Film2MediaScraper(settings, solver, logger)
    try:
        result = scraper.run()
    except LoginError as exc:
        logger.error("Login failed: %s", exc)
        return 1
    except ScrapeAborted as exc:
        logger.error("Stopped early: %s", exc)
        return 2
    except KeyboardInterrupt:
        logger.warning("Interrupted by user. Progress is saved in %s", settings.library_path)
        return 130

    stats = result["stats"]
    print()
    print("=" * 64)
    print("  نتیجه اجرا / Run summary")
    print("=" * 64)
    print(f"  صفحات        : {stats['pages']}")
    print(f"  آیتم‌های یافت‌شده: {stats['found']}")
    print(f"  پردازش‌شده    : {stats['processed']}")
    print(f"  رد‌شده       : {stats['skipped']}")
    print(f"  ناموفق       : {stats['failed']}")
    print(f"  جدید         : {stats.get('new', 0)}")
    print(f"  عکس‌ها       : {stats['images']}")
    print(f"  تریلرها      : {stats['trailers']}")
    if stats.get("stop_reason"):
        print(f"  دلیل توقف    : {stats['stop_reason']}")
    print(f"  JSON         : {result['json']}")
    print("=" * 64)
    print(json.dumps(result["library"], ensure_ascii=False))
    return 2 if stats.get("stop_reason") else 0


if __name__ == "__main__":
    sys.exit(main())
