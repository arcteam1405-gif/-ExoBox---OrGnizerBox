"""Phase 1: HexDL plugin corrections (documentary flag and IMDb rating).

The HTML fixtures are clearly synthetic; no original HexDL HTML was available
in the project. The deployed plugin file is scripts/plugins/hexdl_documentary.py.
"""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path

import pytest

PLUGIN_PATH = Path(__file__).resolve().parents[2] / "scripts" / "plugins" / "hexdl_documentary.py"
BASE = "https://hexdl.com"


def _load_plugin():
    spec = importlib.util.spec_from_file_location("hexdl_documentary_plugin", PLUGIN_PATH)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _page(*, title_en: str = "Sample Movie 2026", title_fa: str = "فیلم نمونه",
          genres=None, extra=None, body: str = "") -> str:
    schema = {
        "@context": "https://schema.org",
        "@type": "Movie",
        "name": title_en,
        "alternateName": title_en,
        "datePublished": "2026-01-01",
        "description": "A synthetic test page.",
        "genre": list(genres if genres is not None else ["Drama"]),
    }
    schema.update(extra or {})
    return f"""<!doctype html><html><head>
<script type="application/ld+json">{json.dumps(schema, ensure_ascii=False)}</script>
</head><body class="hex-cinema-content-movie">
<h1 class="hc-main-title"><span class="hc-title-fa">{title_fa}</span>
<span class="hc-sub-title">{title_en}</span></h1>
<div class="hc-article"><p>Synthetic synopsis text for the plugin test page.</p></div>
{body}
</body></html>"""


def test_non_documentary_page_is_not_marked_documentary():
    plugin = _load_plugin()
    data = plugin.parse_detail(_page(), BASE + "/sample-movie/", BASE)
    assert data["genres_fa"] == ["Drama"]
    assert data["is_documentary"] == 0


def test_documentary_genre_marks_documentary():
    plugin = _load_plugin()
    data = plugin.parse_detail(_page(genres=["Documentary"]), BASE + "/doc-movie/", BASE)
    assert data["is_documentary"] == 1


def test_documentary_archive_url_marks_documentary():
    plugin = _load_plugin()
    data = plugin.parse_detail(_page(), BASE + "/genre-movies/documentary-movie/sample-movie/", BASE)
    assert data["is_documentary"] == 1


def test_site_satisfaction_score_is_not_imdb_rating():
    plugin = _load_plugin()
    html = _page(extra={"aggregateRating": {
        "@type": "AggregateRating", "ratingValue": "9.51", "bestRating": 10,
        "worstRating": 1, "ratingCount": "120",
    }})
    data = plugin.parse_detail(html, BASE + "/sample-movie/", BASE)
    assert data["imdb_rating"] is None
    assert data["user_rating_pct"] is None


def test_explicit_imdb_label_is_accepted():
    plugin = _load_plugin()
    data = plugin.parse_detail(_page(body="<div class='meta'>IMDb: 7.1</div>"),
                               BASE + "/sample-movie/", BASE)
    assert data["imdb_rating"] == 7.1


def test_imdb_named_dom_element_and_persian_digits():
    plugin = _load_plugin()
    data = plugin.parse_detail(_page(body="<span class='hc-imdb-rating'>۹٫۲</span>"),
                               BASE + "/sample-movie/", BASE)
    assert data["imdb_rating"] == 9.2


def test_out_of_range_imdb_value_is_rejected():
    plugin = _load_plugin()
    data = plugin.parse_detail(_page(body="<span class='imdb-score'>95.1</span>"),
                               BASE + "/sample-movie/", BASE)
    assert data["imdb_rating"] is None


def test_imdb_specific_schema_aggregate_is_accepted():
    plugin = _load_plugin()
    html = _page(extra={
        "sameAs": "https://www.imdb.com/title/tt1234567/",
        "aggregateRating": {"@type": "AggregateRating", "ratingValue": "8.4", "bestRating": 10},
    })
    data = plugin.parse_detail(html, BASE + "/sample-movie/", BASE)
    assert data["imdb_rating"] == 8.4


def test_non_title_page_is_rejected():
    plugin = _load_plugin()
    html = """<html><body><h1>تبلیغات در هکس دانلود</h1>
    <div class="hc-article"><p>Page without title, year, genre or links.</p></article></body></html>"""
    with pytest.raises(ValueError, match="not a title page"):
        plugin.parse_detail(html, BASE + "/ads/", BASE)


@pytest.mark.parametrize(("visible", "original", "date", "year"), [
    ("1917 2019", "1917", "2019-12-25", 2019),
    ("2001: A Space Odyssey 1968", "2001: A Space Odyssey", "1968-04-03", 1968),
    ("Class of 1984", "Class of 1984", "1982-08-20", 1982),
])
def test_numbers_in_original_title_are_not_release_years(visible, original, date, year):
    plugin = _load_plugin()
    html = _page(title_en=visible, extra={"alternateName": original, "releaseDate": date})
    data = plugin.parse_detail(html, BASE + "/sample-movie/", BASE)
    assert data["title_en"] == original
    assert data["year"] == year


def test_signed_hls_content_url_is_a_direct_trailer():
    plugin = _load_plugin()
    html = _page(extra={"trailer": {"contentUrl": "/trailers/example.m3u8?key=a%20b&sig=c%2Fd"}})
    data = plugin.parse_detail(html, BASE + "/sample-movie/", BASE)
    assert data["trailers"] == [
        {"url": BASE + "/trailers/example.m3u8?key=a%20b&sig=c%2Fd", "kind": "direct"},
    ]
