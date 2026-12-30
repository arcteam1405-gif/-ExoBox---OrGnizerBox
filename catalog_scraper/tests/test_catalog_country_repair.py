"""Catalog country repair script: strict extraction, inference and dry-run safety."""

from __future__ import annotations

import json
import sqlite3

from scripts import repair_catalog_country_iran as repair


def _make_catalog(path):
    conn = sqlite3.connect(path)
    conn.executescript(
        """
        CREATE TABLE titles (
            id TEXT PRIMARY KEY,
            title_fa TEXT,
            countries TEXT,
            meta_json TEXT,
            languages TEXT,
            country_inferred INTEGER DEFAULT 0,
            is_iranian INTEGER DEFAULT 0
        );
        """
    )
    rows = [
        (
            "t1",
            "فیلم نمونه",
            "[]",
            json.dumps({"page_text": "کشور سازنده: ایران – ژانر: درام"}),
            "[]",
        ),
        (
            "t2",
            "ایرانی یک تصادف ساده",
            "[]",
            json.dumps({"page_text": "داستان بدون برچسب کشور"}),
            "[]",
        ),
        (
            "t3",
            "Foreign",
            '[{"fa": "فرانسه", "iso": "FR"}]',
            json.dumps({"page_text": "کشور سازنده: ایران – ژانر: درام"}),
            "[]",
        ),
        (
            "t4",
            "Noisy",
            "[]",
            json.dumps({"page_text": "محصول سال 1394 است و در جشنواره..."}),
            "[]",
        ),
    ]
    conn.executemany(
        "INSERT INTO titles (id, title_fa, countries, meta_json, languages) VALUES (?,?,?,?,?)",
        rows,
    )
    conn.commit()
    conn.close()


def test_plan_extracts_and_infers_but_never_touches_explicit_countries(tmp_path):
    catalog = tmp_path / "catalog.sqlite3"
    _make_catalog(catalog)
    changes = repair.build_plan(catalog)
    by_id = {change["id"]: change for change in changes}
    assert set(by_id) == {"t1", "t2"}
    assert by_id["t1"]["countries"] == [{"fa": "ایران", "iso": "IR"}]
    assert by_id["t1"]["country_inferred"] == 0
    assert by_id["t2"]["countries"] == [{"fa": "ایران", "iso": "IR"}]
    assert by_id["t2"]["country_inferred"] == 1


def test_apply_writes_only_empty_rows_and_keeps_backup(tmp_path):
    catalog = tmp_path / "catalog.sqlite3"
    _make_catalog(catalog)
    changes = repair.build_plan(catalog)
    backup = repair.apply_plan(catalog, changes, tmp_path / "backups")
    assert backup.is_file()
    conn = sqlite3.connect(catalog)
    rows = dict(conn.execute("SELECT id, countries FROM titles").fetchall())
    conn.close()
    assert rows["t1"] == '[{"fa": "ایران", "iso": "IR"}]'
    assert rows["t3"] == '[{"fa": "فرانسه", "iso": "FR"}]'
    assert repair.build_plan(catalog) == []
