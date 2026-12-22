"""Optional, separately invoked TMDB lookup. Never transmits a Zarfilm session or account."""
import getpass
import json
import re
import time

import httpx
from PIL import Image

from network import StopRun, Skip, UA, bounded
from storage import MB

NOTICE = "This product uses the TMDB API but is not endorsed or certified by TMDB."


class TMDB:
    def __init__(self, token, transport=None):
        self.token = token
        self.client = httpx.Client(timeout=30, follow_redirects=False, trust_env=False,
                                   headers={"User-Agent": UA}, transport=transport)
        self.last = None

    def request(self, path, image=False):
        headers = {} if image else {"Authorization": "Bearer " + self.token}
        host = "https://image.tmdb.org/t/p/" if image else "https://api.themoviedb.org/3/"
        if self.last is not None:
            time.sleep(max(0, 0.5 - (time.monotonic() - self.last)))
        self.last = time.monotonic()
        try:
            with self.client.stream("GET", host + path, headers=headers) as res:
                if res.status_code in (401, 403, 429) or res.status_code >= 500:
                    raise StopRun("tmdb_http_" + str(res.status_code))
                if res.status_code != 200:
                    raise Skip("tmdb_http_" + str(res.status_code))
                raw = bounded(res, 18 * MB if image else 2 * MB)
            return raw if image else json.loads(raw)
        except httpx.HTTPError as exc:
            raise StopRun("tmdb_network_error") from exc

    def enrich(self, store, row):
        kind = "movie" if row["type"] == "movie" else "tv"
        imdb = row["imdb_id"]
        if not re.fullmatch(r"tt\d{5,12}", imdb or ""):
            raise Skip("invalid_imdb_id")
        records = self.request(f"find/{imdb}?external_source=imdb_id").get(kind + "_results", [])
        if len(records) != 1 or not isinstance(records[0].get("id"), int):
            raise Skip("no_unique_match")
        match = records[0]
        ident = match["id"]
        url = row["url"]
        errors = []
        for role, field, size in (("poster", "poster_path", "w500"), ("banner", "backdrop_path", "w1280")):
            if store.db.execute("SELECT 1 FROM assets WHERE url=? AND role=? AND status='ok'", (url, role)).fetchone():
                continue
            path = match.get(field) or ""
            if not re.fullmatch(r"/[a-zA-Z0-9_-]+\.(jpg|png|webp)", path):
                continue
            src = "https://image.tmdb.org/t/p/" + size + path
            with store.db:
                try:
                    store.image(url, role, "tmdb", src, self.request(size + path, True))
                except (Skip, OSError, ValueError, Image.DecompressionBombError) as exc:
                    errors.append(role)
                    store.asset(url, role, "tmdb", src, "failed", note=type(exc).__name__)
        clips = self.request(f"{kind}/{ident}/videos?language=en-US").get("results", [])
        keys = [v["key"] for v in clips if v.get("type") == "Trailer" and v.get("official") is True
                and v.get("site") == "YouTube" and re.fullmatch(r"[\w-]{11}", v.get("key", ""))]
        video = "https://www.youtube.com/watch?v=" + keys[0] if keys else None
        return "partial" if errors else "matched", ident, video


def run(store, kind, limit, retry):
    print(NOTICE)
    rows = store.db.execute("""SELECT t.* FROM titles t LEFT JOIN enrichment e ON e.url=t.url
        WHERE t.level='detail' AND (t.type=? OR ?='both') AND t.imdb_id IS NOT NULL
        AND (e.status IS NULL OR (? AND e.status<>'matched') OR EXISTS(
            SELECT 1 FROM assets a WHERE a.url=t.url AND a.origin='tmdb' AND a.status='failed'))
        ORDER BY t.url LIMIT ?""", (kind, kind, retry, limit)).fetchall()
    if not rows:
        print("No eligible records with IMDb IDs.")
        return
    token = getpass.getpass("TMDB API Read Access Token (hidden): ").strip()
    if not token:
        raise StopRun("no_tmdb_token")
    api = TMDB(token)
    try:
        for i, row in enumerate(rows, 1):
            try:
                status, ident, video = api.enrich(store, row)
            except (Skip, ValueError, TypeError, AttributeError) as exc:
                status, ident, video = str(exc) if isinstance(exc, Skip) else "invalid_response", None, None
            with store.db:
                store.db.execute("INSERT OR REPLACE INTO enrichment(url,status,tmdb_id,youtube) VALUES(?,?,?,?)",
                                 (row["url"], status, ident, video))
            if i == 1 or i % 10 == 0 or i == len(rows):
                print(f"TMDB {i}/{len(rows)}", flush=True)
    finally:
        api.client.close()
