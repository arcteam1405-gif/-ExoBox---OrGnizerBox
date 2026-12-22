"""Tests for parallel pipeline primitives, errors, completeness and TMDB enrichment."""

from __future__ import annotations

import json
import logging

import pytest

from catalog_scraper.config import Settings
from catalog_scraper.http import classify_error
from catalog_scraper.store import Store
from catalog_scraper.tmdb import enrich_title


@pytest.fixture()
def store(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    store = Store(settings, logging.getLogger("test"))
    yield store
    store.close()


def _title(store: Store, **extra):
    data = {
        "type": "movie", "title_en": "Verity", "title_en_norm": "verity", "title_fa": "وریتی",
        "year": 2026, "countries": [{"fa": "آمریکا", "iso": "US"}], "genres": ["جنایی"],
        "languages": ["انگلیسی"], "synopsis_short": "خلاصه", "imdb_rating": 7.4,
        "has_dub": 1, "has_hardsub": 1, "completeness": 80.0,
    }
    data.update(extra)
    return store.upsert_title(data)


def _ok_assets(store: Store, title_id: str) -> None:
    store.upsert_asset({"kind": "poster", "title_id": title_id, "source_url": "https://x/p.jpg",
                        "file_path": f"media/posters/{title_id}.webp", "status": "ok"})
    store.upsert_asset({"kind": "banner", "title_id": title_id, "source_url": "https://x/b.jpg",
                        "file_path": f"media/banners/{title_id}.webp", "status": "ok"})


# -- error classification ------------------------------------------------
def test_classify_error_kinds():
    assert classify_error("HTTP Error 451: Unavailable For Legal Reasons", 451) == "temporary"
    assert classify_error("timeout while fetching", 0) == "temporary"
    assert classify_error("HTTP Error 404: Not Found", 404) == "permanent"
    assert classify_error("Video unavailable", 0) == "permanent"
    assert classify_error("Unsupported URL", 0) == "permanent"


# -- leases / atomic claims ---------------------------------------------
def test_claim_urls_is_exclusive_and_requeues_expired(store):
    store.queue_urls("f2m", [("https://x/1", "1"), ("https://x/2", "2")])
    first = store.claim_urls("f2m", 1, lease_seconds=900)
    assert len(first) == 1
    claimed_first = first[0]["url"]
    second = store.claim_urls("f2m", 2, lease_seconds=900)
    assert len(second) == 1 and second[0]["url"] != claimed_first
    assert store.claim_urls("f2m", 2, lease_seconds=900) == []
    # expired lease becomes claimable again
    store.conn.execute(
        "UPDATE items_state SET lease_until = ? WHERE url = ?",
        (store._iso_ago(10), claimed_first))
    store.conn.commit()
    again = store.claim_urls("f2m", 2, lease_seconds=900)
    assert [row["url"] for row in again] == [claimed_first]


def test_claim_media_respects_retry_and_permanent(store):
    title_id = _title(store)
    store.upsert_asset({"kind": "poster", "title_id": title_id, "source_url": "https://x/p.jpg",
                        "status": "pending"})
    picked = store.claim_media("assets", kind="poster")
    assert len(picked) == 1
    status = store.conn.execute(
        "SELECT status FROM assets WHERE id = ?", (picked[0]["id"],)).fetchone()["status"]
    assert status == "downloading"
    # still leased -> not claimed by another worker
    assert store.claim_media("assets", kind="poster") == []
    # a failed row is not retried before retry_after_seconds
    store.conn.execute(
        "UPDATE assets SET status = 'failed', error_kind = 'temporary', updated_at = ? "
        "WHERE title_id = ?", (store._iso_ago(0), title_id))
    store.conn.commit()
    assert store.claim_media("assets", kind="poster", retry_after_seconds=300) == []
    # after retry window it is claimable again
    store.conn.execute(
        "UPDATE assets SET updated_at = ? WHERE title_id = ?",
        (store._iso_ago(600), title_id))
    store.conn.commit()
    assert len(store.claim_media("assets", kind="poster")) == 1
    # permanent errors are never claimed automatically
    store.conn.execute(
        "UPDATE assets SET status = 'failed', error_kind = 'permanent', updated_at = ? "
        "WHERE title_id = ?", (store._iso_ago(9999), title_id))
    store.conn.commit()
    assert store.claim_media("assets", kind="poster") == []
    assert len(store.claim_media("assets", kind="poster", exclude_permanent=False)) == 1


# -- errors table --------------------------------------------------------
def test_record_list_resolve_and_retry_errors(store):
    store.record_error("parse", "boom", site="f2m", url="https://x/1", kind="temporary")
    store.record_error("tmdb", "not found on TMDB", title_id="t1", kind="permanent")
    summary = store.errors_summary()
    assert summary["open"] == 2
    assert summary["temporary"] == 1 and summary["permanent"] == 1
    assert summary["by_stage"] == {"parse": 1, "tmdb": 1}
    assert len(store.errors_list(status="open", kind="permanent")) == 1
    store.resolve_error("parse", site="f2m", url="https://x/1")
    assert store.errors_summary()["open"] == 1
    # retry turns permanent open errors into temporary and clears attempts
    store.conn.execute("UPDATE errors SET attempts = 3 WHERE status = 'open'")
    store.conn.commit()
    store.reset_errors_for_retry()
    row = store.errors_list(status="open")[0]
    assert row["kind"] == "temporary" and row["attempts"] == 0


# -- completeness view ---------------------------------------------------
def test_complete_requires_poster_banner_and_trailer(store):
    title_id = _title(store)
    assert not store.title_is_complete(title_id)
    _ok_assets(store, title_id)
    # no trailer yet -> not complete
    assert not store.title_is_complete(title_id)
    # failed trailer is not enough
    store.upsert_trailer({"title_id": title_id, "source_url": "https://x/t.mp4",
                          "kind": "mp4", "status": "failed", "error_kind": "temporary"})
    assert not store.title_is_complete(title_id)
    # working trailer completes it
    store.upsert_trailer({"title_id": title_id, "source_url": "https://x/t.mp4",
                          "kind": "mp4", "status": "ok", "file_path": "media/trailers/t.mp4"})
    assert store.title_is_complete(title_id)
    # missing field breaks completeness
    store.conn.execute("UPDATE titles SET imdb_rating = NULL WHERE id = ?", (title_id,))
    store.conn.commit()
    assert not store.title_is_complete(title_id)


def test_no_trailer_row_completes_title(store):
    title_id = _title(store)
    _ok_assets(store, title_id)
    store.mark_no_trailer(title_id)
    assert store.title_is_complete(title_id)
    row = store.conn.execute(
        "SELECT status FROM trailers WHERE title_id = ? AND kind = 'none'", (title_id,)).fetchone()
    assert row is not None and row["status"] == "none"


# -- TMDB enrichment -----------------------------------------------------
class _FakeTmdb:
    def __init__(self, found=True):
        self.found = found

    def search(self, *args, **kwargs):
        return {"id": 42, "media_type": "movie"} if self.found else None

    def enrich(self, tmdb_id, kind):
        return {
            "tmdb_id": 42, "imdb_id": "tt1234567", "tmdb_rating": 8.1, "tmdb_votes": 123,
            "synopsis_short": "خلاصه از TMDB", "title_en": "Other Name",
            "genres": ["Drama"], "countries": ["US"], "poster_url": "https://img/poster.jpg",
            "banner_url": "https://img/banner.jpg", "trailers": [],
            "cast": [{"name_en": "Jane Doe", "character_name": "Hero", "billing_order": 1}],
            "directors": ["John Smith"],
        }


def test_enrich_title_fills_only_empty_fields(store, tmp_path):
    title_id = _title(store, synopsis_short="", imdb_rating=None)
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    row = dict(store.title_by_id(title_id))
    result = enrich_title(store, settings, row, _FakeTmdb(), logging.getLogger("test"))
    assert result["status"] == "ok"
    updated = dict(store.title_by_id(title_id))
    assert updated["title_en"] == "Verity"  # existing name kept
    assert updated["title_fa"] == "وریتی"
    assert updated["synopsis_short"] == "خلاصه از TMDB"
    # TMDB's own score must not be stored as an IMDb rating.
    assert updated["imdb_rating"] is None
    meta = json.loads(updated["meta_json"] or "{}")
    assert meta["tmdb"]["rating"] == 8.1 and meta["tmdb"]["votes"] == 123
    assert updated["tmdb_id"] == "42" and updated["imdb_id"] == "tt1234567"
    assert store.conn.execute(
        "SELECT 1 FROM assets WHERE title_id = ? AND kind = 'poster' AND status = 'pending'",
        (title_id,)).fetchone()
    assert store.conn.execute(
        "SELECT 1 FROM title_people WHERE title_id = ?", (title_id,)).fetchone()
    assert store.conn.execute(
        "SELECT 1 FROM sources WHERE title_id = ? AND site = 'tmdb'", (title_id,)).fetchone()


def test_enrich_title_not_found_marks_error_and_leaves_trailer_unknown(store, tmp_path):
    title_id = _title(store)
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    row = dict(store.title_by_id(title_id))
    result = enrich_title(store, settings, row, _FakeTmdb(found=False), logging.getLogger("test"))
    assert result["status"] == "not_found"
    errors = store.errors_list(status="open", stage="tmdb")
    assert len(errors) == 1 and errors[0]["kind"] == "permanent"
    trailer = store.conn.execute(
        "SELECT status FROM trailers WHERE title_id = ? AND kind = 'none'", (title_id,)).fetchone()
    assert trailer is None
