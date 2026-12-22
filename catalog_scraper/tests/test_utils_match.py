"""Normalisation helpers used by both the scraper and the desktop app."""

from __future__ import annotations

from catalog_scraper.people import person_name_norm
from catalog_scraper.utils import (
    country_to_iso,
    filename_norm,
    jalali_to_gregorian,
    parse_release_name,
    title_norm,
)


def test_title_norm_unifies_persian_and_punctuation():
    assert title_norm("Sword & Silence") == "sword and silence"
    assert title_norm("The Last of Us") == "last of us"
    assert title_norm("يک كتاب") == title_norm("یک کتاب")


def test_filename_norm_drops_quality_and_group():
    assert filename_norm("Verity.2026.1080p.WEB-DL.Farsi.Dubbed.Film2Media.mkv") == \
        filename_norm("Verity.2026.720p.WEB-DL.Farsi.Dubbed.Film2Media.mkv")
    norm = filename_norm("Young.and.Hungry.S01E01.720p.WEB-DL.PaHe.Farsi.Sub.Film2Media.mkv")
    assert "720" not in norm and "film2media" not in norm
    assert norm == "young.and.hungry.s01e01"


def test_parse_release_name():
    parsed = parse_release_name("Sword.and.Silence.S01E09.1080p.WEB-DL.Farsi.Sub.Film2Media.mkv")
    assert parsed["title"] == "Sword and Silence"
    assert (parsed["season"], parsed["episode"]) == (1, 9)
    assert parsed["quality"] == 1080
    assert parsed["audio"] == "hardsub"

    movie = parse_release_name("Drummer.Boy.2026.720p.ZF.mkv")
    assert movie["year"] == 2026 and movie["quality"] == 720
    assert movie["season"] is None


def test_country_iso_map():
    assert country_to_iso("آمریکا") == "US"
    assert country_to_iso("United States") == "US"
    assert country_to_iso("کره جنوبی") == "KR"
    assert country_to_iso("England") is None


def test_jalali_conversion():
    assert jalali_to_gregorian("1405/09/23") == ("1405/09/23", "2026-12-14")
    assert jalali_to_gregorian("—") is None


def test_person_name_norm():
    assert person_name_norm("Tom  Hanks") == "tom hanks"
