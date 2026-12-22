"""How are the per-episode links stored in the download box?"""

from __future__ import annotations

import re
from pathlib import Path

from bs4 import BeautifulSoup

FIX = Path(__file__).resolve().parent.parent / "catalog_scraper" / "tests" / "fixtures"
soup = BeautifulSoup((FIX / "f2m-series-detail.html").read_text(encoding="utf-8"), "lxml")
group = soup.select(".download-list")[0]
print("abrtech anchors in group:", len(group.select("a[href*=abrtech]")))
print("clipboard/data attrs:", len(group.select("[data-clipboard-text]")), len(group.select("[onclick]")))
for el in group.select("[onclick]")[:4]:
    print("  onclick el:", el.name, el.get("class"), re.sub(r"\s+", " ", el.get("onclick", ""))[:300])
for el in group.select("[data-clipboard-text]")[:2]:
    print("  clipboard:", el.get("data-clipboard-text")[:300])
raw = str(group)
print("\nRAW group (first 3000):\n", re.sub(r"\s+", " ", raw)[:3000])
print("\nDATA attrs found:", set(re.findall(r'(data-[a-z-]+)=', raw)))
print("\nSxxExx occurrences in group:", len(re.findall(r"S\d{2}E\d{2}", raw)))
print("\nALL hrefs in group:", [a["href"][:110] for a in group.select("a[href]")][:14])
