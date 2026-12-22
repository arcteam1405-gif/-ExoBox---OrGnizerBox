"""Inspect series detail, persons listing, zard home cards."""

from __future__ import annotations

import re
from pathlib import Path

from bs4 import BeautifulSoup

FIX = Path(__file__).resolve().parent.parent / "catalog_scraper" / "tests" / "fixtures"


def soup(name: str) -> BeautifulSoup:
    return BeautifulSoup((FIX / name).read_text(encoding="utf-8", errors="replace"), "lxml")


def txt(node) -> str:
    return re.sub(r"\s+", " ", node.get_text(" ")).strip() if node else ""


print("### SERIES DETAIL")
s = soup("f2m-series-detail.html")
print("h1:", txt(s.select_one("h1.entry-title")))
print("og:title:", (s.find("meta", property="og:title") or {}).get("content", "")[:120])
for group in s.select(".download-list")[:3]:
    print("\n GROUP:", group.get("class"), "|", txt(group.select_one("p.title"))[:90])
    lis = group.select("li")
    print("  li count:", len(lis))
    for li in lis[:3]:
        print("   row:", txt(li)[:200])
        link = li.select_one("a[href*=abrtech], a[download], a[href*='.mkv']")
        print("   link:", (link.get("href") if link else None))
print("\n download box headings:", [txt(h) for h in s.select("#downloads .section-title, #downloads h2, #downloads h3")][:6])
print(" status words:", [w for w in ("در حال پخش", "فصل اول", "قسمت", "کامل") if w in txt(s)][:6])
text = txt(s)
for label in ("کارگردان", "بازیگران", "کشور سازنده", "زبان", "وضعیت", "IMDb", "امتیاز", "مدت"):
    i = text.find(label)
    print(f" {label}:", text[i:i + 120] if i >= 0 else "-")

print("\n### PERSONS LISTING")
p = soup("f2m-persons.html")
print("anchors with /persons/:", [a["href"] for a in p.select("a[href*='/persons/']")][:6])
img = p.select_one("img")
print("first img:", (img.get("src") if img else None))
for blk in p.select("div, li, article")[:40]:
    a = blk.select_one("a[href*='/persons/']")
    if a and blk.get("class"):
        print(" card:", blk.get("class"), "->", a["href"], "|", txt(blk)[:60])
        break

print("\n### ZARD HOME CARD")
z = soup("zard-home.html")
anchor = z.select_one("a[href*='/movie/clayface-2026/']")
if anchor:
    card = anchor
    for _ in range(4):
        card = card.parent if card.parent else card
    print("card html:", re.sub(r"\s+", " ", str(card))[:1200])
print("nav links:", [(a.get_text(" ", strip=True)[:20], a["href"]) for a in z.select("nav a[href]")][:20])
