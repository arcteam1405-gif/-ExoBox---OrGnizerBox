"""Image and trailer downloading for a single movie/series.

هر عکس و هر تریلر یک ``id`` یکتا و پایدار می‌گیرد. فایل‌ها در
``output/media/images`` و ``output/media/trailers`` ذخیره می‌شوند و
مسیر نسبی + مسیر مطلق در JSON ثبت می‌شود.
"""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

from .compressor import FfmpegError, compress_hls, compress_video, require_ffmpeg
from .config import Settings
from .http_client import DownloadError, HttpClient
from .store import utc_now
from .utils import (
    file_sha1,
    human_size,
    normalize_url,
    sniff_image_ext,
    stable_uuid,
)

_VIDEO_EXTS = {".mp4", ".mkv", ".webm", ".mov", ".flv", ".m4v"}


def _relative(path: Path, root: Path) -> str:
    try:
        return str(path.resolve().relative_to(root.resolve())).replace("\\", "/")
    except ValueError:
        return path.name


def _guess_video_ext(url: str, content_type: str = "") -> str:
    suffix = Path(urlparse(url).path).suffix.lower()
    if suffix in _VIDEO_EXTS:
        return suffix
    if "webm" in content_type:
        return ".webm"
    if "quicktime" in content_type:
        return ".mov"
    return ".mp4"


class MediaDownloader:
    def __init__(
        self,
        client: HttpClient,
        settings: Settings,
        logger: logging.Logger,
        *,
        ffmpeg_ok: bool = True,
    ) -> None:
        self.client = client
        self.settings = settings
        self.logger = logger
        self.ffmpeg_ok = ffmpeg_ok

    # ------------------------------------------------------------------
    # images
    # ------------------------------------------------------------------
    def download_image(
        self,
        movie_id: str,
        url: str,
        *,
        kind: str = "gallery",
        label: str = "",
    ) -> dict[str, Any]:
        """Download one image and return its JSON record."""
        url = normalize_url(url, url) or url
        image_id = stable_uuid("image", movie_id, url)
        record: dict[str, Any] = {
            "id": image_id,
            "movie_id": movie_id,
            "kind": kind,
            "label": label,
            "source_url": url,
            "file_path": "",
            "abs_path": "",
            "status": "pending",
            "error": None,
            "bytes": 0,
            "content_type": "",
            "sha1": "",
            "downloaded_at": None,
        }

        if self.settings.dry_run:
            record["status"] = "dry-run"
            return record

        # مسیر بر اساس id پایدار است، پس اجرای مجدد همان فایل را می‌بیند.
        existing = self._find_existing(self.settings.images_dir, image_id)
        if existing and existing.stat().st_size > 0 and not self.settings.force:
            record.update(
                {
                    "file_path": _relative(existing, self.settings.output_dir),
                    "abs_path": str(existing),
                    "bytes": existing.stat().st_size,
                    "status": "cached",
                    "downloaded_at": utc_now(),
                }
            )
            return record

        temp_path = self.settings.images_dir / f"{image_id}.download"
        try:
            info = self.client.download(url, temp_path, referer=self.settings.base_url)
            data_head = temp_path.read_bytes()[:512]
            extension = sniff_image_ext(data_head)
            if extension is None:
                # فایل واقعاً تصویر نیست (مثلاً صفحه‌ی 404 با پسوند .jpg).
                raise DownloadError(
                    "response is not a valid image "
                    f"(content-type: {info.get('content_type', 'unknown')})"
                )

            final_path = self.settings.images_dir / f"{image_id}{extension}"
            if final_path.exists():
                final_path.unlink()
            temp_path.replace(final_path)
            record.update(
                {
                    "file_path": _relative(final_path, self.settings.output_dir),
                    "abs_path": str(final_path),
                    "bytes": final_path.stat().st_size,
                    "content_type": info.get("content_type", ""),
                    "sha1": file_sha1(final_path),
                    "status": "ok",
                    "downloaded_at": utc_now(),
                }
            )
            self.logger.debug(
                "Image ok %s (%s) %s", kind, human_size(record["bytes"]), url
            )
        except Exception as exc:
            # فایل ناقص هرگز باقی نمی‌ماند.
            for leftover in (temp_path,):
                if leftover.exists():
                    try:
                        leftover.unlink()
                    except OSError:
                        pass
            record["status"] = "failed"
            record["error"] = f"{exc.__class__.__name__}: {exc}"
            self.logger.warning("Image failed (%s): %s", kind, exc)
        return record

    @staticmethod
    def _find_existing(folder: Path, asset_id: str) -> Path | None:
        if not folder.exists():
            return None
        for candidate in folder.glob(f"{asset_id}.*"):
            if candidate.suffix == ".part" or candidate.name.endswith(".download"):
                continue
            if candidate.is_file():
                return candidate
        return None

    # ------------------------------------------------------------------
    # trailers
    # ------------------------------------------------------------------
    def download_trailer(self, movie_id: str, trailer: dict) -> dict[str, Any]:
        """Download + compress one trailer. Never raises."""
        url = normalize_url(trailer.get("url") or "", trailer.get("url") or "") or ""
        kind = trailer.get("kind") or ("direct" if Path(urlparse(url).path).suffix in _VIDEO_EXTS else "embed")
        trailer_id = stable_uuid("trailer", movie_id, url)
        record: dict[str, Any] = {
            "id": trailer_id,
            "movie_id": movie_id,
            "source_url": url,
            "label": trailer.get("label", ""),
            "source_kind": kind,
            "file_path": "",
            "abs_path": "",
            "status": "pending",
            "error": None,
            "compressed_size_bytes": 0,
            "original_size_bytes": 0,
            "duration_seconds": None,
            "width": None,
            "height": None,
            "codec": "h264",
            "audio_codec": "aac",
            "downloaded_at": None,
        }

        if not url:
            record["status"] = "failed"
            record["error"] = "empty trailer url"
            return record

        if kind == "embed":
            # تریلر فقط به‌صورت امبد (یوتیوب/آپارات) موجود است.
            record["status"] = "external"
            record["error"] = "embed_only: no downloadable video file"
            return record

        if self.settings.dry_run:
            record["status"] = "dry-run"
            return record

        final_path = self.settings.trailers_dir / f"{trailer_id}.mp4"
        if final_path.exists() and final_path.stat().st_size > 1024 and not self.settings.force:
            record.update(self._existing_trailer_record(final_path))
            return record

        if not self.ffmpeg_ok:
            record["status"] = "failed"
            record["error"] = "ffmpeg is not available; trailer not compressed"
            self.logger.warning("Skipping trailer (no ffmpeg): %s", url)
            return record

        try:
            require_ffmpeg(self.settings)
            if kind == "hls":
                result = compress_hls(url, final_path, self.settings, self.logger)
                record.update(result.to_dict())
                record["original_size_bytes"] = 0
            else:
                extension = _guess_video_ext(url)
                raw_path = self.settings.cache_dir / f"{trailer_id}.source{extension}"
                try:
                    info = self.client.download(url, raw_path, referer=self.settings.base_url)
                    if raw_path.stat().st_size < 1024:
                        raise DownloadError("trailer file is too small / incomplete")
                    self.logger.info(
                        "Trailer downloaded: %s (%s)", url, human_size(info.get("size"))
                    )
                    result = compress_video(
                        raw_path, final_path, self.settings, self.logger
                    )
                    record.update(result.to_dict())
                    record["original_size_bytes"] = result.original_bytes
                finally:
                    # فایل خام حجیم همیشه پاک می‌شود (موفق یا ناموفق).
                    if raw_path.exists():
                        try:
                            raw_path.unlink()
                        except OSError:
                            pass
            # مسیر مطلق و نسبی را یکدست کن (JSON قابل جابه‌جایی).
            record["abs_path"] = str(final_path)
            record["file_path"] = _relative(final_path, self.settings.output_dir)
            record["status"] = "ok"
            record["downloaded_at"] = utc_now()
            record["error"] = None
            self.logger.info(
                "Trailer ok %s -> %s",
                human_size(record["original_size_bytes"]),
                human_size(record["compressed_size_bytes"]),
            )
        except (FfmpegError, DownloadError, OSError, ValueError) as exc:
            record["status"] = "failed"
            record["error"] = f"{exc.__class__.__name__}: {exc}"
            record["compressed_size_bytes"] = 0
            if final_path.exists() and final_path.stat().st_size < 1024:
                try:
                    final_path.unlink()
                except OSError:
                    pass
            self.logger.warning("Trailer failed: %s (%s)", url, exc)
        except Exception as exc:  # pragma: no cover - last resort guard
            record["status"] = "failed"
            record["error"] = f"unexpected: {exc.__class__.__name__}: {exc}"
            self.logger.exception("Unexpected trailer error for %s", url)
        return record

    def _existing_trailer_record(self, path: Path) -> dict[str, Any]:
        record: dict[str, Any] = {
            "file_path": _relative(path, self.settings.output_dir),
            "abs_path": str(path),
            "compressed_size_bytes": path.stat().st_size,
            "status": "cached",
            "downloaded_at": utc_now(),
        }
        try:
            from .compressor import probe

            info = probe(path, self.settings)
            record["duration_seconds"] = info.get("duration")
            record["width"] = info.get("width")
            record["height"] = info.get("height")
        except Exception:
            pass
        return record


def make_asset_index_record(asset: dict) -> dict:
    """Compact copy stored under ``assets`` in the JSON."""
    keep = (
        "id",
        "movie_id",
        "kind",
        "source_url",
        "file_path",
        "abs_path",
        "status",
        "bytes",
        "compressed_size_bytes",
        "error",
    )
    return {key: asset.get(key) for key in keep if key in asset}


__all__ = ["MediaDownloader", "make_asset_index_record"]
