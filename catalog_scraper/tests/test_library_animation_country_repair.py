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
            overview TEXT,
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


def _make_catalog(path):
    conn = sqlite3.connect(path)
    conn.executescript(
        """
        CREATE TABLE titles (
            tmdb_id TEXT,
            title_fa TEXT,
            title_en TEXT,
            title_en_norm TEXT,
            year INTEGER,
            countries TEXT,
            type TEXT
        );
        """
    )
    rows = [
        ("862", "داستان اسباب بازی", "Toy Story", "toy story", 2020, '[{"fa": "آمریکا", "iso": "US"}]', "movie"),
        ("999", "سریال نمونه", "Sample Show", "sample show", 2021, '[{"fa": "انگلستان", "iso": "GB"}]', "series"),
    ]
    conn.executemany(
        "INSERT INTO titles (tmdb_id, title_fa, title_en, title_en_norm, year, countries, type) "
        "VALUES (?,?,?,?,?,?,?)",
        rows,
    )
    conn.commit()
    conn.close()


def _make_kind_db(path):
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
            overview TEXT,
            created_at INTEGER NOT NULL DEFAULT 0
        );
        INSERT INTO media_items VALUES
            ('tv-862', 'series', NULL, 'Toy Story', 'Toy Story', 2020, 862, '["درام"]', '[]', '', 1),
            ('show-999', 'series', NULL, 'Sample Show', 'Sample Show', 2021, 999, '["درام"]', '[]', '', 2);
        """
    )
    conn.commit()
    conn.close()


def test_catalog_lookup_respects_movie_series_kind(tmp_path):
    catalog = tmp_path / "catalog.sqlite3"
    _make_catalog(catalog)
    db = tmp_path / "cinematec.db"
    _make_kind_db(db)
    plan = repair.build_plan(db, catalog)
    by_id = {change["id"]: change for change in plan["changes"]}
    # TMDB 862 exists only as a movie in the catalog: it must not fill a series row.
    assert "tv-862" not in by_id
    assert by_id["show-999"]["to"]["countries_json"] == '["انگلستان"]'


def test_iran_inference_from_explicit_evidence(tmp_path):
    db = tmp_path / "cinematec.db"
    conn = sqlite3.connect(db)
    conn.executescript(
        """
        CREATE TABLE media_items (
            id TEXT PRIMARY KEY, media_type TEXT NOT NULL, animation_format TEXT,
            title TEXT NOT NULL, original_title TEXT, year INTEGER, tmdb_id INTEGER,
            genres_json TEXT, countries_json TEXT, overview TEXT,
            created_at INTEGER NOT NULL DEFAULT 0
        );
        INSERT INTO media_items VALUES
            ('ir1', 'series', NULL, 'پوست شیر', 'پوست شیر', 2022, NULL, '["درام"]', '[]',
             'سریال جدید ایرانی محصول نمایش خانگی', 1),
            ('foreign', 'movie', NULL, 'Dune', 'Dune', 2021, NULL, '["درام"]', '[]',
             'A desert planet story', 2);
        """
    )
    conn.commit(); conn.close()
    plan = repair.build_plan(db, None)
    by_id = {c["id"]: c for c in plan["changes"]}
    assert by_id["ir1"]["to"]["countries_json"] == '["ایران"]'
    assert "foreign" not in by_id
