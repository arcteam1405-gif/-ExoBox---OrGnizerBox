"""One-time merge of two catalog folders (SQLite + media), with backup.

Usage:
    python scripts/merge_catalog_dbs.py --target "D:\\DOWNBOX\\data" \
        --source "%APPDATA%\\com.cinematec.organizer\\catalog" [--dry-run]

Rules:
- Before any change, both catalog.sqlite3 files are backed up.
- Duplicate titles are matched with Store.find_title (imdb/tmdb id, then
  normalized name + year + type). Existing target data is kept; empty target
  fields are filled from the source.
- Media files are copied from source to target only when the target file does
  not exist; nothing is overwritten or deleted.
- All child rows (sources, versions, links, assets, trailers, people,
  subtitles, items_state) are migrated with the mapped title ids.
"""

from __future__ import annotations

import argparse
import json
import shutil
import sqlite3
import sys
import time
from datetime import datetime
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from catalog_scraper.utils import stable_id  # noqa: E402

JSON_FIELDS = ("aka", "countries", "languages", "genres", "genres_slug", "directors",
               "writers", "studios", "release_dates", "audio_langs", "subtitle_langs",
               "meta_json")


def _is_empty(value: Any) -> bool:
    if value is None:
        return True
    if isinstance(value, str):
        return value.strip() in ("", "[]", "{}", "null")
    return False


def _row_dict(row: sqlite3.Row) -> dict[str, Any]:
    return {key: row[key] for key in row.keys()}


def backup_databases(target: Path, source: Path, backup_root: Path) -> dict[str, str]:
    backup_root.mkdir(parents=True, exist_ok=True)
    out: dict[str, str] = {}
    for name, root in (("target", target), ("source", source)):
        src_db = root / "catalog.sqlite3"
        if not src_db.exists():
            continue
        dst_db = backup_root / f"{name}_catalog.sqlite3"
        src = sqlite3.connect(f"file:{src_db}?mode=ro", uri=True)
        dst = sqlite3.connect(dst_db)
        try:
            src.backup(dst)
        finally:
            dst.close()
            src.close()
        out[name] = str(dst_db)
    return out


class MediaCopier:
    def __init__(self, source_root: Path, target_root: Path, dry_run: bool = False) -> None:
        self.source_root = source_root
        self.target_root = target_root
        self.dry_run = dry_run
        self.copied = 0
        self.copied_bytes = 0
        self.missing = 0

    def copy(self, rel_path: str) -> None:
        rel_path = (rel_path or "").strip().replace("\\", "/")
        if not rel_path:
            return
        src_path = Path(rel_path) if Path(rel_path).is_absolute() else self.source_root / rel_path
        dst_path = Path(rel_path) if Path(rel_path).is_absolute() else self.target_root / rel_path
        if not src_path.exists():
            self.missing += 1
            return
        if dst_path.exists() and dst_path.stat().st_size > 0:
            return
        if self.dry_run:
            self.copied += 1
            try:
                self.copied_bytes += src_path.stat().st_size
            except OSError:
                pass
            return
        dst_path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src_path, dst_path)
        self.copied += 1
        self.copied_bytes += dst_path.stat().st_size


def _insert_or_update_title(conn: sqlite3.Connection, row: dict[str, Any], title_id: str) -> None:
    columns = {col[1] for col in conn.execute("PRAGMA table_info(titles)")}
    data = {k: v for k, v in row.items() if k in columns and k != "id"}
    data["id"] = title_id
    if "updated_at" in columns:
        data["updated_at"] = row.get("updated_at") or data.get("updated_at")
    if "first_seen" in columns:
        data["first_seen"] = row.get("first_seen") or data.get("first_seen")
    keys = list(data.keys())
    placeholders = ",".join("?" for _ in keys)
    updates = ",".join(f"{k}=excluded.{k}" for k in keys if k != "id")
    conn.execute(
        f"INSERT INTO titles({','.join(keys)}) VALUES({placeholders}) "
        f"ON CONFLICT(id) DO UPDATE SET {updates}",
        tuple(data[k] for k in keys),
    )


def _merge_title_fields(conn: sqlite3.Connection, target_id: str, row: dict[str, Any]) -> None:
    current = conn.execute("SELECT * FROM titles WHERE id = ?", (target_id,)).fetchone()
    if not current:
        return
    columns = {col[1] for col in conn.execute("PRAGMA table_info(titles)")}
    updates: dict[str, Any] = {}
    for key, value in row.items():
        if key in ("id", "updated_at", "first_seen") or key not in columns:
            continue
        if _is_empty(current[key]) and not _is_empty(value):
            updates[key] = value
    if updates:
        sets = ", ".join(f"{key} = ?" for key in updates)
        conn.execute(f"UPDATE titles SET {sets} WHERE id = ?",
                     (*updates.values(), target_id))


def _ensure_source(conn: sqlite3.Connection, row: dict[str, Any], title_id: str) -> str:
    existing = conn.execute(
        "SELECT id FROM sources WHERE site = ? AND url = ?", (row["site"], row["url"])
    ).fetchone()
    if existing:
        return existing["id"]
    sid = row.get("id") or stable_id("source", row["site"], row["url"])
    if conn.execute("SELECT 1 FROM sources WHERE id = ?", (sid,)).fetchone():
        sid = stable_id("source", row["site"], row["url"], title_id)
    conn.execute(
        "INSERT INTO sources(id, site, title_id, url, slug, last_crawled, etag, last_modified, "
        "parser_version, item_status) VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(site, url) "
        "DO UPDATE SET title_id = excluded.title_id",
        (sid, row["site"], title_id, row["url"], row.get("slug"), row.get("last_crawled"),
         row.get("etag"), row.get("last_modified"), row.get("parser_version"),
         row.get("item_status")),
    )
    return sid


def _upsert_asset(conn: sqlite3.Connection, row: dict[str, Any], *, title_id: str | None,
                  person_id: str | None, copier: MediaCopier) -> None:
    columns = {col[1] for col in conn.execute("PRAGMA table_info(assets)")}
    data = {k: v for k, v in row.items() if k in columns and k != "id"}
    kind = data.get("kind") or "poster"
    source_url = data.get("source_url") or ""
    data["id"] = stable_id("asset", kind, source_url, title_id or "", person_id or "")
    data["title_id"] = title_id
    data["person_id"] = person_id
    data.setdefault("error_kind", "")
    copier.copy(data.get("file_path") or "")
    keys = list(data.keys())
    placeholders = ",".join("?" for _ in keys)
    updates = ",".join(f"{k}=excluded.{k}" for k in keys if k != "id")
    conn.execute(
        f"INSERT INTO assets({','.join(keys)}) VALUES({placeholders}) "
        f"ON CONFLICT(id) DO UPDATE SET {updates}",
        tuple(data[k] for k in keys),
    )


def _upsert_trailer(conn: sqlite3.Connection, row: dict[str, Any], title_id: str,
                    copier: MediaCopier) -> None:
    columns = {col[1] for col in conn.execute("PRAGMA table_info(trailers)")}
    data = {k: v for k, v in row.items() if k in columns and k != "id"}
    data["id"] = stable_id("trailer", title_id, data.get("source_url") or "")
    data["title_id"] = title_id
    data.setdefault("error_kind", "")
    copier.copy(data.get("file_path") or "")
    keys = list(data.keys())
    placeholders = ",".join("?" for _ in keys)
    updates = ",".join(f"{k}=excluded.{k}" for k in keys if k != "id")
    conn.execute(
        f"INSERT INTO trailers({','.join(keys)}) VALUES({placeholders}) "
        f"ON CONFLICT(id) DO UPDATE SET {updates}",
        tuple(data[k] for k in keys),
    )


def _upsert_version(conn: sqlite3.Connection, row: dict[str, Any], title_id: str,
                    source_id: str) -> str:
    vid = stable_id("version", title_id, row["audio"], row.get("season") or 0)
    conn.execute(
        "INSERT INTO versions(id, title_id, source_id, audio, label_fa, season, episodes_count, "
        "quality, encoder, avg_size, airing, note) VALUES(?,?,?,?,?,?,?,?,?,?,?,?) "
        "ON CONFLICT(id) DO UPDATE SET label_fa = excluded.label_fa, "
        "episodes_count = excluded.episodes_count, quality = excluded.quality, "
        "encoder = excluded.encoder, avg_size = excluded.avg_size, "
        "airing = excluded.airing, note = excluded.note",
        (vid, title_id, source_id, row["audio"], row.get("label_fa"), row.get("season"),
         row.get("episodes_count"), row.get("quality"), row.get("encoder"),
         row.get("avg_size"), int(row.get("airing") or 0), row.get("note")),
    )
    return vid


def _upsert_link(conn: sqlite3.Connection, row: dict[str, Any], title_id: str,
                 version_id: str) -> None:
    quality = int(row["quality"])
    url_canonical = row.get("url_canonical") or row["url_raw"]
    lid = stable_id("link", title_id, quality, url_canonical)
    conn.execute(
        "INSERT INTO links(id, version_id, title_id, season, episode, quality, url_raw, "
        "url_canonical, resolved_url, host, host_scope, ext, filename_norm, size_bytes, status, "
        "checked_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) "
        "ON CONFLICT(id) DO UPDATE SET url_raw = excluded.url_raw, "
        "resolved_url = COALESCE(NULLIF(excluded.resolved_url,''), links.resolved_url), "
        "filename_norm = excluded.filename_norm, size_bytes = excluded.size_bytes, "
        "status = excluded.status",
        (lid, version_id, title_id, row.get("season"), row.get("episode"), quality,
         row["url_raw"], url_canonical, row.get("resolved_url") or "", row.get("host"),
         row.get("host_scope") or "user_domain", row.get("ext"),
         row.get("filename_norm"), row.get("size_bytes"), row.get("status") or "unverified",
         row.get("checked_at")),
    )


def merge_catalogs(target_root: Path, source_root: Path, *, dry_run: bool = False,
                   backup_root: Path | None = None) -> dict[str, Any]:
    target_root = target_root.resolve()
    source_root = source_root.resolve()
    target_db = target_root / "catalog.sqlite3"
    source_db = source_root / "catalog.sqlite3"
    if not target_db.exists():
        raise SystemExit(f"target database not found: {target_db}")
    if not source_db.exists():
        raise SystemExit(f"source database not found: {source_db}")
    if target_root == source_root:
        raise SystemExit("target and source must be different folders")

    result: dict[str, Any] = {"dry_run": dry_run, "target": str(target_root),
                              "source": str(source_root)}
    if backup_root is None:
        stamp = datetime.now().strftime("%Y%m%d_%H%M%S")
        backup_root = target_root.parent / f"data_backup_{stamp}"
    if not dry_run:
        result["backups"] = backup_databases(target_root, source_root, backup_root)
        result["backup_dir"] = str(backup_root)

    from catalog_scraper.config import Settings
    from catalog_scraper.store import Store
    import logging

    settings = Settings(catalog_dir=target_root, state_dir=target_root)
    store = Store(settings, logging.getLogger("merge"))
    conn = store.conn
    conn.row_factory = sqlite3.Row
    copier = MediaCopier(source_root, target_root, dry_run=dry_run)
    src = sqlite3.connect(f"file:{source_db}?mode=ro", uri=True)
    src.row_factory = sqlite3.Row

    title_map: dict[str, str] = {}
    person_map: dict[str, str] = {}
    stats = {"source_titles": 0, "titles_new": 0, "titles_matched": 0,
             "sources": 0, "versions": 0, "links": 0, "assets": 0, "trailers": 0,
             "people": 0, "title_people": 0, "subtitles": 0, "items_state": 0,
             "media_copied": 0, "media_bytes": 0, "media_missing": 0}
    started = time.time()

    # preload people map lazily from source people rows when linking title_people
    def map_person(src_id: str) -> str:
        if src_id in person_map:
            return person_map[src_id]
        row = src.execute("SELECT * FROM people WHERE id = ?", (src_id,)).fetchone()
        if not row:
            person_map[src_id] = src_id
            return src_id
        existing = None
        if row["name_en_norm"]:
            existing = conn.execute("SELECT id FROM people WHERE name_en_norm = ?",
                                    (row["name_en_norm"],)).fetchone()
        if existing:
            pid = existing["id"]
        else:
            pid = row["id"]
            if conn.execute("SELECT 1 FROM people WHERE id = ?", (pid,)).fetchone():
                pid = stable_id("person", row["name_en_norm"] or row["id"])
            conn.execute(
                "INSERT INTO people(id, name_en, name_en_norm, name_fa, aliases, imdb_id, "
                "tmdb_id, updated_at) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET "
                "name_en = COALESCE(NULLIF(people.name_en,''), excluded.name_en)",
                (pid, row["name_en"], row["name_en_norm"], row["name_fa"], row["aliases"],
                 row["imdb_id"], row["tmdb_id"], row["updated_at"]),
            )
            stats["people"] += 1
        person_map[src_id] = pid
        return pid

    title_rows = src.execute("SELECT * FROM titles ORDER BY rowid").fetchall()
    for index, raw in enumerate(title_rows, start=1):
        row = _row_dict(raw)
        stats["source_titles"] += 1
        try:
            found = store.find_title(row.get("title_en_norm") or "", row.get("year"),
                                     row.get("type") or "movie",
                                     imdb_id=row.get("imdb_id"), tmdb_id=row.get("tmdb_id"))
        except Exception:
            found = None
        if found:
            dst_id = found["id"]
            stats["titles_matched"] += 1
            if not dry_run:
                _merge_title_fields(conn, dst_id, row)
        else:
            dst_id = row["id"]
            existing_id = conn.execute("SELECT 1 FROM titles WHERE id = ?", (dst_id,)).fetchone()
            if existing_id:
                dst_id = getattr(store, "title_id")(row.get("title_en_norm") or "", row.get("year"),
                                                   row.get("type") or "movie")
            stats["titles_new"] += 1
            if not dry_run:
                _insert_or_update_title(conn, row, dst_id)
        title_map[row["id"]] = dst_id
        if dry_run:
            continue

        source_map: dict[str, str] = {}
        for srow in src.execute("SELECT * FROM sources WHERE title_id = ?", (row["id"],)):
            sid = _ensure_source(conn, _row_dict(srow), dst_id)
            source_map[srow["id"]] = sid
            stats["sources"] += 1

        version_map: dict[str, str] = {}
        for vrow in src.execute("SELECT * FROM versions WHERE title_id = ?", (row["id"],)):
            src_sid = vrow["source_id"] or ""
            sid = source_map.get(src_sid, "")
            if not sid and src_sid:
                sid = source_map.get("", "")
            vid = _upsert_version(conn, _row_dict(vrow), dst_id, sid)
            version_map[vrow["id"]] = vid
            stats["versions"] += 1

        for lrow in src.execute("SELECT * FROM links WHERE title_id = ?", (row["id"],)):
            vid = version_map.get(lrow["version_id"] or "", "")
            _upsert_link(conn, _row_dict(lrow), dst_id, vid)
            stats["links"] += 1

        for arow in src.execute("SELECT * FROM assets WHERE title_id = ?", (row["id"],)):
            _upsert_asset(conn, _row_dict(arow), title_id=dst_id, person_id=None, copier=copier)
            stats["assets"] += 1

        for trow in src.execute("SELECT * FROM trailers WHERE title_id = ?", (row["id"],)):
            _upsert_trailer(conn, _row_dict(trow), dst_id, copier)
            stats["trailers"] += 1

        for prow in src.execute("SELECT * FROM title_people WHERE title_id = ?", (row["id"],)):
            pid = map_person(prow["person_id"])
            conn.execute(
                "INSERT INTO title_people(title_id, person_id, role_type, character_name, "
                "billing_order) VALUES(?,?,?,?,?) ON CONFLICT(title_id, person_id, role_type) "
                "DO UPDATE SET character_name = COALESCE(NULLIF(excluded.character_name,''), "
                "title_people.character_name), billing_order = COALESCE(excluded.billing_order, "
                "title_people.billing_order)",
                (dst_id, pid, prow["role_type"], prow["character_name"], prow["billing_order"]),
            )
            stats["title_people"] += 1

        for sub in src.execute("SELECT * FROM subtitles WHERE title_id = ?", (row["id"],)):
            src_sid = sub["source_id"] or ""
            sid = source_map.get(src_sid, src_sid)
            subId = stable_id("subtitle", dst_id, sub["url"])
            conn.execute(
                "INSERT INTO subtitles(id, title_id, source_id, lang, url, local_path) "
                "VALUES(?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET "
                "local_path = COALESCE(NULLIF(excluded.local_path,''), subtitles.local_path)",
                (subId, dst_id, sid, sub["lang"] or "fa", sub["url"], sub["local_path"]),
            )
            if sub["local_path"]:
                copier.copy(sub["local_path"])
            stats["subtitles"] += 1

        if index % 250 == 0:
            conn.commit()
            print(f"  merged {index}/{len(title_rows)} titles...", flush=True)
    conn.commit()

    if not dry_run:
        # person photo assets (not tied to a title)
        for arow in src.execute("SELECT * FROM assets WHERE COALESCE(title_id,'') = '' "
                                "AND COALESCE(person_id,'') <> ''"):
            pid = map_person(arow["person_id"])
            _upsert_asset(conn, _row_dict(arow), title_id=None, person_id=pid, copier=copier)
            if arow["file_path"]:
                copier.copy(arow["file_path"])
            stats["assets"] += 1
        # crawl queue: do not lose pending work; existing target rows win
        for irow in src.execute("SELECT * FROM items_state"):
            try:
                conn.execute(
                    "INSERT OR IGNORE INTO items_state(site, url, kind, status, reason, attempts, "
                    "updated_at) VALUES(?,?,?,?,?,?,?)",
                    (irow["site"], irow["url"], irow["kind"], irow["status"], irow["reason"],
                     irow["attempts"], irow["updated_at"]),
                )
                stats["items_state"] += 1
            except sqlite3.Error:
                pass
        conn.commit()
        store.conn.commit()
        try:
            conn.execute("ANALYZE")
            conn.commit()
        except sqlite3.Error:
            pass

    stats["media_copied"] = copier.copied
    stats["media_bytes"] = copier.copied_bytes
    stats["media_missing"] = copier.missing
    stats["elapsed_seconds"] = round(time.time() - started, 1)
    if not dry_run:
        stats["target_titles"] = int(conn.execute("SELECT COUNT(*) FROM titles").fetchone()[0])
        stats["target_complete"] = 0
        try:
            stats["target_complete"] = int(conn.execute(
                "SELECT COUNT(*) FROM v_catalog WHERE is_complete = 1").fetchone()[0])
        except sqlite3.Error:
            pass
        stats["errors_open"] = 0
        try:
            stats["errors_open"] = int(conn.execute(
                "SELECT COUNT(*) FROM errors WHERE status = 'open'").fetchone()[0])
        except sqlite3.Error:
            pass
    src.close()
    store.close()
    return stats


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Merge two catalog folders with backup")
    parser.add_argument("--target", required=True, help="destination catalog folder")
    parser.add_argument("--source", required=True, help="source catalog folder to merge in")
    parser.add_argument("--backup-dir", help="backup folder (default: sibling data_backup_<time>)")
    parser.add_argument("--dry-run", action="store_true", help="only count, change nothing")
    args = parser.parse_args(argv)
    source = Path(args.source).expanduser()
    result = merge_catalogs(
        Path(args.target).expanduser(), source, dry_run=args.dry_run,
        backup_root=Path(args.backup_dir).expanduser() if args.backup_dir else None,
    )
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
