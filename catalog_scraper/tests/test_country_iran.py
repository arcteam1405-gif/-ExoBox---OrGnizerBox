"""Country extraction, Iran inference and country-name normalisation."""

from __future__ import annotations

from catalog_scraper import metadata
from catalog_scraper.parsers import f2m, zard

BASE = "https://zardfilm.in"


def _zard_detail(info_html: str, body_extra: str = "") -> str:
    return f"""
<html dir="rtl" lang="fa-IR"><head>
  <title>دانلود فیلم Sample 2026 | زرد فیلم</title>
  <meta property="og:title" content="دانلود فیلم Sample 2026">
</head><body>
  <h1 class="zh-title">Sample</h1>
  <span class="zh-fa">نمونه</span>
  <div class="zh-info"><p>{info_html}</p></div>
  <div class="zh-story"><p>داستان نمونه.</p></div>
  {body_extra}
</body></html>
"""


def test_zard_keeps_country_without_iso_mapping():
    html = _zard_detail("ژانر درام · مدت ۱۰۰ دقیقه", "<p>کشور سازنده: Atlantis</p>")
    data = zard.parse_detail(html, BASE + "/movie/sample-2026/", BASE)
    assert data["countries"] == [{"fa": "Atlantis", "iso": None}]


def test_zard_reads_country_label_from_page_body():
    html = _zard_detail("ژانر درام · مدت ۱۰۰ دقیقه", "<p>کشور سازنده: ایران – ژانر: درام</p>")
    data = zard.parse_detail(html, BASE + "/movie/sample-2026/", BASE)
    derived = metadata.derive_fields(data)
    assert derived["countries"] == [{"fa": "ایران", "iso": "IR"}]
    assert derived["is_iranian"] == 1
    assert derived["country_inferred"] == 0


def test_zard_country_label_still_works_in_info_text():
    html = _zard_detail("محصول آمریکا · ژانر درام · مدت ۱۰۰ دقیقه")
    data = zard.parse_detail(html, BASE + "/movie/sample-2026/", BASE)
    assert data["countries"] == [{"fa": "آمریکا", "iso": "US"}]


def test_f2m_keeps_unknown_country_and_supports_country_label():
    body = """
<h1 class="title">Sample <span dir="ltr">Sample</span></h1>
<div class="intro">
  <span>کشور سازنده :</span> <a>Atlantis</a>
  <span>ژانر :</span> <a>درام</a>
</div>
<div class="story"><p>داستان نمونه.</p></div>
"""
    data = f2m.parse_detail(body, "https://www.behnegar.top/88003/sample-2026/", "https://www.behnegar.top")
    assert data["countries"] == [{"fa": "Atlantis", "iso": None}]


def test_inference_marks_explicit_iranian_title():
    derived = metadata.derive_fields(
        {
            "type": "movie",
            "title_fa": "ایرانی یک تصادف ساده",
            "title_en": "It Was Just an Accident",
            "countries": [],
        }
    )
    assert derived["countries"] == [{"fa": "ایران", "iso": "IR"}]
    assert derived["country_inferred"] == 1
    assert derived["is_iranian"] == 1


def test_inference_marks_persian_language():
    derived = metadata.derive_fields(
        {
            "type": "movie",
            "title_fa": "زخم کاری",
            "title_en": "Zakhm Kari",
            "languages": "[\"فارسی\"]",
            "countries": [],
        }
    )
    assert derived["countries"] == [{"fa": "ایران", "iso": "IR"}]
    assert derived["country_inferred"] == 1
    assert derived["is_iranian"] == 1


def test_inference_never_overrides_explicit_country():
    derived = metadata.derive_fields(
        {
            "type": "movie",
            "title_fa": "ایرانی یک تصادف ساده",
            "countries": [{"fa": "فرانسه", "iso": "FR"}],
        }
    )
    assert derived["countries"] == [{"fa": "فرانسه", "iso": "FR"}]
    assert derived["country_inferred"] == 0


def test_inference_does_not_guess_from_persian_text_alone():
    derived = metadata.derive_fields(
        {
            "type": "movie",
            "title_fa": "زخم کاری",
            "title_en": "زخم کاری",
            "plot_fa": "داستان یک خانواده در شهر.",
            "countries": [],
        }
    )
    assert derived["countries"] == []
    assert derived["country_inferred"] == 0


def test_country_names_are_canonicalised():
    countries = metadata.normalize_countries(
        [
            {"fa": "بریتانیا"},
            {"fa": "UK"},
            {"fa": "South Africa"},
            {"fa": "Malaysia"},
            {"fa": "Indonesia"},
            {"fa": "Kenya"},
        ]
    )
    assert countries == [
        {"fa": "انگلستان", "iso": "GB"},
        {"fa": "آفریقای جنوبی", "iso": "ZA"},
        {"fa": "مالزی", "iso": "MY"},
        {"fa": "اندونزی", "iso": "ID"},
        {"fa": "کنیا", "iso": "KE"},
    ]
