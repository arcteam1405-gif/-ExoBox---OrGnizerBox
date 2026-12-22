"""Inspect the real Zard detail page structure (new theme)."""

from __future__ import annotations

import re
from pathlib import Path

from bs4 import BeautifulSoup

html = Path("catalog_scraper/tests/fixtures/zard-detail.html").read_text(encoding="utf-8")
soup = BeautifulSoup(html, "lxml")

print("TITLE:", soup.title.get_text(strip=True) if soup.title else "-")
print("h1:", [re.sub(r"\s+", " ", h.get_text(" ")).strip() for h in soup.select("h1")][:2])
print("meta:", [(m.get("property") or m.get("name"), (m.get("content") or "")[:80])
                for m in soup.select("meta[property], meta[name]") if m.get("content")][:12])

print("\n--- elements with zdl / zbn / zf-btn / download words")
for selector in ("[class*=zdl]", "[class*=zbn]", "[class*=download]", "[id*=download]",
                 "[class*=player]", "[class*=ep]", "[class*=season]", "[class*=cast]",
                 "[class*=act]", "[class*=story]", "[class*=deta]"):
    nodes = soup.select(selector)
    if not nodes:
        continue
    print(f"\n{selector} -> {len(nodes)}")
    for node in nodes[:2]:
        print("  ", node.name, node.get("class"), node.get("id"),
              "|", re.sub(r"\s+", " ", node.get_text(" "))[:160])
        attrs = {k: v for k, v in node.attrs.items() if k not in ("class", "style")}
        if attrs:
            print("     attrs:", {k: str(v)[:120] for k, v in attrs.items()})

print("\n--- iframes:", [(i.get("src") or "")[:120] for i in soup.select("iframe")])
print("--- base64-ish attrs:")
for node in soup.find_all(True):
    for key, value in node.attrs.items():
        if isinstance(value, str) and len(value) > 40 and re.fullmatch(r"[A-Za-z0-9+/=]{40,}", value):
            print("   ", node.name, key, value[:80])

text = re.sub(r"\s+", " ", soup.get_text(" "))
for label in ("دانلود", "زیرنویس", "دوبله", "بازیگران", "کارگردان", "محصول", "ژانر", "مدت",
              "IMDb", "رده سنی", "امتیاز", "قسمت", "فصل"):
    idx = text.find(label)
    print(f"{label}:", text[max(0, idx - 40): idx + 100] if idx >= 0 else "-")

print("\n--- links (sample):")
seen = set()
for a in soup.select("a[href]"):
    href = a["href"]
    if href in seen or href.startswith("#"):
        continue
    seen.add(href)
    if re.search(r"\.(mkv|mp4)|player|download|srt", href):
        print("  ", a.get_text(" ", strip=True)[:30], "->", href[:140])
