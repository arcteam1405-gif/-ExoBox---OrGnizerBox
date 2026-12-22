"""Phase 2 tests: non-destructive media storage consistency audit."""

from __future__ import annotations

import hashlib
import json
import logging
import sqlite3

from catalog_scraper.config import Settings
from catalog_scraper.store import Store
from scripts import audit_media_consistency as audit


def _setup(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger("audit-test"))
    title_id = store.upsert_title({
        "type": "movie", "title_en": "Audit Title", "title_en_norm": "audit title",
        "year": 2024,
    })
    media_dir = settings.catalog / "media"
    for sub in ("posters", "banners", "people", "trailers"):
        (media_dir / sub).mkdir(parents=True, exist_ok=True)
    return settings, store, title_id, media_dir


def _seed_problem_data(tmp_path):
    settings, store, title_id, media_dir = _setup(tmp_path)
    good = media_dir / "posters" / "good.webp"
    good.write_bytes(b"good-image-bytes")
    empty = media_dir / "posters" / "empty.webp"
    empty.write_bytes(b"")
    orphan = media_dir / "posters" / "orphan.webp"
    orphan.write_bytes(b"orphan-image")
    temp = media_dir / "trailers" / ".lock-123.mp4"
    temp.write_bytes(b"partial")
    shared = media_dir / "trailers" / f"{title_id}.mp4"
    shared.write_bytes(b"video-bytes")
    dup1 = media_dir / "banners" / "dup1.webp"
    dup1.write_bytes(b"banner-one")
    dup2 = media_dir / "banners" / "dup2.webp"
    dup2.write_bytes(b"banner-two")

    assets = [
        ("a-good", "poster", title_id, "https://x/p1.jpg", "media/posters/good.webp", "ok"),
        ("a-missing", "poster", title_id, "https://x/p2.jpg", "media/posters/missing.webp", "ok"),
        ("a-empty", "banner", title_id, "https://x/b1.jpg", "media/posters/empty.webp", "ok"),
        ("a-absolute", "poster", title_id, "https://x/p3.jpg", "C:/outside/p.webp", "ok"),
        ("a-traversal", "poster", title_id, "https://x/p4.jpg",
         "media/posters/../../secret.webp", "ok"),
        ("a-nofile", "poster", title_id, "https://x/p5.jpg", "", "ok"),
        ("a-dup1", "banner", title_id, "https://x/dup.jpg", "media/banners/dup1.webp", "ok"),
        ("a-dup2", "banner", title_id, "https://x/dup.jpg", "media/banners/dup2.webp", "ok"),
        ("a-shared", "poster", title_id, "https://x/shared.jpg", f"media/trailers/{title_id}.mp4",
         "failed"),
    ]
    for asset_id, kind, tid, url, path, status in assets:
        store.conn.execute(
            "INSERT INTO assets(id, kind, title_id, source_url, file_path, status) "
            "VALUES (?, ?, ?, ?, ?, ?)", (asset_id, kind, tid, url, path, status))
    trailers = [
        ("t-ok-1", title_id, "https://x/t1.mp4", f"media/trailers/{title_id}.mp4", "ok"),
        ("t-ok-2", title_id, "https://x/t2.mp4", "", "ok"),
        ("t-failed", title_id, "https://x/t3.mp4", "", "failed"),
    ]
    for trailer_id, tid, url, path, status in trailers:
        store.conn.execute(
            "INSERT INTO trailers(id, title_id, source_url, file_path, status) "
            "VALUES (?, ?, ?, ?, ?)", (trailer_id, tid, url, path, status))
    store.conn.commit()
    store.close()
    return settings, title_id, {"good": good, "empty": empty, "orphan": orphan,
                                "temp": temp, "shared": shared}


def _sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def test_audit_reports_consistency_problems_without_modifying_anything(tmp_path):
    settings, _title_id, files = _seed_problem_data(tmp_path)
    db = settings.db_path
    before_db = _sha(db)
    before_files = {key: _sha(path) for key, path in files.items()}

    report = audit.audit_media(db, settings.catalog, sample_limit=20)
    counts = report["counts"]
    assert report["storage_connected"] is True and report["read_only"] is True
    assert counts["assets_total"] == 9 and counts["trailers_total"] == 3
    assert counts["missing_files"] == 1
    assert counts["empty_files"] == 1
    assert counts["invalid_paths"] == 2
    assert counts["orphan_files"] == 1
    assert counts["temp_files"] == 1
    assert counts["ok_without_file"] == 2  # asset a-nofile + trailer t-ok-2
    assert counts["duplicate_asset_sources"] == 1
    assert counts["shared_file_paths"] == 1
    assert counts["trailer_duplicate_titles"] == 1
    assert counts["disk_files"] == 7
    assert {item["file_path"] for item in report["samples"]["missing_files"]} == {
        "media/posters/missing.webp"}
    assert {item["reason"] for item in report["samples"]["invalid_paths"]} == {
        "absolute_path", "path_traversal"}
    assert {item["file_path"] for item in report["samples"]["orphan_files"]} == {
        "media/posters/orphan.webp"}
    assert {item["file_path"] for item in report["samples"]["temp_files"]} == {
        "media/trailers/.lock-123.mp4"}

    # Non-destructive: files and DB are untouched.
    assert _sha(db) == before_db
    for key, path in files.items():
        assert path.exists() and _sha(path) == before_files[key]


def test_audit_cli_json_and_disconnected_storage(tmp_path, capsys):
    settings, _title_id, files = _seed_problem_data(tmp_path)
    missing_root = tmp_path / "disconnected-drive"
    assert audit.main(["--db", str(settings.db_path), "--storage-dir", str(missing_root),
                       "--json"]) == 0
    report = json.loads(capsys.readouterr().out)
    assert report["storage_connected"] is False
    assert report["references_preserved"] is True
    assert report["checks_skipped"]
    assert report["counts"]["assets_with_file"] > 0
    assert report["counts"]["missing_files"] == 0
    assert report["counts"]["orphan_files"] == 0
    assert report["samples"]["missing_files"] == []
    assert all(path.exists() for path in files.values())


def test_audit_rejects_missing_database(tmp_path, capsys):
    code = audit.main(["--db", str(tmp_path / "absent.sqlite3"), "--json"])
    assert code == 2
    assert "not found" in capsys.readouterr().err


def test_audit_cli_human_output(tmp_path, capsys):
    settings, _title_id, _files = _seed_problem_data(tmp_path)
    assert audit.main(["--db", str(settings.db_path), "--storage-dir",
                       str(settings.catalog)]) == 0
    output = capsys.readouterr().out
    assert "missing_files: 1" in output and "orphan_files: 1" in output


def test_audit_handles_store_created_rows(tmp_path):
    settings, store, title_id, media_dir = _setup(tmp_path)
    store.upsert_asset({
        "kind": "poster", "title_id": title_id, "source_url": "https://x/real.jpg",
        "file_path": "media/posters/real.webp", "status": "ok",
    })
    (media_dir / "posters" / "real.webp").write_bytes(b"real-image")
    store.upsert_trailer({
        "title_id": title_id, "source_url": "https://x/trailer.mp4",
        "file_path": f"media/trailers/{title_id}.mp4", "status": "ok",
    })
    (media_dir / "trailers" / f"{title_id}.mp4").write_bytes(b"real-video")
    store.close()
    report = audit.audit_media(settings.db_path, settings.catalog)
    counts = report["counts"]
    assert counts["assets_total"] == 1 and counts["trailers_total"] == 1
    assert counts["missing_files"] == 0 and counts["orphan_files"] == 0
    assert counts["temp_files"] == 0 and counts["empty_files"] == 0
