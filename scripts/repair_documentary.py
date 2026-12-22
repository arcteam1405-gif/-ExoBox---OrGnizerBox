"""Repair wrong ``is_documentary`` flags using genre evidence only.

Dry-run by default. ``--apply`` first writes a native SQLite backup next to the
target database, then updates only ``titles.is_documentary`` for rows whose
stored ``genres`` list clearly contains (or does not contain) the genre
"مستند". Rows without a usable genre list are listed for review and never
changed. No page text is read or downloaded.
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

from catalog_scraper.metadata import is_documentary_genres  # noqa: E402


def _genres(row: sqlite3.Row) -> list[str]:
    raw = row["genres"]
    if not raw:
        return []
    try:
        data = json.loads(raw)
    except (TypeError, json.JSONDecodeError):
        return []
    if isinstance(data, dict):
        data = [data]
    if not isinstance(data, list):
        return []
    out: list[str] = []
    for item in data:
        if isinstance(item, dict):
            item = item.get("fa") or item.get("name") or ""
        text = str(item).strip()
        if text:
            out.append(text)
    return out


def native_backup(db_path: Path, backup_dir: Path) -> Path:
    backup_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    target = backup_dir / f"{db_path.stem}_before_documentary_{stamp}{db_path.suffix}"
    src = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        src.execute("PRAGMA query_only=ON")
        dst = sqlite3.connect(target)
        try:
            src.backup(dst)
        finally:
            dst.close()
    finally:
        src.close()
    return target


def inspect(db_path: Path) -> tuple[list[dict], list[dict]]:
    if not db_path.exists():
        raise SystemExit(f"database not found: {db_path}")
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        conn.execute("PRAGMA query_only=ON")
        fixes: list[dict] = []
        review: list[dict] = []
        for row in conn.execute(
            "SELECT id, title_fa, title_en, genres, is_documentary FROM titles ORDER BY id"
        ):
            genres = _genres(row)
            current = int(row["is_documentary"] or 0)
            if not genres:
                if current:
                    review.append({
                        "id": row["id"], "title": row["title_en"] or row["title_fa"],
                        "current": current, "reason": "genre list empty",
                    })
                continue
            wanted = is_documentary_genres(genres)
            if wanted != current:
                fixes.append({
                    "id": row["id"], "title": row["title_en"] or row["title_fa"],
                    "current": current, "wanted": wanted,
                    "genres": genres,
                })
        return fixes, review
    finally:
        conn.close()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", default=str(ROOT / "catalog" / "catalog.sqlite3"))
    parser.add_argument("--apply", action="store_true",
                        help="write fixes (creates a native backup first)")
    parser.add_argument("--backup-dir", default=str(ROOT / "docs" / "qa" / "backups"))
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    db_path = Path(args.db).expanduser().resolve()
    fixes, review = inspect(db_path)
    payload = {"db": str(db_path), "mode": "apply" if args.apply else "dry-run",
               "fixes": fixes, "review": review, "backup": None}

    if args.apply and fixes:
        backup = native_backup(db_path, Path(args.backup_dir).expanduser().resolve())
        payload["backup"] = str(backup)
        conn = sqlite3.connect(db_path)
        try:
            with conn:
                for item in fixes:
                    conn.execute(
                        "UPDATE titles SET is_documentary = ? WHERE id = ?",
                        (int(item["wanted"]), item["id"]),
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
            print(f"  fix {item['id']}: {item['current']} -> {item['wanted']} "
                  f"({item['title']}) genres={item['genres']}")
        for item in review:
            print(f"  review {item['id']}: {item['title']} ({item['reason']})")
        if payload["backup"]:
            print(f"backup: {payload['backup']}")
        elif not args.apply:
            print("dry-run only; rerun with --apply to write")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
