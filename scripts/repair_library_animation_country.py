"""Repair library animation classification and country labels.

Dry-run by default; ``--apply`` creates a native SQLite backup first.

Rules:
* A row whose ``genres_json`` mentions animation/anime, or that already has
  ``animation_format``, becomes ``media_type='animation'``.
* ``animation_format`` is preserved when present, otherwise it is ``series``
  for a series-like row and ``movie`` for everything else.
* Country names are canonicalised (e.g. بریتانیا → انگلستان) and empty
  countries are filled only from a unique catalog match (tmdb id, or exact
  normalised title + year). Duplicate groups are reported, never merged.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from catalog_scraper.metadata import COUNTRY_CANON  # noqa: E402
from catalog_scraper.utils import country_to_iso  # noqa: E402

ANIMATION_GENRE_RE = re.compile(r"انیمیشن|انیمه|animation|anime", re.IGNORECASE)
IRAN_PRODUCTION_WORDS = (
    "فیلم", "سریال", "اثر", "انیمیشن", "محصول", "تولید", "کارگردان", "ساخته", "سینمای",
)
IRAN_DIRECT_PHRASES = ("محصول ایران", "تولید ایران", "ساخت ایران", "کشور ایران")


def has_iran_evidence(title: str, original_title: str, overview: str) -> bool:
    for text in (title or "", original_title or "", overview or ""):
        if "iranian" in text.lower() or text.lstrip().startswith("ایرانی"):
            return True
        if any(phrase in text for phrase in IRAN_DIRECT_PHRASES):
            return True
        start = 0
        while True:
            pos = text.find("ایرانی", start)
            if pos == -1:
                break
            prefix = text[max(0, pos - 40):pos]
            if any(word in prefix for word in IRAN_PRODUCTION_WORDS):
                return True
            start = pos + len("ایرانی")
    return False


def _json_list(raw):
    if isinstance(raw, list):
        return raw
    if not raw:
        return []
    try:
        data = json.loads(raw)
    except (TypeError, json.JSONDecodeError):
        return []
    return data if isinstance(data, list) else []


def _country_names(raw) -> list[str]:
    names: list[str] = []
    for entry in _json_list(raw):
        if isinstance(entry, dict):
            entry = entry.get("fa") or entry.get("name") or ""
        text = str(entry or "").strip()
        if text and text not in names:
            names.append(text)
    return names


def canonical_country(name: str) -> str:
    trimmed = name.strip()
    iso = country_to_iso(trimmed)
    if iso and iso in COUNTRY_CANON:
        return COUNTRY_CANON[iso][0]
    return trimmed


def normalize_countries(countries: list[str]) -> list[str]:
    out: list[str] = []
    for country in countries:
        canonical = canonical_country(country)
        if canonical and canonical not in out:
            out.append(canonical)
    return out


def is_animation_genres(genres: list[str]) -> bool:
    return any(ANIMATION_GENRE_RE.search(genre) for genre in genres)


def animation_change(
    media_type: str, animation_format: str | None, genres: list[str]
) -> tuple[str, str | None] | None:
    format_value = (animation_format or "").strip() or None
    if not (is_animation_genres(genres) or format_value):
        return None
    series_like = media_type == "series" or format_value == "series"
    desired = format_value or ("series" if series_like else "movie")
    return ("animation", desired)


def normalize_title(value: str) -> str:
    return re.sub(r"[\W_]+", " ", (value or "").lower(), flags=re.UNICODE).strip()


def load_catalog_index(catalog_path: Path | None) -> dict:
    index = {"tmdb": {}, "title": {}}
    if catalog_path is None or not catalog_path.exists():
        return index
    con = sqlite3.connect(f"file:{catalog_path.as_posix()}?mode=ro", uri=True)
    con.row_factory = sqlite3.Row
    try:
        for row in con.execute(
            "SELECT tmdb_id, title_fa, title_en, title_en_norm, year, countries, type FROM titles"
        ):
            countries = normalize_countries(_country_names(row["countries"]))
            if not countries:
                continue
            is_series = str(row["type"] or "").lower() in {"series", "tv"}
            tmdb = str(row["tmdb_id"] or "").strip()
            if tmdb:
                index["tmdb"].setdefault((is_series, tmdb), []).append(countries)
            for raw in (row["title_fa"], row["title_en"], row["title_en_norm"]):
                key = normalize_title(str(raw or ""))
                if not key:
                    continue
                index["title"].setdefault((is_series, key, row["year"]), []).append(countries)
    finally:
        con.close()
    return index


def _series_like(media_type: str, animation_format: str | None) -> bool:
    return media_type == "series" or (
        media_type == "animation" and (animation_format or "") == "series"
    )


def catalog_countries(
    index: dict, row: sqlite3.Row, title: str, year, series_like: bool
) -> list[str]:
    tmdb = str(row["tmdb_id"] or "").strip()
    if tmdb:
        matches = {
            tuple(item) for item in index["tmdb"].get((series_like, tmdb), [])
        }
        return list(next(iter(matches))) if len(matches) == 1 else []
    key = (series_like, normalize_title(title), year)
    if key in index["title"]:
        matches = {tuple(item) for item in index["title"][key]}
        if len(matches) == 1:
            return list(next(iter(matches)))
    return []


def build_plan(db_path: Path, catalog_path: Path | None) -> dict:
    index = load_catalog_index(catalog_path)
    conn = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        conn.execute("PRAGMA query_only=ON")
        changes: list[dict] = []
        duplicates: list[dict] = []
        groups: dict[tuple[str, int | None], list[sqlite3.Row]] = {}
        for row in conn.execute(
            "SELECT id, media_type, animation_format, title, original_title, year, tmdb_id, "
            "genres_json, countries_json, overview FROM media_items ORDER BY created_at ASC, id ASC"
        ):
            current_type = str(row["media_type"] or "")
            current_format = row["animation_format"]
            genres = [
                str(genre.get("fa") if isinstance(genre, dict) else genre).strip()
                for genre in _json_list(row["genres_json"])
            ]
            genres = [genre for genre in genres if genre]
            update: dict = {}
            animation = animation_change(current_type, current_format, genres)
            if animation:
                new_type, new_format = animation
                if new_type != current_type:
                    update["media_type"] = new_type
                if (current_format or None) != new_format:
                    update["animation_format"] = new_format
            countries = _country_names(row["countries_json"])
            normalized = normalize_countries(countries)
            if not normalized:
                catalog = catalog_countries(
                    index,
                    row,
                    row["title"] or "",
                    row["year"],
                    _series_like(current_type, current_format),
                )
                if catalog:
                    normalized = catalog
            if not normalized and has_iran_evidence(
                row["title"] or "",
                row["original_title"] or "",
                row["overview"] or "",
            ):
                normalized = ["ایران"]
            if normalized != countries:
                update["countries_json"] = json.dumps(normalized, ensure_ascii=False)
            if update:
                changes.append(
                    {
                        "id": row["id"],
                        "title": row["title"],
                        "from": {
                            key: (
                                current_format
                                if key == "animation_format"
                                else row[key]
                            )
                            for key in update
                        },
                        "to": update,
                    }
                )
            key = (normalize_title(row["title"] or ""), row["year"])
            if row["title"]:
                groups.setdefault(key, []).append(row)
        for (name, year), rows in groups.items():
            if len(rows) < 2:
                continue
            signatures = {
                (
                    row["media_type"],
                    row["animation_format"] or "",
                    tuple(_country_names(row["countries_json"])),
                )
                for row in rows
            }
            if len(signatures) > 1:
                duplicates.append(
                    {"title": name, "year": year, "rows": len(rows), "variants": len(signatures)}
                )
        return {"changes": changes, "duplicates": duplicates}
    finally:
        conn.close()


def backup_database(db_path: Path, backup_dir: Path) -> Path:
    backup_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    target = backup_dir / f"{db_path.stem}_before_animation_country_{stamp}{db_path.suffix}"
    src = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        dst = sqlite3.connect(target)
        try:
            src.backup(dst)
        finally:
            dst.close()
    finally:
        src.close()
    return target


def apply_plan(db_path: Path, plan: dict, backup_dir: Path, manifest: Path | None) -> Path:
    backup = backup_database(db_path, backup_dir)
    conn = sqlite3.connect(db_path)
    try:
        with conn:
            for change in plan["changes"]:
                to = change["to"]
                sets = ", ".join(f"{column} = ?" for column in to)
                conn.execute(
                    f"UPDATE media_items SET {sets} WHERE id = ?",
                    [*to.values(), change["id"]],
                )
    finally:
        conn.close()
    if manifest is not None:
        manifest.parent.mkdir(parents=True, exist_ok=True)
        manifest.write_text(
            json.dumps(
                {"backup": str(backup), "applied": len(plan["changes"]), **plan},
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )
    return backup


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", required=True, help="Library cinematec.db path")
    parser.add_argument("--catalog", default="", help="Optional catalog.sqlite3 path")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--backup-dir", default="")
    parser.add_argument("--manifest", default="")
    args = parser.parse_args(argv)

    db_path = Path(args.db)
    if not db_path.is_file():
        print(f"database not found: {db_path}", file=sys.stderr)
        return 2
    catalog_path = Path(args.catalog) if args.catalog else None
    plan = build_plan(db_path, catalog_path)
    print(
        f"planned: {len(plan['changes'])} rows to change; "
        f"duplicate groups with differing variants: {len(plan['duplicates'])}"
    )
    for change in plan["changes"][:10]:
        print(f"  {change['id']}: {change['to']}")
    if not args.apply:
        print("dry-run: nothing changed (pass --apply to execute)")
        return 0
    backup_dir = Path(args.backup_dir) if args.backup_dir else db_path.parent / "backups"
    manifest = Path(args.manifest) if args.manifest else None
    backup = apply_plan(db_path, plan, backup_dir, manifest)
    print(f"applied: {len(plan['changes'])} rows; backup: {backup}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
