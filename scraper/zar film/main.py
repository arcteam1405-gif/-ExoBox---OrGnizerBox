"""Command line entry point. Defaults to a small bounded run."""
import argparse
import json
import math
from pathlib import Path
import sqlite3
import sys
import zipfile

from media import media_queue
from network import Reader, StopRun, crawl, discover
from storage import Store, import_zip


def options(args):
    p = argparse.ArgumentParser(description="Zarfilm — EXOBOX catalog companion")
    p.add_argument("--out", type=Path, default=Path("output"), help="isolated catalog folder")
    sub = p.add_subparsers(dest="action", required=True)
    sub.add_parser("offline", help="import saved pages and images without network").add_argument("archive", type=Path)
    sub.add_parser("report", help="export SQLite records and counts")
    sub.add_parser("audit", help="validate saved files and flag missing items")
    for action in ("discover", "crawl", "media", "tmdb"):
        parser = sub.add_parser(action)
        parser.add_argument("--kind", choices=("movie", "series", "both"), default="both")
        if action != "discover":
            limit = parser.add_mutually_exclusive_group()
            limit.add_argument("--limit", type=int, default=5, help="maximum titles (default 5)")
            limit.add_argument("--all", action="store_true", help="process the whole eligible queue")
            parser.add_argument("--retry", action="store_true", help="include previous errors")
        if action != "tmdb":
            parser.add_argument("--delay", type=float, default=3, help="seconds between requests (minimum 2)")
        if action in ("discover", "crawl"):
            parser.add_argument("--refresh", action="store_true", help="reread unchanged sitemap files too")
        if action in ("crawl", "media"):
            parser.add_argument("--login", action="store_true", help="interactive sign-in in a temporary browser")
        if action == "crawl":
            parser.add_argument("--metadata-only", action="store_true", help="save URLs only during this run")
    opt = p.parse_args(args)
    if getattr(opt, "limit", 1) < 1:
        p.error("--limit must be positive")
    if hasattr(opt, "delay") and (not math.isfinite(opt.delay) or opt.delay < 2):
        p.error("choose --delay of at least two seconds")
    return opt


def run(store, opt):
    if opt.action == "offline":
        print(import_zip(store, opt.archive))
        return
    if opt.action == "report":
        return
    if opt.action == "audit":
        store.audit()
        return
    if opt.action == "discover":
        limit = 0
    else:
        limit = -1 if opt.all else opt.limit
    if opt.action == "tmdb":
        from tmdb import run as enrich
        enrich(store, opt.kind, limit, opt.retry)
        return
    reader = Reader(opt.delay)
    try:
        reader.read_policy()
        if getattr(opt, "login", False):
            reader.login()
        if opt.action == "discover":
            discover(store, reader, opt.kind, opt.refresh)
        elif opt.action == "crawl":
            crawl(store, reader, opt.kind, limit, opt.retry, opt.refresh, not opt.metadata_only)
            if opt.all and not opt.metadata_only:
                # A previous run might have stopped after committing a title but before saving its assets.
                media_queue(store, reader, opt.kind, -1, False)
        else:
            media_queue(store, reader, opt.kind, limit, opt.retry)
    finally:
        reader.close()


def main(args=None):
    opt = options(args)
    store = Store(opt.out)
    code = 0
    try:
        run(store, opt)
    except KeyboardInterrupt:
        print("\nPaused. Progress is saved.", file=sys.stderr)
        code = 130
    except StopRun as exc:
        print("Stopped:", str(exc), file=sys.stderr)
        code = 2
    except (OSError, ValueError, EOFError, sqlite3.Error, zipfile.BadZipFile) as exc:
        print("Error:", type(exc).__name__, file=sys.stderr)
        code = 1
    finally:
        try:
            summary = store.export()
            print(json.dumps(summary, ensure_ascii=False, indent=2))
            if summary["sitemaps"].get("failed") or summary["queue"].get("failed"):
                print("There are unresolved entries. See maps and queue in SQLite.", file=sys.stderr)
        finally:
            store.close()
    return code


if __name__ == "__main__":
    sys.exit(main())
