"""M6 - media: posters/banners/people photos (WebP) and compressed trailers.

Nothing here may download a film or an episode: the HTTP client refuses those
URLs and the trailer path aborts as soon as the file is too big or too long.
"""

from __future__ import annotations

import json
import logging
import re
import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Any
from urllib.parse import urljoin, urlsplit

from .config import Settings
from .http import (AuthExpired, Blocked, DownloadRefused, GeoBlocked, HttpClient, HttpError,
                   TrailerHostCoolingDown,
                   classify_error, is_movie_download)
from .parsers.common import clean_trailer_url
from .utils import human_size, log_operation, sanitize_sensitive, sha256_file
from .integrity import (FileReplacementError, atomic_replace, destination_lock,
                        safe_unlink, unique_temp_path)

IMAGE_LIMITS = {
    "poster": (600, 900),
    "banner": (1280, 720),
    "actor_photo": (300, 450),
}
WEBP_QUALITY = 80
TRAILER_CRF = 30
TRAILER_CRF_RETRY = 32
TRAILER_PRESET = "medium"


def trailer_bitrate_kbps(width: int, height: int) -> int:
    """Reasonable H.264 bitrate cap for a trailer at its original resolution."""
    pixels = max(1, int(width or 0)) * max(1, int(height or 0))
    if pixels <= 854 * 480:
        return 900
    if pixels <= 1280 * 720:
        return 1600
    if pixels <= 1920 * 1080:
        return 2800
    return 4500


class MediaError(RuntimeError):
    pass


# ---------------------------------------------------------------------------
# preflight
# ---------------------------------------------------------------------------
def preflight(settings: Settings, logger: logging.Logger) -> dict[str, Any]:
    result = {"ffmpeg": False, "ffprobe": False, "pillow": False, "free_gb": 0.0}
    result["ffmpeg"] = bool(shutil.which(settings.ffmpeg_bin))
    result["ffprobe"] = bool(shutil.which(settings.ffprobe_bin))
    try:
        import PIL  # noqa: F401

        result["pillow"] = True
    except ImportError:
        result["pillow"] = False
    try:
        usage = shutil.disk_usage(settings.catalog)
        result["free_gb"] = round(usage.free / (1024 ** 3), 1)
    except OSError:
        pass
    if not result["pillow"]:
        logger.error("Pillow is not installed: images cannot be converted (pip install pillow)")
    if not result["ffmpeg"]:
        logger.error("ffmpeg not found: trailers cannot be compressed (install ffmpeg)")
    if not result["ffprobe"]:
        logger.error("ffprobe not found: trailer validation is impossible (install ffmpeg)")
    return result


# ---------------------------------------------------------------------------
# images
# ---------------------------------------------------------------------------
SUPPORTED_IMAGE_FORMATS = {"JPEG", "PNG", "WEBP"}


def validate_image(path: Path) -> tuple[bool, int, int, str]:
    """Return (ok, width, height, error). Empty/corrupt/wrong files fail."""
    try:
        path = Path(path)
        if not path.is_file() or path.stat().st_size <= 0:
            return False, 0, 0, "empty file"
        with path.open("rb") as handle:
            head = handle.read(512).lstrip().lower()
        if head.startswith((b"<html", b"<!doctype", b"{", b"[", b"<?xml")):
            return False, 0, 0, "not an image (text/HTML/JSON content)"
        from PIL import Image

        with Image.open(path) as image:
            image_format = (image.format or "").upper()
            if image_format not in SUPPORTED_IMAGE_FORMATS:
                return False, 0, 0, f"unsupported image format: {image_format or 'unknown'}"
            image.verify()
        with Image.open(path) as image:
            image.load()
            width, height = image.width, image.height
        if width <= 0 or height <= 0:
            return False, 0, 0, "invalid dimensions"
        if width < 8 or height < 8:
            return False, 0, 0, "image is too small (placeholder)"
        return True, width, height, ""
    except Exception as exc:  # corrupt bytes, truncated image, ...
        return False, 0, 0, str(exc)[:200]


def fetch_image(client: HttpClient, url: str, kind: str, asset_id: str, settings: Settings,
                logger: logging.Logger, referer: str = "") -> dict[str, Any]:
    """Download one image, validate it, then atomically write the WebP file."""
    from PIL import Image

    if kind not in IMAGE_LIMITS:
        raise MediaError(f"unknown image kind: {kind}")
    if not url or url.startswith("data:"):
        return {"file_path": "", "status": "failed", "error_kind": "permanent",
                "error": "invalid image URL (data URI or empty)", "source_url": url,
                "kind": kind}
    folder = settings.media_subdir(f"{kind}s" if kind != "actor_photo" else "people")
    rel_path = Path("media") / folder.name / f"{asset_id}.webp"
    abs_path = settings.catalog / rel_path
    if abs_path.exists() and abs_path.stat().st_size > 0:
        ok, width, height, error = validate_image(abs_path)
        if ok:
            return {"file_path": str(rel_path).replace("\\", "/"), "width": width,
                    "height": height, "format": "webp",
                    "bytes": abs_path.stat().st_size, "sha256": sha256_file(abs_path),
                    "status": "ok", "source_url": url, "kind": kind}
        logger.warning("cached image is invalid (%s) - will try a replacement: %s", error, abs_path)

    tmp_raw: Path | None = None
    part: Path | None = None
    try:
        folder.mkdir(parents=True, exist_ok=True)
        tmp_raw = unique_temp_path(tempfile.gettempdir(),
                                   prefix=f"catalog-img-{asset_id}-", suffix=".download")
        with destination_lock(abs_path):
            if abs_path.exists() and abs_path.stat().st_size > 0:
                ok, width, height, _error = validate_image(abs_path)
                if ok:
                    return {"file_path": str(rel_path).replace("\\", "/"), "width": width,
                            "height": height, "format": "webp",
                            "bytes": abs_path.stat().st_size, "sha256": sha256_file(abs_path),
                            "status": "ok", "source_url": url, "kind": kind}
            # An image URL is never a film file; filenames such as ``...s01e07...webp``
            # must not be blocked by the movie-download guard.
            client.download(url, tmp_raw, referer=referer, max_bytes=25 * 1024 * 1024,
                            allow_movie_file=True)
            if not tmp_raw.is_file() or tmp_raw.stat().st_size <= 0:
                raise MediaError("downloaded image is empty")
            ok, width, height, error = validate_image(tmp_raw)
            if not ok:
                raise MediaError(f"downloaded image is invalid: {error}")
            with Image.open(tmp_raw) as image:
                image.load()
                image = image.convert("RGB")
                max_w, max_h = IMAGE_LIMITS[kind]
                if image.width > max_w or image.height > max_h:
                    ratio = min(max_w / image.width, max_h / image.height)
                    size = (max(1, int(image.width * ratio)), max(1, int(image.height * ratio)))
                    image = image.resize(size, Image.LANCZOS)
                part = unique_temp_path(abs_path.parent,
                                        prefix=f".{asset_id}-", suffix=".webp.part")
                image.save(part, "WEBP", quality=WEBP_QUALITY, method=4)
                ok, checked_w, checked_h, error = validate_image(part)
                if not ok:
                    raise MediaError(f"written image is invalid: {error}")
                atomic_replace(part, abs_path)
                part = None
            ok, checked_w, checked_h, error = validate_image(abs_path)
            if not ok:
                raise MediaError(f"stored image is invalid: {error}")
            log_operation(logger, "image_fetch", status="ok", asset_category=kind,
                          final_outcome="saved",
                          details=f"asset_id={asset_id} path={rel_path} bytes={abs_path.stat().st_size}")
            return {
                "file_path": str(rel_path).replace("\\", "/"),
                "width": checked_w or width,
                "height": checked_h or height,
                "format": "webp",
                "bytes": abs_path.stat().st_size,
                "sha256": sha256_file(abs_path),
                "status": "ok",
                "source_url": url,
                "kind": kind,
            }
    except (HttpError, DownloadRefused, FileReplacementError, OSError, ValueError, Exception) as exc:
        # PIL raises several error types for corrupt bytes; keep the row retryable.
        logger.warning("image failed (%s): %s - %s", kind, url, exc)
        message = str(exc)[:300]
        error_kind = classify_error(message)
        if isinstance(exc, (FileReplacementError, PermissionError)):
            error_kind = "temporary"
        log_operation(logger, "image_fetch", status="failed", asset_category=kind,
                      error_category=error_kind, final_outcome="image_failed",
                      details=f"asset_id={asset_id} url={url} error={message}")
        return {"file_path": "", "status": "failed", "error": message,
                "error_kind": error_kind, "source_url": url, "kind": kind}
    finally:
        if tmp_raw is not None:
            safe_unlink(tmp_raw, logger)
        if part is not None:
            safe_unlink(part, logger)


# ---------------------------------------------------------------------------
# video probes / compression
# ---------------------------------------------------------------------------
def probe(settings: Settings, path: Path) -> dict[str, Any]:
    cmd = [settings.ffprobe_bin, "-v", "error", "-print_format", "json",
           "-show_format", "-show_streams", str(path)]
    try:
        output = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
    except (OSError, subprocess.SubprocessError) as exc:
        raise MediaError(f"ffprobe failed: {exc}") from exc
    if output.returncode != 0 or output.stderr.strip():
        raise MediaError(f"ffprobe error: {output.stderr[:300]}")
    data = json.loads(output.stdout or "{}")
    video = next((s for s in data.get("streams", []) if s.get("codec_type") == "video"
                  and not s.get("disposition", {}).get("attached_pic")), {})
    duration = float(data.get("format", {}).get("duration") or video.get("duration") or 0)
    fps = 0.0
    rate = video.get("avg_frame_rate") or video.get("r_frame_rate") or "0/1"
    try:
        num, _, den = rate.partition("/")
        fps = float(num) / float(den or 1)
    except (ValueError, ZeroDivisionError):
        fps = 0.0
    video_duration = 0.0
    try:
        video_duration = float(video.get("duration") or 0)
    except (TypeError, ValueError):
        video_duration = 0.0
    try:
        bit_rate = int(float(data.get("format", {}).get("bit_rate") or 0))
    except (TypeError, ValueError):
        bit_rate = 0
    return {"duration": duration, "video_duration": video_duration,
            "width": int(video.get("width") or 0),
            "height": int(video.get("height") or 0), "fps": fps, "bit_rate": bit_rate}


def validate_video(settings: Settings, path: Path) -> dict[str, Any]:
    """Validate a video file with real content checks and ffprobe when available."""
    path = Path(path)
    if not path.is_file() or path.stat().st_size <= 0:
        return {"ok": False, "status": "invalid", "error": "empty video file", "info": {}}
    try:
        with path.open("rb") as handle:
            head = handle.read(512).lstrip().lower()
    except OSError as exc:
        return {"ok": False, "status": "invalid", "error": f"cannot read video: {exc}", "info": {}}
    if head.startswith((b"<html", b"<!doctype", b"{", b"[", b"<?xml", b"<head", b"%pdf")):
        return {"ok": False, "status": "invalid",
                "error": "not a media file (text/HTML/JSON response)", "info": {}}
    if not shutil.which(settings.ffprobe_bin):
        return {"ok": False, "status": "unverified",
                "error": "ffprobe is not available: video file was not verified", "info": {}}
    try:
        info = probe(settings, path)
    except MediaError as exc:
        return {"ok": False, "status": "invalid", "error": str(exc)[:300], "info": {}}
    if info.get("width", 0) <= 0 or info.get("height", 0) <= 0 or info.get("duration", 0) <= 0:
        return {"ok": False, "status": "invalid",
                "error": "no valid video stream (width/height/duration missing)", "info": info}
    return {"ok": True, "status": "valid", "error": "", "info": info}


def _ffmpeg_error_detail(stderr: str, limit: int = 400) -> str:
    """Return the useful error lines from ffmpeg output, not progress noise."""
    text = (stderr or "").replace("\r", "\n")
    lines = [line.strip() for line in text.split("\n") if line.strip()]
    markers = (
        "error", "invalid", "failed", "no space", "denied", "permission", "cannot",
        "can't", "unable", "not found", "no such", "divisible", "could not",
        "unrecognized", "unknown encoder", "out of memory", "not supported",
    )
    important: list[str] = []
    for line in lines:
        low = line.lower()
        if any(marker in low for marker in markers) and line not in important:
            important.append(line)
    if important:
        return " | ".join(important[-4:])[-limit:]
    useful = [line for line in lines
              if not line.startswith(("frame=", "size=", "video:", "u:"))]
    return (useful[-1] if useful else (stderr or ""))[-limit:]


def compress(settings: Settings, raw: Path, out: Path, *, crf: int = TRAILER_CRF,
             max_width: int = 1280, max_height: int = 720, fps: float = 0.0,
             with_audio: bool = True, preset: str = TRAILER_PRESET,
             max_bitrate_kbps: int = 0, bufsize_kbps: int = 0,
             logger: logging.Logger | None = None) -> dict[str, Any]:
    out.parent.mkdir(parents=True, exist_ok=True)
    vf = (f"scale='min({max_width},iw)':'min({max_height},ih)':"
          "force_original_aspect_ratio=decrease:force_divisible_by=2")
    if fps and fps > 30:
        vf += ",fps=30"
    cmd = [
        settings.ffmpeg_bin, "-hide_banner", "-xerror", "-y", "-i", str(raw),
        "-map", "0:v:0",
    ]
    if with_audio:
        cmd += ["-map", "0:a:0?", "-c:a", "aac", "-b:a", "64k", "-ac", "2"]
    else:
        cmd += ["-an"]
    cmd += [
        "-vf", vf,
        "-c:v", "libx264", "-preset", preset, "-crf", str(crf),
        "-profile:v", "high", "-pix_fmt", "yuv420p",
    ]
    if max_bitrate_kbps and int(max_bitrate_kbps) > 0:
        rate = int(max_bitrate_kbps)
        cmd += ["-maxrate", f"{rate}k", "-bufsize", f"{int(bufsize_kbps or rate * 2)}k"]
    cmd += [
        "-movflags", "+faststart", "-sn", "-dn", "-map_metadata", "-1",
        str(out),
    ]
    try:
        output = subprocess.run(cmd, capture_output=True, text=True, timeout=1800)
    except (OSError, subprocess.SubprocessError) as exc:
        raise MediaError(f"ffmpeg failed: {exc}") from exc
    if output.returncode != 0 or not out.exists():
        raise MediaError(f"ffmpeg error: {_ffmpeg_error_detail(output.stderr)}")
    if logger:
        logger.debug("compressed: %s -> %s (crf %s, preset %s, maxrate %s kbps)",
                     human_size(raw.stat().st_size), human_size(out.stat().st_size),
                     crf, preset, max_bitrate_kbps)
    return {"bytes": out.stat().st_size, "crf": crf, "width": max_width, "height": max_height,
            "preset": preset, "max_bitrate_kbps": int(max_bitrate_kbps or 0)}


def download_embed_trailer(url: str, raw: Path, settings: Settings,
                           logger: logging.Logger, kind: str = "embed") -> None:
    """دانلود تریلر embed (یوتیوب/آپارات) با yt-dlp؛ یوتیوب از پراکسی لوکال."""
    tool = ytdlp_path(settings)
    if not tool:
        raise MediaError("yt-dlp not available for embed trailer")
    stem = raw.with_suffix("")
    template = str(stem) + ".%(ext)s"
    cmd = [tool, "--ignore-config", "--no-playlist", "--no-warnings", "--no-progress", "--force-overwrites",
           "-f", "best[height<=720][ext=mp4]/best[height<=720]/best",
           "-o", template]
    if settings.tmdb_proxy and (kind == "youtube" or "youtube" in url or "youtu.be" in url):
        cmd += ["--proxy", settings.tmdb_proxy]
    cmd.append(url)
    try:
        output = subprocess.run(cmd, capture_output=True, text=True, timeout=900)
    except (OSError, subprocess.SubprocessError) as exc:
        raise MediaError(f"yt-dlp failed: {exc}") from exc
    if output.returncode != 0:
        raise MediaError(f"yt-dlp error: {(output.stderr or output.stdout)[-400:]}")
    candidates = sorted(stem.parent.glob(stem.name + ".*"), key=lambda p: p.stat().st_size,
                        reverse=True)
    candidates = [p for p in candidates if p.suffix.lower() not in (".part", ".ytdl")]
    if not candidates:
        raise MediaError("yt-dlp produced no file")
    candidates[0].replace(raw)


def ytdlp_path(settings: Settings) -> str:
    """مسیر yt-dlp: از آرگومان/تنظیمات/محیط یا PATH."""
    for candidate in (settings.ytdlp_bin,):
        if candidate and Path(candidate).is_file():
            return candidate
        if candidate and shutil.which(candidate):
            return shutil.which(candidate) or candidate
    for name in ("yt-dlp.exe", "yt-dlp"):
        found = shutil.which(name)
        if found:
            return found
    return ""


def download_hls_trailer(url: str, dest: Path, settings: Settings, max_bytes: int) -> None:
    # Excluding the crypto protocol keeps this path limited to clear streams.
    cmd = [settings.ffmpeg_bin, "-nostdin", "-v", "error", "-xerror", "-y",
           "-protocol_whitelist", "http,https,tcp,tls",
           "-rw_timeout", str(int(settings.timeout * 1_000_000)), "-i", url,
           "-map", "0:v:0", "-map", "0:a:0?", "-c", "copy",
           "-t", str(settings.trailer_max_duration_s + 2), "-fs", str(max_bytes), str(dest)]
    try:
        result = subprocess.run(cmd, capture_output=True, text=True, timeout=180)
    except (OSError, subprocess.SubprocessError) as exc:
        raise MediaError(f"HLS download failed: {exc}") from exc
    if result.returncode or not dest.is_file():
        raise MediaError(f"HLS download failed: {_ffmpeg_error_detail(result.stderr)}")
    if dest.stat().st_size >= max_bytes:
        raise DownloadRefused("HLS trailer reached the download size cap")


TRAILER_LIMIT_MB = 20.0
TRAILER_MAX_WIDTH = 854
TRAILER_MAX_HEIGHT = 480


def trailer_limit_bytes(settings: Settings) -> int:
    value = getattr(settings, "trailer_max_output_mb", TRAILER_LIMIT_MB) or TRAILER_LIMIT_MB
    return max(1, int(float(value) * 1024 * 1024))


def _processing(payload: dict[str, Any]) -> str:
    return json.dumps(payload, ensure_ascii=False)


def transcode_to_limit(settings: Settings, source: Path, out: Path,
                       info: dict[str, Any], limit_bytes: int,
                       logger: logging.Logger) -> dict[str, Any]:
    """Reduce a >20MB trailer to <=480p with a bitrate computed from duration."""
    duration = max(1.0, float(info.get("duration") or info.get("video_duration") or 1.0))
    target_bytes = int(limit_bytes * 0.90)
    audio_kbps = 64
    total_kbps = target_bytes * 8.0 / duration / 1000.0
    video_kbps = int(max(120.0, min(1500.0, total_kbps - audio_kbps)))
    crf = TRAILER_CRF
    last_error = ""
    for attempt in range(1, 5):
        result = None
        for with_audio in ((True, False) if attempt == 1 else (False,)):
            try:
                result = compress(
                    settings, source, out, crf=crf,
                    max_width=TRAILER_MAX_WIDTH, max_height=TRAILER_MAX_HEIGHT,
                    max_bitrate_kbps=video_kbps,
                    bufsize_kbps=max(240, video_kbps * 2),
                    fps=info.get("fps") or 0.0, with_audio=with_audio, logger=logger)
            except MediaError as exc:
                last_error = str(exc)
                continue
            break
        if result is None:
            raise MediaError(last_error or "ffmpeg failed for trailer conversion")
        if result["bytes"] <= limit_bytes:
            result["audio"] = bool(with_audio)
            result["attempt"] = attempt
            return result
        video_kbps = max(96, int(video_kbps * 0.70))
        crf = min(36, crf + 1)
    raise MediaError(
        f"converted trailer is still larger than {limit_bytes} bytes after retries")


def fetch_trailer(client: HttpClient, title_id: str, url: str, settings: Settings,
                  logger: logging.Logger, source_page: str = "",
                  kind: str = "direct", *, source: str = "") -> dict[str, Any]:
    """Download one trailer (direct or embed via yt-dlp), enforce limits.

    A trailer of <= 20MB is kept byte-for-byte (no transcode).  A larger file
    is converted to <=480p with an output under the limit; the original file
    is preserved until the converted temp file is validated.
    """
    base = {"title_id": title_id, "source_url": url, "source_page": source_page,
            "kind": kind, "status": "failed", "file_path": "", "error_kind": ""}
    if (not re.fullmatch(r"[a-zA-Z0-9_-]+", title_id or "")
            or re.fullmatch(r"CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9]", title_id, re.I)):
        return {**base, "error": "invalid title ID for trailer path", "error_kind": "permanent"}
    rel_path = Path("media") / "trailers" / f"{title_id}.mp4"
    out = settings.catalog / rel_path
    raw: Path | None = None
    hls_tmp: Path | None = None
    out_tmp: Path | None = None
    retry_count = 0
    try:
        limit_bytes = trailer_limit_bytes(settings)
        with destination_lock(out):
            if out.is_file() and out.stat().st_size:
                existing = validate_video(settings, out)
                if existing["ok"]:
                    info = existing["info"]
                    size = out.stat().st_size
                    if size <= limit_bytes:
                        return {**base, "status": "ok",
                                "file_path": rel_path.as_posix(),
                                "duration_s": info["duration"], "width": info["width"],
                                "height": info["height"], "bytes_raw": size,
                                "bytes_compressed": size, "crf": None,
                                "processing": _processing({
                                    "transcoded": False, "kept_original": True,
                                    "limit_bytes": limit_bytes, "output_bytes": size})}
                    # Existing valid file is above the limit: convert without
                    # touching the original until the temp result is verified.
                    out.parent.mkdir(parents=True, exist_ok=True)
                    out_tmp = unique_temp_path(out.parent, prefix=f".{title_id}-", suffix=".mp4")
                    try:
                        result = transcode_to_limit(settings, out, out_tmp, info, limit_bytes, logger)
                        check_ok = validate_video(settings, out_tmp)
                        if not check_ok["ok"]:
                            raise MediaError(check_ok.get("error") or "converted trailer is invalid")
                        check = check_ok["info"]
                        if abs(check["duration"] - info["duration"]) > 2:
                            raise MediaError(
                                f"output duration {check['duration']:.1f}s != input {info['duration']:.1f}s")
                        if check["height"] > TRAILER_MAX_HEIGHT and check["width"] > TRAILER_MAX_WIDTH:
                            raise MediaError(
                                f"converted resolution {check['width']}x{check['height']} exceeds 480p")
                        atomic_replace(out_tmp, out)
                        out_tmp = None
                        return {**base, "status": "ok",
                                "file_path": rel_path.as_posix(),
                                "duration_s": round(check["duration"], 2),
                                "width": check["width"], "height": check["height"],
                                "bytes_raw": size, "bytes_compressed": result["bytes"],
                                "crf": result["crf"],
                                "processing": _processing({
                                    "transcoded": True, "limit_bytes": limit_bytes,
                                    "source_bytes": size, "output_bytes": result["bytes"],
                                    "audio": result.get("audio"), "attempt": result.get("attempt"),
                                    "max_width": TRAILER_MAX_WIDTH,
                                    "max_height": TRAILER_MAX_HEIGHT,
                                    "bitrate_kbps": result.get("max_bitrate_kbps")})}
                    except (MediaError, OSError, FileReplacementError) as exc:
                        logger.warning("trailer conversion failed; original kept: %s", exc)
                        return {**base, "status": "failed", "file_path": rel_path.as_posix(),
                                "error": f"trailer conversion failed: {exc}"[:400],
                                "error_kind": "temporary",
                                "processing": _processing({
                                    "transcoded": False, "conversion_failed": True,
                                    "limit_bytes": limit_bytes, "source_bytes": size,
                                    "error": str(exc)[:200]})}
                    finally:
                        if out_tmp is not None:
                            safe_unlink(out_tmp, logger)
                if existing["status"] == "unverified":
                    return {**base, "status": "unverified", "error": existing["error"],
                            "error_kind": "temporary"}
                logger.warning("existing trailer is invalid (%s); keeping it until a valid replacement arrives",
                               existing["error"])
            clean_url = clean_trailer_url(url)
            request_url = urljoin(source_page, clean_url).split("#", 1)[0] if clean_url else ""
            parsed = urlsplit(request_url)
            if (parsed.scheme not in ("http", "https") or not parsed.hostname
                    or parsed.username is not None or re.search(r"\s", request_url)):
                return {**base, "error": "invalid trailer URL", "error_kind": "permanent"}
            embed_kinds = {"aparat", "youtube", "embed"}
            if kind not in embed_kinds and is_movie_download(request_url):
                return {**base, "error": "refused: looks like a film/episode file",
                        "error_kind": "permanent"}
            if not shutil.which(settings.ffmpeg_bin) or not shutil.which(settings.ffprobe_bin):
                return {**base, "status": "unverified", "error": "ffmpeg/ffprobe unavailable for trailer validation",
                        "error_kind": "temporary"}
            raw = unique_temp_path(out.parent, prefix=f".{title_id}-", suffix=".mp4")
            if kind in embed_kinds:
                if not settings.allow_ytdlp:
                    return {**base, "status": "external_only", "error": "embed download disabled"}
                download_embed_trailer(request_url, raw, settings, logger, kind)
            else:
                max_bytes = settings.trailer_max_mb * 1024 * 1024
                download = client.download(request_url, raw, referer=source_page or None,
                                           max_bytes=max_bytes, allow_movie_file=True,
                                           public_trailer=True)
                final_url = download.get("url", request_url) if isinstance(download, dict) else request_url
                retry_count = download.get("retry_count", 0) if isinstance(download, dict) else 0
                with raw.open("rb") as handle:
                    playlist = handle.read(7) == b"#EXTM3U"
                if playlist:
                    hls_tmp = unique_temp_path(out.parent, prefix=f".{title_id}-hls-", suffix=".mp4")
                    download_hls_trailer(final_url, hls_tmp, settings, max_bytes)
                    raw, hls_tmp = hls_tmp, raw
                elif urlsplit(final_url).path.lower().endswith(".m3u8"):
                    raise MediaError("invalid HLS playlist response")
            checked = validate_video(settings, raw)
            if not checked["ok"]:
                raise MediaError(checked.get("error") or "trailer is not a valid video")
            info = checked["info"]
            if info["duration"] > settings.trailer_max_duration_s:
                raise MediaError(
                    f"duration {info['duration']:.0f}s > {settings.trailer_max_duration_s}s: "
                    "this is probably not a trailer")
            raw_bytes = raw.stat().st_size
            out.parent.mkdir(parents=True, exist_ok=True)
            if raw_bytes <= limit_bytes:
                # <= limit: no format/bitrate/resolution change at all.
                atomic_replace(raw, out)
                raw = None
                stored = validate_video(settings, out)
                if not stored["ok"]:
                    raise MediaError(stored.get("error") or "trailer became invalid after move")
                check = stored["info"]
                log_operation(logger, "trailer_fetch", status="ok", title_id=title_id,
                              source=source, retry_count=retry_count,
                              asset_category="trailer", final_outcome="kept_original",
                              details=f"duration={round(check['duration'], 2)} "
                                      f"resolution={check['width']}x{check['height']} "
                                      f"bytes={raw_bytes}")
                return {
                    **base,
                    "status": "ok",
                    "file_path": rel_path.as_posix(),
                    "duration_s": round(check["duration"], 2),
                    "width": check["width"],
                    "height": check["height"],
                    "bytes_raw": raw_bytes,
                    "bytes_compressed": raw_bytes,
                    "crf": None,
                    "processing": _processing({
                        "transcoded": False, "kept_original": True,
                        "limit_bytes": limit_bytes, "output_bytes": raw_bytes}),
                }
            out_tmp = unique_temp_path(out.parent, prefix=f".{title_id}-", suffix=".mp4")
            result = transcode_to_limit(settings, raw, out_tmp, info, limit_bytes, logger)
            output_check = validate_video(settings, out_tmp)
            if not output_check["ok"]:
                raise MediaError(output_check.get("error") or "converted trailer is invalid")
            check = output_check["info"]
            source_duration = info.get("video_duration") or info["duration"]
            if abs(check["duration"] - source_duration) > 2:
                raise MediaError(f"output duration {check['duration']:.1f}s != input {source_duration:.1f}s")
            source_w = max(2, int(info.get("width") or 0))
            source_h = max(2, int(info.get("height") or 0))
            if source_w and source_h:
                source_ratio = source_w / source_h
                check_ratio = check["width"] / max(1, check["height"])
                if abs(check_ratio - source_ratio) > max(0.03, source_ratio * 0.03):
                    raise MediaError(
                        f"output aspect ratio changed: {check['width']}x{check['height']} "
                        f"from {source_w}x{source_h}")
            if check["height"] > TRAILER_MAX_HEIGHT and check["width"] > TRAILER_MAX_WIDTH:
                raise MediaError(
                    f"converted resolution {check['width']}x{check['height']} exceeds 480p")
            if out_tmp.stat().st_size > limit_bytes:
                raise MediaError(
                    f"converted trailer {out_tmp.stat().st_size} bytes exceeds limit {limit_bytes}")
            atomic_replace(out_tmp, out)
            out_tmp = None
            log_operation(logger, "trailer_fetch", status="ok", title_id=title_id,
                          source=source, retry_count=retry_count,
                          asset_category="trailer", final_outcome="transcoded",
                          details=f"duration={round(check['duration'], 2)} "
                                  f"resolution={check['width']}x{check['height']} "
                                  f"raw={raw_bytes} compressed={result['bytes']}")
            return {
                **base,
                "status": "ok",
                "file_path": rel_path.as_posix(),
                "duration_s": round(check["duration"], 2),
                "width": check["width"],
                "height": check["height"],
                "bytes_raw": raw_bytes,
                "bytes_compressed": result["bytes"],
                "crf": result["crf"],
                "processing": _processing({
                    "transcoded": True, "limit_bytes": limit_bytes,
                    "source_bytes": raw_bytes, "output_bytes": result["bytes"],
                    "audio": result.get("audio"), "attempt": result.get("attempt"),
                    "max_width": TRAILER_MAX_WIDTH, "max_height": TRAILER_MAX_HEIGHT,
                    "bitrate_kbps": result.get("max_bitrate_kbps")}),
            }
    except TrailerHostCoolingDown as exc:
        return {**base, "status": "failed", "error": str(exc), "error_kind": "temporary", "deferred": True}
    except (HttpError, Blocked, GeoBlocked, AuthExpired, DownloadRefused, MediaError, OSError,
            FileReplacementError, ValueError) as exc:
        message = sanitize_sensitive(str(exc))[:400]
        low = message.lower()
        if any(marker in low for marker in ("moov atom not found", "invalid data found",
                                             "output duration", "not a media file",
                                             "no valid video stream", "empty video file", "invalid hls playlist",
                                             "probably not a trailer")):
            error_kind = "permanent"
        else:
            error_kind = classify_error(message, getattr(exc, "status", 0))
        log_operation(logger, "trailer_fetch", status="failed", title_id=title_id,
                      source=source, retry_count=getattr(exc, "retry_count", retry_count),
                      asset_category="trailer", error_category=error_kind,
                      final_outcome="trailer_failed",
                      details=message)
        return {**base, "error": message, "error_kind": error_kind,
                "http_status": getattr(exc, "status", 0)}
    finally:
        if hls_tmp is not None:
            safe_unlink(hls_tmp, logger)
        if raw is not None:
            safe_unlink(raw, logger)
        if out_tmp is not None:
            safe_unlink(out_tmp, logger)
