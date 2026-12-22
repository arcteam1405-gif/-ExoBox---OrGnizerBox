"""Live end-to-end check: movie links, old series seasons, one compressed trailer."""

from __future__ import annotations

import json

from catalog_scraper.config import Settings
from catalog_scraper.runner import Runner
from catalog_scraper.utils import setup_logging

settings = Settings.from_env()
settings.only_sites = ["f2m"]
settings.ensure_dirs()
logger = setup_logging(settings.log_path)
runner = Runner(settings, logger)
site = settings.site("f2m")
report = {}

try:
    runner.ensure_login(site)

    # 1) movie with the new download box
    movie = runner._fetch_one(site, "https://www.behnegar.top/88003/verity-2026/")
    title_id = runner.store.conn.execute(
        "SELECT id FROM titles WHERE title_en_norm = 'verity'").fetchone()["id"]
    rows = runner.store.conn.execute(
        "SELECT quality, season, episode, filename_norm FROM links WHERE title_id = ?",
        (title_id,)).fetchall()
    report["movie"] = {
        "title_en": movie["title_en"],
        "links": [dict(row) for row in rows][:8],
        "qualities": sorted({row["quality"] for row in rows}),
        "assets": runner.store.conn.execute(
            "SELECT kind, file_path, width, height FROM assets WHERE title_id = ?",
            (title_id,)).fetchall() and [dict(r) for r in runner.store.conn.execute(
                "SELECT kind, file_path, width, height, bytes FROM assets WHERE title_id = ?",
                (title_id,))],
    }

    # 2) old series: season directories
    series = runner._fetch_one(site, "https://www.behnegar.top/series/falling-skies/")
    report["series_pages"] = series.get("season_pages")
    series_id = runner.store.conn.execute(
        "SELECT id FROM titles WHERE title_en_norm = 'falling skies'").fetchone()["id"]
    if series["season_pages"]:
        added = runner._fetch_season(site, series["season_pages"][0]["url"], series_id)
        report["series_links_added"] = added
        report["series_links_total"] = runner.store.link_count(series_id)
        report["series_sample"] = [dict(row) for row in runner.store.conn.execute(
            "SELECT quality, season, episode, filename_norm FROM links "
            "WHERE title_id = ? LIMIT 5", (series_id,))]

    # 3) one trailer
    from catalog_scraper import media

    if movie["trailers"]:
        trailer = media.fetch_trailer(
            runner.client(site), title_id, movie["trailers"][0]["url"], settings, logger,
            "https://www.behnegar.top/88003/verity-2026/")
        report["trailer"] = {
            key: trailer.get(key) for key in
            ("status", "file_path", "duration_s", "width", "height",
             "bytes_raw", "bytes_compressed", "crf", "error")
        }
finally:
    runner.close()

print(json.dumps(report, ensure_ascii=False, indent=2))
