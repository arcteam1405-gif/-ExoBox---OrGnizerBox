from pathlib import Path

from catalog_scraper.parsers import zard

for name, url in (("zard-movie.html", "https://zardfilm.in/movie/clayface-2026/"),
                  ("zard-series.html", "https://zardfilm.in/movie/dexter-resurrection-2/"),
                  ("zard-detail-synthetic.html", "https://zardfilm.in/movie/drummer-boy-2026/")):
    html = Path("catalog_scraper/tests/fixtures", name).read_text(encoding="utf-8")
    data = zard.parse_detail(html, url, "https://zardfilm.in")
    print("\n==", name)
    for key in ("title_fa", "title_en", "year", "type", "countries", "languages", "genres_fa",
                "imdb_rating", "user_rating_pct", "votes", "age_badge_site", "mpaa_rating",
                "runtime_min", "has_dub", "has_hardsub", "has_1080", "status",
                "latest_season", "latest_episode", "poster_url", "banner_url"):
        print(f"  {key} = {data[key]}")
    print("  versions:", [(v["audio"], v["season"], v["episodes_count"], len(v["links"]))
                          for v in data["versions"]])
    print("  qualities:", sorted({l["quality"] for v in data["versions"] for l in v["links"]}))
    print("  sample links:", [(l["quality"], l["season"], l["episode"], l["filename_norm"][:40])
                              for v in data["versions"] for l in v["links"]][:4])
    print("  cast:", [c["name_en"] for c in data["cast"]][:5], "| directors:", data["directors"])
    print("  warnings:", data["warnings"])
