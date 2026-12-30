"""M9 - orchestration: phases, checkpointing, cancellation, report."""

from __future__ import annotations

import json
import logging
import os
import re
import signal
import sqlite3
import time
from pathlib import Path
from typing import Any
from urllib.parse import unquote, urlparse

from . import discovery, media, metadata, qa
from .auth import CaptchaAborted, LoginError, LoginManager, build_provider
from .config import Settings, SiteConfig
from .http import AuthExpired, Blocked, GeoBlocked, HttpClient, HttpError, is_movie_download
from .matchdoc import write_integration_md
from .parsers import PARSER_VERSION, PARSERS
from .people import merge_people, person_name_norm
from .store import JSON_FIELDS, Store
from .utils import (
    filename_norm,
    host_of,
    human_size,
    log_operation,
    normalize_url,
    sha256_file,
    slugify,
    stable_id,
    title_norm,
    utc_now,
    write_json_atomic,
    write_text_atomic,
)

CORE_FIELDS = ("title_fa", "title_en", "year", "countries", "genres_fa", "synopsis_short",
               "poster_url", "languages", "imdb_rating", "status")


class Runner:
    def __init__(self, settings: Settings, logger: logging.Logger,
                 captcha_mode: str = "local") -> None:
        self.settings = settings.ensure_dirs()
        self.logger = logger
        self.store = Store(settings, logger)
        self.captcha_mode = captcha_mode
        self._clients: dict[str, HttpClient] = {}
        self._logins: dict[str, LoginManager] = {}
        self._stop = False
        self._stop_file = self.settings.state / "stop.flag"
        self._deadline = time.monotonic() + settings.budget_hours * 3600 if settings.budget_hours else 0
        self._html_dir = settings.state / "html"
        if settings.save_html:
            self._html_dir.mkdir(parents=True, exist_ok=True)

    # -- live status (the desktop app polls this file) ------------------
    def _write_status(self, state: str, site: str = "",
                      extra: dict[str, Any] | None = None) -> None:
        try:
            payload: dict[str, Any] = {
                "state": state,
                "site": site,
                "pid": os.getpid(),
                "updated_at": utc_now(),
            }
            # A busy database must not make the whole status write fail: keep the
            # last known counters and still publish state/progress to the app.
            stats = None
            try:
                stats = self.store.stats()
            except Exception:
                stats = getattr(self, "_last_status_stats", None)
            if stats is not None:
                self._last_status_stats = stats
                payload["stats"] = stats
            try:
                payload["queue"] = self.store.queue_counts()
            except Exception:
                payload["queue"] = getattr(self, "_last_status_queue", {})
            else:
                self._last_status_queue = payload["queue"]
            if extra:
                payload["progress"] = extra
            status_file = self.settings.state / "catalog_status.json"
            for attempt in range(5):
                try:
                    write_json_atomic(status_file, payload)
                    break
                except OSError as exc:
                    # The app/UI may read the status file while we replace it; on
                    # Windows that is a brief WinError 5/32, not a dead status writer.
                    transient = (isinstance(exc, PermissionError)
                                 or getattr(exc, "winerror", None) in (5, 32))
                    if not transient or attempt == 4:
                        raise
                    time.sleep(0.1 * (attempt + 1))
        except Exception as exc:  # never let status writing stop the crawl
            self.logger.warning("status write failed: %s", exc)

    # -- helpers -------------------------------------------------------
    def client(self, site: SiteConfig) -> HttpClient:
        if site.key not in self._clients:
            self._clients[site.key] = HttpClient(site, self.settings, self.logger)
        return self._clients[site.key]

    @staticmethod
    def _parser_version(site_key: str) -> str:
        parser = PARSERS.get(site_key)
        return str(getattr(parser, "VERSION", None) or getattr(parser, "PARSER_VERSION", None)
                   or PARSER_VERSION)

    def login(self, site: SiteConfig) -> LoginManager | None:
        if not (site.requires_login or site.login_optional):
            return None
        if site.key not in self._logins:
            self._logins[site.key] = LoginManager(
                self.client(site), site, self.settings,
                build_provider(self.settings, self.captcha_mode), self.logger,
                optional=bool(site.login_optional and not site.requires_login))
        return self._logins[site.key]

    def ensure_login(self, site: SiteConfig) -> None:
        manager = self.login(site)
        if manager is not None:
            manager.ensure_login()

    def close(self) -> None:
        for client in self._clients.values():
            client.close()
        self.store.close()

    def _time_left(self) -> bool:
        if self._deadline and time.monotonic() > self._deadline:
            self.logger.warning("time budget reached (%.1fh) - stopping cleanly",
                                self.settings.budget_hours)
            return False
        if not self._stop and self._stop_file.exists():
            self._stop = True
            self.logger.warning("stop request received - finishing the current item, then stopping")
        return not self._stop

    def reset_stop(self) -> None:
        """شروع تازه: پرچم توقف اجرای قبلی پاک شود تا موتور بی‌وقفه ادامه دهد."""
        self._stop = False
        try:
            self._stop_file.unlink(missing_ok=True)
        except OSError:
            pass

    def _sleep_interruptible(self, seconds: float) -> bool:
        """خواب کوتاه بین دورها؛ با درخواست توقف یا پرچم توقف فوراً بیدار می‌شود."""
        end = time.monotonic() + max(0.0, float(seconds))
        while time.monotonic() < end:
            if not self._time_left():
                return False
            self._write_status("waiting", "", {"stage": "sleep", "next_cycle_in_s": int(end - time.monotonic())})
            step = min(5.0, end - time.monotonic())
            if step > 0:
                time.sleep(max(0.1, step))
        return self._time_left()

    def cancel(self, *_args: Any) -> None:
        self._stop = True
        self.logger.warning("Ctrl+C received - finishing the current item, then stopping")

    # -- phases --------------------------------------------------------
    def preflight(self) -> dict[str, Any]:
        report: dict[str, Any] = {"sites": {}, "media": media.preflight(self.settings, self.logger)}
        for site in self.settings.active_sites():
            try:
                discovery.preflight(self.client(site), site, self.logger)
                report["sites"][site.key] = {"ok": True, "iran_ip_required": site.requires_iran_ip}
            except GeoBlocked as exc:
                report["sites"][site.key] = {"ok": False, "error": "GEO_BLOCKED", "detail": str(exc)}
                self.logger.error("[%s] GEO_BLOCKED: %s", site.key, exc)
            except Exception as exc:
                report["sites"][site.key] = {"ok": False, "error": str(exc)}
                self.logger.error("[%s] preflight failed: %s", site.key, exc)
        return report

    def login_all(self) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for site in self.settings.active_sites():
            manager = self.login(site)
            if manager is None:
                result[site.key] = "no_login_needed"
                continue
            try:
                manager.ensure_login()
                result[site.key] = "logged_in"
            except GeoBlocked as exc:
                result[site.key] = f"GEO_BLOCKED: {exc}"
            except Exception as exc:
                result[site.key] = f"failed: {exc}"
                self.logger.error("[%s] login failed: %s", site.key, exc)
        return result

    def discover(self) -> dict[str, Any]:
        report: dict[str, Any] = {}
        for site in self.settings.active_sites():
            try:
                self.ensure_login(site)
                report[site.key] = discovery.seed(
                    self.client(site), site, self.store, self.settings, self.logger)
            except GeoBlocked as exc:
                report[site.key] = {"error": "GEO_BLOCKED", "detail": str(exc)}
                self.logger.error("[%s] GEO_BLOCKED while discovering: %s", site.key, exc)
            except Exception as exc:
                report[site.key] = {"error": str(exc)}
                self.logger.error("[%s] discovery failed: %s", site.key, exc)
        return report

    @staticmethod
    def _merge_health(health: dict[str, Any] | None, results: list[dict[str, Any]]) -> dict[str, Any]:
        """جمع سلامت پارس بدون متوقف‌کردن اجرا؛ صفحه‌های خراب فقط گزارش می‌شوند."""
        health = dict(health or {"ok": True, "checked": 0, "broken": 0})
        if not results:
            return health
        try:
            chunk = qa.check_parse_health(results)
        except qa.ParseHealthError as exc:
            health["ok"] = False
            health.setdefault("errors", []).append(str(exc)[:300])
            chunk = {"ok": False, "checked": len(results), "broken": 0}
        health["checked"] = int(health.get("checked", 0)) + int(chunk.get("checked", 0) or 0)
        health["broken"] = int(health.get("broken", 0)) + int(chunk.get("broken", 0) or 0)
        return health

    def _duplicate_of_other_site(self, site: SiteConfig, url: str) -> sqlite3.Row | None:
        """قبل از دانلود صفحه‌ی جزئیات، تکراری‌بودن اثر از سایت دیگر را تشخیص بده.

        فقط اسلاگ‌های لاتین (مثل ``verity-2026``) قابل تشخیص قبل از دانلود هستند؛
        اسلاگ‌های فارسی بعد از پارس با ``find_title`` ادغام می‌شوند.
        """
        path = unquote(urlparse(url).path)
        slug = path.strip("/").rsplit("/", 1)[-1]
        if not slug or not re.search(r"[A-Za-z]", slug) or re.search(r"[\u0600-\u06FF]", slug):
            return None
        year = None
        match = re.search(r"(?:^|[-_ ])((?:18|19|20)\d{2})$", slug)
        if match:
            year = int(match.group(1))
            slug = slug[: match.start()]
        slug = re.sub(r"(?:[-_ ]?(?:season|s)[-_ ]?\d{1,2})$", "", slug, flags=re.I)
        hint = title_norm(slug.replace("-", " ").replace("_", " "))
        if len(hint) < 3:
            return None
        kind = "series" if "/series/" in urlparse(url).path.lower() else None
        return self.store.find_title_from_any_site(hint, year, exclude_site=site.key, kind=kind)

    def fetch(self, limit_per_site: int | None = None) -> dict[str, Any]:
        """خواندن صف تا خالی شدن (قابل توقف و ادامه).

        صف سایت‌ها به‌صورت نوبتی (round-robin) خوانده می‌شود تا سایت دوم پشت سر
        هزاران آیتم سایت اول معطل نماند. هیچ خطای یک آیتم کل اجرا را متوقف نمی‌کند:
        آیتم ناموفق تا سقف تلاش دوباره امتحان می‌شود، اثر تکراری از سایت دیگر بدون
        دانلود رد می‌شود مگر اینکه اطلاعاتش ناقص باشد که در آن صورت صفحه خوانده و
        فقط فیلدهای خالی از سایت دیگر پر می‌شوند، و توقف‌های امن (کپچا/بلاک/بودجه)
        صف را دست‌نخورده نگه می‌دارند.
        """
        limit = limit_per_site if limit_per_site is not None else self.settings.per_site
        report: dict[str, Any] = {}
        batch_size = max(1, int(self.settings.fetch_batch))
        states: list[dict[str, Any]] = [
            {"site": site, "processed": 0, "failed": 0, "deduped": 0, "attempted": 0,
             "results": [], "health": {"ok": True, "checked": 0, "broken": 0},
             "blocked_streak": 0, "stop": False, "done": False}
            for site in self.settings.active_sites()
        ]

        def site_progress(st: dict[str, Any]) -> None:
            site = st["site"]
            remaining = sum(self.store.item_status_counts(site.key).get(k, 0)
                            for k in ("discovered", "failed"))
            self.logger.info(
                "[%s] queue: parsed=%s failed=%s duplicate=%s remaining=%s",
                site.key, st["processed"], st["failed"], st["deduped"], remaining)

        def write_progress() -> None:
            active = next((st for st in states if not st["done"] and not st["stop"]), None)
            self._write_status("fetching", active["site"].key if active else "", {
                "processed": sum(st["processed"] for st in states),
                "failed": sum(st["failed"] for st in states),
                "deduped": sum(st["deduped"] for st in states),
                "sites": {st["site"].key: {"processed": st["processed"],
                                            "failed": st["failed"],
                                            "deduped": st["deduped"]} for st in states},
            })

        while self._time_left():
            active = [st for st in states if not st["done"] and not st["stop"]]
            if not active:
                break
            for st in active:
                if not self._time_left() or self._stop:
                    break
                site = st["site"]
                if limit and st["attempted"] >= limit:
                    st["done"] = True
                    continue
                rows = self.store.next_urls(
                    site.key, batch_size, max_attempts=self.settings.max_item_attempts)
                if not rows:
                    st["done"] = True
                    continue
                write_progress()
                progressed = 0
                for row in rows:
                    if not self._time_left() or self._stop:
                        break
                    if limit and st["attempted"] >= limit:
                        break
                    url = row["url"]
                    kind = row["kind"] or "detail"
                    st["attempted"] += 1
                    try:
                        if kind.startswith("season|"):
                            added = self._fetch_season(site, url, kind.split("|", 1)[1])
                            self.store.mark_items(site.key, [url], "parsed", f"links={added}")
                            st["processed"] += 1
                            progressed += 1
                            continue
                        duplicate = self._duplicate_of_other_site(site, url)
                        gaps: list[str] = []
                        if duplicate is not None:
                            gaps = self.store.title_gaps(duplicate["id"])
                        if duplicate is not None and not gaps:
                            self.store.mark_items(
                                site.key, [url], "duplicate",
                                f"already indexed from {duplicate['_source_site']}: {duplicate['id']}")
                            st["deduped"] += 1
                            progressed += 1
                            continue
                        result = self._fetch_one(
                            site, url,
                            merge_into=duplicate["id"] if duplicate is not None else None)
                        if duplicate is not None:
                            self.logger.info(
                                "[%s] filled missing fields (%s) of %s from %s",
                                site.key, ",".join(gaps), duplicate["id"], url)
                        st["results"].append(result)
                        if len(st["results"]) >= 25:
                            st["health"] = self._merge_health(st["health"], st["results"])
                            st["results"].clear()
                        self.store.mark_items(site.key, [url], "parsed")
                        st["processed"] += 1
                        progressed += 1
                        st["blocked_streak"] = 0
                    except AuthExpired:
                        self.logger.warning("[%s] session expired - re-login", site.key)
                        try:
                            manager = self.login(site)
                            if manager is not None:
                                manager.relogin_on_expiry()
                            self.store.requeue_items(
                                site.key, [url], "session expired, retry after login")
                        except (LoginError, CaptchaAborted, GeoBlocked) as exc:
                            self.logger.error("[%s] login not completed: %s", site.key, exc)
                            self.store.requeue_items(site.key, [url], f"login needed: {exc}"[:300])
                            st["stop"] = True
                            break
                    except GeoBlocked as exc:
                        self.logger.error("[%s] GEO_BLOCKED: %s - stopping this site only",
                                          site.key, exc)
                        self.store.requeue_items(site.key, [url], "geo blocked, retry later")
                        st["stop"] = True
                        break
                    except (LoginError, CaptchaAborted) as exc:
                        self.logger.error("[%s] login not completed: %s", site.key, exc)
                        st["stop"] = True
                        break
                    except Exception as exc:
                        st["failed"] += 1
                        progressed += 1
                        if isinstance(exc, Blocked):
                            st["blocked_streak"] += 1
                        self.logger.warning("[%s] %s failed: %s", site.key, url, exc)
                        attempts = int(row["attempts"] or 0) + 1
                        reason = str(exc)[:300]
                        if attempts < self.settings.max_item_attempts:
                            # شمردن تلاش تا بعد از سقف، آیتم برای اجرای بعدی رد شود
                            self.store.mark_items(site.key, [url], "discovered", reason)
                        else:
                            self.store.mark_items(site.key, [url], "failed", reason)
                        if st["blocked_streak"] >= 5:
                            self.logger.error(
                                "[%s] repeated blocking (%s in a row) - pausing; run again later",
                                site.key, st["blocked_streak"])
                            st["stop"] = True
                            break
                    if st["attempted"] % 20 == 0:
                        site_progress(st)
                        write_progress()
                if st["results"]:
                    st["health"] = self._merge_health(st["health"], st["results"])
                    st["results"].clear()
                if not progressed:
                    st["done"] = True
                site_progress(st)
                write_progress()

        write_progress()
        for st in states:
            site = st["site"]
            report[site.key] = {"processed": st["processed"], "failed": st["failed"],
                                "deduped": st["deduped"], "health": st["health"]}
            self.logger.info("[%s] fetch done: %s parsed, %s failed, %s duplicates",
                             site.key, st["processed"], st["failed"], st["deduped"])
        self._write_status("idle")
        return report

    def _fetch_one(self, site: SiteConfig, url: str,
                   merge_into: str | None = None) -> dict[str, Any]:
        client = self.client(site)
        response = client.get(url, allow_login_form=False, referer=site.base_url + "/")
        parser = PARSERS[site.key]
        result = parser.parse_detail(response.text, url, site.base_url)
        if self.settings.save_html:
            name = f"{site.key}-{slugify(url)[:80]}.html"
            write_text_atomic(self._html_dir / name, response.text)
        if result.get("warnings"):
            self.logger.debug("[%s] parse warnings for %s: %s", site.key, url,
                              "; ".join(result["warnings"]))
        self._persist(site, result, merge_into=merge_into)
        return result

    def import_url(self, url: str) -> dict[str, Any]:
        """Manual URL import: same parser, login/captcha and DB merge as the engine."""
        url = (url or "").strip()
        parsed = urlparse(url)
        if parsed.scheme not in ("http", "https") or not parsed.netloc:
            raise ValueError("invalid URL: http(s) URL is required")
        host = parsed.netloc.lower().removeprefix("www.")
        site = None
        for cfg in self.settings.sites.values():
            base_host = urlparse(cfg.base_url).netloc.lower().removeprefix("www.")
            if host not in (base_host, *cfg.aliases):
                continue
            regex = cfg.item_path_regex or r"/[^/]+/?$"
            if not re.search(regex, parsed.path or "/", re.I):
                continue
            if cfg.skip_path_regex and re.search(cfg.skip_path_regex, parsed.path or "/", re.I):
                continue
            site = cfg
            break
        if site is None:
            raise ValueError(f"unsupported domain or non-title URL: {parsed.netloc}")
        url = site.canonical(url)
        self._write_status("importing", site.key, {"stage": "start", "url": url})
        existing_id = self.store.source_title_id(site.key, url)
        if existing_id:
            duplicate = {"id": existing_id, "_source_site": site.key}
        else:
            duplicate = self._duplicate_of_other_site(site, url)
        gaps = self.store.title_gaps(duplicate["id"]) if duplicate is not None else []
        result: dict[str, Any] | None = None
        if duplicate is not None and not gaps:
            self.store.queue_urls(site.key, [(url, "detail")])
            self.store.mark_items(site.key, [url], "duplicate",
                                  f"already indexed from {duplicate['_source_site']}: {duplicate['id']}")
            title_id = duplicate["id"]
            self.store.upsert_source(site.key, title_id, url, "",
                                     parser_version=self._parser_version(site.key))
        else:
            self._write_status("importing", site.key, {"stage": "fetch", "url": url})
            self.store.queue_urls(site.key, [(url, "detail")])
            self.ensure_login(site)
            merge_into = duplicate["id"] if duplicate is not None else None
            try:
                result = self._fetch_one(site, url, merge_into=merge_into)
            except AuthExpired:
                manager = self.login(site)
                if manager is None:
                    raise
                manager.relogin_on_expiry()
                result = self._fetch_one(site, url, merge_into=merge_into)
            title_id = self.store.source_title_id(site.key, url)
            if not title_id:
                title_id = self.store.find_title(
                    title_norm(result.get("title_en") or result.get("title_fa") or ""),
                    result.get("year"), result.get("type", "movie"),
                    imdb_id=result.get("imdb_id"), tmdb_id=result.get("tmdb_id"))["id"]
            self.store.mark_items(site.key, [url], "parsed", f"title={title_id}")
        title_row = self.store.title_by_id(title_id)
        title = dict(title_row) if title_row is not None else {}
        meta = result or {}
        payload = {
            "ok": True,
            "site": site.key,
            "site_label": site.label,
            "url": url,
            "title_id": title_id,
            "merged": bool(duplicate),
            "title_fa": meta.get("title_fa") or title.get("title_fa") or "",
            "title_en": meta.get("title_en") or title.get("title_en") or "",
            "type": meta.get("type") or title.get("type") or "movie",
            "kind": meta.get("type") or title.get("type") or "movie",
            "year": meta.get("year") or title.get("year"),
            "links": self.store.links_for_title(title_id),
            "assets": self.store.assets_for_title(title_id),
            "trailers": self.store.trailers_for_title(title_id),
        }
        self._write_status("idle", site.key, {"stage": "done", "title_id": title_id})
        return payload

    def _fetch_season(self, site: SiteConfig, url: str, title_id: str) -> int:
        """Old series pages: one host directory per season (Apache index)."""
        keyword = PARSERS[site.key]
        if not hasattr(keyword, "parse_season_directory"):
            return 0
        response = self.client(site).get(url, allow_login_form=False)
        files = keyword.parse_season_directory(response.text, response.url)
        if not files:
            raise ValueError("no episode files in the season directory")
        source_id = self.store.source_id_for(title_id, site.key)
        grouped: dict[tuple[str, int | None], list[dict]] = {}
        for row in files:
            grouped.setdefault((row.get("audio", "hardsub"), row.get("season")), []).append(row)
        for (audio, season), rows in grouped.items():
            version_id = self.store.upsert_version(
                title_id, source_id, audio, f"فصل {season}" if season else "فصل ۱",
                season, len({row["episode"] for row in rows if row["episode"]}),
                quality="", encoder="", avg_size="", airing=False)
            for row in rows:
                if row.get("quality") not in (480, 720):
                    continue
                self.store.upsert_link(
                    title_id, version_id, quality=row["quality"], url_raw=row["url"],
                    url_canonical=_canonical_link(row["url"]), season=row.get("season"),
                    episode=row.get("episode"), host=row.get("host", ""),
                    ext=row.get("ext", "mkv"), filename_norm=row.get("filename_norm", ""))
        self.logger.info("[%s] season %s: %s files -> %s links", site.key, url, len(files),
                         self.store.link_count(title_id))
        return len(files)

    # -- persistence ---------------------------------------------------
    def _persist(self, site: SiteConfig, result: dict[str, Any],
                 merge_into: str | None = None) -> str:
        """Save one item atomically: all rows persist, or none do."""
        with self.store.transaction():
            return self._persist_rows(site, result, merge_into=merge_into)

    def _persist_rows(self, site: SiteConfig, result: dict[str, Any],
                      merge_into: str | None = None) -> str:
        metadata.enrich_result(result)
        norm = title_norm(result.get("title_en") or result.get("title_fa") or "")
        if not norm:
            raise ValueError("item has no usable title")
        kind = result.get("type", "movie")
        core = {key: result.get(key) for key in CORE_FIELDS}
        completeness = round(
            sum(1 for value in core.values() if value not in (None, "", [], {})) / len(CORE_FIELDS) * 100, 1)

        payload = {
            "type": kind,
            "media_type": result.get("media_type", kind),
            "is_animation": result.get("is_animation", 0),
            "animation_kind": result.get("animation_kind"),
            "animation_type": result.get("animation_type"),
            "is_anime": int(result.get("is_anime", 0)),
            "anime_type": result.get("anime_type"),
            "is_iranian": int(result.get("is_iranian", 0)),
            "is_documentary": result.get("is_documentary", 0),
            "title_fa": result.get("title_fa"),
            "title_en": result.get("title_en"),
            "title_en_norm": norm,
            "aka": result.get("aka") or [],
            "year": result.get("year"),
            "countries": result.get("countries") or [],
            "country_inferred": result.get("country_inferred", 0),
            "languages": result.get("languages") or [],
            "genres": result.get("genres_fa") or [],
            "genres_slug": result.get("genres_slug") or [],
            "imdb_rating": result.get("imdb_rating"),
            "imdb_id": result.get("imdb_id"),
            "tmdb_id": result.get("tmdb_id"),
            "runtime_min": result.get("runtime_min"),
            "age_badge_site": result.get("age_badge_site") or "",
            "mpaa_rating": result.get("mpaa_rating") or "",
            "synopsis_short": result.get("synopsis_short"),
            "synopsis_full": result.get("synopsis_full"),
            "plot_fa": result.get("plot_fa") or result.get("synopsis_full"),
            "directors": result.get("directors") or [],
            "writers": result.get("writers") or [],
            "studios": result.get("studios") or [],
            "budget_usd": result.get("budget_usd"),
            "box_office_usd": result.get("box_office_usd"),
            "like_pct": result.get("like_pct"),
            "likes": result.get("likes"),
            "dislikes": result.get("dislikes"),
            "user_rating_pct": result.get("user_rating_pct"),
            "votes": result.get("votes"),
            "status": result.get("status") or "completed",
            "latest_season": result.get("latest_season"),
            "latest_episode": result.get("latest_episode"),
            "has_dub": result.get("has_dub", 0),
            "has_hardsub": result.get("has_hardsub", 0),
            "has_sub": result.get("has_sub", 0),
            "dual_audio": result.get("dual_audio", 0),
            "uncut": result.get("uncut", 0),
            "has_1080": int(result.get("has_1080", 0)),
            "audio_langs": result.get("audio_langs") or [],
            "subtitle_langs": result.get("subtitle_langs") or [],
            "meta_json": result.get("meta_json") or {},
            "release_dates": result.get("release_dates") or {},
            "site_published_at": result.get("site_published_at") or "",
            "site_updated_note": result.get("site_updated_note") or "",
            "completeness": completeness,
        }
        # ادغام با رکورد قبلی همان اثر (حتی اگر از سایت دیگر آمده باشد):
        # هیچ داده‌ای از سایت غنی‌تر پاک نمی‌شود و فقط فیلدهای خالی پر می‌شوند.
        existing = self.store.title_by_id(merge_into) if merge_into else None
        year = payload.get("year")
        if existing is not None and (
            existing["title_en_norm"] != norm
            or existing["type"] != kind
            or (year and existing["year"] and int(year) != int(existing["year"]))
            or Store._conflicting_ids(existing, payload.get("imdb_id"), payload.get("tmdb_id"))
        ):
            existing = None
        filling_gaps = existing is not None
        if existing is None:
            existing = self.store.find_title(
                norm, result.get("year"), kind,
                imdb_id=result.get("imdb_id"), tmdb_id=result.get("tmdb_id"))
        if existing is not None:
            # هویت اثر قبلی حفظ شود تا ردیف دومی ساخته نشود
            payload["title_en_norm"] = existing["title_en_norm"]
            payload["type"] = existing["type"]
            if existing["title_en"]:
                incoming_en = payload.get("title_en")
                if incoming_en and incoming_en.strip() != existing["title_en"].strip():
                    aka = list(payload.get("aka") or [])
                    if incoming_en not in aka:
                        aka.append(incoming_en)
                    payload["aka"] = aka
                payload["title_en"] = existing["title_en"]
            if not payload.get("title_en"):
                payload["title_en"] = existing["title_en"]
            if existing["year"]:
                payload["year"] = existing["year"]
            if filling_gaps:
                for field in ("title_fa", "imdb_id", "imdb_rating"):
                    if existing[field]:
                        payload[field] = existing[field]
            columns = {col["name"] for col in self.store.conn.execute("PRAGMA table_info(titles)")}
            for field in columns:
                if field in ("id", "updated_at", "first_seen"):
                    continue
                old = existing[field]
                if old in (None, "", "[]", "{}"):
                    continue
                # Duplicate-gap merge (merge_into): existing valid data is kept
                # and only empty fields are filled from the other source.
                if filling_gaps or payload.get(field) in (None, "", [], {}):
                    if field in JSON_FIELDS and isinstance(old, str):
                        try:
                            old = json.loads(old)
                        except json.JSONDecodeError:
                            pass
                    payload[field] = old
            payload["completeness"] = max(float(payload.get("completeness") or 0),
                                           float(existing["completeness"] or 0))
            payload["has_1080"] = int(max(payload["has_1080"], existing["has_1080"] or 0))
            for flag in ("has_dub", "has_hardsub", "has_sub", "dual_audio", "uncut",
                         "is_animation", "is_anime", "is_iranian", "is_documentary"):
                payload[flag] = int(max(int(payload.get(flag) or 0), int(existing[flag] or 0)))
            for field in ("animation_type", "anime_type", "media_type", "plot_fa"):
                if not payload.get(field) and existing[field]:
                    payload[field] = existing[field]
            # meta_json: داده‌های متنی قبلی حفظ و فقط کلیدهای خالی از سایت جدید پر شوند
            try:
                old_meta = json.loads(existing["meta_json"] or "{}")
            except (TypeError, json.JSONDecodeError):
                old_meta = {}
            new_meta = payload.get("meta_json") or {}
            if isinstance(old_meta, dict) and old_meta:
                if isinstance(new_meta, dict):
                    merged = dict(new_meta)
                    merged.update({k: v for k, v in old_meta.items() if v not in (None, "", [], {})})
                    payload["meta_json"] = merged
                else:
                    payload["meta_json"] = old_meta
            if existing["first_seen"]:
                payload["first_seen"] = existing["first_seen"]

        save_id = existing["id"] if existing is not None else None
        if save_id is None:
            candidate_id = self.store.title_id(norm, result.get("year"), kind)
            if self.store.title_by_id(candidate_id) is not None:
                # Same normalized name/year/type exists with conflicting or ambiguous
                # identity: keep it and save this item under a stable separate id.
                discriminator = str(result.get("imdb_id") or result.get("tmdb_id")
                                    or result.get("url") or "")
                save_id = stable_id("title", norm, result.get("year") or 0, kind,
                                    discriminator)
        title_id = self.store.upsert_title(payload, title_id=save_id)
        source_id = self.store.upsert_source(site.key, title_id, result["url"],
                                             result.get("slug", ""),
                                             parser_version=self._parser_version(site.key))
        # Age rating evidence is stored per source; manual rows are never overwritten.
        for raw_value, system_hint, evidence in (
            (result.get("mpaa_rating"), "", "page rating label"),
            (result.get("age_badge_site"), "", "site age badge"),
        ):
            if raw_value:
                self.store.add_age_rating(
                    title_id, str(raw_value), source_site=site.key,
                    source_url=result.get("url", ""), system=system_hint, evidence=evidence)
                break
        if result.get("mpaa_rating") and result.get("age_badge_site") and (
                str(result.get("mpaa_rating")).strip() != str(result.get("age_badge_site")).strip()):
            self.store.add_age_rating(
                title_id, str(result.get("age_badge_site")), source_site=site.key,
                source_url=result.get("url", ""), evidence="site age badge")
        if result.get("content_warnings"):
            self.store.add_warnings(title_id, result["content_warnings"],
                                    source_site=site.key, source_url=result.get("url", ""))

        # versions + links (parsers keep only 480/720)
        for version in result.get("versions") or []:
            version_id = self.store.upsert_version(
                title_id, source_id, version["audio"], version.get("label", ""),
                version.get("season"), version.get("episodes_count"),
                version.get("quality", ""), version.get("encoder", ""),
                version.get("avg_size", "") or "", bool(version.get("airing")),
            )
            for link in version.get("links") or []:
                quality = link.get("quality")
                if quality not in (480, 720):
                    continue
                canonical = _canonical_link(link["url"])
                self.store.upsert_link(
                    title_id, version_id, quality=quality, url_raw=link["url"],
                    url_canonical=canonical, season=link.get("season"),
                    episode=link.get("episode"), host=link.get("host") or host_of(link["url"]),
                    ext=link.get("ext", "mkv"),
                    filename_norm=link.get("filename_norm") or filename_norm(link["url"]),
                )

        # old series box: one directory per season, fetched in a second pass
        for page in result.get("season_pages") or []:
            self.store.queue_urls(site.key, [(page["url"], f"season|{title_id}")])

        # people
        people: list[dict[str, Any]] = []
        for row in result.get("cast") or []:
            display_name = row.get("name_en") or row.get("name_fa") or ""
            people.append({
                "name_en": row.get("name_en") or row.get("name_fa") or "",
                "name_fa": row.get("name_fa", ""),
                "name_en_norm": person_name_norm(display_name),
                "aliases": [name for name in (row.get("name_fa"), row.get("name_en")) if name],
                "role_type": "actor", "character_name": row.get("character_name", ""),
                "billing_order": row.get("billing_order"),
            })
        for role, key in (("director", "directors"), ("writer", "writers")):
            for index, name in enumerate(result.get(key) or [], start=1):
                people.append({"name_en": name, "name_en_norm": person_name_norm(name),
                               "role_type": role, "billing_order": index})
        people = merge_people(people)
        if people:
            self.store.link_people(title_id, people)

        # پوستر/بنر در صف رسانه ثبت می‌شوند و workerهای تصویر به‌صورت موازی دانلود می‌کنند
        # (فقط URL ذخیره می‌شود؛ دانلود درون fetch باعث کندی و ترتیبی‌شدن کار می‌شد).
        for kind, url in (("poster", result.get("poster_url")), ("banner", result.get("banner_url"))):
            if not url:
                continue
            self.store.upsert_asset({"kind": kind, "title_id": title_id,
                                     "source_url": url, "file_path": "",
                                     "status": "pending", "error": "", "error_kind": ""})

        # trailer candidates are queued, downloaded in the media phase
        for trailer in result.get("trailers") or []:
            self.store.upsert_trailer({
                "title_id": title_id, "source_page": result["url"],
                "source_url": trailer["url"], "kind": trailer.get("kind", "direct"),
                "status": "pending" if trailer.get("kind") == "direct" else "external_only",
            })
        for subtitle in result.get("subtitles") or []:
            self.store.upsert_subtitle(title_id, source_id, subtitle["url"],
                                       subtitle.get("lang", "fa"))

        link_total = self.store.link_count(title_id)
        self.logger.info("[%s] saved %s (%s %s) links=%s", site.key, result.get("title_en"),
                         result.get("type"), result.get("year"), link_total)
        log_operation(self.logger, "persist_title", status="ok", source=site.key,
                      title_id=title_id, final_outcome="saved",
                      details=f"links={link_total}")
        return title_id

        # -- media phase / repair ------------------------------------------
    def _site_for_title(self, title_id: str) -> SiteConfig:
        row = self.store.conn.execute(
            "SELECT site FROM sources WHERE title_id = ? "
            "ORDER BY CASE site WHEN 'f2m' THEN 0 ELSE 1 END LIMIT 1", (title_id,)).fetchone()
        key = row["site"] if row else "f2m"
        if key not in self.settings.sites:
            key = next(iter(self.settings.sites), "f2m")
        return self.settings.site(key)

    def _source_page(self, title_id: str, fallback: str = "") -> str:
        row = self.store.conn.execute(
            "SELECT url FROM sources WHERE title_id = ? LIMIT 1", (title_id,)).fetchone()
        return row["url"] if row and row["url"] else fallback

    def _repair_images(self, limit: int = 0) -> dict[str, int]:
        """Download every pending/failed or missing-on-disk image, Iranian titles first."""
        import os

        rows = list(self.store.conn.execute(
            "SELECT a.*, t.is_iranian, t.type AS title_type FROM assets a "
            "LEFT JOIN titles t ON t.id = a.title_id "
            "WHERE a.status <> 'ok' OR COALESCE(a.file_path,'') = '' "
            "OR a.source_url <> '' ORDER BY COALESCE(t.is_iranian,0) DESC, "
            "CASE WHEN t.type = 'movie' THEN 0 ELSE 1 END, "
            "CASE a.status WHEN 'pending' THEN 0 WHEN 'failed' THEN 1 ELSE 2 END, "
            "a.rowid"
        ))
        stats = {"ok": 0, "downloaded": 0, "failed": 0, "skipped": 0, "processed": 0}
        for row in rows:
            if not self._time_left():
                break
            if limit and stats["processed"] >= limit:
                break
            # فایل سالم روی دیسک هست؟ فقط وضعیت دیتابیس را درست کن.
            rel = row["file_path"] or ""
            path = Path(rel) if os.path.isabs(rel) else self.settings.catalog / rel
            ok, width, height, _error = media.validate_image(path) if rel else (False, 0, 0, "")
            if ok:
                self.store.upsert_asset({"kind": row["kind"], "title_id": row["title_id"],
                                         "source_url": row["source_url"] or "",
                                         "file_path": rel.replace("\\", "/"), "width": width,
                                         "height": height, "format": "webp",
                                         "bytes": path.stat().st_size, "status": "ok", "error": ""})
                stats["ok"] += 1
                stats["processed"] += 1
                continue
            if not row["source_url"]:
                stats["skipped"] += 1
                continue
            site = self._site_for_title(row["title_id"])
            asset_id = stable_id("asset-file", row["title_id"], row["kind"])
            info = media.fetch_image(self.client(site), row["source_url"], row["kind"],
                                     asset_id, self.settings, self.logger,
                                     referer=self._source_page(row["title_id"]))
            self.store.upsert_asset({"kind": row["kind"], "title_id": row["title_id"],
                                     "source_url": row["source_url"], **info})
            if info.get("status") == "ok":
                stats["ok"] += 1
                stats["downloaded"] += 1
            else:
                stats["failed"] += 1
            stats["processed"] += 1
            if stats["processed"] % 10 == 0:
                self._write_status("repairing", "", {"stage": "images", **stats})
            if stats["downloaded"] and stats["downloaded"] % 25 == 0:
                self.logger.info("images repair: %s ok (%s new downloads), %s failed",
                                 stats["ok"], stats["downloaded"], stats["failed"])
        return stats

    def _repair_trailers(self, limit: int = 0) -> dict[str, Any]:
        if self.settings.skip_trailers:
            return {"trailers": "skipped"}
        pending = list(self.store.conn.execute(
            "SELECT tr.*, (SELECT site FROM sources WHERE title_id = tr.title_id AND url = tr.source_page LIMIT 1) AS site, "
            "COALESCE(t.is_iranian,0) AS is_iranian, t.type AS title_type "
            "FROM trailers tr LEFT JOIN titles t ON t.id = tr.title_id "
            "WHERE tr.status IN ('pending','failed') "
            "AND NOT EXISTS (SELECT 1 FROM trailers o WHERE o.title_id = tr.title_id AND o.status IN ('ok','oversize')) "
            "ORDER BY COALESCE(t.is_iranian,0) DESC, "
            "CASE WHEN t.type = 'movie' THEN 0 ELSE 1 END, tr.updated_at"
        ))
        done = ok = failed = 0
        for row in pending:
            if not self._time_left():
                break
            if limit and done >= limit:
                break
            site_key = row["site"] or "f2m"
            if site_key not in self.settings.sites:
                site_key = next(iter(self.settings.sites), "f2m")
            site = self.settings.site(site_key)
            if self.settings.trailers_movies_only and row["title_type"] != "movie":
                continue
            info = media.fetch_trailer(self.client(site), row["title_id"], row["source_url"],
                                       self.settings, self.logger, row["source_page"] or "",
                                       row["kind"] or "direct")
            self.store.upsert_trailer({"title_id": row["title_id"],
                                       "source_page": row["source_page"] or "",
                                       "source_url": row["source_url"],
                                       "kind": row["kind"] or "direct", **info})
            done += 1
            if info.get("status") in ("ok", "oversize"):
                ok += 1
            else:
                failed += 1
            if done % 5 == 0:
                self.logger.info("trailers repair: %s done (%s ok, %s failed)", done, ok, failed)
                self._write_status("repairing", "", {"stage": "trailers", "ok": ok,
                                                     "failed": failed, "processed": done})
        return {"trailers_processed": done, "ok": ok, "failed": failed}

    def media(self, images_limit: int = 0, trailers_limit: int = 0) -> dict[str, Any]:
        if self.settings.metadata_only or self.settings.dry_run:
            return {"media": "skipped"}
        from .pipeline import run_parallel

        result = run_parallel(
            self.settings, self.logger, captcha_mode=self.captcha_mode,
            do_discover=False, do_fetch=False, do_tmdb=True, do_media=True,
            images_limit=images_limit, trailers_limit=trailers_limit,
            deadline=self._deadline)
        return {"media": result}

    def repair(self, *, metadata_pass: bool = True, media_pass: bool = True,
               merge_people: bool = True, limit: int = 0) -> dict[str, Any]:
        """Repair the existing archive: derived fields, media, duplicate people."""
        self.reset_stop()
        if self.settings.continuous and not limit:
            return self.repair_forever(metadata_pass=metadata_pass, media_pass=media_pass,
                                       merge_people=merge_people)
        result: dict[str, Any] = {}
        self._write_status("repairing", "", {"stage": "start"})
        try:
            if metadata_pass:
                result["metadata"] = self.repair_metadata()
            if merge_people:
                result["people"] = self.store.merge_similar_people()
            if not self.settings.metadata_only and not self.settings.dry_run:
                from .pipeline import run_parallel

                result["parallel"] = run_parallel(
                    self.settings, self.logger, captcha_mode=self.captcha_mode,
                    do_discover=False, do_fetch=False, do_tmdb=True,
                    do_media=media_pass, images_limit=limit, trailers_limit=limit,
                    deadline=self._deadline)
            if not limit:
                try:
                    result["export"] = self.export()
                except Exception as exc:
                    result["export"] = {"error": str(exc)}
            result["storage"] = self.store.storage_report()
            return result
        finally:
            self._write_status("idle")

    def repair_forever(self, *, metadata_pass: bool = True, media_pass: bool = True,
                       merge_people: bool = True) -> dict[str, Any]:
        """ترمیم بی‌وقفه: هر دور تصویر/تریلر جاافتاده را می‌آورد و بعد دوباره شروع می‌کند."""
        cycle = 0
        last: dict[str, Any] = {}
        self.logger.info("continuous repair mode: endless media/metadata repair until stopped")
        try:
            while self._time_left():
                cycle += 1
                self.logger.info("repair cycle #%s start", cycle)
                self._write_status("repairing", "", {"stage": "start", "cycle": cycle})
                try:
                    res: dict[str, Any] = {"cycle": cycle}
                    if metadata_pass and (cycle == 1 or cycle % 10 == 0):
                        res["metadata"] = self.repair_metadata()
                    if merge_people and cycle == 1:
                        res["people"] = self.store.merge_similar_people()
                    if not self.settings.metadata_only and not self.settings.dry_run:
                        from .pipeline import run_parallel

                        res["parallel"] = run_parallel(
                            self.settings, self.logger, captcha_mode=self.captcha_mode,
                            do_discover=False, do_fetch=False, do_tmdb=True,
                            do_media=media_pass,
                            images_limit=self.settings.cycle_images,
                            trailers_limit=self.settings.cycle_trailers,
                            deadline=self._deadline)
                    if cycle == 1 or cycle % 5 == 0:
                        try:
                            res["export"] = self.export()
                        except Exception as exc:
                            res["export"] = {"error": str(exc)}
                    res["storage"] = self.store.storage_report()
                    last = res
                except Exception as exc:
                    self.logger.exception("repair cycle #%s failed: %s", cycle, exc)
                    last = {"cycle": cycle, "error": str(exc)}
                if not self._time_left():
                    break
                self._write_status("waiting", "", {"stage": "sleep", "cycle": cycle})
                if not self._sleep_interruptible(self.settings.cycle_sleep_s):
                    break
            self.logger.warning("continuous repair stopped by user")
            return {"cycles": cycle, "last": last, "stopped": True}
        finally:
            self._write_status("idle")

    def repair_metadata(self) -> dict[str, Any]:
        """Re-derive canonical fields for every stored title (no network)."""
        # آدرس منبع را جدا و یک‌بار می‌خوانیم؛ زیرکوئری همبسته برای هر عنوان
        # می‌توانست چند دقیقه طول بکشد.
        source_urls: dict[str, str] = {}
        for srow in self.store.conn.execute(
                "SELECT title_id, url FROM sources ORDER BY last_crawled ASC"):
            url_value = srow["url"]
            if url_value:
                source_urls[srow["title_id"]] = url_value
        rows = list(self.store.conn.execute("SELECT * FROM titles"))
        updates: list[tuple] = []
        for row in rows:
            data = dict(row)
            data["url"] = source_urls.get(data.get("id") or "", "")
            derived = metadata.derive_fields(data)
            genres_json = json.dumps(derived["genres"], ensure_ascii=False)
            countries_json = json.dumps(derived["countries"], ensure_ascii=False)
            plot = derived["plot_fa"] or data.get("synopsis_full") or data.get("synopsis_short") or ""
            changed = (
                data.get("media_type") != derived["media_type"]
                or int(data.get("is_animation") or 0) != derived["is_animation"]
                or data.get("animation_type") != derived["animation_type"]
                or int(data.get("is_anime") or 0) != derived["is_anime"]
                or data.get("anime_type") != derived["anime_type"]
                or int(data.get("is_iranian") or 0) != derived["is_iranian"]
                or int(data.get("country_inferred") or 0) != derived["country_inferred"]
                or (data.get("plot_fa") or "") != plot
                or (data.get("genres") or "[]") != genres_json
                or (data.get("countries") or "[]") != countries_json
            )
            if changed:
                updates.append((
                    derived["media_type"], derived["is_animation"], derived["animation_kind"],
                    derived["animation_type"], derived["is_anime"], derived["anime_type"],
                    derived["is_iranian"], derived["country_inferred"],
                    plot, genres_json, countries_json, data["id"],
                ))
        if updates:
            # updated_at عمداً دست نمی‌خورد تا ترتیب «جدیدترین» در برنامه به هم نریزد.
            self.store.conn.executemany(
                "UPDATE titles SET media_type = ?, is_animation = ?, animation_kind = ?, "
                "animation_type = ?, is_anime = ?, anime_type = ?, is_iranian = ?, "
                "country_inferred = ?, plot_fa = ?, genres = ?, countries = ? WHERE id = ?",
                updates)
            self.store.conn.commit()
        self.logger.info("metadata repair: %s titles updated of %s", len(updates), len(rows))
        return {"updated": len(updates), "total": len(rows)}

    # -- export --------------------------------------------------------
    def export(self) -> dict[str, Any]:
        jsonl = self.store.export_jsonl(self.settings.catalog / "catalog.jsonl")
        integration = write_integration_md(self.store, self.settings)
        report = qa.build_report(self.store, self.settings, self.logger)
        write_json_atomic(self.settings.catalog / "report.json", report)
        write_json_atomic(self.settings.catalog / "review_queue.json",
                          report.get("review_queue", []))
        manifest = self.store.export_manifest(self.settings.catalog / "manifest.json",
                                              {"jsonl_rows": jsonl})
        write_json_atomic(self.settings.state / "last_run.json", {
            "finished_at": utc_now(), "report": report, "manifest": manifest,
        })
        self.logger.info("export: %s rows -> catalog.jsonl, INTEGRATION.md, report.json",
                         jsonl)
        return {"jsonl": jsonl, "integration": str(integration), "manifest": manifest}

    # -- all phases ----------------------------------------------------
    def _run_cycle(self, *, pilot: bool = False, images_limit: int = 0,
                   trailers_limit: int = 0, requeue_failed: bool = False) -> dict[str, Any]:
        start = time.monotonic()
        result: dict[str, Any] = {}
        self._write_status("starting")
        try:
            from .pipeline import run_parallel

            if requeue_failed:
                for site in self.settings.active_sites():
                    count = self.store.requeue_failed(site.key)
                    if count:
                        self.logger.info("[%s] %s failed items re-queued for another try",
                                         site.key, count)
            result["parallel"] = run_parallel(
                self.settings, self.logger, captcha_mode=self.captcha_mode,
                do_discover=True, do_fetch=True, do_tmdb=True,
                do_media=not self.settings.metadata_only and not self.settings.dry_run,
                limit_per_site=(self.settings.per_site or (25 if pilot else 0)),
                images_limit=images_limit, trailers_limit=trailers_limit,
                deadline=self._deadline)
            if result["parallel"].get("blocked"):
                result["blocked"] = result["parallel"]["blocked"]
            try:
                result["export"] = self.export()
            except Exception as exc:
                self.logger.exception("export phase failed: %s", exc)
                result["export"] = {"error": str(exc)}
            result["seconds"] = round(time.monotonic() - start, 1)
            return result
        except Exception as exc:
            self.logger.exception("run failed: %s", exc)
            result["error"] = str(exc)
            result["seconds"] = round(time.monotonic() - start, 1)
            return result

    def run_all(self, pilot: bool = False) -> dict[str, Any]:
        self.reset_stop()
        if not self.settings.continuous or pilot:
            self._write_status("starting")
            try:
                return self._run_cycle(pilot=pilot)
            finally:
                self._write_status("idle")
                self.close()
        # حالت بی‌وقفه: دور بی‌پایان اسکرپ + دانلود تا کاربر دکمه توقف را بزند.
        original_only = list(self.settings.only_sites)
        cycle = 0
        last: dict[str, Any] = {}
        self.logger.info("continuous mode: endless crawl; stop with the Stop button")
        try:
            while self._time_left():
                cycle += 1
                self.settings.only_sites = list(original_only)
                self.logger.info("continuous cycle #%s start", cycle)
                last = self._run_cycle(
                    images_limit=self.settings.cycle_images,
                    trailers_limit=self.settings.cycle_trailers,
                    requeue_failed=True,
                )
                if not self._time_left():
                    break
                self.logger.info("continuous cycle #%s done; next cycle in %.0fs",
                                 cycle, self.settings.cycle_sleep_s)
                self._write_status("waiting", "", {"stage": "sleep", "cycle": cycle})
                if not self._sleep_interruptible(self.settings.cycle_sleep_s):
                    break
            self.logger.warning("continuous mode stopped by user")
            return {"cycles": cycle, "last": last, "stopped": True}
        finally:
            self._write_status("idle")
            self.close()


def _canonical_link(url: str) -> str:
    """Drop the ``?v=`` subscription token so links dedupe across runs."""
    from urllib.parse import parse_qsl, urlencode, urlparse, urlunparse

    parsed = urlparse(url)
    query = [(k, v) for k, v in parse_qsl(parsed.query) if k.lower() != "v"]
    return urlunparse((parsed.scheme, parsed.netloc.lower(), parsed.path, "", urlencode(query), ""))
