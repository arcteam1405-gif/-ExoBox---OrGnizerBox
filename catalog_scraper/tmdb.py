"""TMDB enrichment: fill missing catalog data through the app's local proxy.

Only empty fields are filled; data from Film2Media / ZardFilm is never erased.
All requests go through ``settings.tmdb_proxy`` (the local HTTP proxy port that
the desktop app passes in), and the API key comes from settings.
"""

from __future__ import annotations

import json
import logging
import time
from typing import Any

import requests

from .config import Settings
from .http import classify_error
from .store import JSON_FIELDS, Store
from .utils import stable_id, title_norm, utc_now

IMAGE_BASE = "https://image.tmdb.org/t/p/original"
API_BASE = "https://api.themoviedb.org/3"

EN_GENRES_FA = {
    "Action": "اکشن", "Adventure": "ماجراجویی", "Animation": "انیمیشن", "Comedy": "کمدی",
    "Crime": "جنایی", "Documentary": "مستند", "Drama": "درام", "Family": "خانوادگی",
    "Fantasy": "فانتزی", "History": "تاریخی", "Horror": "ترسناک", "Music": "موسیقی",
    "Mystery": "معمایی", "Romance": "عاشقانه", "Science Fiction": "علمی تخیلی",
    "TV Movie": "فیلم تلویزیونی", "Thriller": "هیجان‌انگیز", "War": "جنگی",
    "Western": "وسترن", "Action & Adventure": "اکشن", "Sci-Fi & Fantasy": "علمی تخیلی",
    "Kids": "کودکان", "News": "خبری", "Reality": "واقع‌نما", "Soap": "سریال دنباله‌دار",
    "Talk": "گفتگو", "War & Politics": "جنگی",
}


class TmdbError(RuntimeError):
    def __init__(self, message: str, status: int = 0) -> None:
        super().__init__(message)
        self.status = status
        self.kind = classify_error(message, status)


class TmdbClient:
    def __init__(self, settings: Settings, logger: logging.Logger) -> None:
        self.settings = settings
        self.logger = logger
        self.api_key = (settings.tmdb_api_key or "").strip()
        self.proxy = (settings.tmdb_proxy or "").strip()
        self.session = requests.Session()
        self.session.headers.update({
            "User-Agent": "CinematecMac/1.0 (catalog-scraper)",
            "Accept": "application/json",
        })
        if self.proxy:
            self.session.proxies = {"http": self.proxy, "https": self.proxy}
        self._last = 0.0

    @property
    def enabled(self) -> bool:
        return bool(self.api_key)

    def _throttle(self) -> None:
        # TMDB rate limit: about 40 requests / 10s.
        elapsed = time.monotonic() - self._last
        if elapsed < 0.28:
            time.sleep(0.28 - elapsed)
        self._last = time.monotonic()

    def _get(self, path: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        if not self.api_key:
            raise TmdbError("TMDB API key is not configured")
        query = {"api_key": self.api_key, "language": "fa-IR"}
        query.update(params or {})
        url = f"{API_BASE}{path}"
        last: Exception | None = None
        for attempt in range(1, 4):
            self._throttle()
            try:
                response = self.session.get(url, params=query, timeout=25)
            except requests.RequestException as exc:
                last = exc
                if attempt < 3:
                    time.sleep(1.5 * attempt)
                    continue
                raise TmdbError(f"network error: {exc}") from exc
            if response.status_code == 429:
                wait = response.headers.get("Retry-After", "2")
                time.sleep(float(wait) if str(wait).isdigit() else 2.0)
                last = TmdbError("HTTP 429 rate limited", 429)
                continue
            if response.status_code >= 500:
                time.sleep(1.0 * attempt)
                last = TmdbError(f"HTTP {response.status_code}", response.status_code)
                continue
            if response.status_code == 404:
                return {}
            if response.status_code >= 400:
                raise TmdbError(f"HTTP {response.status_code}: {response.text[:200]}",
                                response.status_code)
            try:
                return response.json() or {}
            except ValueError as exc:
                raise TmdbError(f"invalid TMDB response: {exc}") from exc
        if isinstance(last, TmdbError):
            raise last
        raise TmdbError(f"TMDB request failed: {last}")

    # -- search --------------------------------------------------------
    def search(self, title_en: str, title_fa: str, year: int | None, kind: str,
               imdb_id: str = "", tmdb_id: str = "") -> dict[str, Any] | None:
        endpoint = "tv" if kind == "series" else "movie"
        if tmdb_id:
            return {"id": int(tmdb_id), "media_type": endpoint}
        if imdb_id:
            found = self._get(f"/find/{imdb_id}", {"external_source": "imdb_id"})
            key = "tv_results" if endpoint == "tv" else "movie_results"
            results = found.get(key) or []
            if results:
                item = results[0]
                return {"id": item.get("id"), "media_type": endpoint}
        queries: list[str] = []
        for value in (title_en, title_fa):
            value = (value or "").strip()
            if value and value not in queries:
                queries.append(value)
        best: dict[str, Any] | None = None
        best_score = -1.0
        for query in queries:
            params: dict[str, Any] = {"query": query}
            if year:
                params["year" if endpoint == "movie" else "first_air_date_year"] = int(year)
            try:
                data = self._get(f"/search/{endpoint}", params)
            except TmdbError:
                raise
            for item in data.get("results") or []:
                name = item.get("title") or item.get("name") or item.get("original_title") or ""
                date = item.get("release_date") or item.get("first_air_date") or ""
                item_year = int(date[:4]) if date[:4].isdigit() else None
                score = 0.0
                if title_norm(name) in {title_norm(title_en), title_norm(title_fa)} - {""}:
                    score += 5.0
                if year and item_year == int(year):
                    score += 4.0
                elif year and item_year and abs(item_year - int(year)) <= 1:
                    score += 2.0
                score += min(float(item.get("vote_count") or 0), 5000) / 5000.0
                if score > best_score:
                    best_score = score
                    best = {"id": item.get("id"), "media_type": endpoint}
            if best is not None and best_score >= 9.0:
                break
        if best is None or (year and best_score < 4.0):
            return None
        return best

    # -- details -------------------------------------------------------
    def enrich(self, tmdb_id: Any, kind: str) -> dict[str, Any]:
        endpoint = "tv" if kind == "series" else "movie"
        append = ("credits,images,external_ids,release_dates,keywords,videos,"
                  "alternative_titles,content_ratings")
        detail = self._get(f"/{endpoint}/{tmdb_id}",
                           {"append_to_response": append})
        if not detail:
            raise TmdbError("TMDB title not found", 404)
        english = self._get(f"/{endpoint}/{tmdb_id}",
                            {"language": "en-US", "append_to_response": "credits,videos"})
        return self._map(detail, english, kind)

    def _map(self, detail: dict[str, Any], english: dict[str, Any], kind: str) -> dict[str, Any]:
        is_tv = kind == "series"
        title_fa = (detail.get("title") or detail.get("name") or "").strip()
        title_en = (detail.get("original_title") or detail.get("original_name")
                    or english.get("title") or english.get("name")
                    or detail.get("title") or detail.get("name") or "").strip()
        # اگر عنوان فارسی TMDB لاتین بود، عنوان اصلی انگلیسی بهتر است.
        if title_fa and not any("\u0600" <= ch <= "\u06ff" for ch in title_fa):
            if english.get("title") or english.get("name"):
                title_en = english.get("title") or english.get("name") or title_en
        overview = (detail.get("overview") or "").strip()
        overview_en = (english.get("overview") or "").strip()
        date = detail.get("release_date") or detail.get("first_air_date") or ""
        year = int(date[:4]) if date[:4].isdigit() else None
        runtime = detail.get("runtime")
        if not runtime and detail.get("episode_run_time"):
            runtime = (detail.get("episode_run_time") or [None])[0]
        runtimes = detail.get("runtime")
        if is_tv:
            runtimes = None
        genres = []
        for item in detail.get("genres") or []:
            name = item.get("name") or ""
            if name and not any("\u0600" <= ch <= "\u06ff" for ch in name):
                name = EN_GENRES_FA.get(name, name)
            if name:
                genres.append(name)
        countries = []
        for code in (detail.get("origin_country") or []):
            if code and code not in [c.get("iso") for c in countries]:
                countries.append({"fa": code, "iso": code})
        languages = []
        for item in detail.get("spoken_languages") or []:
            name = item.get("english_name") or item.get("name") or ""
            if name and name not in languages:
                languages.append(name)
        studios = [item.get("name") for item in (detail.get("production_companies") or [])
                   if item.get("name")]
        directors: list[str] = []
        writers: list[str] = []
        cast: list[dict[str, Any]] = []
        credits = detail.get("credits") or {}
        for person in credits.get("crew") or []:
            name = person.get("name") or ""
            if not name:
                continue
            if person.get("job") == "Director":
                directors.append(name)
            if person.get("department") == "Writing":
                writers.append(name)
        for index, person in enumerate((credits.get("cast") or [])[:20], start=1):
            name = person.get("name") or ""
            if not name:
                continue
            cast.append({"name_en": name, "name_fa": "", "role_type": "actor",
                         "character_name": person.get("character") or "",
                         "billing_order": index})
        images = detail.get("images") or {}
        poster_path = detail.get("poster_path")
        if not poster_path:
            posters = images.get("posters") or []
            poster_path = posters[0].get("file_path") if posters else None
        banner_path = detail.get("backdrop_path")
        if not banner_path:
            backdrops = images.get("backdrops") or []
            banner_path = backdrops[0].get("file_path") if backdrops else None
        videos = ((detail.get("videos") or {}).get("results") or [])
        trailers: list[dict[str, str]] = []
        ranked = sorted(
            videos,
            key=lambda v: (0 if (v.get("site") or "").lower() == "youtube" else 1,
                           0 if (v.get("type") or "").lower() == "trailer" else 1,
                           0 if v.get("official") else 1,
                           -(v.get("size") or 0)),
        )
        for video in ranked:
            if (video.get("site") or "").lower() != "youtube" or not video.get("key"):
                continue
            if (video.get("type") or "").lower() not in ("trailer", "teaser"):
                continue
            url = f"https://www.youtube.com/watch?v={video['key']}"
            if url not in [t["url"] for t in trailers]:
                trailers.append({"url": url, "kind": "youtube"})
            if len(trailers) >= 2:
                break
        external = detail.get("external_ids") or {}
        imdb_id = external.get("imdb_id") or detail.get("imdb_id") or ""
        keywords = [item.get("name") for item in ((detail.get("keywords") or {}).get(
            "keywords" if not is_tv else "results") or []) if item.get("name")]
        aka = [item.get("title") for item in ((detail.get("alternative_titles") or {}).get(
            "titles" if not is_tv else "results") or []) if item.get("title")][:10]
        return {
            "tmdb_id": str(detail.get("id") or ""),
            "imdb_id": imdb_id,
            "title_en": title_en,
            "title_fa": title_fa,
            "synopsis_short": (overview or overview_en)[:500],
            "synopsis_full": overview or overview_en,
            "plot_fa": overview or overview_en,
            "year": year,
            "runtime_min": int(runtime) if runtime else None,
            # TMDB vote_average is TMDB's own user score, not an IMDb rating.
            "tmdb_rating": round(float(detail.get("vote_average") or 0), 1) or None,
            "tmdb_votes": detail.get("vote_count"),
            "countries": countries,
            "languages": languages,
            "genres": genres,
            "directors": directors[:8],
            "writers": writers[:8],
            "studios": studios[:8],
            "budget_usd": detail.get("budget") or None,
            "box_office_usd": detail.get("revenue") or None,
            "cast": cast,
            "poster_url": f"{IMAGE_BASE}{poster_path}" if poster_path else "",
            "banner_url": f"{IMAGE_BASE}{banner_path}" if banner_path else "",
            "trailers": trailers,
            "aka": aka,
            "keywords": keywords[:15],
            "site_published_at": detail.get("release_date") or detail.get("first_air_date") or "",
            "status": "upcoming" if detail.get("status") in ("Planned", "In Production") else "completed",
        }


def _is_empty(value: Any) -> bool:
    return value in (None, "", "[]", "{}", 0, 0.0) and not isinstance(value, bool)


def _json_list(value: Any) -> list[Any]:
    if isinstance(value, list):
        return value
    try:
        parsed = json.loads(value or "[]")
        return parsed if isinstance(parsed, list) else []
    except (TypeError, json.JSONDecodeError):
        return []


def enrich_title(store: Store, settings: Settings, row: dict[str, Any],
                 tmdb: TmdbClient, logger: logging.Logger) -> dict[str, Any]:
    """Enrich one stored title from TMDB. Returns a small status dict."""
    title_id = row["id"]
    title_name = row.get("title_fa") or row.get("title_en") or title_id
    kind = row.get("type") or "movie"
    try:
        found = tmdb.search(
            row.get("title_en") or "", row.get("title_fa") or "", row.get("year"),
            kind, imdb_id=row.get("imdb_id") or "", tmdb_id=row.get("tmdb_id") or "")
        if not found:
            store.record_error("tmdb", "not found on TMDB", title_id=title_id,
                               title_name=title_name, kind="permanent")
            store.upsert_source("tmdb", title_id, f"tmdb://{kind}/not-found",
                                parser_version="1.1.3")
            return {"status": "not_found"}
        data = tmdb.enrich(found["id"], kind)
    except TmdbError as exc:
        store.record_error("tmdb", str(exc), title_id=title_id, title_name=title_name,
                           kind=exc.kind)
        return {"status": "error", "error": str(exc)[:200]}

    columns = {col["name"] for col in store.conn.execute("PRAGMA table_info(titles)")}
    updates: dict[str, Any] = {}
    for field in ("title_fa", "title_en", "synopsis_short", "synopsis_full", "plot_fa",
                  "year", "runtime_min", "imdb_id", "tmdb_id", "budget_usd",
                  "box_office_usd"):
        value = data.get(field)
        if value is None or value == "":
            continue
        current = row.get(field)
        if field in ("imdb_id", "tmdb_id"):
            if not current:
                updates[field] = str(value)
        elif _is_empty(current):
            updates[field] = value
    for field in ("countries", "languages", "genres", "directors", "writers", "studios", "aka"):
        value = data.get(field) or []
        if value and not _json_list(row.get(field)):
            updates[field] = value
    if data.get("synopsis_full") and not row.get("plot_fa"):
        updates["plot_fa"] = data["synopsis_full"]
    if "title_en" in updates or "title_fa" in updates or "aka" in updates:
        base = updates.get("title_en") or row.get("title_en") or ""
        if base:
            updates["title_en_norm"] = title_norm(base)
    meta = _json_dict(row.get("meta_json"))
    tmdb_meta = {"tmdb": {"keywords": data.get("keywords") or [],
                          "tmdb_id": data.get("tmdb_id"),
                          "imdb_id": data.get("imdb_id"),
                          "rating": data.get("tmdb_rating"),
                          "votes": data.get("tmdb_votes")}}
    if meta.get("tmdb") != tmdb_meta["tmdb"]:
        meta["tmdb"] = tmdb_meta["tmdb"]
        updates["meta_json"] = json.dumps(meta, ensure_ascii=False)
    if updates:
        updates = {k: (json.dumps(v, ensure_ascii=False) if k in JSON_FIELDS and not isinstance(v, str)
                       else v) for k, v in updates.items() if k in columns}
        updates["updated_at"] = utc_now()
        cols = ", ".join(f"{key} = ?" for key in updates)
        with store.tx() as conn:
            conn.execute(f"UPDATE titles SET {cols} WHERE id = ?",
                         (*updates.values(), title_id))

    # people from TMDB only when the title has no cast yet
    has_cast = store.conn.execute(
        "SELECT 1 FROM title_people WHERE title_id = ? AND role_type = 'actor' LIMIT 1",
        (title_id,)).fetchone()
    if not has_cast and data.get("cast"):
        from .people import person_name_norm

        people = []
        for person in data["cast"]:
            display = person.get("name_en") or ""
            if not display:
                continue
            people.append({"name_en": display, "name_fa": "", "name_en_norm": person_name_norm(display),
                           "aliases": [display], "role_type": "actor",
                           "character_name": person.get("character_name") or "",
                           "billing_order": person.get("billing_order")})
        for role, key in (("director", "directors"), ("writer", "writers")):
            for index, name in enumerate(data.get(key) or [], start=1):
                people.append({"name_en": name, "name_en_norm": person_name_norm(name),
                               "role_type": role, "billing_order": index})
        if people:
            store.link_people(title_id, people)

    # poster / banner only if the site has no working image
    for kind_asset, url in (("poster", data.get("poster_url")),
                            ("banner", data.get("banner_url"))):
        if not url:
            continue
        existing = store.conn.execute(
            "SELECT 1 FROM assets WHERE title_id = ? AND kind = ? AND status = 'ok' LIMIT 1",
            (title_id, kind_asset)).fetchone()
        if existing:
            continue
        store.upsert_asset({"kind": kind_asset, "title_id": title_id, "source_url": url,
                            "status": "pending"})

    source_page = f"https://www.themoviedb.org/{'tv' if kind == 'series' else 'movie'}/{data.get('tmdb_id')}"
    store.upsert_source("tmdb", title_id, source_page, parser_version="1.1.3", item_status="parsed")
    for trailer in data.get("trailers") or []:
        trailer_kind = trailer.get("kind", "youtube")
        store.upsert_trailer({
            "title_id": title_id, "source_page": source_page, "source_url": trailer["url"],
            "kind": trailer_kind,
            "status": "pending" if trailer_kind == "direct" or settings.allow_ytdlp else "external_only",
        })

    store.resolve_error("tmdb", title_id=title_id)
    return {"status": "ok", "updated": len(updates),
            "trailers": len(data.get("trailers") or []),
            "poster": bool(data.get("poster_url")), "banner": bool(data.get("banner_url"))}


def _json_dict(value: Any) -> dict[str, Any]:
    if isinstance(value, dict):
        return dict(value)
    try:
        parsed = json.loads(value or "{}")
        return parsed if isinstance(parsed, dict) else {}
    except (TypeError, json.JSONDecodeError):
        return {}
