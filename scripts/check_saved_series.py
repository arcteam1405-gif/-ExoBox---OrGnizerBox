from __future__ import annotations

import re
import sqlite3

import requests

conn = sqlite3.connect("catalog/catalog.sqlite3")
rows = conn.execute("SELECT site, url FROM sources").fetchall()
s = requests.Session()
import json
from pathlib import Path

cookies = json.loads(Path("state/cookies_f2m.json").read_text(encoding="utf-8"))
for k, v in cookies.items():
    s.cookies.set(k, v)
s.headers.update({"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/131 Safari/537.36"})

for site, url in rows[:1]:
    r = s.get(url, timeout=40)
    html = r.text
    print(url, r.status_code, len(html))
    print("has #downloads:", 'id="downloads"' in html, "| download-list:", html.count("download-list"),
          "| abrtech:", html.count("abrtech"), "| mkv:", html.count(".mkv"))
    from bs4 import BeautifulSoup
    soup = BeautifulSoup(html, "lxml")
    box = soup.select_one("#downloads")
    print("box text:", re.sub(r"\s+", " ", box.get_text(" "))[:600] if box else None)
    text = re.sub(r"\s+", " ", soup.get_text(" "))
    for word in ("بزودی", "به زودی", "در حال پخش", "قسمت"):
        i = text.find(word)
        print(f"  {word}:", text[max(0, i - 60): i + 60] if i >= 0 else "-")
    print("h1:", [h.get_text(" ", strip=True) for h in soup.select("h1.entry-title")])
    print("og:title:", (soup.find("meta", property="og:title") or {}).get("content"))
