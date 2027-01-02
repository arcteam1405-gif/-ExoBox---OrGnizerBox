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


def _make_full_db(path):
    conn = sqlite3.connect(path)
    conn.executescript(
        """
        CREATE TABLE media_items (
            id TEXT PRIMARY KEY,
            media_type TEXT NOT NULL,
            animation_format TEXT,
            is_anime INTEGER NOT NULL DEFAULT 0,
            classification_override TEXT,
            title TEXT NOT NULL,
            original_title TEXT,
            year INTEGER,
            tmdb_id INTEGER,
            genres_json TEXT,
            countries_json TEXT,
            overview TEXT,
            rating REAL DEFAULT 0,
            poster_path TEXT,
            trailer_path TEXT,
            source_path TEXT,
            created_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE seasons (
            id INTEGER PRIMARY KEY,
            media_id TEXT,
            season_number INTEGER,
            episode_count INTEGER
        );
        INSERT INTO media_items VALUES
            ('live-jp', 'movie', NULL, 0, NULL, 'Japanese Drama', 'Japanese Drama',
             2020, NULL, '["درام"]', '["ژاپن"]', '', 7.0, 'p1.jpg', 't1.mp4', 'D:/live', 1),
            ('anime-series', 'series', NULL, 0, NULL, 'Naruto', 'Naruto',
             2002, NULL, '["Anime"]', '[]', '', 8.5, 'p2.jpg', 't2.mp4', 'D:/anime', 2),
            ('anim-movie', 'movie', NULL, 0, NULL, 'Persian Animation', 'Persian Animation',
             2015, NULL, '["پویانمایی"]', '[]', '', 6.0, 'p3.jpg', NULL, 'D:/anim', 3),
            ('cartoon-movie', 'movie', NULL, 0, NULL, 'Cartoon Film', 'Cartoon Film',
             2016, NULL, '["کارتون"]', '[]', '', 6.5, 'p4.jpg', NULL, 'D:/cartoon', 4),
            ('sticky-anime', 'animation', 'movie', 1, NULL, 'Sticky Anime', 'Sticky Anime',
             1999, NULL, '[]', '[]', '', 9.0, 'p5.jpg', 't5.mp4', 'D:/sticky', 5),
            ('manual-override', 'movie', NULL, 0, 'movie', 'Corrected By User', 'Corrected By User',
             2010, NULL, '["انیمیشن"]', '[]', '', 5.0, 'p6.jpg', NULL, 'D:/manual', 6);
        INSERT INTO seasons (media_id, season_number, episode_count)
        VALUES ('anime-series', 1, 220), ('sticky-anime', 1, 12);
        """
    )
    conn.commit()
    conn.close()


def test_six_classes_override_rollback_and_data_preservation(tmp_path):
    db = tmp_path / "cinematec.db"
    _make_full_db(db)
    plan = repair.build_plan(db, None)
    by_id = {change["id"]: change for change in plan["changes"]}
    assert set(by_id) == {"anime-series", "anim-movie", "cartoon-movie"}
    assert plan["skippedOverrides"] == 1
    assert by_id["anime-series"]["to"]["media_type"] == "animation"
    assert by_id["anime-series"]["to"]["animation_format"] == "series"
    assert by_id["anime-series"]["to"]["is_anime"] == 1
    assert by_id["anim-movie"]["to"].get("is_anime", 0) == 0
    assert "live-jp" not in by_id, "country alone must never create anime"
    assert "sticky-anime" not in by_id, "existing anime must not be downgraded"
    assert "manual-override" not in by_id, "manual override must be preserved"
    assert plan["before"]["live_action_movie"] == 4
    assert plan["after"]["live_action_movie"] == 2
    assert plan["after"]["anime_series"] == 1
    assert plan["after"]["animated_movie"] == 2
    assert plan["after"]["anime_movie"] == 1

    before_rows = {
        row[0]: row[1:]
        for row in sqlite3.connect(db).execute(
            "SELECT id, poster_path, trailer_path, source_path, rating FROM media_items"
        )
    }
    before_seasons = list(
        sqlite3.connect(db).execute(
            "SELECT media_id, season_number, episode_count FROM seasons ORDER BY media_id"
        )
    )

    manifest = tmp_path / "manifest.json"
    backup = repair.apply_plan(db, plan, tmp_path / "backups", manifest)
    conn = sqlite3.connect(db)
    rows = {
        row[0]: row[1:]
        for row in conn.execute(
            "SELECT id, media_type, animation_format, is_anime FROM media_items"
        )
    }
    conn.close()
    assert rows["anime-series"] == ("animation", "series", 1)
    assert rows["anim-movie"] == ("animation", "movie", 0)
    assert rows["cartoon-movie"] == ("animation", "movie", 0)
    assert rows["live-jp"] == ("movie", None, 0)
    assert rows["sticky-anime"] == ("animation", "movie", 1)
    assert rows["manual-override"] == ("movie", None, 0)

    after_rows = {
        row[0]: row[1:]
        for row in sqlite3.connect(db).execute(
            "SELECT id, poster_path, trailer_path, source_path, rating FROM media_items"
        )
    }
    after_seasons = list(
        sqlite3.connect(db).execute(
            "SELECT media_id, season_number, episode_count FROM seasons ORDER BY media_id"
        )
    )
    assert after_rows == before_rows, "posters/trailers/ratings/paths must be preserved"
    assert after_seasons == before_seasons, "seasons/episodes must be preserved"
    assert repair.build_plan(db, None)["changes"] == [], "apply must be idempotent"

    assert repair.main(["--db", str(db), "--rollback", str(backup)]) == 0
    conn = sqlite3.connect(db)
    restored = {
        row[0]: row[1:]
        for row in conn.execute(
            "SELECT id, media_type, animation_format, is_anime FROM media_items"
        )
    }
    conn.close()
    assert restored["anime-series"] == ("series", None, 0)
    assert restored["anim-movie"] == ("movie", None, 0)
    assert restored["live-jp"] == ("movie", None, 0)


def test_catalog_anime_flag_is_structured_evidence(tmp_path):
    catalog = tmp_path / "catalog.sqlite3"
    conn = sqlite3.connect(catalog)
    conn.executescript(
        """
        CREATE TABLE titles (
            tmdb_id TEXT, title_fa TEXT, title_en TEXT, title_en_norm TEXT,
            year INTEGER, countries TEXT, type TEXT,
            is_animation INTEGER DEFAULT 0, is_anime INTEGER DEFAULT 0,
            animation_type TEXT, anime_type TEXT
        );
        INSERT INTO titles VALUES
            ('500', 'ناروتو', 'Naruto', 'naruto', 2002, '[]', 'series',
             1, 1, 'animation_series', 'anime_series'),
            ('600', 'درام ژاپنی', 'Japanese Drama', 'japanese drama', 2020, '[{"fa": "ژاپن"}]', 'movie',
             0, 0, NULL, NULL);
        """
    )
    conn.commit()
    conn.close()
    db = tmp_path / "cinematec.db"
    conn = sqlite3.connect(db)
    conn.executescript(
        """
        CREATE TABLE media_items (
            id TEXT PRIMARY KEY, media_type TEXT NOT NULL, animation_format TEXT,
            is_anime INTEGER NOT NULL DEFAULT 0, classification_override TEXT,
            title TEXT NOT NULL, original_title TEXT, year INTEGER, tmdb_id INTEGER,
            genres_json TEXT, countries_json TEXT, overview TEXT,
            created_at INTEGER NOT NULL DEFAULT 0
        );
        INSERT INTO media_items VALUES
            ('cat-anime', 'series', NULL, 0, NULL, 'Naruto', 'Naruto', 2002, 500,
             '[]', '[]', '', 1),
            ('cat-live', 'movie', NULL, 0, NULL, 'Japanese Drama', 'Japanese Drama', 2020, 600,
             '["درام"]', '["ژاپن"]', '', 2);
        """
    )
    conn.commit()
    conn.close()
    plan = repair.build_plan(db, catalog)
    by_id = {change["id"]: change for change in plan["changes"]}
    assert by_id["cat-anime"]["to"]["is_anime"] == 1
    assert by_id["cat-anime"]["to"]["animation_format"] == "series"
    assert "cat-live" not in by_id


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
