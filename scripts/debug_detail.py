from pathlib import Path

from catalog_scraper.parsers import f2m

html = Path("catalog_scraper/tests/fixtures/f2m-detail.html").read_text(encoding="utf-8")
data = f2m.parse_detail(html, "https://www.behnegar.top/88003/verity-2026/",
                        "https://www.behnegar.top")
for key in ("title_fa", "title_en", "year", "like_pct", "likes", "dislikes", "genres_fa",
            "countries", "languages", "release_dates", "site_updated_note", "banner_url",
            "trailers", "parse_health", "has_1080", "dual_audio"):
    print(key, "=", data[key])
print("versions:", [(v["audio"], v["season"], v["episodes_count"], len(v["links"]))
                    for v in data["versions"]])
