"""Fetch a modern Zard movie page and dump the download box markup."""

from __future__ import annotations

import re
from pathlib import Path

import requests
from bs4 import BeautifulSoup

s = requests.Session()
s.headers.update({
    "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/131.0.0.0 Safari/537.36",
    "Accept-Language": "fa-IR,fa;q=0.9",
})
for slug in ("clayface-2026", "wildwood-movie", "dexter-resurrection-2"):
    url = f"https://zardfilm.in/movie/{slug}/"
    r = s.get(url, timeout=40)
    print("\n===", url, r.status_code, len(r.text))
    if r.status_code != 200:
        print(re.sub(r"\s+", " ", r.text)[:160])
        continue
    soup = BeautifulSoup(r.text, "lxml")
    print("h1:", [h.get_text(" ", strip=True) for h in soup.select("h1")][:2])
    print("og:title:", (soup.find("meta", property="og:title") or {}).get("content"))
    print("player.php:", r.text.count("player.php"), "gapfilm:", r.text.count("gapfilm"),
          "firstart:", r.text.count("firstart"), "tarahipro:", r.text.count("tarahipro"),
          "zdl:", r.text.count("zdl-"), ".mkv:", r.text.count(".mkv"), "iframe:", len(soup.select("iframe")),
          "video:", len(soup.select("video")))
    ep = soup.select_one(".zdl-ep")
    if ep:
        print("EP HTML:", re.sub(r"\s+", " ", str(ep))[:900])
    season = soup.select_one(".zdl-season")
    if season:
        print("SEASON attrs:", season.attrs)
        print("qualities text:", re.sub(r"\s+", " ", season.get_text(" "))[:250])
    box = soup.select_one(".download-box")
    if box:
        print("BOX first 600:", re.sub(r"\s+", " ", str(box))[:600])
    if slug == "clayface-2026":
        Path("catalog_scraper/tests/fixtures/zard-movie.html").write_text(r.text, encoding="utf-8")
        print("saved fixture zard-movie.html")
