"""Tests for the ZardFilm parser.

The detail fixture is synthetic (real pages answered 451 from the build
machine) and is clearly marked as such. The listing/home fixture is real.
"""

from __future__ import annotations

from catalog_scraper.parsers import zard
from conftest import fixture

BASE = "https://zardfilm.in"


def test_home_listing_real():
    cards = zard.parse_listing(fixture("zard-home.html"), BASE + "/", r"^/movie/[^/]+/?$")
    urls = [card["url"] for card in cards]
    assert any("clayface-2026" in url for url in urls)
    assert all(url.startswith(BASE) for url in urls)
    rated = [card for card in cards if card.get("imdb_rating")]
    assert rated, "IMDb ratings are part of the card text"


def test_detail_basics():
    data = zard.parse_detail(fixture("zard-detail-synthetic.html"),
                            BASE + "/movie/drummer-boy-2026/", BASE)
    assert data["title_en"] == "Drummer Boy"
    assert data["year"] == 2026
    assert data["type"] == "series"  # the page mentions a season/episode block
    assert data["mpaa_rating"] == "PG-13"
    assert data["age_badge_site"].startswith("+18")
    assert data["runtime_min"] == 102
    assert data["directors"] == ["Chris Columbus"]
    assert data["writers"] == ["Sara Smith"]
    assert data["budget_usd"] == 30_000_000
    assert data["box_office_usd"] == 120_000_000
    assert data["imdb_rating"] == 6.9


def test_base64_player_is_decoded():
    data = zard.parse_detail(fixture("zard-detail-synthetic.html"),
                            BASE + "/movie/drummer-boy-2026/", BASE)
    assert data["banner_url"].endswith("1024x597.webp")
    assert data["subtitles"] and data["subtitles"][0]["url"].endswith(".srt")


def test_gateway_quality_mapping_and_1080_flag():
    data = zard.parse_detail(fixture("zard-detail-synthetic.html"),
                            BASE + "/movie/drummer-boy-2026/", BASE)
    qualities = {link["quality"] for version in data["versions"] for link in version["links"]}
    assert qualities <= {480, 720}
    assert 720 in qualities and 480 in qualities
    assert data["has_1080"] == 1
    assert data["has_dub"] == 1 and data["has_hardsub"] == 1


def test_cast_dedupe():
    data = zard.parse_detail(fixture("zard-detail-synthetic.html"),
                            BASE + "/movie/drummer-boy-2026/", BASE)
    names = [person["name_en"] for person in data["cast"]]
    assert names.count("Tom Hanks") == 1
    assert "Emma Stone" in names
