"""Inspect saved fixtures and print the structures the parsers need."""

from __future__ import annotations

import re
from pathlib import Path

from bs4 import BeautifulSoup

ROOT = Path(__file__).resolve().parent.parent
FIX = ROOT / "catalog_scraper" / "tests" / "fixtures"


def soup_of(name: str) -> BeautifulSoup:
    return BeautifulSoup((FIX / name).read_text(encoding="utf-8", errors="replace"), "lxml")


def show(label: str, node, limit: int = 700) -> None:
    if node is None:
        print(f"-- {label}: NONE")
        return
    text = re.sub(r"\s+", " ", node.get_text(" ")).strip()
    print(f"-- {label}: {text[:limit]}")
    print(f"   attrs: {dict(node.attrs)}")


def series_listing() -> None:
    soup = soup_of("f2m-series-listing.html")
    print("### SERIES LISTING")
    for art in soup.select("article.entry")[:3]:
        print("  article classes:", art.get("class"))
        for a in art.find_all("a", href=True)[:4]:
            print("   a:", a.get("class"), "->", a["href"])
        title = art.select_one("h2, h3, .entry-title")
        print("   title:", re.sub(r"\s+", " ", (title.get_text(" ") if title else ""))[:100])


def detail() -> None:
    soup = soup_of("f2m-detail.html")
    print("\n### DETAIL")
    modal = soup.select_one("#trailerModal")
    show("trailerModal", modal, 900)
    if modal:
        for a in modal.find_all(["a", "iframe", "video", "source", "button"], href=True)[:6]:
            print("   modal link:", a.name, a.get("href"), a.get_text(" ", strip=True)[:40])
    print("\n-- meta rows:")
    for row in soup.select("#post-intro .entry-meta, #post-intro ul, #post-intro dl")[:6]:
        show("row", row, 500)
    print("\n-- labels in page:")
    text = re.sub(r"\s+", " ", soup.get_text(" "))
    for label in ("کارگردان", "نویسنده", "بازیگران", "کشور", "زبان", "مدت", "اکران", "انتشار", "IMDb", "امتیاز"):
        idx = text.find(label)
        if idx >= 0:
            print(f"   {label}: ...{text[idx:idx+130]}")
        else:
            print(f"   {label}: not found")
    print("\n-- people links:")
    people = [a["href"] for a in soup.find_all("a", href=True) if "person" in a["href"]]
    print("   ", people[:8])
    box = soup.select_one("#download, [id*=download]")
    if box:
        print("\n-- download box classes:", box.get("class"), "id:", box.get("id"))
        for child in box.find_all("div", recursive=False)[:4]:
            print("   child div:", child.get("class"))
        groups = box.select(".accordion-item, .card, .download-group, table")
        print("   groups:", len(groups))
        for g in groups[:2]:
            show("group", g, 400)
        for link in box.select("a[href]")[:10]:
            print("   link:", link.get_text(" ", strip=True)[:50], "->", link["href"][:140])


def zard() -> None:
    print("\n### ZARD POST CONTENT (wp-json)")
    soup = soup_of("zard-post-content.html")
    for tag in soup.find_all(True):
        attrs = {k: v for k, v in tag.attrs.items() if k in ("class", "id", "href", "src")}
        if attrs:
            print(f"   <{tag.name}> {attrs}")
    print("   TEXT:", re.sub(r"\s+", " ", soup.get_text(" "))[:900])


series_listing()
detail()
zard()
