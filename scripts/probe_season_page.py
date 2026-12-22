from __future__ import annotations

import json
import re
from pathlib import Path

import requests
from bs4 import BeautifulSoup

s = requests.Session()
cookies = json.loads(Path("state/cookies_f2m.json").read_text(encoding="utf-8"))
for k, v in cookies.items():
    s.cookies.set(k, v)
s.headers.update({"User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/131 Safari/537.36"})

page = s.get("https://www.behnegar.top/series/falling-skies/", timeout=40)
soup = BeautifulSoup(page.text, "lxml")
links = []
for a in soup.select("#downloads a[href]"):
    text = re.sub(r"\s+", " ", a.get_text(" ")).strip()
    if "فصل" in text or "دانلود" in text:
        links.append((text[:40], a["href"]))
print("season links:", links[:10])

if links:
    url = links[0][1]
    r = s.get(url, timeout=40)
    print("season page:", url, r.status_code, len(r.text))
    Path("state/season-page.html").write_text(r.text, encoding="utf-8")
    soup2 = BeautifulSoup(r.text, "lxml")
    print("download-list:", len(soup2.select(".download-list")), "abrtech:", r.text.count("abrtech"),
          "mkv:", r.text.count(".mkv"), "SxxExx:", len(re.findall(r"S\d{2}E\d{2}", r.text)))
    print("h1:", [h.get_text(" ", strip=True) for h in soup2.select("h1")][:3])
    print("og:title:", (soup2.find("meta", property="og:title") or {}).get("content"))
    group = soup2.select_one(".download-list")
    if group:
        print("group class:", group.get("class"), "|", re.sub(r"\s+", " ", group.get_text(" "))[:300])
        print("first hrefs:", [a["href"][:120] for a in group.select("a[href]")][:6])
