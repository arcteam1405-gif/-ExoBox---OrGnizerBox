"""Offline tests for the Film2Media parser (real saved pages)."""

from __future__ import annotations

import pytest

from catalog_scraper.parsers import f2m
from conftest import fixture

BASE = "https://www.behnegar.top"
ITEM_REGEX = r"^/(\d+/[^/]+|series/[^/]+|animation/[^/]+)/?$"


def test_listing_cards():
    items = f2m.parse_listing(fixture("f2m-listing.html"), f"{BASE}/movies/", ITEM_REGEX)
    assert len(items) >= 20
    first = items[0]
    assert first["url"].startswith(BASE)
    assert first["title"]
    assert first["type"] == "movie"
    assert first["poster_url"].endswith((".jpg", ".jpeg", ".png", ".webp"))
    assert "-360x480" not in first["poster_url"]
    assert all("-360x480" not in item["poster_url"] for item in items)


def test_listing_series_type():
    items = f2m.parse_listing(fixture("f2m-series-listing.html"), f"{BASE}/series/", ITEM_REGEX)
    assert items
    assert all(item["type"] == "series" for item in items)
    assert any("young-hungry" in item["url"] for item in items)


def test_movie_detail():
    data = f2m.parse_detail(fixture("f2m-detail.html"), f"{BASE}/88003/verity-2026/", BASE)
    assert data["type"] == "movie"
    assert data["title_en"] == "Verity"
    assert data["title_fa"] == "وریتی"
    assert data["year"] == 2026
    assert data["like_pct"] == 71
    assert data["likes"] == 939 and data["dislikes"] == 396
    assert "جنایی" in data["genres_fa"]
    assert data["poster_url"].startswith("https://")
    assert data["banner_url"].startswith("https://")
    assert data["parse_health"]["ok"] is True


def test_movie_links_are_only_480_720():
    data = f2m.parse_detail(fixture("f2m-detail.html"), f"{BASE}/88003/verity-2026/", BASE)
    qualities = {link["quality"] for version in data["versions"] for link in version["links"]}
    assert qualities <= {480, 720}
    assert 720 in qualities
    assert data["has_1080"] == 1
    assert data["has_dub"] == 1 and data["has_hardsub"] == 1
    for version in data["versions"]:
        for link in version["links"]:
            assert "?" not in link["filename_norm"]
            assert link["filename_norm"].endswith(("verity.2026", "verity.2026.6ch",
                                                   "verity.2026.yify"))
    assert data["dual_audio"] == 1


def test_movie_metadata():
    data = f2m.parse_detail(fixture("f2m-detail.html"), f"{BASE}/88003/verity-2026/", BASE)
    assert data["countries"][0]["iso"] == "US"
    assert "انگلیسی" in data["languages"]
    assert data["release_dates"].get("release") == "1405/09/23"
    assert data["release_dates"].get("release_g") == "2026-12-14"
    assert "BluRay" in data["site_updated_note"]
    assert data["trailers"] and data["trailers"][0]["url"].endswith("_t.mp4")


def test_season_directory_index():
    files = f2m.parse_season_directory(
        fixture("f2m-season-index.html"),
        "https://qpd2b8fxntfab8d5s3n9qtnc.abrtech.top/xG3m/Film/New-Server/Series/"
        "Falling%20Skies/S01/")
    assert len(files) >= 10
    first = files[0]
    assert first["season"] == 1 and first["episode"] == 1
    assert first["filename_norm"].startswith("falling.skies.s01e01")
    assert first["quality"] in (480, 720, 1080)
    assert first["audio"] in {"hardsub", "dubbed_dual"}


def test_series_detail_versions_and_episodes():
    data = f2m.parse_detail(fixture("f2m-series-detail.html"),
                            f"{BASE}/series/young-hungry/", BASE)
    assert data["type"] == "series"
    assert data["title_en"] == "Young & Hungry"
    assert data["versions"], "no download groups parsed"
    seasons = {version["season"] for version in data["versions"]}
    assert {1, 2}.issubset(seasons)
    first = [v for v in data["versions"] if v["season"] == 1][0]
    assert first["episodes_count"] == 10
    assert first["audio"] == "hardsub"
    episodes = sorted(link["episode"] for link in first["links"] if link["episode"])
    assert episodes[:3] == [1, 2, 3]
    assert all(link["filename_norm"] for link in first["links"])
    assert data["latest_season"] >= 2
