"""Parallel pipeline: one worker per source (f2m, zard, TMDB) + media pools.

* Each worker uses its own SQLite connection (WAL + busy_timeout) and its own
  HTTP session.
* Work is claimed atomically with a lease, so nothing is processed twice and a
  crashed worker's claim expires automatically.
* Every failure goes to the ``errors`` table with a temporary/permanent class.
* A stop request (Ctrl+C or ``state/stop.flag``) is seen by every worker; each
  finishes the current item and returns.
"""

from __future__ import annotations

import logging
import sqlite3
import threading
import time
from typing import Any, Callable
from urllib.parse import urlparse

from . import discovery, media
from .auth import CaptchaAborted, LoginError
from .config import Settings, SiteConfig
from .http import AuthExpired, Blocked, GeoBlocked, HttpClient, classify_error
from .parsers import PARSERS
from .store import Store
from .tmdb import TmdbClient, enrich_title
from .utils import log_operation, title_norm, utc_now


class Counters:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.data: dict[str, Any] = {
            "processed": 0, "failed": 0, "deduped": 0, "tmdb": 0, "tmdb_failed": 0,
            "trailers_ok": 0, "trailers_failed": 0, "images_ok": 0, "images_failed": 0,
            "sites": {}, "blocked": [],
        }

    def add(self, key: str, amount: int = 1) -> None:
        with self.lock:
            self.data[key] = int(self.data.get(key, 0)) + amount

    def bump_site(self, site: str, key: str, amount: int = 1) -> None:
        with self.lock:
            entry = self.data["sites"].setdefault(site, {"processed": 0, "failed": 0, "deduped": 0})
            entry[key] = int(entry.get(key, 0)) + amount

    def snapshot(self) -> dict[str, Any]:
        with self.lock:
            data = {k: (dict(v) if isinstance(v, dict) else list(v) if isinstance(v, list) else v)
                    for k, v in self.data.items()}
            data["sites"] = {k: dict(v) for k, v in self.data["sites"].items()}
            return data


def _stop_requested(settings: Settings, deadline: float = 0.0) -> bool:
    if deadline and time.monotonic() > deadline:
        return True
    try:
        return (settings.state / "stop.flag").exists()
    except OSError:
        return False


def _new_runner(settings: Settings, logger: logging.Logger, captcha_mode: str):
    from .runner import Runner

    return Runner(settings, logger, captcha_mode)


# ---------------------------------------------------------------------------
# per-site preparation (preflight + login + discover) and fetch worker
# ---------------------------------------------------------------------------
def _prepare_site(worker, site: SiteConfig, do_discover: bool, counters: Counters,
                  logger: logging.Logger) -> None:
    try:
        try:
            discovery.preflight(worker.client(site), site, logger)
        except GeoBlocked as exc:
            worker.store.record_error("fetch", f"GEO_BLOCKED: {exc}", site=site.key,
                                      url=site.base_url, kind="temporary")
            counters.data["blocked"].append(site.key)
            logger.error("[%s] GEO_BLOCKED: %s - only this source is paused", site.key, exc)
            return
        except Exception as exc:
            logger.warning("[%s] preflight failed: %s", site.key, exc)
        try:
            worker.ensure_login(site)
        except GeoBlocked as exc:
            worker.store.record_error("fetch", f"GEO_BLOCKED: {exc}", site=site.key,
                                      url=site.login_url or site.base_url, kind="temporary")
            counters.data["blocked"].append(site.key)
            return
        except (LoginError, CaptchaAborted) as exc:
            worker.store.record_error("fetch", f"login: {exc}", site=site.key,
                                      url=site.login_url or site.base_url, kind="temporary")
            counters.data["blocked"].append(site.key)
            return
        except Exception as exc:
            worker.store.record_error("fetch", f"login failed: {exc}", site=site.key,
                                      url=site.login_url or site.base_url, kind="temporary")
            counters.data["blocked"].append(site.key)
            return
        if do_discover:
            try:
                result = discovery.seed(worker.client(site), site, worker.store,
                                        worker.settings, logger)
                logger.info("[%s] discover: %s", site.key,
                            {k: v for k, v in (result or {}).items() if k != "samples"})
            except GeoBlocked as exc:
                worker.store.record_error("fetch", f"GEO_BLOCKED: {exc}", site=site.key,
                                          url=site.base_url, kind="temporary")
                counters.data["blocked"].append(site.key)
                return
            except Exception as exc:
                logger.warning("[%s] discover failed: %s", site.key, exc)
                worker.store.record_error("fetch", f"discover: {exc}", site=site.key,
                                          url=site.base_url, kind=classify_error(str(exc)))
    finally:
        try:
            worker.close()
        except Exception:
            pass


def _fetch_site(site: SiteConfig, settings: Settings, logger: logging.Logger,
                captcha_mode: str, limit: int, counters: Counters, deadline: float,
                stop_event: threading.Event) -> None:
    source_stop = threading.Event()
    worker = _new_runner(settings, logger, captcha_mode)
    max_attempts = max(1, int(settings.max_item_attempts))
    attempted = 0
    blocked_streak = 0
    try:
        while not stop_event.is_set() and not _stop_requested(settings, deadline):
            if limit and attempted >= limit:
                break
            if source_stop.is_set():
                break
            rows = worker.store.claim_urls(site.key, 1, settings.lease_seconds, max_attempts)
            if not rows:
                break
            row = rows[0]
            url = row["url"]
            kind = row["kind"] or "detail"
            attempted += 1
            try:
                if kind.startswith("season|"):
                    title_id = kind.split("|", 1)[1]
                    added = worker._fetch_season(site, url, title_id)
                    worker.store.mark_items(site.key, [url], "parsed", f"links={added}")
                    worker.store.resolve_error("parse", site=site.key, url=url)
                    counters.add("processed")
                    counters.bump_site(site.key, "processed")
                    continue
                duplicate = worker._duplicate_of_other_site(site, url)
                gaps = worker.store.title_gaps(duplicate["id"]) if duplicate is not None else []
                if duplicate is not None and not gaps:
                    worker.store.mark_items(
                        site.key, [url], "duplicate",
                        f"already indexed from {duplicate['_source_site']}: {duplicate['id']}")
                    counters.add("deduped")
                    counters.bump_site(site.key, "deduped")
                    continue
                worker._fetch_one(site, url,
                                  merge_into=duplicate["id"] if duplicate is not None else None)
                worker.store.mark_items(site.key, [url], "parsed")
                worker.store.resolve_error("parse", site=site.key, url=url)
                counters.add("processed")
                counters.bump_site(site.key, "processed")
                blocked_streak = 0
            except AuthExpired:
                logger.warning("[%s] session expired - re-login", site.key)
                try:
                    manager = worker.login(site)
                    if manager is not None:
                        manager.relogin_on_expiry()
                    worker.store.mark_items(site.key, [url], "discovered",
                                            "session expired, retry after login", count_attempt=False)
                except (LoginError, CaptchaAborted, GeoBlocked) as exc:
                    worker.store.record_error("fetch", f"login needed: {exc}", site=site.key,
                                              url=site.login_url or site.base_url, kind="temporary")
                    worker.store.mark_items(site.key, [url], "discovered",
                                            f"login needed: {exc}"[:300], count_attempt=False)
                    source_stop.set()
            except GeoBlocked as exc:
                message = f"GEO_BLOCKED: {exc}"
                logger.error("[%s] %s - stopping this source only", site.key, message)
                worker.store.record_error("fetch", message, site=site.key, url=url,
                                          kind="temporary")
                worker.store.mark_items(site.key, [url], "discovered",
                                        "geo blocked, retry later", count_attempt=False)
                with counters.lock:
                    if site.key not in counters.data["blocked"]:
                        counters.data["blocked"].append(site.key)
                source_stop.set()
            except (LoginError, CaptchaAborted) as exc:
                worker.store.record_error("fetch", f"login: {exc}", site=site.key,
                                          url=site.login_url or site.base_url, kind="temporary")
                worker.store.mark_items(site.key, [url], "discovered",
                                        f"login needed: {exc}"[:300], count_attempt=False)
                source_stop.set()
            except Exception as exc:
                message = str(exc)[:300]
                attempts = int(row["attempts"] or 0) + 1
                ekind = classify_error(message, getattr(exc, "status", 0))
                if ekind == "permanent" or attempts >= max_attempts:
                    worker.store.mark_items(site.key, [url], "failed", message)
                else:
                    worker.store.mark_items(site.key, [url], "discovered", message)
                worker.store.record_error("parse", message, site=site.key, url=url, kind=ekind)
                counters.add("failed")
                counters.bump_site(site.key, "failed")
                logger.warning("[%s] %s failed: %s", site.key, url, message)
                log_operation(
                    logger, "fetch_item", status="failed", source=site.key,
                    retry_count=attempts, error_category=ekind,
                    final_outcome=("failed" if ekind == "permanent" or attempts >= max_attempts
                                   else "requeued"),
                    details=f"url={url} error={message}",
                )
                if isinstance(exc, Blocked):
                    blocked_streak += 1
                    if blocked_streak >= 5:
                        logger.error("[%s] repeated blocking - pausing this source", site.key)
                        source_stop.set()
                if stop_event.is_set() or _stop_requested(settings, deadline):
                    pass
    finally:
        try:
            worker.close()
        except Exception:
            pass


# ---------------------------------------------------------------------------
# TMDB worker
# ---------------------------------------------------------------------------
def _tmdb_worker(settings: Settings, logger: logging.Logger, counters: Counters,
                 deadline: float, stop_event: threading.Event) -> None:
    tmdb = TmdbClient(settings, logger)
    if not tmdb.enabled or not settings.tmdb_enabled:
        logger.info("TMDB enrichment skipped (no API key or disabled)")
        return
    store = Store(settings, logger)
    failed: set[str] = set()
    try:
        logger.info("TMDB worker started (proxy=%s)", settings.tmdb_proxy or "direct")
        while not stop_event.is_set() and not _stop_requested(settings, deadline):
            rows = list(store.conn.execute(
                "SELECT t.* FROM titles t "
                "WHERE NOT EXISTS (SELECT 1 FROM sources s WHERE s.title_id = t.id AND s.site = 'tmdb') "
                "AND NOT EXISTS (SELECT 1 FROM errors e WHERE e.title_id = t.id AND e.stage = 'tmdb' "
                "  AND e.status = 'open' AND e.kind = 'permanent') "
                "ORDER BY COALESCE(t.is_iranian,0) DESC, t.rowid"
            ))
            todo = [row for row in rows if row["id"] not in failed]
            if not todo:
                break
            progressed = False
            for row in todo:
                if stop_event.is_set() or _stop_requested(settings, deadline):
                    break
                result = enrich_title(store, settings, dict(row), tmdb, logger)
                progressed = True
                if result.get("status") == "error":
                    failed.add(row["id"])
                    counters.add("tmdb_failed")
                    logger.warning("[tmdb] %s: %s", row["title_en"] or row["title_fa"],
                                   result.get("error"))
                else:
                    counters.add("tmdb")
            if not progressed:
                break
        logger.info("TMDB worker finished: %s processed, %s failed",
                    counters.data.get("tmdb", 0), counters.data.get("tmdb_failed", 0))
    finally:
        try:
            store.close()
        except Exception:
            pass


# ---------------------------------------------------------------------------
# media workers
# ---------------------------------------------------------------------------
class MediaWorkerContext:
    def __init__(self, settings: Settings, logger: logging.Logger, counters: Counters,
                 deadline: float, stop_event: threading.Event, sources_done: threading.Event,
                 images_limit: int = 0, trailers_limit: int = 0) -> None:
        self.settings = settings
        self.logger = logger
        self.counters = counters
        self.deadline = deadline
        self.stop_event = stop_event
        self.sources_done = sources_done
        self.images_limit = images_limit
        self.trailers_limit = trailers_limit
        self.lock = threading.Lock()
        self.image_done = 0
        self.trailer_done = 0
        self.active_trailers: set[str] = set()
        self.refreshed_trailer_pages: set[str] = set()


def _media_client(ctx: MediaWorkerContext, url: str, site_key: str, cache: dict[str, HttpClient]) -> HttpClient:
    settings, logger = ctx.settings, ctx.logger
    if "image.tmdb.org" in url or "tmdb.org" in url:
        key = "__tmdb__"
        if key not in cache:
            first = next(iter(settings.sites.values()))
            cache[key] = HttpClient(first, settings, logger,
                                    proxy_url=settings.tmdb_proxy, load_cookies=False)
        return cache[key]
    if site_key not in settings.sites:
        site_key = next(iter(settings.sites), "f2m")
    if site_key not in cache:
        cache[site_key] = HttpClient(settings.site(site_key), settings, logger)
    return cache[site_key]


def _title_name(store: Store, title_id: str) -> str:
    row = store.conn.execute(
        "SELECT COALESCE(NULLIF(title_fa,''), title_en, '') AS name FROM titles WHERE id = ?",
        (title_id,)).fetchone()
    return row["name"] if row else ""


def _upsert_with_retry(store: Store, method: str, payload: dict[str, Any],
                       logger: logging.Logger) -> None:
    """Write a media row without letting a momentary lock kill a worker."""
    last: Exception | None = None
    for attempt in range(8):
        try:
            getattr(store, method)(payload)
            return
        except sqlite3.OperationalError as exc:
            last = exc
            store.rollback()
            text = str(exc).lower()
            if "locked" in text or "busy" in text:
                time.sleep(min(10.0, 1.0 * (attempt + 1)))
                continue
            raise
    if last is not None:
        raise last


def _release_media(store: Store, table: str, row_id: Any, reason: str) -> None:
    """ردیف رسانه را بدون شمارش خطا به صف برگردان تا lease منقضی نشود."""
    if table not in ("trailers", "assets"):
        return
    try:
        store.conn.execute(
            f"UPDATE {table} SET status = 'pending', updated_at = ? WHERE id = ?",
            (utc_now(), row_id),
        )
        store.conn.commit()
    except sqlite3.Error:
        store.rollback()


def _refresh_stale_trailer(ctx: MediaWorkerContext, store: Store, client: HttpClient,
                           row: dict[str, Any]) -> None:
    page = row.get("source_page")
    parser = PARSERS.get(row.get("site"))
    if not page or not parser or _stop_requested(ctx.settings, ctx.deadline):
        return
    with ctx.lock:
        if page in ctx.refreshed_trailer_pages or len(ctx.refreshed_trailer_pages) >= 12:
            return
        ctx.refreshed_trailer_pages.add(page)
    response = client.public_trailer_page(page)
    if not response:
        return
    final_url, html = response
    try:
        parsed = parser.parse_detail(html, final_url, client.site.base_url)
    except (ValueError, TypeError, KeyError):
        return
    title = store.title_by_id(row["title_id"])
    if (title is None or not title["year"] or parsed.get("year") != title["year"]
            or parsed.get("type") != title["type"]
            or title_norm(parsed.get("title_en") or parsed.get("title_fa")) != title["title_en_norm"]
            or store._conflicting_ids(title, parsed.get("imdb_id"), parsed.get("tmdb_id"))):
        return
    for candidate in parsed.get("trailers") or []:
        kind = candidate.get("kind", "direct")
        store.upsert_trailer({"title_id": title["id"], "source_page": page,
                              "source_url": candidate["url"], "kind": kind,
                              "status": "pending" if kind == "direct" else "external_only"})


def _trailer_worker(ctx: MediaWorkerContext, index: int) -> None:
    settings, logger = ctx.settings, ctx.logger
    if settings.skip_trailers:
        return
    store = Store(settings, logger, init_schema=False)
    cache: dict[str, HttpClient] = {}
    try:
        while not ctx.stop_event.is_set() and not _stop_requested(settings, ctx.deadline):
            with ctx.lock:
                if ctx.trailers_limit and ctx.trailer_done + len(ctx.active_trailers) >= ctx.trailers_limit:
                    break
                rows = store.claim_media("trailers", settings.lease_seconds, limit=1,
                                         movies_only=settings.trailers_movies_only,
                                         host_available=HttpClient.trailer_host_available,
                                         title_available=lambda tid: tid not in ctx.active_trailers)
                if rows:
                    ctx.active_trailers.add(rows[0]["title_id"])
            if not rows:
                if ctx.sources_done.is_set():
                    break
                ctx.stop_event.wait(0.7)
                continue
            row = rows[0]
            url = row["source_url"] or ""
            kind = row["kind"] or "direct"
            title_id = row["title_id"]
            site_key = row.get("site") or ""
            try:
                client = _media_client(ctx, url, site_key, cache)
                info = media.fetch_trailer(client, title_id, url, settings, logger,
                                           row.get("source_page") or "", kind, source=site_key)
                if not store.finish_trailer_claim(row, info):
                    continue
                if info.get("http_status") in (403, 404, 410):
                    _refresh_stale_trailer(ctx, store, client, row)
            except sqlite3.OperationalError as exc:
                # قفل دیتابیس نباید کل worker را بکشد؛ ردیف برای دور بعد آزاد می‌شود.
                store.rollback()
                logger.warning("trailer worker #%s: database busy (%s) - retrying later",
                               index, exc)
                ctx.stop_event.wait(2.0)
                continue
            finally:
                with ctx.lock:
                    ctx.active_trailers.discard(title_id)
                    ctx.trailer_done += 1
            if info.get("status") in ("ok", "oversize"):
                ctx.counters.add("trailers_ok")
                if ctx.trailer_done % 5 == 0:
                    logger.info("trailers: %s ok, %s failed", ctx.counters.data.get("trailers_ok"),
                                ctx.counters.data.get("trailers_failed"))
            elif not info.get("deferred") and info.get("status") != "external_only":
                ctx.counters.add("trailers_failed")
            with ctx.lock:
                if ctx.trailers_limit and ctx.trailer_done >= ctx.trailers_limit:
                    break
    except Exception as exc:  # keep pool alive
        logger.exception("trailer worker #%s crashed: %s", index, exc)
    finally:
        try:
            store.close()
        except Exception:
            pass


def _image_worker(ctx: MediaWorkerContext, index: int) -> None:
    settings, logger = ctx.settings, ctx.logger
    store = Store(settings, logger, init_schema=False)
    cache: dict[str, HttpClient] = {}
    try:
        while not ctx.stop_event.is_set() and not _stop_requested(settings, ctx.deadline):
            with ctx.lock:
                if ctx.images_limit and ctx.image_done >= ctx.images_limit:
                    break
            rows = store.claim_media("assets", settings.lease_seconds, limit=1)
            if not rows:
                if ctx.sources_done.is_set():
                    break
                ctx.stop_event.wait(0.7)
                continue
            row = rows[0]
            url = row["source_url"] or ""
            kind = row["kind"]
            title_id = row["title_id"]
            site_key = row.get("site") or "f2m"
            asset_key = str(row.get("title_name") or "")
            del asset_key
            from .utils import stable_id

            asset_id = stable_id("asset-file", title_id, kind)
            client = _media_client(ctx, url, site_key, cache)
            try:
                info = media.fetch_image(client, url, kind, asset_id, settings, logger,
                                         referer=row.get("source_page") or "")
                _upsert_with_retry(store, "upsert_asset", {
                    "kind": kind, "title_id": title_id, "source_url": url, **info,
                }, logger)
            except sqlite3.OperationalError as exc:
                store.rollback()
                logger.warning("image worker #%s: database busy (%s) - retrying later",
                               index, exc)
                _release_media(store, "assets", row["id"], "database busy")
                time.sleep(2.0)
                continue
            with ctx.lock:
                ctx.image_done += 1
            if info.get("status") == "ok":
                ctx.counters.add("images_ok")
                store.resolve_error(kind, title_id=title_id)
            else:
                message = info.get("error") or "image failed"
                ekind = info.get("error_kind") or classify_error(message)
                ctx.counters.add("images_failed")
                store.record_error(kind, message, title_id=title_id,
                                   title_name=_title_name(store, title_id),
                                   site=site_key, url=url, kind=ekind)
            with ctx.lock:
                if ctx.images_limit and ctx.image_done >= ctx.images_limit:
                    break
    except Exception as exc:
        logger.exception("image worker #%s crashed: %s", index, exc)
    finally:
        try:
            store.close()
        except Exception:
            pass


# ---------------------------------------------------------------------------
# orchestration
# ---------------------------------------------------------------------------
def run_parallel(settings: Settings, logger: logging.Logger, *, captcha_mode: str = "local",
                 do_discover: bool = False, do_fetch: bool = True, do_tmdb: bool = True,
                 do_media: bool = True, limit_per_site: int = 0,
                 images_limit: int = 0, trailers_limit: int = 0,
                 deadline: float = 0.0) -> dict[str, Any]:
    """اجرای موازی همه بخش‌ها؛ تا توقف کاربر یا خالی شدن صف‌ها."""
    settings.ensure_dirs()
    base = _new_runner(settings, logger, captcha_mode)
    counters = Counters()
    stop_event = threading.Event()
    sources_done = threading.Event()
    threads: list[threading.Thread] = []
    try:
        base.reset_stop()
        if do_media and not (settings.skip_trailers or settings.metadata_only or settings.dry_run):
            base.store.reconcile_missing_trailers()
        # پاک‌سازی قفل‌های کهنه‌ی اجرای قبلی (پس از کرش)

        # Live status runs from the very start (prepare/login/discover included) and
        # until the last media worker is done, so the app never shows a stale state.
        status_done = threading.Event()
        status_phase = {"stage": "prepare"}

        def status_writer() -> None:
            """نوشتن وضعیت زنده تا پایان همه workerها (آماده‌سازی، منبع و رسانه)."""
            while not status_done.wait(2.0):
                if _stop_requested(settings, deadline):
                    break
                stage = status_phase["stage"]
                state = ("starting" if stage == "prepare"
                         else "fetching" if stage == "fetch" else "repairing")
                snap = counters.snapshot()
                stats = {}
                try:
                    stats = base.store.stats()
                except Exception:
                    pass
                base._write_status(state, "", {
                    "stage": stage, **snap, "stats": stats,
                })

        writer = threading.Thread(target=status_writer, name="status", daemon=True)
        writer.start()

        # ۱) آماده‌سازی هر سایت (preflight + login + discover) به‌صورت موازی
        active_sites = list(settings.active_sites())
        prepare_threads: list[threading.Thread] = []
        for site in active_sites:
            def _prep(site=site):
                worker = _new_runner(settings, logger, captcha_mode)
                _prepare_site(worker, site, do_discover, counters, logger)
            thread = threading.Thread(target=_prep, name=f"prepare-{site.key}", daemon=True)
            prepare_threads.append(thread)
            thread.start()
        for thread in prepare_threads:
            thread.join()
        blocked = set(counters.data.get("blocked") or [])
        if blocked:
            logger.warning("sources paused this cycle: %s", sorted(blocked))
            base.store.set_meta("last_blocked_sites", ",".join(sorted(blocked)))

        status_phase["stage"] = "fetch" if do_fetch else "repair"

        # ۲) workerهای موازی: رسانه‌ها از همان ابتدا شروع می‌کنند
        media_ctx = MediaWorkerContext(settings, logger, counters, deadline, stop_event,
                                       sources_done, images_limit=images_limit,
                                       trailers_limit=trailers_limit)
        if do_media and not settings.metadata_only and not settings.dry_run:
            for index in range(0 if settings.skip_trailers else max(0, int(settings.trailer_workers))):
                th = threading.Thread(target=_trailer_worker, args=(media_ctx, index),
                                      name=f"trailer-{index}", daemon=True)
                threads.append(th)
                th.start()
            for index in range(max(0, int(settings.image_workers))):
                th = threading.Thread(target=_image_worker, args=(media_ctx, index),
                                      name=f"image-{index}", daemon=True)
                threads.append(th)
                th.start()

        # ۳) worker هر منبع + worker TMDB
        source_threads: list[threading.Thread] = []
        if do_fetch:
            for site in active_sites:
                if site.key in blocked:
                    continue
                th = threading.Thread(
                    target=_fetch_site,
                    args=(site, settings, logger, captcha_mode, limit_per_site, counters,
                          deadline, stop_event),
                    name=f"fetch-{site.key}", daemon=True)
                source_threads.append(th)
                th.start()
        if do_tmdb:
            th = threading.Thread(
                target=_tmdb_worker,
                args=(settings, logger, counters, deadline, stop_event),
                name="tmdb", daemon=True)
            source_threads.append(th)
            th.start()

        def watch_stop() -> None:
            while any(th.is_alive() for th in source_threads):
                if _stop_requested(settings, deadline):
                    stop_event.set()
                    return
                time.sleep(0.5)

        stopper = threading.Thread(target=watch_stop, name="stop-watch", daemon=True)
        stopper.start()
        for th in source_threads:
            th.join()
        sources_done.set()
        # workerهای رسانه تا خالی شدن صف ادامه می‌دهند
        stopper2 = threading.Thread(target=watch_stop, name="stop-watch-media", daemon=True)
        stopper2.start()
        for th in threads:
            th.join()
        status_done.set()
        writer.join(timeout=3.0)
        snap = counters.snapshot()
        stats = base.store.stats()
        base._write_status("idle")
        result = {
            "parallel": True,
            "counters": snap,
            "stats": stats,
            "blocked": sorted(blocked),
            "errors": base.store.errors_summary(),
        }
        logger.info("parallel cycle done: processed=%s failed=%s tmdb=%s trailers_ok=%s "
                    "images_ok=%s errors_open=%s", snap.get("processed"), snap.get("failed"),
                    snap.get("tmdb"), snap.get("trailers_ok"), snap.get("images_ok"),
                    stats.get("errors_open"))
        return result
    finally:
        stop_event.set()
        sources_done.set()
        try:
            if "status_done" in locals():
                status_done.set()
        except Exception:
            pass
        try:
            base.close()
        except Exception:
            pass
