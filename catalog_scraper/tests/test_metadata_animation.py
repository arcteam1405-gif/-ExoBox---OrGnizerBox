"""Regression tests: animation/anime detection and genre extraction.

The old logic searched the whole page text for "انیمیشن"/"انیمه". Every page
contains site-menu links with those words, so almost every title was marked
as animation and got those genres added.
"""

import json

from catalog_scraper import metadata
from catalog_scraper.parsers import zard


def _row(**overrides):
    base = {
        "type": "movie",
        "title_fa": "هیولا",
        "title_en": "Beast",
        "genres": json.dumps(["انیمه", "انیمیشن"], ensure_ascii=False),
        "is_animation": 1,
        "is_anime": 1,
        "animation_kind": "cartoon",
        "countries": "[]",
        "meta_json": json.dumps({
            "page_text": "فیلم سریال ژانر انیمیشن انیمه اکشن ... منوی سایت",
            "info_text": "فیلم اکشن درام هیجان انگیز هیولا Beast 2025",
            "fields": {"genres": ["اکشن", "درام", "هیجان انگیز"]},
        }, ensure_ascii=False),
    }
    base.update(overrides)
    return base


def test_site_menu_words_do_not_mark_title_as_animation():
    derived = metadata.derive_fields(_row())
    assert derived["is_animation"] == 0
    assert derived["is_anime"] == 0
    assert derived["animation_kind"] is None
    assert derived["animation_type"] is None
    assert derived["genres"] == ["اکشن", "درام", "هیجان‌انگیز"]


def test_real_anime_genre_is_kept():
    row = _row(
        title_fa="وان پیس",
        title_en="One Piece",
        meta_json=json.dumps({"fields": {"genres": ["اکشن", "انیمه"]}}, ensure_ascii=False),
    )
    derived = metadata.derive_fields(row)
    assert derived["is_anime"] == 1
    assert derived["is_animation"] == 1
    assert derived["animation_kind"] == "anime"
    assert derived["anime_type"] == "anime_movie"
    assert "انیمه" in derived["genres"]


def test_real_animation_genre_is_kept():
    row = _row(
        title_fa="داستان اسباب بازی 5",
        title_en="Toy Story 5",
        meta_json=json.dumps({"fields": {"genres": ["انیمیشن", "کمدی"]}}, ensure_ascii=False),
    )
    derived = metadata.derive_fields(row)
    assert derived["is_animation"] == 1
    assert derived["is_anime"] == 0
    assert derived["animation_kind"] == "cartoon"
    assert derived["genres"] == ["انیمیشن", "کمدی"]


def test_persian_and_english_animation_genres_normalize():
    for genre in ["انیمیشن", "پویانمایی", "کارتون", "Animation", "Animated", "Cartoon"]:
        row = _row(
            title_fa="فیلم نمونه",
            title_en="Sample Film",
            meta_json=json.dumps({"fields": {"genres": [genre]}}, ensure_ascii=False),
        )
        derived = metadata.derive_fields(row)
        assert derived["is_animation"] == 1, genre
        assert derived["is_anime"] == 0, genre
        assert derived["animation_kind"] == "cartoon", genre


def test_zard_label_genres_are_recovered_without_animation():
    row = _row(
        title_fa="ایتلو آرجونا",
        title_en="Itllu Arjuna",
        meta_json=json.dumps({
            "info_text": "فیلم اکشن درام ایتلو آرجونا Itllu Arjuna 2026 زیرنویس چسبیده IMDb 6.8",
            "fields": {"genres": []},
        }, ensure_ascii=False),
    )
    derived = metadata.derive_fields(row)
    assert derived["genres"] == ["اکشن", "درام"]
    assert derived["is_animation"] == 0
    assert derived["is_anime"] == 0


def test_extract_genres_from_label_text():
    assert metadata.extract_genres_from_text(
        "فیلم اکشن درام علمی تخیلی ماجراجویی The Batman 2022"
    ) == ["اکشن", "درام", "علمی تخیلی", "ماجراجویی"]
    assert metadata.extract_genres_from_text("سریال کمدی اداره The Office") == ["کمدی"]
    assert metadata.extract_genres_from_text("") == []


def test_zard_parser_reads_genres_from_label_template():
    html = (
        '<html><body><h1 class="zh-title">ایتلو آرجونا Itllu Arjuna 2026</h1>'
        '<div class="zh-info">فیلم اکشن درام ایتلو آرجونا Itllu Arjuna 2026 '
        'زیرنویس چسبیده IMDb 6.8 /10</div><div class="zh-story">خلاصه</div>'
        "</body></html>"
    )
    result = zard.parse_detail(html, "https://zardfilm.in/movie/itllu-arjuna-2026/",
                               "https://zardfilm.in")
    assert result["genres_fa"] == ["اکشن", "درام"]
    assert result["is_animation"] == 0
    assert result["is_anime"] == 0
