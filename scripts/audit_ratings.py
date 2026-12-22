"""Read-only audit of suspicious IMDb ratings in a catalog database.

Flags:
- out_of_range: rating <= 0 or > 10
- excessive_precision: more than one decimal place (e.g. 9.51)
- site_score_mismatch: user_rating_pct/10 differs from imdb_rating by > 1.5
  (informational: the site score is a user satisfaction percentage, not IMDb)
- missing: title has a source but no IMDb rating

Never writes to the database. Works on the local copy or a read-only path.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def audit(db_path: Path) -> dict:
    if not db_path.exists():
        raise SystemExit(f"database not found: {db_path}")
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        conn.execute("PRAGMA query_only=ON")
        rows = list(conn.execute(
            "SELECT t.id, t.title_fa, t.title_en, t.imdb_rating, t.user_rating_pct, t.like_pct, "
            "COALESCE(src.c, 0) AS sources FROM titles t "
            "LEFT JOIN (SELECT title_id, COUNT(*) AS c FROM sources GROUP BY title_id) src "
            "ON src.title_id = t.id ORDER BY t.id"
        ))
    finally:
        conn.close()

    out: dict[str, list[dict]] = {
        "out_of_range": [], "excessive_precision": [],
        "site_score_mismatch": [], "missing": [],
    }
    for row in rows:
        rating = row["imdb_rating"]
        name = row["title_en"] or row["title_fa"] or row["id"]
        if rating is None:
            if row["sources"]:
                out["missing"].append({"id": row["id"], "title": name})
            continue
        if not (0 < float(rating) <= 10):
            out["out_of_range"].append({"id": row["id"], "title": name, "imdb_rating": rating})
            continue
        if round(float(rating), 1) != float(rating):
            out["excessive_precision"].append({"id": row["id"], "title": name, "imdb_rating": rating})
        pct = row["user_rating_pct"]
        if pct is not None and abs(float(pct) / 10.0 - float(rating)) > 1.5:
            out["site_score_mismatch"].append({
                "id": row["id"], "title": name, "imdb_rating": rating,
                "user_rating_pct": pct,
            })
    return {"db": str(db_path), "titles_checked": len(rows), "findings": out}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", default=str(ROOT / "catalog" / "catalog.sqlite3"))
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--fail-on-suspicious", action="store_true")
    args = parser.parse_args(argv)
    report = audit(Path(args.db).expanduser().resolve())
    findings = report["findings"]
    total = sum(len(items) for items in findings.values())
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print(f"db: {report['db']}")
        print(f"titles checked: {report['titles_checked']}  findings: {total}")
        for kind, items in findings.items():
            print(f"  {kind}: {len(items)}")
            for item in items[:50]:
                print(f"    {item}")
    if args.fail_on_suspicious and total:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
