"""Round 3: series detail + person page fixtures, and row-level structures."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import requests
from bs4 import BeautifulSoup

ROOT = Path(__file__).resolve().parent.parent
FIX = ROOT / "catalog_scraper" / "tests" / "fixtures"
UA = ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
      "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")


def session() -> requests.Session:
    s = requests.Session()
    s.headers.update({"User-Agent": UA, "Accept-Language": "fa-IR,fa;q=0.9"})
    try:
        cookies = json.loads((ROOT / "scraper/output/cache/cookies.json").read_text(encoding="utf-8"))
    except Exception:
        cookies = {}
    for k, v in (cookies or {}).items():
        s.cookies.set(k, v)
    return s


def get(s, url, name):
    print(f"\n=== {url}")
    r = s.get(url, timeout=45)
    print("  status", r.status_code, "bytes", len(r.content))
    if r.status_code == 200:
        (FIX / name).write_text(r.text, encoding="utf-8", errors="replace")
        print("  saved", name)
    return r


def dump_download_rows() -> None:
    soup = BeautifulSoup((FIX / "f2m-detail.html").read_text(encoding="utf-8"), "lxml")
    for group in soup.select(".download-list"):
        print(f"\n### GROUP class={group.get('class')} id={group.get('id')}")
        head = group.find_previous(["h2", "h3", "h4", "div"])
        print("   prev heading:", re.sub(r"\s+", " ", head.get_text(" "))[:160] if head else None)
        rows = group.select("li, tr, .row, .download-item, .dl-item")
        print("   rows:", len(rows))
        for row in rows[:2]:
            print("   ROW html:", re.sub(r"\s+", " ", str(row))[:900])
        print("   raw head:", re.sub(r"\s+", " ", str(group))[:1200])


def dump_trailer() -> None:
    html = (FIX / "f2m-detail.html").read_text(encoding="utf-8")
    print("\n### TRAILER modal raw")
    idx = html.find('id="trailerModal"')
    print(re.sub(r"\s+", " ", html[idx: idx + 2500]))
    print("\n### data attributes with media")
    for m in re.finditer(r'data-[a-z-]+="(https?:[^"]*\.(?:mp4|webm|m3u8)[^"]*)"', html):
        print("  ", m.group(0)[:200])


def dump_zard_home() -> None:
    soup = BeautifulSoup((FIX / "zard-home.html").read_text(encoding="utf-8"), "lxml")
    print("\n### ZARD HOME counts")
    for node in soup.select("a[href]"):
        text = re.sub(r"\s+", " ", node.get_text(" ")).strip()
        if re.search(r"[۰-۹0-9][۰-۹0-9٬,]{2,}", text) and len(text) < 90:
            print(f"   {text[:70]!r} -> {node['href']}")


def dump_persons_listing() -> None:
    soup = BeautifulSoup((FIX / "f2m-persons.html").read_text(encoding="utf-8"), "lxml")
    print("\n### PERSONS listing")
    for card in soup.select("article, .person, .entry")[:3]:
        print("   card classes:", card.get("class"))
        for a in card.find_all("a", href=True)[:3]:
            print("     a ->", a["href"], "|", a.get_text(" ", strip=True)[:40])
        img = card.select_one("img")
        if img:
            print("     img:", (img.get("src") or img.get("data-src"))[:120])


def main() -> int:
    s = session()
    get(s, "https://www.behnegar.top/series/young-hungry/", "f2m-series-detail.html")
    get(s, "https://www.behnegar.top/persons/page/2/", "f2m-persons.html")
    dump_persons_listing()
    zard_sitemap = s.get("https://zardfilm.in/sitemap_index.xml", timeout=45)
    print("\n=== zard sitemap", zard_sitemap.status_code)
    print(re.sub(r"\s+", " ", zard_sitemap.text)[:900])
    f2m_sitemap = s.get("https://www.behnegar.top/sitemap.xml", timeout=45)
    print("\n=== f2m sitemap", f2m_sitemap.status_code)
    print(re.sub(r"\s+", " ", f2m_sitemap.text)[:700])
    dump_download_rows()
    dump_trailer()
    dump_zard_home()
    return 0


if __name__ == "__main__":
    sys.exit(main())
