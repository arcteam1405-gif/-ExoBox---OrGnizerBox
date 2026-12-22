"""On-the-fly trailer compression with ffmpeg.

تریلر را به MP4 با کدک libx264، CRF بالا، حداکثر ارتفاع 720p،
صدای AAC 64k و ``+faststart`` تبدیل می‌کند تا حجم کم و پخش استاندارد
باشد. اگر ffmpeg نباشد یا خطا بدهد، خطای شفاف برمی‌گرداند.
"""

from __future__ import annotations

import json
import logging
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

from .config import Settings


class FfmpegError(RuntimeError):
    """ffmpeg/ffprobe failed or is not available."""


@dataclass
class CompressionResult:
    output_path: Path
    original_bytes: int
    compressed_bytes: int
    duration_seconds: float | None
    width: int | None
    height: int | None
    crf: int
    preset: str
    audio_bitrate: str
    scale_filter: str

    def to_dict(self) -> dict:
        return {
            "file_path": str(self.output_path).replace("\\", "/"),
            "compressed_size_bytes": self.compressed_bytes,
            "original_size_bytes": self.original_bytes,
            "duration_seconds": self.duration_seconds,
            "width": self.width,
            "height": self.height,
            "codec": "h264",
            "crf": self.crf,
            "preset": self.preset,
            "audio_codec": "aac",
            "audio_bitrate": self.audio_bitrate,
            "scale_filter": self.scale_filter,
        }


def _run(cmd: list[str], timeout: float) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(
            cmd,
            capture_output=True,
            timeout=timeout,
            check=False,
        )
    except FileNotFoundError as exc:
        raise FfmpegError(f"executable not found: {cmd[0]}") from exc
    except subprocess.TimeoutExpired as exc:
        raise FfmpegError(f"command timed out after {timeout}s: {cmd[0]}") from exc


def ffmpeg_path(settings: Settings) -> str | None:
    """Return the ffmpeg executable path (PATH or configured)."""
    return shutil.which(settings.ffmpeg_bin)


def ffprobe_path(settings: Settings) -> str | None:
    return shutil.which(settings.ffprobe_bin)


def require_ffmpeg(settings: Settings) -> None:
    if not ffmpeg_path(settings):
        raise FfmpegError(
            "ffmpeg is not installed or not on PATH "
            f"(configured binary: {settings.ffmpeg_bin})"
        )


def probe(path: Path, settings: Settings) -> dict:
    """Read duration and resolution with ffprobe."""
    probe_bin = ffprobe_path(settings)
    if not probe_bin:
        raise FfmpegError("ffprobe is not installed or not on PATH")
    result = _run(
        [
            probe_bin,
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            str(path),
        ],
        timeout=60,
    )
    if result.returncode != 0:
        stderr = result.stderr.decode("utf-8", "replace")[-800:]
        raise FfmpegError(f"ffprobe failed: {stderr}")
    try:
        data = json.loads(result.stdout.decode("utf-8", "replace") or "{}")
    except json.JSONDecodeError as exc:
        raise FfmpegError(f"invalid ffprobe output: {exc}") from exc

    video = next(
        (stream for stream in data.get("streams", []) if stream.get("codec_type") == "video"),
        {},
    )
    duration_raw = data.get("format", {}).get("duration") or video.get("duration")
    try:
        duration = float(duration_raw) if duration_raw else None
    except (TypeError, ValueError):
        duration = None
    return {
        "duration": duration,
        "width": int(video.get("width") or 0) or None,
        "height": int(video.get("height") or 0) or None,
        "has_audio": any(s.get("codec_type") == "audio" for s in data.get("streams", [])),
        "format": data.get("format", {}).get("format_name", ""),
    }


def choose_crf(height: int | None) -> int:
    """Higher resolution -> higher CRF (smaller output)."""
    if not height:
        return 30
    if height >= 1080:
        return 32
    if height >= 720:
        return 30
    if height >= 480:
        return 29
    return 28


def _build_command(
    input_source: str,
    output_path: Path,
    settings: Settings,
    crf: int,
    has_audio: bool,
    is_hls: bool,
) -> tuple[list[str], str]:
    max_height = max(240, settings.max_trailer_height)
    # فقط کوچک‌سازی؛ ویدیوی کوچک‌تر بزرگ نمی‌شود. عرض زوج می‌ماند.
    scale_filter = f"scale=-2:'min({max_height},ih)'"
    cmd = [
        settings.ffmpeg_bin,
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
    ]
    if is_hls:
        cmd += ["-user_agent", settings.user_agent, "-protocol_whitelist", "file,http,https,tcp,tls"]
    cmd += ["-i", input_source, "-vf", scale_filter, "-c:v", "libx264", "-preset", settings.ffmpeg_preset]
    cmd += ["-crf", str(crf), "-profile:v", "main", "-pix_fmt", "yuv420p"]
    if has_audio:
        cmd += ["-c:a", "aac", "-b:a", settings.audio_bitrate, "-ac", "2"]
    else:
        cmd += ["-an"]
    cmd += [
        "-map_metadata",
        "-1",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
        str(output_path),
    ]
    return cmd, scale_filter


def compress_video(
    input_path: Path,
    output_path: Path,
    settings: Settings,
    logger: logging.Logger,
    *,
    has_audio: bool | None = None,
) -> CompressionResult:
    """Compress a local video file to a small, playable MP4.

    Raises ``FfmpegError`` on any failure; the caller cleans temp files.
    """
    require_ffmpeg(settings)
    input_path = Path(input_path)
    output_path = Path(output_path)
    if not input_path.exists() or input_path.stat().st_size == 0:
        raise FfmpegError(f"input file is missing or empty: {input_path}")

    info = probe(input_path, settings) if ffprobe_path(settings) else {}
    height = info.get("height")
    if has_audio is None:
        has_audio = bool(info.get("has_audio", True))
    crf = choose_crf(height)

    output_path.parent.mkdir(parents=True, exist_ok=True)
    temp_output = output_path.with_suffix(output_path.suffix + ".tmp.mp4")
    if temp_output.exists():
        temp_output.unlink()

    cmd, scale_filter = _build_command(
        str(input_path), temp_output, settings, crf, bool(has_audio), is_hls=False
    )
    logger.debug("ffmpeg: %s", " ".join(cmd))
    result = _run(cmd, timeout=settings.ffmpeg_timeout)
    if result.returncode != 0:
        stderr = result.stderr.decode("utf-8", "replace")[-1200:]
        if temp_output.exists():
            temp_output.unlink()
        raise FfmpegError(f"ffmpeg exited with {result.returncode}: {stderr}")

    if not temp_output.exists() or temp_output.stat().st_size < 1024:
        if temp_output.exists():
            temp_output.unlink()
        raise FfmpegError("ffmpeg produced an empty or invalid file")

    # خروجی را با ffprobe بررسی کن.
    duration = None
    out_width = None
    out_height = None
    if ffprobe_path(settings):
        try:
            out_info = probe(temp_output, settings)
            duration = out_info.get("duration")
            out_width = out_info.get("width")
            out_height = out_info.get("height")
            if duration is not None and duration <= 0:
                raise FfmpegError("compressed file has zero duration")
        except FfmpegError:
            temp_output.unlink()
            raise

    temp_output.replace(output_path)
    original_bytes = input_path.stat().st_size
    compressed_bytes = output_path.stat().st_size
    logger.info(
        "Compressed trailer: %s -> %s (crf=%s, height<=%s)",
        f"{original_bytes / 1_048_576:.1f} MB",
        f"{compressed_bytes / 1_048_576:.2f} MB",
        crf,
        settings.max_trailer_height,
    )
    return CompressionResult(
        output_path=output_path,
        original_bytes=original_bytes,
        compressed_bytes=compressed_bytes,
        duration_seconds=duration,
        width=out_width,
        height=out_height,
        crf=crf,
        preset=settings.ffmpeg_preset,
        audio_bitrate=settings.audio_bitrate,
        scale_filter=scale_filter,
    )


def compress_hls(
    url: str,
    output_path: Path,
    settings: Settings,
    logger: logging.Logger,
) -> CompressionResult:
    """Download and compress an HLS (``.m3u8``) trailer in one ffmpeg pass."""
    require_ffmpeg(settings)
    output_path = Path(output_path)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    temp_output = output_path.with_suffix(output_path.suffix + ".tmp.mp4")
    if temp_output.exists():
        temp_output.unlink()

    crf = choose_crf(settings.max_trailer_height)
    cmd, scale_filter = _build_command(url, temp_output, settings, crf, True, is_hls=True)
    logger.debug("ffmpeg (hls): %s", " ".join(cmd))
    result = _run(cmd, timeout=settings.ffmpeg_timeout)
    if result.returncode != 0 or not temp_output.exists() or temp_output.stat().st_size < 1024:
        if temp_output.exists():
            temp_output.unlink()
        stderr = result.stderr.decode("utf-8", "replace")[-1200:]
        raise FfmpegError(f"HLS transcode failed: {stderr}")

    info = {}
    if ffprobe_path(settings):
        info = probe(temp_output, settings)
    temp_output.replace(output_path)
    return CompressionResult(
        output_path=output_path,
        original_bytes=0,
        compressed_bytes=output_path.stat().st_size,
        duration_seconds=info.get("duration"),
        width=info.get("width"),
        height=info.get("height"),
        crf=crf,
        preset=settings.ffmpeg_preset,
        audio_bitrate=settings.audio_bitrate,
        scale_filter=scale_filter,
    )


def check_environment(settings: Settings) -> dict:
    """Report whether ffmpeg/ffprobe are usable."""
    result = {"ffmpeg": False, "ffprobe": False, "version": ""}
    binary = ffmpeg_path(settings)
    if binary:
        result["ffmpeg"] = True
        outcome = _run([binary, "-version"], timeout=20)
        if outcome.returncode == 0:
            result["version"] = outcome.stdout.decode("utf-8", "replace").splitlines()[0][:120]
    result["ffprobe"] = bool(ffprobe_path(settings))
    return result
