"""Library animation/country repair script: dry-run, apply and idempotency."""

from __future__ import annotations

import json
import sqlite3

from scripts import repair_library_animation_country as repair


def _make_db(path):
    conn = sqlite3.connect(path)
    conn.executescript(
        """
        CREATE TABLE media_items (
            id TEXT PRIMARY KEY,
            media_type TEXT NOT NULL,
            animation_format TEXT,
            title TEXT NOT NULL,
            original_title TEXT,
            year INTEGER,
            tmdb_id INTEGER,
            genres_json TEXT,
            countries_json TEXT,
            created_at INTEGER NOT NULL DEFAULT 0
        );
        """
    )
    rows = [
        # movie with animation genre must become animation/movie
        ("a1", "movie", None, "Toy Story 3", "Toy Story 3", 2010, None, '["انیمیشن"]', '[]', 1),
        # series with anime genre must become animation/series
        ("a2", "series", None, "Naruto", "Naruto", 2002, None, '["انیمه"]', '[]', 2),
        # invariant broken: format present but media_type is movie
        ("a3", "movie", "movie", "Cars", "Cars", 2006, None, '[]', '[]', 3),
        # country normalisation
        ("c1", "movie", None, "Film", "Film", 2020, None, '["درام"]', '["بریتانیا"]', 4),
        # unaffected
        ("c2", "series", None, "Show", "Show", 2019, None, '["درام"]', '["آمریکا"]', 5),
    ]
    conn.executemany(
        "INSERT INTO media_items (id, media_type, animation_format, title, original_title, "
        "year, tmdb_id, genres_json, countries_json, created_at) VALUES (?,?,?,?,?,?,?,?,?,?)",
        rows,
    )
    conn.commit()
    conn.close()


def test_plan_and_apply_are_safe(tmp_path):
    db = tmp_path / "cinematec.db"
    _make_db(db)
    plan = repair.build_plan(db, None)
    changed_ids = {change["id"] for change in plan["changes"]}
    assert changed_ids == {"a1", "a2", "a3", "c1"}

    # dry-run writes nothing
    assert repair.main(["--db", str(db)]) == 0
    conn = sqlite3.connect(db)
    assert conn.execute("SELECT media_type FROM media_items WHERE id='a1'").fetchone()[0] == "movie"
    conn.close()

    manifest = tmp_path / "manifest.json"
    backup = repair.apply_plan(db, plan, tmp_path / "backups", manifest)
    assert backup.is_file()
    assert manifest.is_file()

    conn = sqlite3.connect(db)
    rows = {
        row[0]: row[1:]
        for row in conn.execute(
            "SELECT id, media_type, animation_format, countries_json FROM media_items"
        )
    }
    conn.close()
    assert rows["a1"] == ("animation", "movie", "[]")
    assert rows["a2"] == ("animation", "series", "[]")
    assert rows["a3"] == ("animation", "movie", "[]")
    assert rows["c1"] == ("movie", None, '["انگلستان"]')
    assert rows["c2"] == ("series", None, '["آمریکا"]')

    # second dry-run finds nothing left
    assert repair.build_plan(db, None)["changes"] == []
