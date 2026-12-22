"""Main scraping pipeline.

اسکرپر اصلی:
- ورود با کپچا
- پیمایش صفحات لیست تا ``max_pages``
- پردازش هر فیلم/سریال به‌صورت مستقل (خطای هر آیتم بقیه را متوقف نمی‌کند)
- ذخیره‌ی JSON بعد از هر آیتم (قابل توقف و ادامه)
- تازه‌سازی خودکار سشن در صورت ریدایرکت به صفحه‌ی ورود
"""

from __future__ import annotations

import logging
from dataclasses import dataclass
from typing import Any
from urllib.parse import urlparse

from .auth import LoginManager
from .captcha import CaptchaSolver
from .compressor import check_environment
from .config import Settings
from .http_client import AuthExpired, Blocked, HttpClient, HttpError, create_client
from .media import MediaDownloader, make_asset_index_record
from .parser import Detail, ItemLink, parse_detail, parse_listing, parse_next_page
from .store import Library, utc_now
from .utils import (
    normalize_url,
    sleep_jitter,
    stable_uuid,
    url_for_page,
    write_json_atomic,
)


class ScrapeAborted(RuntimeError):
    """The run stopped early (blocked or fatal login failure)."""


@dataclass
class RunStats:
    pages: int = 0
    found: int = 0
    processed: int = 0
    skipped: int = 0
    failed: int = 0
    new: int = 0
    images: int = 0
    trailers: int = 0
    stop_reason: str = ""

    def as_dict(self) -> dict:
        return self.__dict__.copy()


class Film2MediaScraper:
    def __init__(
        self,
        settings: Settings,
        solver: CaptchaSolver,
        logger: logging.Logger | None = None,
    ) -> None:
        self.settings = settings
        self.solver = solver
        self.logger = logger or logging.getLogger("film2media")
        self.client: HttpClient | None = None
        self.library = Library(settings, self.logger)
        self.stats = RunStats()
        self._auth_refreshes = 0

    # ==================================================================
    # setup / teardown
    # ==================================================================
    def _setup(self) -> None:
        env = check_environment(self.settings)
        if env["ffmpeg"]:
            self.logger.info("ffmpeg found: %s", env["version"] or "ok")
        else:
            self.logger.warning(
                "ffmpeg NOT found. Trailers will be recorded as failed, "
                "everything else keeps working."
            )
        if not env["ffprobe"]:
            self.logger.warning("ffprobe NOT found; compressed file checks are limited.")

        self.logger.info("Starting engine: %s", self.settings.engine)
        self.client = create_client(self.settings, self.logger)
        self.downloader = MediaDownloader(
            self.client, self.settings, self.logger, ffmpeg_ok=env["ffmpeg"]
        )

    def _login(self) -> None:
        assert self.client is not None
        manager = LoginManager(self.client, self.settings, self.solver, self.logger)
        manager.ensure_login(force=not self.library.movies)

    # ==================================================================
    # safe fetch with automatic session refresh
    # ==================================================================
    def _get_html(self, url: str, *, allow_auth_form: bool = False) -> str:
        assert self.client is not None
        try:
            return self.client.get(url, allow_auth_form=allow_auth_form).text
        except AuthExpired:
            self._refresh_session(url)
            return self.client.get(url, allow_auth_form=allow_auth_form).text

    def _refresh_session(self, failed_url: str) -> None:
        assert self.client is not None
        self._auth_refreshes += 1
        if self._auth_refreshes > 6:
            raise ScrapeAborted("too many session refreshes; stopping to avoid a login loop")
        self.logger.warning("Session expired while fetching %s - logging in again", failed_url)
        manager = LoginManager(self.client, self.settings, self.solver, self.logger)
        manager.ensure_login(force=True)

    # ==================================================================
    # main loop
    # ==================================================================
    def run(self) -> dict[str, Any]:
        assert self.client is not None or True
        self._setup()
        try:
            # Dry run still logs in: member-only pages must render, but no media is saved.
            self._login()

            page_url = self.settings.start_url
            visited: set[str] = set()
            for page_number in range(1, max(1, self.settings.max_pages) + 1):
                self._write_status("running", page=page_number)
                if not page_url or page_url in visited:
                    self.logger.info("Pagination finished (page %s)", page_number - 1)
                    break
                visited.add(page_url)
                try:
                    html = self._get_html(page_url)
                except Blocked as exc:
                    self.stats.stop_reason = f"blocked on listing page: {exc}"
                    self.logger.error("Blocked while fetching listing: %s", exc)
                    break
                except HttpError as exc:
                    self.logger.error("Listing page failed: %s", exc)
                    break

                links = parse_listing(html, page_url, self.settings.base_url)
                self.stats.pages += 1
                self.stats.found += len(links)
                self.logger.info(
                    "Page %s: %s item(s) found (%s)", page_number, len(links), page_url
                )

                if not links:
                    self.logger.warning(
                        "No item links on this page. Check --start-url or the site layout."
                    )

                new_on_page = 0
                for link in links:
                    if self.settings.max_items and self.stats.processed >= self.settings.max_items:
                        self.logger.info("Reached --max-items limit (%s)", self.settings.max_items)
                        self.stats.stop_reason = "max-items reached"
                        return self._finish()

                    try:
                        new_before = self.stats.new
                        self._process_item(link)
                        if self.stats.new > new_before:
                            new_on_page += 1
                    except Blocked as exc:
                        self.stats.stop_reason = f"blocked while processing {link.url}: {exc}"
                        self.logger.error("Blocked: %s", exc)
                        self.library.save()
                        return self._finish()
                    except ScrapeAborted:
                        raise
                    except Exception as exc:  # هر آیتم مستقل است
                        self.stats.failed += 1
                        self.logger.exception("Item failed: %s (%s)", link.url, exc)

                    sleep_jitter(0, self.settings.jitter)
                    if self.stats.processed % max(1, self.settings.save_every) == 0:
                        self.library.save()

                # Update mode: an entire page without a new item means we are up to date.
                if self.settings.update_only_new and page_number >= 1 and new_on_page == 0:
                    self.stats.stop_reason = "no new items (library is up to date)"
                    self.logger.info("Update finished: no new items on page %s", page_number)
                    break

                next_url = None
                try:
                    next_url = parse_next_page(html, page_url, self.settings.base_url)
                except Exception:
                    next_url = None
                if next_url:
                    page_url = normalize_url(page_url, next_url)
                else:
                    # fallback: الگوی ?page=N
                    page_url = url_for_page(self.settings.start_url, page_number + 1)

                if page_number >= self.settings.max_pages:
                    break
        except ScrapeAborted as exc:
            self.stats.stop_reason = str(exc)
            self.logger.error("Run aborted: %s", exc)
        finally:
            self.library.save()
            self._teardown()
        return self._finish()

    def _finish(self) -> dict[str, Any]:
        self.library.save()
        summary = self.library.summary()
        self.logger.info("Summary: %s", summary)
        self._write_status(
            "stopped" if self.stats.stop_reason else "finished",
            message=self.stats.stop_reason,
        )
        return {"stats": self.stats.as_dict(), "library": summary, "json": str(self.settings.library_path)}

    def _teardown(self) -> None:
        if self.client is not None:
            try:
                self.client.close()
            except Exception:
                pass

    # ==================================================================
    # one item
    # ==================================================================
    def _process_item(self, link: ItemLink) -> bool:
        """Process one item. Returns True when it was newly added or refreshed."""
        url = link.url
        movie_id = stable_uuid("movie", url)

        existing = self.library.get(movie_id) or self.library.find_by_url(url)
        if existing:
            movie_id = existing["id"]

        # --- Resumable: کار انجام‌شده را تکرار نکن ---
        if existing and not self.settings.force:
            status = existing.get("status")
            has_metadata = bool(((existing.get("metadata") or {}).get("title") or "").strip())
            if status == "failed":
                if not self.settings.retry_failed:
                    self.logger.info("Skip (previously failed, use --retry-failed): %s", url)
                    self.stats.skipped += 1
                    return False
            elif self.library.is_complete(existing):
                self.logger.info("Skip (already complete): %s", existing.get("title") or url)
                self.stats.skipped += 1
                return False
            elif has_metadata and not self.settings.retry_failed:
                # متادیتا و رسانه‌ها قبلاً دانلود شده‌اند؛ دوباره صفحه‌ی جزئیات گرفته نمی‌شود.
                self.logger.info("Skip (already downloaded): %s", existing.get("metadata", {}).get("title") or url)
                self.stats.skipped += 1
                return False
            elif self.library.files_present(existing):
                self.logger.info("Skip (files present): %s", existing.get("title") or url)
                self.stats.skipped += 1
                return False

        assert self.client is not None
        self.logger.info("Processing: %s", link.title or url)
        self._write_status("running", item=link.title or url)
        response = None
        try:
            response = self.client.get(url)
        except AuthExpired:
            self._refresh_session(url)
            response = self.client.get(url)
        except HttpError as exc:
            record = self._base_record(movie_id, url, existing, link.title)
            record["status"] = "failed"
            record["errors"].append(f"detail page: HTTP {exc.status}")
            self.library.upsert(record)
            self.stats.failed += 1
            self.logger.warning("Detail page failed: %s (%s)", url, exc)
            return False

        detail = parse_detail(response.text, response.url, self.settings.base_url)
        record = self._base_record(movie_id, url, existing, link.title)
        record["source_url"] = response.url
        record["metadata"] = {
            "title": detail.title or link.title,
            "original_title": detail.original_title,
            "kind": detail.kind,
            "year": detail.year,
            "imdb_rating": detail.imdb_rating,
            "duration": detail.duration,
            "quality": detail.quality,
            "genres": detail.genres,
            "directors": detail.directors,
            "cast": detail.cast,
            "countries": detail.countries,
            "languages": detail.languages,
            "story": detail.story,
            "raw": detail.raw_meta,
        }
        record["access"] = {
            "requires_subscription": detail.requires_subscription,
            "login_required": detail.login_required,
        }
        record["download_links"] = detail.download_links
        record["episodes"] = detail.episodes
        record["trailer_candidates"] = detail.trailers

        # --- عکس‌ها ---
        images: list[dict] = []
        if detail.poster_url:
            images.append(
                self.downloader.download_image(movie_id, detail.poster_url, kind="poster", label="poster")
            )
        for index, image_url in enumerate(detail.gallery_urls, start=1):
            images.append(
                self.downloader.download_image(
                    movie_id, image_url, kind="gallery", label=f"gallery-{index}"
                )
            )
        record["images"] = images
        record["poster_id"] = next(
            (img["id"] for img in images if img.get("kind") == "poster" and img.get("status") != "failed"),
            images[0]["id"] if images else None,
        )
        record["image_ids"] = [img["id"] for img in images]

        # --- تریلرها ---
        trailers = [
            self.downloader.download_trailer(movie_id, trailer)
            for trailer in detail.trailers[:3]
        ]
        record["trailers"] = trailers
        record["trailer_ids"] = [trailer["id"] for trailer in trailers]

        # --- وضعیت ---
        record["status"] = self._compute_status(record)
        record["errors"] = self._collect_errors(record)
        record["updated_at"] = utc_now()
        record["scraped_at"] = utc_now()

        self.library.upsert(record)
        for image in images:
            self.library.register_asset("image", make_asset_index_record(image))
        for trailer in trailers:
            self.library.register_asset("trailer", make_asset_index_record(trailer))

        self.stats.processed += 1
        if existing is None:
            self.stats.new += 1
        self._write_metadata(record)
        self.stats.images += sum(1 for img in images if img["status"] in {"ok", "cached"})
        self.stats.trailers += sum(1 for t in trailers if t["status"] == "ok")
        if record["status"] in {"failed", "partial"}:
            self.stats.failed += 1

        self.logger.info(
            "%s | images: %s/%s | trailers: %s/%s | status: %s",
            record["metadata"]["title"] or url,
            sum(1 for img in images if img["status"] in {"ok", "cached"}),
            len(images),
            sum(1 for t in trailers if t["status"] == "ok"),
            len(trailers),
            record["status"],
        )
        if record["status"] in {"partial", "failed"}:
            for error in record["errors"][:3]:
                self.logger.warning("  - %s", error)

        if self.stats.processed % max(1, self.settings.save_every) == 0:
            self.library.save()
        self._write_status("running", item=record["metadata"]["title"] or url)
        return True

    # ==================================================================
    # helpers
    # ==================================================================
    def _write_status(self, state: str, *, page: int | None = None, item: str = "", message: str = "") -> None:
        """Write a small status file; the desktop app polls it for progress."""
        try:
            write_json_atomic(
                self.settings.status_path,
                {
                    "state": state,
                    "page": page,
                    "item": item,
                    "message": message,
                    "stats": self.stats.as_dict(),
                    "updated_at": utc_now(),
                    "captcha": str(self.settings.captcha_dir / "last_captcha.json"),
                },
            )
        except OSError as exc:
            self.logger.debug("Could not write status file: %s", exc)

    def _write_metadata(self, record: dict) -> None:
        """Write one JSON file per movie under ``metadata/``."""
        if self.settings.dry_run:
            return
        try:
            self.settings.metadata_dir.mkdir(parents=True, exist_ok=True)
            write_json_atomic(
                self.settings.metadata_dir / f"{record['id']}.json", record
            )
        except OSError as exc:
            self.logger.debug("Could not write metadata JSON: %s", exc)
    # ==================================================================
    def _base_record(
        self, movie_id: str, url: str, existing: dict | None, title_hint: str = ""
    ) -> dict:
        base = dict(existing) if existing else {}
        base.setdefault("id", movie_id)
        base.setdefault("source_url", url)
        base.setdefault("first_seen_at", utc_now())
        base.setdefault("created_at", utc_now())
        base["updated_at"] = utc_now()
        base.setdefault("errors", [])
        base.setdefault("images", [])
        base.setdefault("image_ids", [])
        base.setdefault("poster_id", None)
        base.setdefault("trailers", [])
        base.setdefault("trailer_ids", [])
        base.setdefault("download_links", [])
        base.setdefault("episodes", [])
        base.setdefault("trailer_candidates", [])
        base.setdefault("metadata", {"title": title_hint})
        base.setdefault("access", {"requires_subscription": False, "login_required": False})
        return base

    def _compute_status(self, record: dict) -> str:
        images = record.get("images", [])
        trailers = record.get("trailers", [])
        failed_images = [i for i in images if i.get("status") == "failed"]
        failed_trailers = [t for t in trailers if t.get("status") == "failed"]
        meta = record.get("metadata", {})
        has_title = bool((meta.get("title") or "").strip())

        if not has_title and not images:
            return "failed"
        if record.get("access", {}).get("requires_subscription"):
            return "restricted"
        if failed_images or failed_trailers:
            # اگر همه‌ی عکس‌ها خراب باشند آیتم ناقص/ناموفق است.
            if images and len(failed_images) == len(images):
                return "failed"
            return "partial"
        return "ok"

    def _collect_errors(self, record: dict) -> list[str]:
        errors: list[str] = []
        for image in record.get("images", []):
            if image.get("status") == "failed" and image.get("error"):
                errors.append(f"image {image['id']}: {image['error']}")
        for trailer in record.get("trailers", []):
            if trailer.get("status") == "failed" and trailer.get("error"):
                errors.append(f"trailer {trailer['id']}: {trailer['error']}")
        if record.get("access", {}).get("requires_subscription"):
            errors.append("restricted: active subscription may be required for downloads")
        return errors


def item_kind_from_url(url: str) -> str:
    path = urlparse(url).path.lower()
    if "series" in path or "serial" in path:
        return "series"
    return "movie"


# Re-export for type checkers / callers.
__all__ = ["Film2MediaScraper", "ScrapeAborted", "RunStats", "Detail"]
