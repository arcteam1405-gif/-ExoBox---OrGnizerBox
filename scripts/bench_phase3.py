"""Phase 3.7 benchmark: actual catalog size and isolated performance tests.

Usage:
    python scripts/bench_phase3.py --db path/to/catalog.sqlite3
    python scripts/bench_phase3.py --synth 16000 --json docs/qa/bench_phase3.json

Synthetic mode creates an isolated temp database, bulk-loads titles and links,
benchmarks startup/stats/search/filter/pagination/detail/duplicate detection/
metadata sync/repeated ingestion, records EXPLAIN QUERY PLAN, and compares
new Phase 3 indexes against a copy with those indexes dropped.
"""

from __future__ import annotations

import argparse
import json
import logging
import sqlite3
import statistics
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from catalog_scraper.config import Settings  # noqa: E402
from catalog_scraper.store import Store  # noqa: E402
from scripts.audit_duplicates import audit_database  # noqa: E402

NEW_INDEXES = (
    "idx_titles_imdb", "idx_titles_tmdb", "idx_titles_documentary",
    "idx_titles_age_status", "idx_versions_title", "idx_sources_title",
    "idx_links_title", "idx_subtitles_title",
)


def _time_call(fn, *args, repeats: int = 5, **kwargs) -> dict[str, Any]:
    times = []
    result = None
    for _ in range(repeats):
        start = time.perf_counter()
        result = fn(*args, **kwargs)
        times.append((time.perf_counter() - start) * 1000)
    return {
        "runs_ms": [round(t, 3) for t in times],
        "min_ms": round(min(times), 3),
        "median_ms": round(statistics.median(times), 3),
        "max_ms": round(max(times), 3),
        "result_size": len(result) if isinstance(result, (list, tuple, dict)) else None,
    }


def _seed_synth(store: Store, count: int) -> None:
    conn = store.conn
    genres = json.dumps(["درام", "علمی تخیلی"], ensure_ascii=False)
    now = "2026-01-01T00:00:00Z"
    with conn:
        for i in range(count):
            year = 1980 + (i % 45)
            kind = "series" if i % 4 == 0 else "movie"
            title = f"Sample Title {i:05d}" if i % 3 else f"نمونه عنوان {i:05d}"
            norm = f"sample title {i:05d}" if i % 3 else f"نمونه عنوان {i:05d}"
            tid = f"title-{i:06d}"
            imdb = f"tt{7000000 + i}" if i % 5 == 0 else None
            conn.execute(
                "INSERT INTO titles(id, type, title_en, title_fa, title_en_norm, year, "
                "imdb_id, imdb_rating, genres, countries, synopsis_short, completeness, "
                "is_documentary, age_rating_status, age_rating_norm, has_dub, first_seen, "
                "updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (tid, kind, f"Sample Title {i:05d}", title, norm, year, imdb,
                 round(4 + (i % 60) / 10, 1), genres, json.dumps(["US"]),
                 "Short synopsis text for search filter tests.", (i % 100),
                 1 if i % 13 == 0 else 0, "rated" if i % 2 == 0 else "missing",
                 "PG-13" if i % 2 == 0 else None, i % 2, now, now),
            )
            if i % 2 == 0:
                site = "f2m" if i % 4 == 0 else "zard"
                sid = f"src-{i:06d}"
                conn.execute(
                    "INSERT INTO sources(id, site, title_id, url, slug, last_crawled) "
                    "VALUES(?,?,?,?,?,?)",
                    (sid, site, tid, f"https://{site}.test/item/{i}", f"item-{i}", now),
                )
                vid = f"ver-{i:06d}"
                conn.execute(
                    "INSERT INTO versions(id, title_id, source_id, audio, season, episodes_count, "
                    "quality) VALUES(?,?,?,?,?,?,?)",
                    (vid, tid, sid, "hardsub" if i % 6 else "dubbed_dual",
                     1 if kind == "series" else None, 10 if kind == "series" else None, "720"),
                )
                conn.execute(
                    "INSERT INTO links(id, version_id, title_id, season, episode, quality, "
                    "url_raw, url_canonical, host, ext, filename_norm, status) "
                    "VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                    (f"lnk-{i:06d}-720", vid, tid, 1 if kind == "series" else None,
                     1 if kind == "series" else None, 720,
                     f"https://dl.test/{i}-720.mkv", f"https://dl.test/{i}-720.mkv",
                     "dl.test", "mkv", f"sample title {i} 720", "unverified"),
                )
            if i % 20 == 0:
                conn.execute(
                    "INSERT INTO title_age_ratings(id, title_id, raw_value, normalized, system, "
                    "country, status, source_site, manual, updated_at) "
                    "VALUES(?,?,?,?,?,?,?,?,?,?)",
                    (f"age-{i:06d}", tid, "PG-13", "PG-13", "MPAA", "US", "rated",
                     "f2m", 0, now),
                )


def _plans(store: Store) -> dict[str, list[str]]:
    queries = {
        "q_title_fa": "SELECT id FROM titles t WHERE exo_norm(COALESCE(t.title_fa,'')) LIKE '%وریتی%'",
        "q_title_en": "SELECT id FROM titles t WHERE exo_norm(COALESCE(t.title_en,'')) LIKE '%sample title%'",
        "type_year_sort": "SELECT id FROM titles t WHERE t.type='movie' ORDER BY COALESCE(t.year,0) DESC LIMIT 50",
        "imdb": "SELECT id FROM titles WHERE imdb_id = 'tt7000000' AND type = 'movie'",
        "source_filter": "SELECT id FROM titles t WHERE EXISTS (SELECT 1 FROM sources s WHERE s.title_id=t.id AND s.site='f2m')",
        "page_count": "SELECT COUNT(*) FROM titles t WHERE t.type='series'",
    }
    out = {}
    for name, sql in queries.items():
        rows = store.conn.execute("EXPLAIN QUERY PLAN " + sql).fetchall()
        out[name] = [str(row[-1]) for row in rows]
    return out


def _run_bench(store: Store, *, audit_db: Path, sample_id: str) -> dict[str, Any]:
    timings: dict[str, Any] = {}
    timings["search_q_persian"] = _time_call(store.search_titles, q="وریتی", limit=50,
                                              repeats=5)
    timings["search_q_english"] = _time_call(store.search_titles, q="sample title", limit=50,
                                             repeats=5)
    timings["search_filter_combined"] = _time_call(
        store.search_titles, q="sample title", type="movie", source="f2m",
        sort="year_desc", limit=50, page=2, repeats=5)
    timings["pagination"] = _time_call(store.search_titles, q="sample title", limit=50,
                                       page=5, sort="title_asc", repeats=5)
    timings["legacy_search"] = _time_call(store.search, "وریتی", 20, repeats=5)
    timings["title_detail"] = _time_call(store.title_detail, sample_id, repeats=5)
    timings["stats"] = _time_call(store.stats, repeats=5)
    timings["duplicate_audit"] = _time_call(audit_database, audit_db, repeats=1)
    # metadata sync lookup and repeated ingestion update of same row
    timings["find_title"] = _time_call(store.find_title, "sample title 00001", 1981,
                                       "movie", repeats=5)
    title_payload = {
        "type": "movie", "title_en": "Bench Sync", "title_en_norm": "bench sync",
        "year": 2024, "imdb_id": "tt9000001", "title_fa": "همگام", "genres": ["درام"],
    }
    tid = store.upsert_title(dict(title_payload))

    def repeated():
        for _ in range(10):
            store.upsert_title(dict(title_payload), title_id=tid)

    timings["repeated_ingestion_10x"] = _time_call(repeated, repeats=3)
    timings["plans"] = _plans(store)
    return timings


def benchmark_synthetic(count: int) -> dict[str, Any]:
    with tempfile.TemporaryDirectory(prefix="exobox-bench-") as tmp:
        root = Path(tmp)
        settings = Settings(catalog_dir=root / "catalog", state_dir=root / "state")
        settings.load_sites()
        settings.ensure_dirs()
        logger = logging.getLogger("bench")
        logger.setLevel(logging.CRITICAL)
        started = time.perf_counter()
        store = Store(settings, logger)
        _seed_synth(store, count)
        seed_seconds = round(time.perf_counter() - started, 2)
        db_path = Path(settings.db_path)
        size_bytes = db_path.stat().st_size
        # pick a titled sample id
        sample_row = store.conn.execute(
            "SELECT id FROM titles WHERE title_en = 'Sample Title 00001' LIMIT 1").fetchone()
        sample_id = sample_row["id"] if sample_row else ""
        after = _run_bench(store, audit_db=db_path, sample_id=sample_id)
        store.close()

        # before/after: copy DB and drop Phase 3 indexes, reset stats, measure same queries
        old_path = root / "catalog" / "catalog_no_phase3_indexes.sqlite3"
        src = sqlite3.connect(db_path)
        dst = sqlite3.connect(old_path)
        with src:
            src.backup(dst)
        src.close()
        for index in NEW_INDEXES:
            dst.execute(f"DROP INDEX IF EXISTS {index}")
        dst.commit()
        dst.close()
        settings_old = Settings(catalog_dir=root / "catalog", state_dir=root / "state")
        settings_old.load_sites()
        # point Store at the copied DB path by subclass-free setting override
        store_old = Store.__new__(Store)
        store_old.settings = settings_old
        store_old.logger = logger
        store_old.db_path = old_path
        store_old.conn = sqlite3.connect(old_path, timeout=60, check_same_thread=False)
        store_old.conn.row_factory = sqlite3.Row
        store_old.conn.execute("PRAGMA busy_timeout=60000")
        store_old._tx_depth = 0
        try:
            store_old.conn.execute(
                "SELECT exo_norm('x')")  # functions are registered only in __init__
        except sqlite3.OperationalError:
            # register functions the same way Store.__init__ does
            import unicodedata  # noqa: F401
            from catalog_scraper.utils import normalize_search_compact, normalize_search_text
            store_old.conn.create_function("exo_norm", 1, normalize_search_text,
                                           deterministic=True)
            store_old.conn.create_function("exo_compact", 1, normalize_search_compact,
                                           deterministic=True)
        before = _run_bench(store_old, audit_db=old_path, sample_id=sample_id)
        store_old.conn.close()
        return {
            "synthetic_titles": count,
            "seed_seconds": seed_seconds,
            "db_size_bytes": size_bytes,
            "with_phase3_indexes": after,
            "without_phase3_indexes_before": before,
        }


def benchmark_real(db_path: Path) -> dict[str, Any]:
    settings = Settings(catalog_dir=db_path.parent, state_dir=db_path.parent)
    settings.load_sites()
    logger = logging.getLogger("bench-real")
    logger.setLevel(logging.CRITICAL)
    start = time.perf_counter()
    store = Store(settings, logger)
    open_ms = (time.perf_counter() - start) * 1000
    sample = store.conn.execute("SELECT id FROM titles LIMIT 1").fetchone()
    timings = {
        "open_store_ms": round(open_ms, 3),
        "db_size_bytes": db_path.stat().st_size,
        "titles": store.conn.execute("SELECT COUNT(*) FROM titles").fetchone()[0],
        "stats": _time_call(store.stats, repeats=3),
        "search_titles": _time_call(store.search_titles, q="", limit=50, repeats=3),
        "duplicate_audit": _time_call(audit_database, db_path, repeats=1),
        "plans": _plans(store),
    }
    if sample:
        timings["title_detail"] = _time_call(store.title_detail, sample["id"], repeats=3)
    store.close()
    return timings


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Phase 3 performance benchmark")
    parser.add_argument("--db", help="existing catalog database (READ-ONLY audit; stats run)")
    parser.add_argument("--synth", type=int, default=0, help="synthetic title count")
    parser.add_argument("--json", dest="json_out", help="write JSON result")
    args = parser.parse_args(argv)
    report: dict[str, Any] = {"generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    if args.synth:
        report["synthetic"] = benchmark_synthetic(args.synth)
    if args.db:
        report["real"] = benchmark_real(Path(args.db))
    if not args.synth and not args.db:
        report["synthetic"] = benchmark_synthetic(2000)
    if args.json_out:
        out = Path(args.json_out).expanduser()
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
