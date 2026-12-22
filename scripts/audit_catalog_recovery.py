"""Reproduce the read-only catalog recovery audit without opening Store."""
import argparse
import csv
import json
import os
import re
import sqlite3
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import unquote, urlsplit


def has_values(value):
    try:
        return isinstance(values := json.loads(value or "[]"), list) and bool(values)
    except (ValueError, TypeError):
        return False


def public_name(url):
    try:
        parsed = urlsplit(url or "")
        return parsed.hostname or "", unquote(parsed.path.rsplit("/", 1)[-1])
    except ValueError:
        return "", ""


def audit(conn, media_root):
    def rows(sql):
        return conn.execute(sql).fetchall()

    def exists(path):
        if not path:
            return False
        try:
            file = media_root / path
            return file.is_file() and file.stat().st_size > 0
        except OSError:
            return False

    titles = {r["id"]: r for r in rows("SELECT * FROM titles")}
    sources = defaultdict(set)
    pages = defaultdict(set)
    page_owners = defaultdict(set)
    trailers = defaultdict(list)
    assets = defaultdict(list)
    roles = defaultdict(set)
    warnings = defaultdict(set)
    conflicts = []
    focus = "f332e207-6e79-5570-a811-823bdc395626"
    focus_details = {"sources": [], "trailers": [], "review": []}
    for r in rows("SELECT * FROM sources"):
        sources[r["title_id"]].add(r["site"])
        pages[r["title_id"]].add(r["url"])
        page_owners[r["url"]].add(r["title_id"])
        if r["title_id"] == focus:
            focus_details["sources"].append([r["site"], public_name(r["url"])[0], r["item_status"]])
    for r in rows("SELECT title_id,role_type FROM title_people"):
        roles[r["title_id"]].add(r["role_type"])
    for r in rows("SELECT title_id,category,status FROM content_warnings"):
        if r["status"] in ("present", "absent", "none", "verified", "confirmed"):
            warnings[r["title_id"]].add(r["category"])
    path_owners = defaultdict(set)
    file_status = Counter()
    duplicate_keys = Counter()
    valid_disk = defaultdict(set)
    source_mismatch = Counter()
    candidate_hosts = Counter()
    for table, by_title in (("assets", assets), ("trailers", trailers)):
        for r in rows(f"SELECT * FROM {table}"):
            tid, status, path = r["title_id"], r["status"], r["file_path"]
            kind = r["kind"] if table == "assets" else "trailer"
            by_title[tid].append(r)
            file_status[f"{kind}_{status}"] += 1
            duplicate_keys[(tid, kind, r["source_url"] or "")] += 1
            if path:
                path_owners[os.path.normcase(os.path.abspath(media_root / path))].add((tid, kind))
            if status == "ok" or table == "trailers" and status == "oversize":
                if exists(path):
                    file_status[f"{kind}_on_disk_rows"] += 1
                    valid_disk[tid].add(kind)
                else:
                    file_status["missing_registered_files"] += 1
            if table != "trailers" or tid not in titles:
                continue
            host, basename = public_name(r["source_url"])
            if host and status in ("pending", "failed", "unverified"):
                candidate_hosts[(status, host)] += 1
            if r["source_page"] and r["source_page"] not in pages[tid]:
                source_mismatch[tid] += 1
                conflicts.append((tid, "source_page_unmatched", "", host, ""))
                for owner in page_owners.get(r["source_page"], ()):
                    conflicts.append((tid, "source_page_owned_by_other_title", titles[tid]["year"] or "", host, owner))
            canonical = titles[tid]
            year_match = re.search(r"(?<!\d)((?:19|20)\d{2})[ ._-]+(?:trailer|trailar|teaser|fragman)\b",
                                   basename, re.IGNORECASE)
            file_year = int(year_match[1]) if year_match else None
            if file_year and canonical["year"] and file_year != canonical["year"]:
                conflicts.append((tid, "trailer_filename_year_hint", canonical["year"], host, file_year))
            if tid == focus:
                focus_details["trailers"].append([host, file_year, status, r["kind"],
                                                  public_name(r["source_page"])[0], r["error_kind"]])
    for r in rows("SELECT title_a,title_b,reason FROM review_queue"):
        conflicts.append((r["title_a"], "existing_review_queue", "", "", ""))
        if focus in (r["title_a"], r["title_b"]):
            focus_details["review"].append(r["title_b"])
    for col in ("imdb_id", "tmdb_id"):
        groups = defaultdict(list)
        for tid, r in titles.items():
            if r[col]:
                groups[(r["type"] if col == "tmdb_id" else "", r[col])].append(tid)
        for (_, external), matching in groups.items():
            if len(matching) > 1:
                for tid in matching:
                    conflicts.append((tid, f"duplicate_{col}", titles[tid]["year"], "", external))
    missing, combinations, flags, computed_sources, old_sources = (Counter() for _ in range(5))
    old_complete = {r["id"] for r in rows("SELECT id FROM v_catalog WHERE is_complete=1")}
    open_errors = defaultdict(set)
    for r in rows("SELECT title_id,stage FROM errors WHERE status='open'"):
        open_errors[r["title_id"]].add(r["stage"])
        flags["open_errors"] += 1
    for tid, r in titles.items():
        candidates = [tr for tr in trailers[tid] if tr["source_url"]]
        old_absence = any(tr["status"] == "none" for tr in trailers[tid])
        absence = not candidates and any(tr["status"] == "none" and tr["kind"] == "none"
                                         and tr["error"] == "no trailer exists" for tr in trailers[tid])
        metadata = {
            "english_title": bool((r["title_en_norm"] or "").strip() and (r["title_en"] or "").strip()),
            "year": bool(r["year"]),
            "synopsis": any((r[key] or "").strip() for key in ("synopsis_short", "synopsis_full")),
            "imdb_rating": isinstance(r["imdb_rating"], (float, int)) and 0 < r["imdb_rating"] <= 10,
            "genres": has_values(r["genres"]),
            "countries": has_values(r["countries"]),
        }
        media = {kind: kind in valid_disk[tid] for kind in ("poster", "banner", "trailer")}
        optional = {
            "persian_title": bool((r["title_fa"] or "").strip()),
            "english_display_title": bool((r["title_en"] or "").strip()),
            "normalized_title_column": bool((r["title_en_norm"] or "").strip()),
            "imdb_id": bool(r["imdb_id"]), "tmdb_id": bool(r["tmdb_id"]),
            "languages": has_values(r["languages"]), "runtime": bool(r["runtime_min"]),
            "directors": has_values(r["directors"]) or "director" in roles[tid],
            "actors": "actor" in roles[tid], "age_rating": bool(r["age_rating_norm"]),
            "content_warnings": bool(warnings[tid]), "source_associations": bool(sources[tid]),
        }
        for field, present in (metadata | media | optional).items():
            missing[field] += not present
        required = metadata | media | {"trailer": media["trailer"] or absence}
        gaps = [k for k, ready in required.items() if not ready]
        combinations["+".join(gaps) or "complete"] += 1
        flags["missing_multiple_required"] += len(gaps) > 1
        flags["complete_metadata_incomplete_media"] += all(metadata.values()) and not all(required[k] for k in media)
        flags["complete_media_incomplete_metadata"] += all(required[k] for k in media) and not all(metadata.values())
        flags["no_trailer_candidate"] += not candidates
        flags["failed_trailer_candidates"] += any(tr["status"] == "failed" for tr in candidates)
        flags["alternative_trailer_candidates"] += len({tr["source_url"] for tr in candidates}) > 1
        flags["registered_validated_trailer_on_disk"] += media["trailer"]
        flags["oversize_validated_trailer_on_disk"] += any(
            tr["status"] == "oversize" and exists(tr["file_path"]) for tr in candidates)
        flags["stale_open_media_errors"] += bool(open_errors[tid] & valid_disk[tid])
        flags["legacy_absence"] += old_absence
        flags["explicit_absence"] += absence
        flags["f2m_zard_intersection"] += {"f2m", "zard"} <= sources[tid]
        flags["outside_f2m_zard"] += not ({"f2m", "zard"} & sources[tid])
        flags["outside_with_source"] += bool(sources[tid]) and not ({"f2m", "zard"} & sources[tid])
        if not ({"f2m", "zard"} & sources[tid]):
            flags["outside_sites:" + ("+".join(sorted(sources[tid])) or "none")] += 1
        flags["legacy_needing_repair"] += (any(a["status"] != "ok" for a in assets[tid])
                                          or any(tr["status"] in ("pending", "failed") for tr in trailers[tid]))
        flags["trailer_only_with_candidate"] += gaps == ["trailer"] and bool(candidates)
        flags["trailer_only_with_pending_candidate"] += gaps == ["trailer"] and any(
            tr["status"] == "pending" for tr in candidates)
        flags["trailer_only_with_eligible_pending_candidate"] += gaps == ["trailer"] and any(
            tr["status"] == "pending" and tr["error_kind"] != "permanent"
            and (not tr["source_page"] or tr["source_page"] in pages[tid]) for tr in candidates)
        flags["with_local_poster"] += media["poster"]
        flags["with_local_banner"] += media["banner"]
        if tid in old_complete:
            old_sources.update(sources[tid])
        if not gaps:
            computed_sources.update(sources[tid])
    if focus in titles:
        focus_details["canonical"] = {k: titles[focus][k] for k in
                                      ("title_en", "year", "type", "imdb_id", "tmdb_id")}
    registered_repair = conn.execute(
        "SELECT COUNT(*) FROM ("
        "SELECT a.title_id FROM assets a WHERE a.title_id IS NOT NULL AND a.status IN ('pending','failed','missing','unverified','downloading') "
        "AND NOT EXISTS (SELECT 1 FROM assets o WHERE o.title_id=a.title_id AND o.kind=a.kind "
        "AND o.status='ok' AND COALESCE(o.file_path,'') <> '') "
        "UNION SELECT tr.title_id FROM trailers tr WHERE tr.status IN ('pending','failed','missing','unverified','downloading') "
        "AND NOT EXISTS (SELECT 1 FROM trailers o WHERE o.title_id=tr.title_id AND o.status IN ('ok','oversize') "
        "AND COALESCE(o.file_path,'') <> ''))"
    ).fetchone()[0]
    flags["new_registered_repair_candidates"] = registered_repair
    result = {
        "status": "PARTIALLY VERIFIED",
        "snapshot_utc": datetime.now(timezone.utc).isoformat(),
        "sqlite": sqlite3.sqlite_version,
        "schema": conn.execute("SELECT value FROM meta WHERE key='schema_version'").fetchone()[0],
        "titles": len(titles),
        "source_titles": Counter(site for sites in sources.values() for site in sites),
        "discovery": {f"{r[0]}:{r[1]}": r[2] for r in rows(
            "SELECT site,status,count(*) FROM items_state GROUP BY site,status")},
        "legacy_complete": len(old_complete), "legacy_complete_by_source": old_sources,
        "disk_backed_complete_by_source": computed_sources,
        "missing_fields": missing, "missing_required_combinations": combinations, "counts": flags,
        "only_missing_required": {field: combinations[field] for field in ("trailer", "poster", "banner", "imdb_rating")},
        "media_rows": file_status,
        "duplicate_media_candidate_rows": sum(n - 1 for n in duplicate_keys.values()),
        "shared_physical_paths": sum(len(owners) > 1 for owners in path_owners.values()),
        "source_page_mismatch_titles": len(source_mismatch),
        "trailer_host_candidates": {f"{status}:{host}": n for (status, host), n in candidate_hosts.items()},
        "focus_title": focus_details,
    }
    return result, sorted(set(conflicts))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro", uri=True) as conn:
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA query_only=ON")
        conn.execute("BEGIN")
        result, conflicts = audit(conn, args.database.resolve().parent)
    (args.output / "CATALOG_RECOVERY_DRY_RUN.json").write_text(
        json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    with (args.output / "CATALOG_IDENTITY_CONFLICTS.csv").open("w", newline="", encoding="utf-8-sig") as file:
        writer = csv.writer(file)
        writer.writerow(("title_id", "evidence", "canonical_year", "host", "observed_value"))
        writer.writerows(conflicts)


if __name__ == "__main__":
    main()
