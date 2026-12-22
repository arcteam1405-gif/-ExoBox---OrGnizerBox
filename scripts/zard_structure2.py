from __future__ import annotations

import re
from pathlib import Path

from bs4 import BeautifulSoup

html = Path("catalog_scraper/tests/fixtures/zard-movie.html").read_text(encoding="utf-8")
soup = BeautifulSoup(html, "lxml")
classes = sorted({c for node in soup.find_all(True) for c in (node.get("class") or [])
                  if c.startswith(("zh-", "zau-", "zfilm"))})
print("zh classes:", classes)
text = re.sub(r"\s+", " ", soup.get_text(" "))
for label in ("IMDb", "بازیگران", "کارگردان", "محصول", "ژانر", "رده سنی", "مدت", "خلاصه",
              "زیرنویس", "دوبله", "بودجه"):
    idx = text.find(label)
    print(f"{label}:", text[max(0, idx - 60): idx + 140] if idx >= 0 else "-")
for selector in ("[itemprop=ratingValue]", ".zh-imdb", "[class*=rating]", "[class*=imdb]",
                 ".zh-cast", ".zcast", "[class*=actor]", "[class*=meta]", ".zh-info"):
    nodes = soup.select(selector)
    if nodes:
        print(selector, "->", len(nodes), re.sub(r"\s+", " ", nodes[0].get_text(" "))[:120])
print("json-ld:", [re.sub(r"\s+", " ", s.string or "")[:300] for s in soup.select("script[type='application/ld+json']")][:2])
print("poster:", [(i.get("src") or "")[:120] for i in soup.select("img") if "poster" in (i.get("src") or "") or "cover" in (i.get("src") or "")][:4])
print("og:image:", (soup.find("meta", property="og:image") or {}).get("content"))
