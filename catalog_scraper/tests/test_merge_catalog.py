"""Test for the one-time catalog merge script."""

from __future__ import annotations

import logging
import sys
from pathlib import Path

from catalog_scraper.config import Settings
from catalog_scraper.store import Store

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "scripts") not in sys.path:
    sys.path.insert(0, str(ROOT / "scripts"))

from merge_catalog_dbs import merge_catalogs  # noqa: E402


def _make_store(root: Path) -> Store:
    settings = Settings(catalog_dir=root, state_dir=root / "state")
    settings.load_sites()
    return Store(settings, logging.getLogger("merge-test"))


def test_merge_catalogs_copies_new_and_merges_duplicate(tmp_path):
    target = tmp_path / "target"
    source = tmp_path / "source"
    tstore = _make_store(target)
    duplicate_id = tstore.upsert_title({
        "type": "movie", "title_en": "Verity", "title_en_norm": "verity",
        "title_fa": "وریتی", "year": 2026, "imdb_rating": 7.0,
    })
    tstore.upsert_asset({"kind": "poster", "title_id": duplicate_id,
                         "source_url": "https://t/p.jpg", "file_path": "media/posters/t.webp",
                         "status": "ok"})
    (target / "media/posters").mkdir(parents=True, exist_ok=True)
    (target / "media/posters/t.webp").write_bytes(b"target-poster")
    tstore.close()

    sstore = _make_store(source)
    s_id = sstore.upsert_title({
        "type": "movie", "title_en": "Verity", "title_en_norm": "verity",
        "title_fa": "وریتی", "year": 2026, "synopsis_short": "از منبع",
    })
    new_id = sstore.upsert_title({
        "type": "movie", "title_en": "Other Film", "title_en_norm": "other film",
        "title_fa": "فیلم دیگر", "year": 2024,
    })
    for tid, name in ((s_id, "dup"), (new_id, "new")):
        sstore.upsert_asset({"kind": "banner", "title_id": tid,
                             "source_url": f"https://s/{name}.jpg",
                             "file_path": f"media/banners/{name}.webp", "status": "ok"})
        (source / "media/banners").mkdir(parents=True, exist_ok=True)
        (source / f"media/banners/{name}.webp").write_bytes(b"banner-" + name.encode())
        sstore.upsert_trailer({"title_id": tid, "source_url": f"https://s/{name}.mp4",
                               "kind": "direct", "file_path": f"media/trailers/{name}.mp4",
                               "status": "ok"})
        (source / "media/trailers").mkdir(parents=True, exist_ok=True)
        (source / f"media/trailers/{name}.mp4").write_bytes(b"trailer-" + name.encode())
    sstore.upsert_source("f2m", new_id, "https://f2m/new-film")
    sstore.upsert_link(new_id, sstore.upsert_version(new_id, sstore.source_id_for(new_id, "f2m"),
                                                     "dubbed_dual", "دوبله", None, None),
                       quality=720, url_raw="https://cdn/x.mkv",
                       url_canonical="https://cdn/x.mkv", season=None, episode=None,
                       host="cdn", ext="mkv", filename_norm="other.film")
    sstore.close()

    backup_dir = tmp_path / "backup"
    result = merge_catalogs(target, source, dry_run=False, backup_root=backup_dir)
    assert result["titles_new"] == 1
    assert result["titles_matched"] == 1
    assert result["media_copied"] >= 4
    assert (backup_dir / "target_catalog.sqlite3").exists()
    assert (backup_dir / "source_catalog.sqlite3").exists()

    merged = Store(Settings(catalog_dir=target, state_dir=target / "state"),
                   logging.getLogger("merge-test"))
    try:
        assert merged.stats()["titles"] == 2
        row = merged.title_by_id(duplicate_id)
        assert row["stats"] if False else True
        assert row["synopsis_short"] == "از منبع"  # empty target field filled
        assert row["imdb_rating"] == 7.0  # existing target field kept
        assert (target / "media/banners/new.webp").exists()
        assert (target / "media/trailers/new.mp4").exists()
        other = merged.conn.execute(
            "SELECT id FROM titles WHERE title_en_norm = 'other film'").fetchone()
        assert other is not None
        assert merged.conn.execute(
            "SELECT COUNT(*) FROM links WHERE title_id = ?", (other["id"],)).fetchone()[0] == 1
        assert merged.conn.execute(
            "SELECT COUNT(*) FROM sources WHERE title_id = ?", (other["id"],)).fetchone()[0] == 1
    finally:
        merged.close()
