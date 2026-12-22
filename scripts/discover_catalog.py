"""One-off live discovery: save real fixtures and print selector facts.

Run:  python scripts/discover_catalog.py
"""

from __future__ import annotations

import json
import re
import sys
import time
from pathlib import Path
from urllib.parse import urljoin

import requests
from bs4 import BeautifulSoup

ROOT = Path(__file__).resolve().parent.parent
FIX = ROOT / "catalog_scraper" / "tests" / "fixtures"
FIX.mkdir(parents=True, exist_ok=True)

UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)
HEADERS = {
    "User-Agent": UA,
    "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
    "Accept-Language": "fa-IR,fa;q=0.9,en-US;q=0.8,en;q=0.7",
}


def load_cookies() -> dict[str, str]:
    path = ROOT / "scraper" / "output" / "cache" / "cookies.json"
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else {}
    except Exception:
        return {}


def make_session(cookies: dict[str, str]) -> requests.Session:
    s = requests.Session()
    s.headers.update(HEADERS)
    for k, v in cookies.items():
        s.cookies.set(k, v)
    return s


def fetch(s: requests.Session, url: str, name: str | None = None, **kw) -> requests.Response:
    print(f"\n=== GET {url}")
    try:
        r = s.get(url, timeout=40, allow_redirects=True, **kw)
    except Exception as exc:
        print(f"  !! error: {exc.__class__.__name__}: {exc}")
        raise
    print(f"  status={r.status_code} url={r.url} bytes={len(r.content)} ctype={r.headers.get('Content-Type')}")
    if name and r.status_code == 200 and "html" in (r.headers.get("Content-Type") or "html"):
        (FIX / name).write_text(r.text, encoding="utf-8", errors="replace")
        print(f"  saved fixture {name}")
    return r


def show(selector: str, soup: BeautifulSoup, limit: int = 5) -> None:
    nodes = soup.select(selector)
    print(f"  {selector!r} -> {len(nodes)}")
    for n in nodes[:limit]:
        text = re.sub(r"\s+", " ", n.get_text(" ")).strip()[:110]
        print(f"      {text}")


def inspect_f2m(s: requests.Session) -> None:
    for base in ("https://www.rayanvand.top", "https://www.behnegar.top"):
        try:
            r = fetch(s, base + "/", None)
        except Exception:
            continue
        if r.status_code == 200 and "authform" not in r.text.lower():
            print(f"  -> F2M base seems usable: {base} (final {r.url})")
            break

    r = fetch(s, "https://www.behnegar.top/movies/", "f2m-listing.html")
    if r.status_code == 200:
        soup = BeautifulSoup(r.text, "lxml")
        for sel in ("article.entry", "article", "a.stretched-link", "h2.entry-title",
                    ".entry-ganers a", ".entry-genres a", "a.next", ".page-numbers a",
                    "nav.pagination a", "img.wp-post-image"):
            show(sel, soup, 3)
        print("  pagination hrefs:", [a.get("href") for a in soup.select(".page-numbers a, nav a") if a.get("href")][:10])

    # --- one series detail ---
    link = None
    if r.status_code == 200:
        soup = BeautifulSoup(r.text, "lxml")
        for a in soup.select("article.entry a, a.stretched-link"):
            href = a.get("href") or ""
            if re.search(r"/\d+/", href):
                link = urljoin(r.url, href)
                break
    print("  detail link:", link)
    if link:
        d = fetch(s, link, "f2m-detail.html")
        if d.status_code == 200:
            soup = BeautifulSoup(d.text, "lxml")
            for sel in ("h1.entry-title", "figure.entry-poster img", "img.coverimg",
                        ".entry-excerpt", ".entry-genres a", "#post-intro", ".entry-meta",
                        "[class*=download]", "[id*=download]", "table", "button", "a[data-toggle]",
                        "iframe", "a[href*=trailer]", "[class*=trailer]"):
                show(sel, soup, 3)
            text = re.sub(r"\s+", " ", soup.get_text(" "))[:1500]
            print("  TEXT HEAD:", text)

    # --- sitemap / wp-json probes ---
    for path in ("/sitemap.xml", "/wp-json/wp/v2/posts?per_page=1", "/robots.txt"):
        try:
            p = fetch(s, "https://www.behnegar.top" + path, None)
            print("  body head:", re.sub(r"\s+", " ", p.text[:200]))
        except Exception:
            pass


def inspect_zard(s: requests.Session) -> None:
    r = fetch(s, "https://zardfilm.in/", "zard-home.html")
    if r.status_code == 200:
        soup = BeautifulSoup(r.text, "lxml")
        print("  title:", soup.title.get_text(strip=True) if soup.title else "-")
        for sel in ("a[href*=movie]", ".entry-title", "[class*=count]", "nav a"):
            show(sel, soup, 3)
    m = fetch(s, "https://zardfilm.in/movie/", "zard-listing.html")
    if m.status_code == 200:
        soup = BeautifulSoup(m.text, "lxml")
        for sel in ("article", ".entry-title a", ".page-numbers a", "a.next", "[class*=poster] img"):
            show(sel, soup, 3)
        hrefs = [a.get("href") for a in soup.select("article a, .entry-title a") if a.get("href")]
        print("  first item hrefs:", hrefs[:8])
        detail = None
        for href in hrefs:
            if re.search(r"zardfilm\.in/[^/]+/?$", href) and "movie" not in href:
                detail = href
                break
        print("  detail:", detail)
        if detail:
            d = fetch(s, detail, "zard-detail.html")
            if d.status_code == 200:
                soup = BeautifulSoup(d.text, "lxml")
                for sel in ("h1", ".entry-content", "script", "a[href*=player]", "a[href*=gapfilm]",
                            "a[href*=download]", "table", "[class*=cast]", "[class*=detail]"):
                    show(sel, soup, 3)
                text = re.sub(r"\s+", " ", soup.get_text(" "))[:1200]
                print("  TEXT HEAD:", text)
    for path in ("/sitemap.xml", "/wp-json/wp/v2/posts?per_page=1"):
        try:
            p = fetch(s, "https://zardfilm.in" + path, None)
            print("  body head:", re.sub(r"\s+", " ", p.text[:200]))
        except Exception:
            pass


def main() -> int:
    cookies = load_cookies()
    print("cookies:", len(cookies))
    s = make_session(cookies)
    inspect_f2m(s)
    time.sleep(1.5)
    inspect_zard(s)
    return 0


if __name__ == "__main__":
    sys.exit(main())
