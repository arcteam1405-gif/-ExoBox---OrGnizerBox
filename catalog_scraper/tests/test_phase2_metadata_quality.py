"""Phase 2 metadata quality regressions: numeric validation and rating attribution."""

from __future__ import annotations

import io
import logging

import pytest
from PIL import Image

from catalog_scraper import media
from catalog_scraper.config import Settings
from catalog_scraper.store import Store
from catalog_scraper.tmdb import TmdbClient


def _store(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    return settings, Store(settings, logging.getLogger("phase2-metadata"))


def test_invalid_numeric_fields_are_rejected_on_insert(tmp_path):
    _settings, store = _store(tmp_path)
    title_id = store.upsert_title({
        "type": "movie", "title_en": "Bad Numbers", "title_en_norm": "bad numbers",
        "year": 2024, "imdb_rating": 95.1, "votes": -5, "runtime_min": 0,
        "user_rating_pct": 140,
    })
    row = store.title_by_id(title_id)
    assert row["imdb_rating"] is None
    assert row["votes"] is None
    assert row["runtime_min"] is None
    assert row["user_rating_pct"] is None

    other = store.upsert_title({
        "type": "movie", "title_en": "Text Rating", "title_en_norm": "text rating",
        "year": 2024, "imdb_rating": "not-a-number", "votes": "abc",
    })
    assert store.title_by_id(other)["imdb_rating"] is None
    store.close()


@pytest.mark.parametrize("bad", [0, 0.0, -1, 10.01, 95.1, "nan", "inf", "abc", ""])
def test_invalid_refresh_never_replaces_valid_rating(tmp_path, bad):
    _settings, store = _store(tmp_path)
    title_id = store.upsert_title({
        "type": "movie", "title_en": "Keep Rating", "title_en_norm": "keep rating",
        "year": 2024, "imdb_rating": 7.4, "votes": 1200, "runtime_min": 110,
        "user_rating_pct": 88,
    })
    store.upsert_title({
        "type": "movie", "title_en": "Keep Rating", "title_en_norm": "keep rating",
        "year": 2024, "imdb_rating": bad, "votes": -2, "runtime_min": -10,
        "user_rating_pct": 500,
    }, title_id=title_id)
    row = store.title_by_id(title_id)
    assert row["imdb_rating"] == 7.4
    assert row["votes"] == 1200
    assert row["runtime_min"] == 110
    assert row["user_rating_pct"] == 88
    store.close()


def test_valid_rating_boundaries_are_kept(tmp_path):
    _settings, store = _store(tmp_path)
    low = store.upsert_title({
        "type": "movie", "title_en": "Low", "title_en_norm": "low",
        "year": 2024, "imdb_rating": 0.1, "votes": 0, "user_rating_pct": 0,
    })
    high = store.upsert_title({
        "type": "movie", "title_en": "High", "title_en_norm": "high",
        "year": 2024, "imdb_rating": 10, "votes": 100, "user_rating_pct": 100,
    })
    assert store.title_by_id(low)["imdb_rating"] == 0.1
    assert store.title_by_id(high)["imdb_rating"] == 10.0
    store.close()


def test_tmdb_score_is_not_mapped_to_imdb_rating(tmp_path):
    # _map is pure; instantiate a client with a dummy key (no network call).
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state",
                        tmdb_api_key="dummy")
    client = TmdbClient(settings, logging.getLogger("phase2-metadata"))
    detail = {
        "id": 42, "title": "Sample", "original_title": "Sample",
        "overview": "Synopsis", "release_date": "2024-01-01", "runtime": 100,
        "vote_average": 8.4, "vote_count": 512, "genres": [{"name": "Drama"}],
        "origin_country": ["US"], "spoken_languages": [{"english_name": "English"}],
        "production_companies": [{"name": "Studio"}],
        "credits": {"crew": [{"name": "Jane Director", "job": "Director"}],
                    "cast": [{"name": "John Actor", "character": "Hero"}]},
        "external_ids": {"imdb_id": "tt1234567"},
    }
    mapped = client._map(detail, {}, "movie")
    assert mapped["tmdb_rating"] == 8.4
    assert mapped["tmdb_votes"] == 512
    assert "imdb_rating" not in mapped
    assert mapped["imdb_id"] == "tt1234567"


def test_tiny_placeholder_image_is_rejected(tmp_path):
    path = tmp_path / "pixel.png"
    buffer = io.BytesIO()
    Image.new("RGB", (1, 1), (255, 255, 255)).save(buffer, "PNG")
    path.write_bytes(buffer.getvalue())
    ok, width, height, error = media.validate_image(path)
    assert ok is False and width == 0 and height == 0
    assert "placeholder" in error.lower()
