"""Repair library animation classification and country labels.

Dry-run by default; ``--apply`` creates a native SQLite backup first.
``--rollback <backup>`` restores a previous backup (and keeps a safety copy).

Rules:
* Genre evidence works in Persian and English: انیمیشن، پویانمایی، کارتون،
  انیمه، Animation, Animated, Cartoon, Anime.
* A row whose structure says animation (stored ``media_type='animation'``,
  ``animation_format``, ``is_anime``, a matching genre, or a unique catalog
  match) becomes ``media_type='animation'`` with a ``movie``/``series``
  format and an ``is_anime`` subtype when structured evidence marks anime.
  Origin country alone never makes a title anime, and an existing animation or
  anime classification is never downgraded when genres are absent.
* A row with a manual ``classification_override`` is left untouched.
* Country names are canonicalised (e.g. بریتانیا → انگلستان) and empty
  countries are filled only from a unique catalog match (tmdb id, or exact
  normalised title + year). Duplicate groups are reported, never merged.
* Only classification/country columns in ``media_items`` are written; IDs,
  seasons, episodes, posters, trailers, history, ratings, favorites and paths
  are preserved. The script never moves or deletes media files.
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

ANIMATION_GENRE_RE = re.compile(
    r"انیمیشن|پویانمایی|کارتون|انیمه|animation|animated|cartoon|anime",
    re.IGNORECASE,
)
ANIME_GENRE_RE = re.compile(r"انیمه|anime", re.IGNORECASE)
IRAN_PRODUCTION_WORDS = (
    "فیلم", "سریال", "اثر", "انیمیشن", "محصول", "تولید", "کارگردان", "ساخته", "سینمای",
)
IRAN_DIRECT_PHRASES = ("محصول ایران", "تولید ایران", "ساخت ایران")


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


def _normalize_genre_text(value: str) -> str:
    return (value or "").strip().replace("ي", "ی").replace("ى", "ی").replace("ك", "ک")


def is_animation_genres(genres: list[str]) -> bool:
    return any(ANIMATION_GENRE_RE.search(_normalize_genre_text(genre)) for genre in genres)


def is_anime_genres(genres: list[str]) -> bool:
    return any(ANIME_GENRE_RE.search(_normalize_genre_text(genre)) for genre in genres)


def resolve_animation(
    media_type: str,
    animation_format: str | None,
    genres: list[str],
    is_anime: bool = False,
    catalog_animation: bool = False,
    catalog_anime: bool = False,
) -> tuple[str, str, int] | None:
    """Six-class-aware animation resolution; None when nothing marks animation."""
    format_value = (animation_format or "").strip() or None
    if format_value not in {"movie", "series"}:
        format_value = None
    evidence_animation = (
        media_type == "animation"
        or format_value is not None
        or bool(is_anime)
        or is_animation_genres(genres)
        or bool(catalog_animation)
        or bool(catalog_anime)
    )
    if not evidence_animation:
        return None
    evidence_anime = bool(is_anime) or is_anime_genres(genres) or bool(catalog_anime)
    if format_value:
        desired_format = format_value
    elif media_type == "series":
        desired_format = "series"
    else:
        desired_format = "movie"
    return ("animation", desired_format, 1 if evidence_anime else 0)


def animation_change(
    media_type: str, animation_format: str | None, genres: list[str]
) -> tuple[str, str] | None:
    resolved = resolve_animation(media_type, animation_format, genres)
    if resolved is None:
        return None
    return (resolved[0], resolved[1])


def media_kind_key(media_type: str, animation_format: str | None, is_anime: bool) -> str:
    if media_type == "animation":
        series = animation_format == "series"
        if is_anime:
            return "anime_series" if series else "anime_movie"
        return "animated_series" if series else "animated_movie"
    return "live_action_series" if media_type == "series" else "live_action_movie"


def normalize_title(value: str) -> str:
    return re.sub(r"[\W_]+", " ", (value or "").lower(), flags=re.UNICODE).strip()


def _table_columns(conn: sqlite3.Connection, table: str) -> set[str]:
    return {row[1] for row in conn.execute(f"PRAGMA table_info({table})")}


def load_catalog_index(catalog_path: Path | None) -> dict:
    index: dict[str, dict] = {"tmdb": {}, "title": {}}
    if catalog_path is None or not catalog_path.exists():
        return index
    con = sqlite3.connect(f"file:{catalog_path.as_posix()}?mode=ro", uri=True)
    con.row_factory = sqlite3.Row
    try:
        columns = _table_columns(con, "titles")

        def col(name: str, fallback: str) -> str:
            return name if name in columns else fallback

        query = (
            "SELECT tmdb_id, title_fa, title_en, title_en_norm, year, countries, type, "
            f"{col('is_animation', '0')} AS is_animation, "
            f"{col('is_anime', '0')} AS is_anime, "
            f"{col('animation_type', 'NULL')} AS animation_type, "
            f"{col('anime_type', 'NULL')} AS anime_type FROM titles"
        )
        for row in con.execute(query):
            countries = normalize_countries(_country_names(row["countries"]))
            anime_type = str(row["anime_type"] or "")
            animation_type = str(row["animation_type"] or "")
            is_anime = bool(int(row["is_anime"] or 0)) or anime_type.startswith("anime_")
            is_animation = (
                bool(int(row["is_animation"] or 0))
                or bool(animation_type)
                or is_anime
            )
            entry = (tuple(countries), is_animation, is_anime)
            is_series = str(row["type"] or "").lower() in {"series", "tv"}
            tmdb = str(row["tmdb_id"] or "").strip()
            if tmdb:
                index["tmdb"].setdefault((is_series, tmdb), []).append(entry)
            for raw in (row["title_fa"], row["title_en"], row["title_en_norm"]):
                key = normalize_title(str(raw or ""))
                if not key:
                    continue
                index["title"].setdefault((is_series, key, row["year"]), []).append(entry)
    finally:
        con.close()
    return index


def _series_like(media_type: str, animation_format: str | None) -> bool:
    return media_type == "series" or (
        media_type == "animation" and (animation_format or "") == "series"
    )


def unique_catalog_entry(
    index: dict, row: sqlite3.Row, title: str, year, series_like: bool
) -> tuple[tuple[str, ...], bool, bool] | None:
    tmdb = str(row["tmdb_id"] or "").strip()
    if tmdb:
        matches = set(index["tmdb"].get((series_like, tmdb), []))
        return next(iter(matches)) if len(matches) == 1 else None
    key = (series_like, normalize_title(title), year)
    if key in index["title"]:
        matches = set(index["title"][key])
        if len(matches) == 1:
            return next(iter(matches))
    return None


def catalog_countries(
    index: dict, row: sqlite3.Row, title: str, year, series_like: bool
) -> list[str]:
    entry = unique_catalog_entry(index, row, title, year, series_like)
    return list(entry[0]) if entry else []


def build_plan(db_path: Path, catalog_path: Path | None) -> dict:
    index = load_catalog_index(catalog_path)
    conn = sqlite3.connect(f"file:{db_path.as_posix()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        conn.execute("PRAGMA query_only=ON")
        columns = _table_columns(conn, "media_items")
        is_anime_expr = "COALESCE(is_anime, 0)" if "is_anime" in columns else "0"
        override_expr = (
            "classification_override" if "classification_override" in columns else "NULL"
        )
        select = (
            "SELECT id, media_type, animation_format, title, original_title, year, tmdb_id, "
            f"genres_json, countries_json, overview, {is_anime_expr} AS is_anime, "
            f"{override_expr} AS classification_override, created_at "
            "FROM media_items ORDER BY created_at ASC, id ASC"
        )
        changes: list[dict] = []
        duplicates: list[dict] = []
        groups: dict[tuple[str, int | None], list[sqlite3.Row]] = {}
        before_counts: dict[str, int] = {}
        after_counts: dict[str, int] = {}
        scanned = 0
        skipped_overrides = 0
        for row in conn.execute(select):
            scanned += 1
            current_type = str(row["media_type"] or "")
            current_format = row["animation_format"]
            current_anime = int(row["is_anime"] or 0) != 0
            genres = [
                str(genre.get("fa") if isinstance(genre, dict) else genre).strip()
                for genre in _json_list(row["genres_json"])
            ]
            genres = [genre for genre in genres if genre]
            entry = unique_catalog_entry(
                index,
                row,
                row["title"] or "",
                row["year"],
                _series_like(current_type, current_format),
            )
            update: dict = {}
            override = str(row["classification_override"] or "").strip()
            if override:
                skipped_overrides += 1
            else:
                desired = resolve_animation(
                    current_type,
                    current_format,
                    genres,
                    is_anime=current_anime,
                    catalog_animation=bool(entry[1]) if entry else False,
                    catalog_anime=bool(entry[2]) if entry else False,
                )
                if desired:
                    new_type, new_format, new_anime = desired
                    if new_type != current_type:
                        update["media_type"] = new_type
                    if (current_format or None) != new_format:
                        update["animation_format"] = new_format
                    if "is_anime" in columns and int(current_anime) != new_anime:
                        update["is_anime"] = new_anime
            countries = _country_names(row["countries_json"])
            normalized = normalize_countries(countries)
            if not normalized and entry and entry[0]:
                normalized = list(entry[0])
            if not normalized and has_iran_evidence(
                row["title"] or "",
                row["original_title"] or "",
                row["overview"] or "",
            ):
                normalized = ["ایران"]
            if normalized != countries:
                update["countries_json"] = json.dumps(normalized, ensure_ascii=False)
            before_key = media_kind_key(current_type, current_format, current_anime)
            before_counts[before_key] = before_counts.get(before_key, 0) + 1
            after_type = update.get("media_type", current_type)
            after_format = update.get("animation_format", current_format)
            after_anime = (
                bool(update.get("is_anime", int(current_anime)))
                if "is_anime" in columns
                else current_anime
            )
            after_key = media_kind_key(after_type, after_format, after_anime)
            after_counts[after_key] = after_counts.get(after_key, 0) + 1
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
        return {
            "changes": changes,
            "duplicates": duplicates,
            "scanned": scanned,
            "skippedOverrides": skipped_overrides,
            "hasIsAnimeColumn": "is_anime" in columns,
            "before": before_counts,
            "after": after_counts,
        }
    finally:
        conn.close()


def backup_database(db_path: Path, backup_dir: Path) -> Path:
    backup_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S-%f")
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


def rollback_database(db_path: Path, backup_path: Path) -> Path:
    """Restore a previous backup, keeping a safety copy of the current DB."""
    if not backup_path.is_file():
        raise FileNotFoundError(f"backup not found: {backup_path}")
    safety = backup_database(db_path, db_path.parent / "backups")
    src = sqlite3.connect(f"file:{backup_path}?mode=ro", uri=True)
    try:
        dst = sqlite3.connect(db_path)
        try:
            src.backup(dst)
        finally:
            dst.close()
    finally:
        src.close()
    return safety


def _format_counts(counts: dict[str, int]) -> str:
    keys = [
        "live_action_movie",
        "live_action_series",
        "animated_movie",
        "animated_series",
        "anime_movie",
        "anime_series",
    ]
    return ", ".join(f"{key}={counts.get(key, 0)}" for key in keys)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", required=True, help="Library cinematec.db path")
    parser.add_argument("--catalog", default="", help="Optional catalog.sqlite3 path")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--backup-dir", default="")
    parser.add_argument("--manifest", default="")
    parser.add_argument(
        "--rollback",
        default="",
        help="Restore this backup file (a safety copy of the current DB is kept)",
    )
    args = parser.parse_args(argv)

    db_path = Path(args.db)
    if not db_path.is_file():
        print(f"database not found: {db_path}", file=sys.stderr)
        return 2
    if args.rollback:
        try:
            safety = rollback_database(db_path, Path(args.rollback))
        except FileNotFoundError as error:
            print(str(error), file=sys.stderr)
            return 2
        print(f"rolled back: {db_path} <- {args.rollback}; safety copy: {safety}")
        return 0
    catalog_path = Path(args.catalog) if args.catalog else None
    plan = build_plan(db_path, catalog_path)
    print(
        f"planned: {len(plan['changes'])} rows to change; "
        f"skipped manual overrides: {plan['skippedOverrides']}; "
        f"duplicate groups with differing variants: {len(plan['duplicates'])}"
    )
    print(f"before: {_format_counts(plan['before'])}")
    print(f"after:  {_format_counts(plan['after'])}")
    if not plan["hasIsAnimeColumn"]:
        print("note: library is_anime column is missing; anime subtype is not persisted")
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
