#!/usr/bin/env python3
"""Non-destructive media storage consistency audit for EXOBOX.

Reads the catalog database in read-only mode and inspects media files.
It never deletes, moves, repairs or creates files/records.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sqlite3
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

TEMP_SUFFIXES = (".part", ".tmp", ".ytdl", ".partial")
MEDIA_DIRS = ("posters", "banners", "people", "trailers")


def _normalize_ref(value: Any) -> str:
    return str(value or "").strip().replace("\\", "/")


def _invalid_ref_reason(rel: str) -> str:
    if not rel:
        return "empty"
    if rel.startswith(("/", "//")) or re.match(r"^[A-Za-z]:", rel):
        return "absolute_path"
    parts = [part for part in rel.split("/") if part not in ("", ".")]
    if any(part == ".." for part in parts):
        return "path_traversal"
    if not rel.startswith("media/"):
        return "outside_media_dir"
    return ""


def _is_temp_name(name: str) -> bool:
    low = name.lower()
    if low.endswith(TEMP_SUFFIXES):
        return True
    if ".part" in low or ".tmp" in low:
        return True
    if name.startswith(".") and low.endswith((".mp4", ".webp", ".jpg", ".png")):
        return True
    if name.startswith("catalog-"):
        return True
    return False


def _connect_ro(db_path: Path) -> sqlite3.Connection:
    uri = f"file:{db_path.as_posix()}?mode=ro"
    conn = sqlite3.connect(uri, uri=True, timeout=10)
    conn.row_factory = sqlite3.Row
    return conn


def _table_exists(conn: sqlite3.Connection, table: str) -> bool:
    return conn.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (table,)).fetchone() is not None


def audit_media(db_path: Path, storage_dir: Path, sample_limit: int = 50) -> dict[str, Any]:
    db_path = Path(db_path)
    storage_dir = Path(storage_dir)
    sample_limit = max(1, int(sample_limit))
    samples: dict[str, list[Any]] = {
        "missing_files": [], "empty_files": [], "invalid_paths": [],
        "orphan_files": [], "temp_files": [], "ok_without_file": [],
        "duplicate_asset_sources": [], "shared_file_paths": [],
        "trailer_duplicate_titles": [],
    }
    counts: Counter[str] = Counter()
    referenced: set[str] = set()
    path_refs: dict[str, list[str]] = defaultdict(list)
    connected = storage_dir.is_dir()
    skipped: list[str] = []

    if not connected:
        skipped.extend(["missing_files", "empty_files", "orphan_files", "temp_files"])

    conn = _connect_ro(db_path)
    try:
        rows: list[dict[str, Any]] = []
        if _table_exists(conn, "assets"):
            for row in conn.execute("SELECT * FROM assets"):
                item = dict(row)
                item["_table"] = "asset"
                item["_owner"] = item.get("title_id") or item.get("person_id") or ""
                rows.append(item)
        if _table_exists(conn, "trailers"):
            for row in conn.execute("SELECT * FROM trailers"):
                item = dict(row)
                item["_table"] = "trailer"
                item["_owner"] = item.get("title_id") or ""
                rows.append(item)
    finally:
        conn.close()

    asset_sources: Counter[tuple[Any, ...]] = Counter()
    trailer_ok: Counter[str] = Counter()
    ok_without_file_seen: set[tuple[str, str]] = set()

    def add_sample(key: str, value: Any) -> None:
        if len(samples[key]) < sample_limit:
            samples[key].append(value)

    for row in rows:
        table = row["_table"]
        status = str(row.get("status") or "")
        raw_path = row.get("file_path")
        rel = _normalize_ref(raw_path)
        owner = row.get("_owner") or ""
        prefix = "assets" if table == "asset" else "trailers"
        counts[f"{prefix}_total"] += 1
        if table == "asset":
            if status == "ok":
                counts["assets_ok"] += 1
            key = (owner, row.get("kind"), row.get("source_url"))
            if row.get("source_url"):
                asset_sources[key] += 1
        else:
            if status == "ok":
                counts["trailers_ok"] += 1
                if owner:
                    trailer_ok[owner] += 1

        ref_id = f"{table}:{row.get('id')}"

        if rel:
            counts[f"{prefix}_with_file"] += 1
            reason = _invalid_ref_reason(rel)
            if reason:
                counts["invalid_paths"] += 1
                add_sample("invalid_paths", {
                    "ref": ref_id, "owner": owner, "file_path": raw_path,
                    "reason": reason, "status": status,
                })
                continue
            referenced.add(rel)
            path_refs[rel].append(ref_id)
        elif status == "ok":
            counts["ok_without_file"] += 1
            if (table, owner) not in ok_without_file_seen:
                ok_without_file_seen.add((table, owner))
                add_sample("ok_without_file", {
                    "ref": ref_id, "owner": owner, "kind": row.get("kind"),
                    "status": status,
                })

        if rel and not _invalid_ref_reason(rel) and connected:
            target = storage_dir / rel
            try:
                exists = target.is_file()
                size = target.stat().st_size if exists else -1
            except OSError as exc:
                exists, size = False, -1
                add_sample("missing_files", {
                    "ref": ref_id, "owner": owner, "file_path": rel,
                    "reason": f"stat_error: {exc}",
                })
            else:
                if not exists:
                    counts["missing_files"] += 1
                    add_sample("missing_files", {
                        "ref": ref_id, "owner": owner, "file_path": rel,
                        "status": status,
                    })
                elif size == 0:
                    counts["empty_files"] += 1
                    add_sample("empty_files", {
                        "ref": ref_id, "owner": owner, "file_path": rel,
                        "status": status,
                    })

    for key, number in asset_sources.items():
        if number > 1:
            counts["duplicate_asset_sources"] += 1
            add_sample("duplicate_asset_sources", {
                "owner": key[0], "kind": key[1], "source_url": key[2], "rows": number,
            })
    for rel, refs in path_refs.items():
        if len(refs) > 1:
            counts["shared_file_paths"] += 1
            add_sample("shared_file_paths", {"file_path": rel, "rows": len(refs), "refs": refs})
    for owner, number in trailer_ok.items():
        if number > 1:
            counts["trailer_duplicate_titles"] += 1
            add_sample("trailer_duplicate_titles", {"title_id": owner, "ok_trailers": number})

    counts["referenced_files"] = len(referenced)
    if connected:
        media_root = storage_dir / "media"
        if media_root.is_dir():
            for dirpath, _dirnames, filenames in os.walk(media_root):
                for name in filenames:
                    path = Path(dirpath) / name
                    try:
                        rel = path.relative_to(storage_dir).as_posix()
                    except ValueError:
                        continue
                    counts["disk_files"] += 1
                    if _is_temp_name(name):
                        counts["temp_files"] += 1
                        add_sample("temp_files", {"file_path": rel})
                    elif rel not in referenced:
                        counts["orphan_files"] += 1
                        add_sample("orphan_files", {"file_path": rel})
        else:
            skipped.append("disk_scan: media directory not found")

    order = [
        "assets_total", "assets_with_file", "assets_ok", "trailers_total",
        "trailers_with_file", "trailers_ok", "referenced_files", "disk_files",
        "missing_files", "empty_files", "invalid_paths", "orphan_files", "temp_files",
        "ok_without_file", "duplicate_asset_sources", "shared_file_paths",
        "trailer_duplicate_titles",
    ]
    return {
        "db": str(db_path),
        "storage_dir": str(storage_dir),
        "storage_connected": connected,
        "read_only": True,
        "checks_skipped": skipped,
        "references_preserved": True,
        "counts": {name: int(counts[name]) for name in order},
        "samples": samples,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Non-destructive media consistency audit")
    parser.add_argument("--db", required=True, help="Path to catalog.sqlite3 (opened read-only)")
    parser.add_argument("--storage-dir", default="",
                        help="Catalog storage root that contains media/ (default: DB folder)")
    parser.add_argument("--json", action="store_true", help="Print JSON report")
    parser.add_argument("--sample-limit", type=int, default=50)
    args = parser.parse_args(argv)
    db_path = Path(args.db)
    if not db_path.is_file():
        print(f"database not found: {db_path}", file=sys.stderr)
        return 2
    storage_dir = Path(args.storage_dir) if args.storage_dir else db_path.parent
    try:
        report = audit_media(db_path, storage_dir, args.sample_limit)
    except sqlite3.Error as exc:
        print(f"database error: {exc}", file=sys.stderr)
        return 2
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print(f"DB: {report['db']}")
        print(f"Storage: {report['storage_dir']} (connected={report['storage_connected']})")
        for name, value in report["counts"].items():
            print(f"{name}: {value}")
        if report["checks_skipped"]:
            print("skipped: " + ", ".join(report["checks_skipped"]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
