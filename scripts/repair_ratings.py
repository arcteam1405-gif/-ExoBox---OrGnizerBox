"""Safe repair for confirmed-invalid IMDb ratings.

Dry-run by default. ``--apply`` first writes a native SQLite backup next to the
target database, then clears only ratings outside the valid range
(``rating <= 0`` or ``rating > 10``). Values with excessive precision (for
example a website score stored as 9.51) are reported for review and are never
changed automatically, because a valid IMDb value cannot be inferred without
reliable IMDb evidence. No page is downloaded and no other column is touched.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))


def _connect_readonly(db_path: Path) -> sqlite3.Connection:
    conn = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA query_only=ON")
    return conn


def verify_db(db_path: Path) -> bool:
    """True when the file is a SQLite catalog database with a titles table."""
    if not db_path.exists():
        return False
    conn = _connect_readonly(db_path)
    try:
        row = conn.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name='titles'"
        ).fetchone()
        return row is not None
    finally:
        conn.close()


def native_backup(db_path: Path, backup_dir: Path) -> Path:
    backup_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    target = backup_dir / f"{db_path.stem}_before_ratings_{stamp}{db_path.suffix}"
    src = _connect_readonly(db_path)
    try:
        dst = sqlite3.connect(target)
        try:
            src.backup(dst)
        finally:
            dst.close()
    finally:
        src.close()
    return target


def inspect(db_path: Path) -> tuple[list[dict], list[dict]]:
    if not verify_db(db_path):
        raise SystemExit(f"database not found or not a catalog database: {db_path}")
    conn = _connect_readonly(db_path)
    try:
        fixes: list[dict] = []
        review: list[dict] = []
        for row in conn.execute(
            "SELECT id, title_fa, title_en, imdb_rating, user_rating_pct "
            "FROM titles WHERE imdb_rating IS NOT NULL ORDER BY id"
        ):
            rating = float(row["imdb_rating"])
            name = row["title_en"] or row["title_fa"] or row["id"]
            if not (0 < rating <= 10):
                fixes.append({
                    "id": row["id"], "title": name, "current": rating, "wanted": None,
                    "reason": "out_of_range",
                    "evidence": f"imdb_rating={rating} is outside 0 < r <= 10",
                })
            elif round(rating, 1) != rating:
                review.append({
                    "id": row["id"], "title": name, "imdb_rating": rating,
                    "user_rating_pct": row["user_rating_pct"],
                    "reason": "excessive_precision",
                    "evidence": "more than one decimal place; verify against IMDb",
                })
        return fixes, review
    finally:
        conn.close()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", required=True, help="path to catalog.sqlite3")
    parser.add_argument("--apply", action="store_true",
                        help="clear confirmed out-of-range ratings (creates a native backup first)")
    parser.add_argument("--backup-dir", default=str(ROOT / "docs" / "qa" / "backups"))
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    db_path = Path(args.db).expanduser().resolve()
    fixes, review = inspect(db_path)
    payload: dict = {"db": str(db_path), "mode": "apply" if args.apply else "dry-run",
                     "fixes": fixes, "review": review, "backup": None}

    if args.apply and fixes:
        backup = native_backup(db_path, Path(args.backup_dir).expanduser().resolve())
        payload["backup"] = str(backup)
        conn = sqlite3.connect(db_path)
        try:
            with conn:
                for item in fixes:
                    conn.execute(
                        "UPDATE titles SET imdb_rating = NULL WHERE id = ? AND imdb_rating = ?",
                        (item["id"], item["current"]),
                    )
        finally:
            conn.close()

    if args.json:
        print(json.dumps(payload, ensure_ascii=False, indent=2))
    else:
        print(f"db: {db_path}")
        print(f"mode: {payload['mode']}")
        print(f"fixes: {len(fixes)}  review: {len(review)}")
        for item in fixes:
            print(f"  clear {item['id']}: {item['current']} ({item['title']})")
        for item in review[:100]:
            print(f"  review {item['id']}: {item['imdb_rating']} ({item['title']})")
        if payload["backup"]:
            print(f"backup: {payload['backup']}")
        elif not args.apply:
            print("dry-run only; rerun with --apply to write")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
