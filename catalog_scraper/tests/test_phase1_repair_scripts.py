"""Phase 1: repair scripts are dry-run by default, safe to repeat and backup first."""

from __future__ import annotations

import logging
import sqlite3

from catalog_scraper.config import Settings
from catalog_scraper.store import Store
from scripts import repair_documentary, repair_ratings


def _db(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger("repair-test"))
    doc_wrong = store.upsert_title({
        "type": "movie", "title_en": "Ordinary Movie", "title_en_norm": "ordinary movie",
        "year": 2024, "genres": ["درام"], "is_documentary": 1,
    })
    doc_right = store.upsert_title({
        "type": "movie", "title_en": "Real Documentary", "title_en_norm": "real documentary",
        "year": 2024, "genres": ["مستند"], "is_documentary": 1,
    })
    doc_review = store.upsert_title({
        "type": "movie", "title_en": "No Genre Doc", "title_en_norm": "no genre doc",
        "year": 2024, "genres": [], "is_documentary": 1,
    })
    bad_zero = store.upsert_title({
        "type": "movie", "title_en": "Zero Rating", "title_en_norm": "zero rating",
        "year": 2020, "imdb_rating": 0.0,
    })
    bad_high = store.upsert_title({
        "type": "movie", "title_en": "High Rating", "title_en_norm": "high rating",
        "year": 2020, "imdb_rating": 95.1,
    })
    suspect = store.upsert_title({
        "type": "movie", "title_en": "Suspect Rating", "title_en_norm": "suspect rating",
        "year": 2020, "imdb_rating": 9.51, "user_rating_pct": 95.1,
    })
    good = store.upsert_title({
        "type": "movie", "title_en": "Good Rating", "title_en_norm": "good rating",
        "year": 2020, "imdb_rating": 7.1,
    })
    store.close()
    # Simulate historical contamination written before Phase 2 validation existed.
    conn = sqlite3.connect(settings.db_path)
    conn.execute("UPDATE titles SET imdb_rating = 0.0 WHERE id = ?", (bad_zero,))
    conn.execute("UPDATE titles SET imdb_rating = 95.1 WHERE id = ?", (bad_high,))
    conn.commit()
    conn.close()
    return settings.db_path, {"doc_wrong": doc_wrong, "doc_right": doc_right,
                              "doc_review": doc_review, "bad_zero": bad_zero,
                              "bad_high": bad_high, "suspect": suspect, "good": good}


def _row(db, title_id):
    conn = sqlite3.connect(f"file:{db.as_posix()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    try:
        return conn.execute("SELECT * FROM titles WHERE id = ?", (title_id,)).fetchone()
    finally:
        conn.close()


def _count(db, table="titles"):
    conn = sqlite3.connect(f"file:{db.as_posix()}?mode=ro", uri=True)
    try:
        return conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
    finally:
        conn.close()


def test_documentary_repair_dry_run_apply_backup_and_repeat(tmp_path):
    db, ids = _db(tmp_path)
    backups = tmp_path / "backups"
    assert repair_documentary.main(["--db", str(db), "--json"]) == 0
    assert _row(db, ids["doc_wrong"])["is_documentary"] == 1  # dry-run changed nothing

    assert repair_documentary.main(
        ["--db", str(db), "--apply", "--backup-dir", str(backups), "--json"]) == 0
    assert _row(db, ids["doc_wrong"])["is_documentary"] == 0
    assert _row(db, ids["doc_right"])["is_documentary"] == 1
    assert _row(db, ids["doc_review"])["is_documentary"] == 1  # no genre evidence -> untouched
    backup_files = list(backups.glob("*_before_documentary_*.sqlite3"))
    assert len(backup_files) == 1
    assert _count(backup_files[0]) == _count(db)
    fixes, review = repair_documentary.inspect(db)
    assert fixes == []
    assert [item["id"] for item in review] == [ids["doc_review"]]
    # second apply is a no-op and does not create another backup
    assert repair_documentary.main(
        ["--db", str(db), "--apply", "--backup-dir", str(backups), "--json"]) == 0
    assert len(list(backups.glob("*_before_documentary_*.sqlite3"))) == 1


def test_rating_repair_dry_run_apply_backup_and_repeat(tmp_path):
    db, ids = _db(tmp_path)
    backups = tmp_path / "backups"
    assert repair_ratings.main(["--db", str(db), "--json"]) == 0
    assert _row(db, ids["bad_zero"])["imdb_rating"] == 0.0
    assert _row(db, ids["bad_high"])["imdb_rating"] == 95.1

    assert repair_ratings.main(
        ["--db", str(db), "--apply", "--backup-dir", str(backups), "--json"]) == 0
    assert _row(db, ids["bad_zero"])["imdb_rating"] is None
    assert _row(db, ids["bad_high"])["imdb_rating"] is None
    # Excessive precision is only reported, never guessed or rewritten.
    assert _row(db, ids["suspect"])["imdb_rating"] == 9.51
    assert _row(db, ids["good"])["imdb_rating"] == 7.1
    backup_files = list(backups.glob("*_before_ratings_*.sqlite3"))
    assert len(backup_files) == 1
    assert _count(backup_files[0]) == _count(db)
    fixes, review = repair_ratings.inspect(db)
    assert fixes == []
    assert [item["id"] for item in review] == [ids["suspect"]]
    assert repair_ratings.main(
        ["--db", str(db), "--apply", "--backup-dir", str(backups), "--json"]) == 0
    assert len(list(backups.glob("*_before_ratings_*.sqlite3"))) == 1
