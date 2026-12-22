"""Non-destructive duplicate audit for a catalog SQLite database.

Usage:
    python scripts/audit_duplicates.py --db path/to/catalog.sqlite3 \
        --json docs/qa/duplicate_audit.json

The database is opened read-only. No row, file, or media item is changed.
Every candidate pair gets one classification:
  confirmed_duplicate, high_confidence, ambiguous, conflicting_identity,
  legitimate_separate.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from catalog_scraper.utils import normalize_search_compact, normalize_search_text  # noqa: E402

CLASSIFICATIONS = (
    "confirmed_duplicate",
    "high_confidence",
    "ambiguous",
    "conflicting_identity",
    "legitimate_separate",
)


def _tokens(text: str) -> set[str]:
    return {t for t in normalize_search_text(text).split() if t}


def _title_row(conn: sqlite3.Connection, row: sqlite3.Row, *,
               counts: dict[str, int] | None = None,
               sources: list[dict[str, str]] | None = None,
               local_refs: list[str] | None = None) -> dict[str, Any]:
    title_id = row["id"]
    if counts is None:
        counts = {}
        for table in ("sources", "versions", "links", "assets", "trailers"):
            counts[table] = int(conn.execute(
                f"SELECT COUNT(*) FROM {table} WHERE title_id = ?", (title_id,)).fetchone()[0])
        counts["subtitles"] = int(conn.execute(
            "SELECT COUNT(*) FROM subtitles WHERE title_id = ?", (title_id,)).fetchone()[0])
        counts["local_media_refs"] = int(conn.execute(
            "SELECT COUNT(*) FROM assets WHERE title_id = ? AND COALESCE(file_path,'') <> ''",
            (title_id,)).fetchone()[0]) + int(conn.execute(
            "SELECT COUNT(*) FROM trailers WHERE title_id = ? AND COALESCE(file_path,'') <> ''",
            (title_id,)).fetchone()[0])
        sources = [dict(r) for r in conn.execute(
            "SELECT site, url FROM sources WHERE title_id = ? ORDER BY site, url",
            (title_id,)).fetchall()]
        local_refs = [r[0] for r in conn.execute(
            "SELECT file_path FROM assets WHERE title_id = ? AND COALESCE(file_path,'') <> '' "
            "UNION SELECT file_path FROM trailers WHERE title_id = ? "
            "AND COALESCE(file_path,'') <> '' UNION SELECT local_path FROM subtitles "
            "WHERE title_id = ? AND COALESCE(local_path,'') <> '' ORDER BY 1",
            (title_id, title_id, title_id)).fetchall()]
    counts = dict(counts)
    counts["local_media_refs"] = len(local_refs or [])
    return {
        "id": title_id,
        "type": row["type"],
        "title_fa": row["title_fa"] or "",
        "title_en": row["title_en"] or "",
        "year": row["year"],
        "imdb_id": (row["imdb_id"] or "").strip(),
        "tmdb_id": str(row["tmdb_id"] or "").strip(),
        "title_en_norm": row["title_en_norm"] or "",
        "norm": normalize_search_text(row["title_en"] or row["title_fa"] or ""),
        "compact": normalize_search_compact(row["title_en"] or row["title_fa"] or ""),
        "fa_norm": normalize_search_compact(row["title_fa"] or ""),
        "tokens": sorted(_tokens(row["title_en"] or row["title_fa"] or "")),
        "completeness": float(row["completeness"] or 0),
        "first_seen": row["first_seen"] or "",
        "sources": sources or [],
        "local_media_refs": local_refs or [],
        "counts": counts,
        "richness": counts["sources"] * 10 + counts["versions"] * 3 + counts["links"]
        + counts["assets"] * 2 + counts["trailers"] * 2 + float(row["completeness"] or 0) / 100,
    }


def _name_match(a: dict[str, Any], b: dict[str, Any]) -> tuple[str, list[str]]:
    """Return ('strong'|'weak'|'none', evidence)."""
    evidence: list[str] = []
    if a["norm"] and a["norm"] == b["norm"]:
        evidence.append("normalized name equal")
    if a["fa_norm"] and a["fa_norm"] == b["fa_norm"]:
        evidence.append("Persian name equal")
    if a["compact"] and a["compact"] == b["compact"]:
        evidence.append("compact name equal")
    if not evidence:
        ta, tb = set(a["tokens"]), set(b["tokens"])
        if ta and tb:
            jaccard = len(ta & tb) / len(ta | tb)
            if jaccard >= 0.8:
                evidence.append(f"token overlap {jaccard:.2f}")
                return ("strong", evidence)
            if jaccard >= 0.5:
                evidence.append(f"partial token overlap {jaccard:.2f}")
                return ("weak", evidence)
        short, long_ = sorted((a["compact"], b["compact"]), key=len)
        if len(short) >= 4 and short in long_:
            # A contained name is partial similarity only; it cannot prove
            # identity or a verified-id conflict without stronger evidence.
            evidence.append("name containment")
            return ("weak", evidence)
        return ("none", [])
    return ("strong", evidence)


def _suggest_keep(a: dict[str, Any], b: dict[str, Any]) -> tuple[dict[str, Any], dict[str, Any]]:
    def score(item: dict[str, Any]) -> tuple:
        return (
            item["richness"],
            1 if item["imdb_id"] else 0,
            1 if item["year"] else 0,
            -len(item["norm"]),
            item["first_seen"] or "zzzz",
            item["id"],
        )
    if score(a) >= score(b):
        return a, b
    return b, a


def classify_pair(a: dict[str, Any], b: dict[str, Any]) -> dict[str, Any] | None:
    match, evidence = _name_match(a, b)
    matching_evidence = list(evidence)
    conflicting_evidence: list[str] = []
    imdb_a, imdb_b = a["imdb_id"].lower(), b["imdb_id"].lower()
    tmdb_a, tmdb_b = a["tmdb_id"].lower(), b["tmdb_id"].lower()
    same_imdb = bool(imdb_a and imdb_a == imdb_b)
    same_tmdb = bool(tmdb_a and tmdb_a == tmdb_b)
    conflict_imdb = bool(imdb_a and imdb_b and imdb_a != imdb_b)
    conflict_tmdb = bool(tmdb_a and tmdb_b and tmdb_a != tmdb_b)
    if imdb_a and imdb_b and relative_conflict(imdb_a, imdb_b):
        conflict_imdb = True
    if tmdb_a and tmdb_b and relative_conflict(tmdb_a, tmdb_b):
        conflict_tmdb = True
    if same_imdb:
        matching_evidence.append("same IMDb id")
    if same_tmdb:
        matching_evidence.append("same TMDB id")
    if conflict_imdb:
        conflicting_evidence.append("conflicting IMDb id")
    if conflict_tmdb:
        conflicting_evidence.append("conflicting TMDB id")
    if a["type"] != b["type"]:
        conflicting_evidence.append(f"type differs: {a['type']} vs {b['type']}")
    if a["year"] and b["year"]:
        diff = abs(int(a["year"]) - int(b["year"]))
        if diff == 0:
            matching_evidence.append("same year")
        elif diff == 1:
            conflicting_evidence.append("year differs by 1")
        else:
            conflicting_evidence.append(f"year differs by {diff}")
    evidence = matching_evidence + conflicting_evidence

    # Different external ids alone (with unrelated names) are not a duplicate
    # candidate. Conflicting ids matter only when the names are similar, while
    # a shared verified id is enough even when names differ.
    if match == "none" and not (same_imdb or same_tmdb):
        return None

    has_ext_ids = bool(imdb_a or imdb_b or tmdb_a or tmdb_b)
    years_known = bool(a["year"] and b["year"])
    year_diff = abs(int(a["year"]) - int(b["year"])) if years_known else None
    years_compatible = (not years_known) or year_diff <= 1
    same_external_id = same_imdb or same_tmdb

    classification = "ambiguous"
    reason = ""
    if a["type"] != b["type"] and (match == "strong" or same_external_id):
        classification = "conflicting_identity"
        reason = "movie and series cannot share one title row"
    elif same_external_id and years_known and year_diff >= 2:
        classification = "conflicting_identity"
        reason = "same verified external id but incompatible years; needs review"
    elif years_known and year_diff >= 2 and match != "none":
        classification = "legitimate_separate"
        reason = "different years with same/similar name (remake or separate work)"
    elif (conflict_imdb or conflict_tmdb) and match == "strong":
        classification = "conflicting_identity"
        reason = "different verified external ids for the same name/year"
    elif same_external_id and a["type"] == b["type"] and years_compatible:
        classification = "confirmed_duplicate"
        reason = "same verified external id and compatible type/year"
    elif match == "strong" and a["type"] == b["type"] and years_known and year_diff == 0:
        classification = "high_confidence" if not same_external_id else "confirmed_duplicate"
        reason = "same name, type and year" + (
            " with matching verified id" if same_external_id else " (no matching external id)")
    elif match == "strong" and a["type"] == b["type"] and not years_known:
        classification = "ambiguous"
        reason = "similar name without year evidence; similar names alone are not enough"
    elif match == "strong" and a["type"] == b["type"] and years_known and year_diff == 1:
        classification = "ambiguous"
        reason = "name match with one-year difference; needs manual verification"
    else:
        classification = "ambiguous"
        reason = "weak similarity without strong identity evidence" if not has_ext_ids else \
            "similar name and incomplete identity evidence"

    keep, merge = _suggest_keep(a, b)
    if classification in ("confirmed_duplicate", "high_confidence"):
        action = "eligible_for_merge_after_manual_review"
        proposal = "dry_run_merge_check_then_manual_apply"
    elif classification == "conflicting_identity":
        action = "keep_separate_fix_or_review"
        proposal = "keep_separate_review_conflict"
    elif classification == "legitimate_separate":
        action = "keep_separate"
        proposal = "keep_separate_no_action"
    else:
        action = "keep_separate_manual_review"
        proposal = "keep_separate_manual_review"

    def side(item: dict[str, Any]) -> dict[str, Any]:
        return {
            "id": item["id"], "title_en": item["title_en"],
            "title_fa": item["title_fa"], "year": item["year"],
            "type": item["type"], "imdb_id": item["imdb_id"],
            "tmdb_id": item["tmdb_id"], "sources": item.get("sources") or [],
            "local_media_refs": item.get("local_media_refs") or [],
            "counts": item["counts"],
        }

    return {
        "classification": classification,
        "reason": reason,
        "matching_evidence": matching_evidence,
        "conflicting_evidence": conflicting_evidence,
        "evidence": evidence,
        "a": side(a),
        "b": side(b),
        "suggested_keep": keep["id"],
        "suggested_merge": merge["id"],
        "recommended_action": action,
        "proposed_operation": proposal,
    }


def relative_conflict(a: str, b: str) -> bool:
    """A non-empty verified id differs (ids are compared case-insensitively)."""
    return bool(a and b and a.strip().lower() != b.strip().lower())


def audit_database(db_path: Path, *, limit: int = 500,
                   check_integrity: bool = True) -> dict[str, Any]:
    started = time.time()
    uri = f"file:{db_path.as_posix()}?mode=ro"
    conn = sqlite3.connect(uri, uri=True)
    conn.row_factory = sqlite3.Row
    try:
        integrity = (conn.execute("PRAGMA integrity_check").fetchone()[0]
                     if check_integrity else "skipped")
        fk = [tuple(row) for row in conn.execute("PRAGMA foreign_key_check")]
        rows = [dict(r) for r in conn.execute("SELECT * FROM titles ORDER BY id")]
        # Batch child counts/sources/local refs once instead of N+1 per-title queries.
        counts_by_table: dict[str, dict[str, int]] = {}
        sources_by_title: dict[str, list[dict[str, str]]] = {}
        local_refs_by_title: dict[str, set[str]] = {}
        for table in ("sources", "versions", "links", "assets", "trailers", "subtitles"):
            try:
                counts_by_table[table] = {
                    r[0]: int(r[1]) for r in conn.execute(
                        f"SELECT title_id, COUNT(*) FROM {table} "
                        "WHERE title_id IS NOT NULL AND title_id <> '' GROUP BY title_id")
                }
            except sqlite3.OperationalError:
                counts_by_table[table] = {}
        for r in conn.execute(
                "SELECT title_id, site, url FROM sources WHERE title_id IS NOT NULL "
                "AND title_id <> '' ORDER BY title_id, site, url"):
            sources_by_title.setdefault(r[0], []).append({"site": r[1] or "", "url": r[2] or ""})
        try:
            for r in conn.execute(
                    "SELECT title_id, file_path FROM assets WHERE title_id IS NOT NULL "
                    "AND COALESCE(file_path,'') <> ''"):
                local_refs_by_title.setdefault(r[0], set()).add(r[1])
        except sqlite3.OperationalError:
            pass
        try:
            for r in conn.execute(
                    "SELECT title_id, file_path FROM trailers WHERE title_id IS NOT NULL "
                    "AND COALESCE(file_path,'') <> ''"):
                local_refs_by_title.setdefault(r[0], set()).add(r[1])
        except sqlite3.OperationalError:
            pass
        try:
            for r in conn.execute(
                    "SELECT title_id, local_path FROM subtitles WHERE title_id IS NOT NULL "
                    "AND COALESCE(local_path,'') <> ''"):
                local_refs_by_title.setdefault(r[0], set()).add(r[1])
        except sqlite3.OperationalError:
            pass
        titles = []
        for r in rows:
            title_id = r["id"]
            per_counts = {table: counts_by_table.get(table, {}).get(title_id, 0)
                          for table in ("sources", "versions", "links", "assets",
                                        "trailers", "subtitles")}
            refs = sorted(local_refs_by_title.get(title_id, set()))
            titles.append(_title_row(
                conn, r, counts={**per_counts, "local_media_refs": len(refs)},
                sources=sources_by_title.get(title_id, []), local_refs=refs))
        total_titles = len(titles)
        buckets: dict[tuple[str, str], list[int]] = {}

        def add(key: tuple[str, str], idx: int) -> None:
            buckets.setdefault(key, []).append(idx)

        # Document frequency for title tokens: generic words (for example "the"
        # or synthetic fixture prefixes) must not create quadratic buckets.
        token_df: dict[str, int] = {}
        for item in titles:
            for token in {t for t in item["tokens"] if len(t) >= 3}:
                token_df[token] = token_df.get(token, 0) + 1

        for idx, item in enumerate(titles):
            if item["imdb_id"]:
                add(("imdb", item["imdb_id"].lower()), idx)
            if item["tmdb_id"]:
                add(("tmdb", item["tmdb_id"].lower()), idx)
            if item["norm"]:
                add(("norm", item["norm"]), idx)
                add(("compact", item["compact"]), idx)
            if item["fa_norm"]:
                add(("fa", item["fa_norm"]), idx)
            for token in sorted({t for t in item["tokens"] if len(t) >= 3}):
                # Discriminative shared tokens only. Common tokens would add O(n^2)
                # pairs without being reliable identity evidence.
                if 2 <= token_df.get(token, 0) <= 200:
                    add(("token", token), idx)

        pairs: set[tuple[int, int]] = set()
        for key, indices in buckets.items():
            if len(indices) < 2:
                continue
            for i_pos in range(len(indices)):
                for j_pos in range(i_pos + 1, len(indices)):
                    i, j = indices[i_pos], indices[j_pos]
                    if i == j:
                        continue
                    pair = (i, j) if i < j else (j, i)
                    pairs.add(pair)
        candidates: list[dict[str, Any]] = []
        summary = {k: 0 for k in CLASSIFICATIONS}
        # Keep the JSON listing balanced across classifications so that a large
        # number of one class does not hide confirmed/high-confidence examples.
        per_class_cap = max(1, (limit + len(CLASSIFICATIONS) - 1) // len(CLASSIFICATIONS))
        listed: dict[str, int] = {k: 0 for k in CLASSIFICATIONS}
        for i, j in sorted(pairs):
            result = classify_pair(titles[i], titles[j])
            if result is None:
                continue
            cls = result["classification"]
            summary[cls] += 1
            if listed[cls] < per_class_cap and len(candidates) < limit:
                candidates.append(result)
                listed[cls] += 1
        # duplicate groups by shared verified external id (quick summary)
        groups: dict[str, list[str]] = {}
        for item in titles:
            if item["imdb_id"]:
                groups.setdefault("imdb:" + item["imdb_id"].lower(), []).append(item["id"])
            if item["tmdb_id"]:
                groups.setdefault("tmdb:" + item["tmdb_id"].lower(), []).append(item["id"])
        duplicate_groups = [
            {"key": key, "title_ids": ids} for key, ids in sorted(groups.items()) if len(ids) > 1
        ]
        return {
            "dry_run": True,
            "database": str(db_path),
            "generated_at": datetime.now(timezone.utc).isoformat(),
            "integrity_check": integrity,
            "foreign_key_violations": len(fk),
            "total_titles": total_titles,
            "candidate_pairs": sum(summary.values()),
            "listed_candidates": len(candidates),
            "classifications": summary,
            "external_id_duplicate_groups": duplicate_groups,
            "candidates": candidates,
            "elapsed_seconds": round(time.time() - started, 3),
        }
    finally:
        conn.close()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Non-destructive catalog duplicate audit")
    parser.add_argument("--db", required=True, help="path to catalog.sqlite3")
    parser.add_argument("--json", dest="json_out", help="write JSON report to this path")
    parser.add_argument("--limit", type=int, default=500,
                        help="max candidate pairs to list (balanced across classifications)")
    parser.add_argument("--skip-integrity", action="store_true",
                        help="skip full PRAGMA integrity_check (for large live databases)")
    args = parser.parse_args(argv)
    db_path = Path(args.db).expanduser()
    if not db_path.exists():
        raise SystemExit(f"database not found: {db_path}")
    report = audit_database(db_path, limit=args.limit,
                            check_integrity=not args.skip_integrity)
    if args.json_out:
        out = Path(args.json_out).expanduser()
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps({
        "dry_run": True, "database": report["database"],
        "total_titles": report["total_titles"],
        "candidate_pairs": report["candidate_pairs"],
        "listed_candidates": report["listed_candidates"],
        "classifications": report["classifications"],
        "external_id_duplicate_groups": len(report["external_id_duplicate_groups"]),
        "elapsed_seconds": report["elapsed_seconds"],
    }, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
