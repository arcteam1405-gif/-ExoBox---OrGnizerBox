"""Second discovery round: pagination, series page, persons, trailer, Zard 451 + wp-json."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

import requests
from bs4 import BeautifulSoup

ROOT = Path(__file__).resolve().parent.parent
FIX = ROOT / "catalog_scraper" / "tests" / "fixtures"
FIX.mkdir(parents=True, exist_ok=True)

UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
)


def session() -> requests.Session:
    s = requests.Session()
    s.headers.update({
        "User-Agent": UA,
        "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        "Accept-Language": "fa-IR,fa;q=0.9,en-US;q=0.8,en;q=0.7",
    })
    try:
        cookies = json.loads((ROOT / "scraper/output/cache/cookies.json").read_text(encoding="utf-8"))
    except Exception:
        cookies = {}
    for k, v in (cookies or {}).items():
        s.cookies.set(k, v)
    return s


def get(s, url, name=None, save=True):
    print(f"\n=== GET {url}")
    r = s.get(url, timeout=45)
    print(f"  status={r.status_code} final={r.url} bytes={len(r.content)}")
    if save and name and r.status_code == 200 and "html" in (r.headers.get("Content-Type") or ""):
        (FIX / name).write_text(r.text, encoding="utf-8", errors="replace")
        print(f"  saved {name}")
    return r


def main() -> int:
    s = session()

    # ---------- F2M pagination + series ----------
    for url in ("https://www.behnegar.top/movies/page/2/",):
        r = get(s, url, None)
        if r.status_code == 200:
            soup = BeautifulSoup(r.text, "lxml")
            print("  items:", len(soup.select("article.entry")), "title:", soup.title.get_text(strip=True))
            last = [a.get("href") for a in soup.select("a.page-numbers, .pagination a, .page-link")]
            print("  pagination links:", last[:12])

    r = get(s, "https://www.behnegar.top/series/", "f2m-series-listing.html")
    series_link = None
    if r.status_code == 200:
        soup = BeautifulSoup(r.text, "lxml")
        print("  items:", len(soup.select("article.entry")))
        for a in soup.select("article.entry a, a.stretched-link"):
            href = a.get("href") or ""
            if re.search(r"/\d+/", href):
                series_link = href
                break
        print("  series link:", series_link)
        print("  pagination:", [a.get("href") for a in soup.select("a.page-numbers, .pagination a")][:10])
    if series_link:
        d = get(s, series_link, "f2m-series-detail.html")
        if d.status_code == 200:
            soup = BeautifulSoup(d.text, "lxml")
            print("  download box html len:", len(str(soup.select_one('[id*=download]') or "")))
            box = soup.select_one("[id*=download]")
            if box:
                print("  BOX HEAD:", re.sub(r"\s+", " ", box.get_text(" "))[:600])
                print("  box classes:", box.get("class"), box.get("id"))
                for link in box.select("a[href]")[:6]:
                    print("   LINK:", link.get_text(" ", strip=True)[:40], "->", link["href"][:160])
                print("  group selectors:", [f"{t.name}.{'.'.join(t.get('class') or [])}"
                                             for t in box.select("div, table")][:12])
    # --- person page ---
    r = get(s, "https://www.behnegar.top/persons/", "f2m-persons.html")
    if r.status_code == 200:
        soup = BeautifulSoup(r.text, "lxml")
        print("  persons links:", [a.get("href") for a in soup.select("a[href]") if "/person" in (a.get("href") or "")][:8])

    # --- trailer: look inside detail fixture ---
    html = (FIX / "f2m-detail.html").read_text(encoding="utf-8", errors="replace")
    print("\n--- trailer search in f2m-detail.html")
    for m in re.finditer(r"تریلر", html):
        print("  ...", re.sub(r"\s+", " ", html[max(0, m.start() - 300): m.start() + 300])[:420])
        break
    print("  trailer words:", html.count("تریلر"))
    for token in ("trailer", "teaser", "پخش تریلر", "modal", "youtube", "aparat"):
        print(f"  count {token!r}:", html.lower().count(token.lower()))

    # ---------- Zard ----------
    r = get(s, "https://zardfilm.in/movie/", None)
    if r.status_code == 451:
        print("  451 BODY:", re.sub(r"\s+", " ", r.text)[:400])
    r2 = s.get("https://zardfilm.in/movie/", timeout=45, headers={"Accept-Language": "en-US,en;q=0.9"})
    print("  retry en header:", r2.status_code, re.sub(r"\s+", " ", r2.text)[:150])

    api = get(s, "https://zardfilm.in/wp-json/wp/v2/posts?per_page=1", None, save=False)
    if api.status_code == 200:
        data = api.json()
        if data:
            post = data[0]
            print("  post keys:", list(post.keys())[:20])
            print("  link:", post.get("link"))
            content = post.get("content", {}).get("rendered", "")
            print("  content len:", len(content))
            (FIX / "zard-post-content.html").write_text(content, encoding="utf-8", errors="replace")
            soup = BeautifulSoup(content, "lxml")
            for sel in ("h1", "a[href*=player]", "a[href*=download]", "img", "iframe"):
                nodes = soup.select(sel)
                print(f"   {sel} -> {len(nodes)}", [ (n.get('href') or n.get('src') or '')[:90] for n in nodes[:3]])
    # try a detail page
    url = "https://zardfilm.in/?p=118666"
    d = get(s, url, "zard-detail.html")
    if d.status_code == 451:
        print("  451 on detail too:", re.sub(r"\s+", " ", d.text)[:300])
    return 0


if __name__ == "__main__":
    sys.exit(main())
