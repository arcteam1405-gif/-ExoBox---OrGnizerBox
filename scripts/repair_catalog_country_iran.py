"""Re-extract missing catalog countries from stored page text and infer Iran.

Dry-run by default; ``--apply`` backs up the catalog database first. Rows with
explicit countries are only canonicalised (never overwritten with new values).
Empty rows are filled from the saved ``meta_json`` page text using the same
label rules as the ZardFilm parser, or from explicit Iranian markers.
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

from catalog_scraper.metadata import (  # noqa: E402
    infer_iran_country,
    is_iranian_countries,
    normalize_countries,
)
from catalog_scraper.utils import country_to_iso  # noqa: E402

COUNTRY_LABELS = ("کشور سازنده", "محصول کشور", "کشور", "محصول")
_STRICT_LABEL_RE = re.compile(
    r"(?:کشور سازنده|محصول کشور|کشور|محصول)\s*[:：]\s*([^\n]{1,60})"
)
_STOP_WORDS = (
    "ژانر", "کارگردان", "سال", "زبان", "مدت", "بازیگران", "نویسنده",
    "رده سنی", "امتیاز", "کیفیت", "IMDb",
)


def _parse_list(raw) -> list:
    if isinstance(raw, list) or isinstance(raw, dict):
        return raw
    if not raw:
        return []
    try:
        return json.loads(raw)
    except (TypeError, json.JSONDecodeError):
        return []


def _has_countries(raw) -> bool:
    data = _parse_list(raw)
    return isinstance(data, list) and len(data) > 0


def _clean_country_part(part: str) -> str:
    text = part.strip(" .،,|-–—·")
    if not text or len(text) > 30 or any(ch.isdigit() for ch in text):
        return ""
    if len(text.split()) > 3:
        return ""
    return text


def extract_countries(meta: dict) -> list[dict]:
    for key in ("info_text", "page_text"):
        text = meta.get(key) or ""
        if not text:
            continue
        match = _STRICT_LABEL_RE.search(text)
        if not match:
            continue
        raw = match.group(1)
        for stop in _STOP_WORDS:
            raw = re.split(rf"[\s–—|,-]+{re.escape(stop)}", raw)[0]
        raw = re.split(r"[|–—]", raw)[0]
        parts = [_clean_country_part(part) for part in re.split(r"[,،/]| و ", raw)]
        # The repair is conservative: only accept parts whose ISO mapping is known.
        parts = [part for part in parts if part and country_to_iso(part)]
        if not parts:
            continue
        countries = normalize_countries([{"fa": part} for part in parts])
        if countries:
            return countries
    return []


def _infer_payload(row: sqlite3.Row, meta: dict) -> dict:
    payload = {
        "title_fa": row["title_fa"] or "",
        "languages": row["languages"] or "",
    }
    fields = meta.get("fields")
    if isinstance(fields, dict):
        for key in ("title_fa", "title_en", "aka"):
            if fields.get(key):
                payload[key] = fields[key]
    return payload


def build_plan(catalog_path: Path) -> list[dict]:
    conn = sqlite3.connect(f"file:{catalog_path.as_posix()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    changes: list[dict] = []
    try:
        conn.execute("PRAGMA query_only=ON")
        for row in conn.execute(
            "SELECT id, title_fa, countries, meta_json, languages, "
            "COALESCE(country_inferred, 0) AS country_inferred FROM titles"
        ):
            try:
                meta = json.loads(row["meta_json"] or "{}")
            except (TypeError, json.JSONDecodeError):
                meta = {}
            if not isinstance(meta, dict):
                meta = {}
            if _has_countries(row["countries"]):
                before = _parse_list(row["countries"])
                countries = normalize_countries(before)
                if countries == before:
                    continue
                inferred = int(row["country_inferred"] or 0)
                reason = "normalized"
            else:
                countries = extract_countries(meta)
                inferred = 0
                reason = "extracted"
                if not countries:
                    countries, inferred = infer_iran_country(
                        _infer_payload(row, meta), []
                    )
                    reason = "inferred"
                if not countries:
                    continue
            changes.append(
                {
                    "id": row["id"],
                    "title": row["title_fa"],
                    "countries": countries,
                    "country_inferred": inferred,
                    "reason": reason,
                }
            )
    finally:
        conn.close()
    return changes


def backup_database(catalog_path: Path, backup_dir: Path) -> Path:
    backup_dir.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    target = backup_dir / f"{catalog_path.stem}_before_country_{stamp}{catalog_path.suffix}"
    src = sqlite3.connect(f"file:{catalog_path.as_posix()}?mode=ro", uri=True)
    try:
        dst = sqlite3.connect(target)
        try:
            src.backup(dst)
        finally:
            dst.close()
    finally:
        src.close()
    return target


def apply_plan(catalog_path: Path, changes: list[dict], backup_dir: Path) -> Path:
    backup = backup_database(catalog_path, backup_dir)
    conn = sqlite3.connect(catalog_path)
    try:
        with conn:
            for change in changes:
                conn.execute(
                    "UPDATE titles SET countries = ?, country_inferred = ?, is_iranian = ? "
                    "WHERE id = ?",
                    (
                        json.dumps(change["countries"], ensure_ascii=False),
                        change["country_inferred"],
                        int(is_iranian_countries(change["countries"])),
                        change["id"],
                    ),
                )
    finally:
        conn.close()
    return backup


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", required=True)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--backup-dir", default="")
    args = parser.parse_args(argv)

    catalog_path = Path(args.catalog)
    if not catalog_path.is_file():
        print(f"catalog not found: {catalog_path}", file=sys.stderr)
        return 2
    changes = build_plan(catalog_path)
    inferred = sum(1 for change in changes if change["reason"] == "inferred")
    extracted = sum(1 for change in changes if change["reason"] == "extracted")
    normalized = len(changes) - inferred - extracted
    print(
        f"planned: {len(changes)} rows ({extracted} extracted from page text, "
        f"{inferred} inferred, {normalized} normalized)"
    )
    for change in changes[:10]:
        print(f"  {change['id']}: {change['title']} -> {change['countries']}")
    if not args.apply:
        print("dry-run: nothing changed (pass --apply to execute)")
        return 0
    backup_dir = Path(args.backup_dir) if args.backup_dir else catalog_path.parent / "backups"
    backup = apply_plan(catalog_path, changes, backup_dir)
    print(f"applied: {len(changes)} rows; backup: {backup}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
