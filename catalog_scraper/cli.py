"""Command line interface (M9).

Examples
--------
python -m catalog_scraper preflight
python -m catalog_scraper login
python -m catalog_scraper pilot --per-site 25
python -m catalog_scraper discover --sites f2m
python -m catalog_scraper run-all --budget-hours 4
python -m catalog_scraper refresh --title-id <uuid>
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from urllib.parse import urlparse

from . import qa
from .config import ConfigError, Settings
from .http import GeoBlocked
from .integrity import acquire_engine_lock, release_engine_lock
from .runner import Runner
from .store import Store
from .utils import filename_norm, setup_logging

PHASES = ("preflight", "login", "pilot", "discover", "fetch", "media", "export",
          "run-all", "incremental", "refresh", "import-url", "report", "matchtest", "plugins",
          "repair", "repair-metadata", "storage", "lookup")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="catalog_scraper",
        description="Offline catalog scraper for Film2Media and ZardFilm",
    )
    parser.add_argument("phase", choices=PHASES, help="which phase to run")
    parser.add_argument("--sites", help="comma separated: f2m,zard (default: all)")
    parser.add_argument("--max-pages", type=int, help="max listing pages per section")
    parser.add_argument("--max-items", dest="max_items", type=int, help="max items per repair run")
    parser.add_argument("--continuous", action="store_true",
                        help="keep crawling and downloading in an endless loop until stopped")
    parser.add_argument("--cycle-sleep", dest="cycle_sleep_s", type=float,
                        help="seconds to wait between continuous cycles")
    parser.add_argument("--cycle-images", dest="cycle_images", type=int,
                        help="max images per continuous cycle")
    parser.add_argument("--cycle-trailers", dest="cycle_trailers", type=int,
                        help="max trailers per continuous cycle")
    parser.add_argument("--per-site", type=int, help="max items per site (pilot)")
    parser.add_argument("--since", dest="since_hours", type=int, help="incremental window (hours)")
    parser.add_argument("--budget-hours", type=float, help="stop cleanly after N hours")
    parser.add_argument("--skip-trailers", action="store_true", help="do not fetch trailers")
    parser.add_argument("--metadata-only", action="store_true",
                        help="index metadata and links only (no image/trailer downloads)")
    parser.add_argument("--trailers-movies-only", action="store_true",
                        help="fetch trailers for movies only")
    parser.add_argument("--fetch-srt", action="store_true", help="download subtitle files too")
    parser.add_argument("--allow-ytdlp", action="store_true", help="use yt-dlp for embed trailers")
    parser.add_argument("--save-html", action="store_true", help="keep raw HTML (pilot debug)")
    parser.add_argument("--captcha-mode", choices=("local", "file"), default="local",
                        help="local = open image + stdin, file = wait for state/captcha/code.txt")
    parser.add_argument("--title-id", dest="refresh_title_id", help="refresh a single title")
    parser.add_argument("--url", dest="refresh_url", help="refresh a single page URL")
    parser.add_argument("--plugins-dir", help="folder with imported scraper plugins")
    parser.add_argument("--json", action="store_true", help="machine readable output (plugins phase)")
    parser.add_argument("--catalog-dir", help="output folder (default: ./catalog)")
    parser.add_argument("--state-dir", help="state folder (default: ./state)")
    parser.add_argument("--proxy", help="http proxy for the whole run")
    parser.add_argument("--tmdb-key", dest="tmdb_api_key", help="TMDB API key (from app settings)")
    parser.add_argument("--tmdb-proxy", dest="tmdb_proxy",
                        help="local HTTP proxy used only by TMDB and embed trailers")
    parser.add_argument("--ytdlp", dest="ytdlp_bin", help="path to yt-dlp executable")
    parser.add_argument("--no-tmdb", dest="tmdb_enabled", action="store_false", default=None,
                        help="disable TMDB enrichment")
    parser.add_argument("--trailer-workers", dest="trailer_workers", type=int)
    parser.add_argument("--image-workers", dest="image_workers", type=int)
    parser.add_argument("--dry-run", action="store_true", help="parse only, no media")
    parser.add_argument("-v", "--verbose", action="store_true")
    return parser


def _settings(args: argparse.Namespace) -> Settings:
    settings = Settings.from_env().apply_cli(args)
    if args.catalog_dir:
        settings.catalog_dir = Path(args.catalog_dir).expanduser()
    if args.state_dir:
        settings.state_dir = Path(args.state_dir).expanduser()
    if args.plugins_dir:
        settings.plugins_dir = Path(args.plugins_dir).expanduser()
        settings.load_plugins()
    settings.captcha_mode = args.captcha_mode
    settings.dry_run = bool(args.dry_run)
    if args.metadata_only:
        settings.metadata_only = True
        settings.skip_trailers = True
    if args.dry_run:
        settings.skip_trailers = True
    return settings.ensure_dirs()


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        settings = _settings(args)
    except ConfigError as exc:
        print(f"config error: {exc}", file=sys.stderr)
        return 2
    lock = acquire_engine_lock(settings.state)
    if lock is None:
        print("another catalog engine is already running for this state folder",
              file=sys.stderr)
        return 4
    try:
        return _run(args, settings)
    finally:
        release_engine_lock(lock)


def _run(args: argparse.Namespace, settings: Settings) -> int:
    logger = setup_logging(settings.log_path, verbose=args.verbose)
    logger.info("catalog scraper: phase=%s settings=%s", args.phase,
                json.dumps(settings.describe(), ensure_ascii=False))

    if args.phase == "report":
        store = Store(settings, logger)
        report = qa.build_report(store, settings, logger)
        store.export_manifest(settings.catalog / "manifest.json")
        print(json.dumps(report["stats"], ensure_ascii=False, indent=2))
        print(json.dumps(report["coverage"], ensure_ascii=False, indent=2)[:2000])
        store.close()
        return 0

    if args.phase == "matchtest":
        return _matchtest(settings, logger)

    if args.phase == "storage":
        store = Store(settings, logger)
        report = store.storage_report()
        store.close()
        if args.json:
            print(json.dumps(report, ensure_ascii=False))
        else:
            print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0

    if args.phase == "lookup":
        store = Store(settings, logger)
        target = args.refresh_url or args.refresh_title_id or ""
        found = store.match_url(target) if target else None
        store.close()
        if args.json:
            print(json.dumps(found or {"matched": False}, ensure_ascii=False))
        else:
            if not found:
                print("پیدا نشد.")
            else:
                print(json.dumps(found, ensure_ascii=False, indent=2)[:4000])
        return 0 if found else 1

    if args.phase == "plugins":
        from .plugins import load_plugins

        report = [item.as_dict() for item in load_plugins(settings, logger)]
        if args.json:
            print(json.dumps(report, ensure_ascii=False))
        else:
            if not report:
                print("هیچ افزونه‌ای پیدا نشد.")
            for item in report:
                state = "OK" if item["ok"] else "ERROR"
                print(f"[{state}] {item['key'] or item['path']} ({item['format']}) "
                      f"{item['label']} {item['error']}")
        return 0 if all(item["ok"] for item in report) else 1

    runner = Runner(settings, logger, captcha_mode=args.captcha_mode)
    runner.logger.info("catalog: %s", settings.catalog)
    try:
        if args.phase == "preflight":
            print(json.dumps(runner.preflight(), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "login":
            print(json.dumps(runner.login_all(), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "pilot":
            result = runner.run_all(pilot=True)
            print(json.dumps(result, ensure_ascii=False, indent=2)[:4000])
        elif args.phase in ("run-all", "incremental"):
            if args.phase == "incremental" and not settings.since_hours:
                settings.since_hours = 24
            result = runner.run_all()
            print(json.dumps(result, ensure_ascii=False, indent=2)[:4000])
        elif args.phase == "discover":
            print(json.dumps(runner.discover(), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "fetch":
            print(json.dumps(runner.fetch(), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "media":
            print(json.dumps(runner.media(), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "export":
            print(json.dumps(runner.export(), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "refresh":
            print(json.dumps(_refresh(runner, settings), ensure_ascii=False, indent=2))
            runner.close()
        elif args.phase == "import-url":
            if not args.refresh_url:
                print(json.dumps({"ok": False, "error": "give --url"}, ensure_ascii=False))
                runner.close()
                return 2
            try:
                result = runner.import_url(args.refresh_url)
            except Exception as exc:
                runner.logger.error("import-url failed: %s", exc)
                print(json.dumps({"ok": False, "error": str(exc)[:400]}, ensure_ascii=False))
                runner.close()
                return 1
            if args.json:
                print("IMPORT_RESULT=" + json.dumps(result, ensure_ascii=False, default=str))
            else:
                print(json.dumps(result, ensure_ascii=False, indent=2, default=str))
            runner.close()
        elif args.phase == "repair":
            result = runner.repair(
                metadata_pass=True,
                media_pass=not settings.metadata_only and not settings.dry_run,
                merge_people=True,
                limit=settings.max_items,
            )
            print(json.dumps(result, ensure_ascii=False)[:4000])
        elif args.phase == "repair-metadata":
            # فقط بازسازی ژانر/انیمه/انیمیشن از داده‌های خود دیتابیس، بدون شبکه.
            result = runner.repair_metadata()
            print(json.dumps(result, ensure_ascii=False))
            runner.close()
    except GeoBlocked as exc:
        logger.error("GEO_BLOCKED: %s", exc)
        runner.close()
        return 3
    except KeyboardInterrupt:
        logger.warning("stopped by user")
        runner.close()
        return 130
    return 0


def _refresh(runner: Runner, settings: Settings) -> dict:
    store = runner.store
    targets: list[tuple[str, str]] = []
    if settings.refresh_title_id:
        rows = store.conn.execute(
            "SELECT site, url FROM sources WHERE title_id = ?",
            (settings.refresh_title_id,)).fetchall()
        targets = [(row["site"], row["url"]) for row in rows]
    elif settings.refresh_url:
        host = urlparse(settings.refresh_url).netloc.lower().removeprefix("www.")
        site = next((key for key, cfg in settings.sites.items()
                     if host and (host == urlparse(cfg.base_url).netloc.lower().removeprefix("www.")
                                  or host in cfg.aliases)), "f2m")
        targets = [(site, settings.refresh_url)]
    if not targets:
        return {"error": "give --title-id or --url"}
    out = []
    for site_key, url in targets:
        site = settings.site(site_key)
        runner.ensure_login(site)
        result = runner._fetch_one(site, url)
        out.append({"site": site_key, "url": url, "title_en": result.get("title_en")})
    return {"refreshed": out}


def _matchtest(settings: Settings, logger) -> int:
    store = Store(settings, logger)
    samples = [
        "Verity.2026.1080p.WEB-DL.Farsi.Dubbed.Film2Media.mkv",
        "Sense.and.Sensibility.2026.720p.WEB-DL.Farsi.Sub.Film2Media.mkv",
        "Young.and.Hungry.S01E01.720p.WEB-DL.PaHe.Farsi.Sub.Film2Media.mkv",
        "Young.and.Hungry.S02E05.1080p.Farsi.Sub.Film2Media.mkv",
        "Wildwood.2026.480p.WEB-DL.Farsi.Dubbed.Film2Media.mp4",
        "Sword.and.Silence.S01E09.1080p.WEB-DL.Farsi.Sub.Film2Media.mkv",
        "Drummer.Boy.2026.720p.ZF.mkv",
        "Dunkerque.2017.720p.BluRay.Farsi.Sub.Film2Media.mkv",
        "The.Last.of.Us.S02E03.720p.WEB-DL.Farsi.Dubbed.Film2Media.mkv",
        "clayface-2026.720p.WEB-DL.ZF.mp4",
    ]
    start = time.perf_counter()
    matched = 0
    for name in samples:
        norm = filename_norm(name)
        row = store.match_link(norm)
        matched += 1 if row else 0
        print(f"{'HIT ' if row else 'MISS'} {name}  ->  {norm}"
              + (f"  (title={row['title_en']})" if row else ""))
    elapsed_ms = (time.perf_counter() - start) * 1000
    print(f"\n{matched}/{len(samples)} matched in {elapsed_ms:.1f} ms "
          f"({elapsed_ms / len(samples):.2f} ms/file)")
    store.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
