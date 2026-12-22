"""Phase 2 native tests: real ffprobe/ffmpeg validation, real trailers and Windows locks."""

from __future__ import annotations

import logging
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from catalog_scraper import integrity, media
from catalog_scraper.config import Settings
from catalog_scraper.media import MediaError

pytestmark = pytest.mark.skipif(
    not (shutil.which("ffmpeg") and shutil.which("ffprobe")),
    reason="native ffmpeg/ffprobe are required for these tests",
)


class WritingClient:
    def __init__(self, data: bytes | Path):
        self.data = data.read_bytes() if isinstance(data, Path) else data
        self.calls = 0

    def download(self, url, dest, **kwargs):
        self.calls += 1
        Path(dest).write_bytes(self.data)
        return {"bytes": len(self.data), "content_type": "video/mp4", "url": url}


def _settings(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.ensure_dirs()
    return settings


def _run(cmd):
    result = subprocess.run(cmd, capture_output=True, text=True, timeout=120)
    assert result.returncode == 0, result.stderr[-400:]


@pytest.fixture(scope="session")
def real_videos(tmp_path_factory):
    folder = tmp_path_factory.mktemp("real-videos")
    valid = folder / "valid.mp4"
    _run(["ffmpeg", "-y", "-loglevel", "error",
          "-f", "lavfi", "-i", "color=c=blue:s=160x90:r=15:d=2",
          "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=2",
          "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", str(valid)])
    audio = folder / "audio.mp4"
    _run(["ffmpeg", "-y", "-loglevel", "error",
          "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=2",
          "-c:a", "aac", str(audio)])
    data = valid.read_bytes()
    truncated = folder / "truncated.mp4"
    truncated.write_bytes(data[: max(1, int(len(data) * 0.55))])
    corrupt = folder / "corrupt.mp4"
    corrupt.write_bytes(b"\x00\x00\x00\x18ftypmp42" + b"junk" * 64)
    html = folder / "html.mp4"
    html.write_bytes(b"<!DOCTYPE html><html><body>Access denied</body></html>")
    empty = folder / "empty.mp4"
    empty.write_bytes(b"")
    hd = folder / "hd720.mp4"
    _run(["ffmpeg", "-y", "-loglevel", "error",
          "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=25:duration=3",
          "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=3",
          "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-b:v", "6M",
          "-maxrate", "8M", "-bufsize", "16M", "-pix_fmt", "yuv420p",
          "-c:a", "aac", "-shortest", str(hd)])
    return {"valid": data, "valid_path": valid, "audio": audio, "truncated": truncated,
            "corrupt": corrupt, "html": html, "empty": empty, "hd": hd,
            "hd_bytes": hd.read_bytes()}


def test_native_validate_video_accepts_real_mp4(tmp_path, real_videos):
    settings = _settings(tmp_path)
    result = media.validate_video(settings, real_videos["valid_path"])
    assert result["ok"] is True and result["status"] == "valid"
    info = result["info"]
    assert info["width"] == 160 and info["height"] == 90
    assert 1.5 <= info["duration"] <= 2.5


@pytest.mark.parametrize("key,expected_kind", [
    ("audio", "invalid"),
    ("truncated", "invalid"),
    ("corrupt", "invalid"),
    ("html", "invalid"),
    ("empty", "invalid"),
])
def test_native_validate_video_rejects_fake_files(tmp_path, real_videos, key, expected_kind):
    settings = _settings(tmp_path)
    result = media.validate_video(settings, real_videos[key])
    assert result["ok"] is False
    assert result["status"] == expected_kind
    assert result["error"]


def test_native_fetch_trailer_valid_then_reused_without_redownload(tmp_path, real_videos):
    settings = _settings(tmp_path)
    logger = logging.getLogger("native-trailer")
    client = WritingClient(real_videos["valid"])
    result = media.fetch_trailer(client, "nativeok", "https://example.test/trailer.mp4",
                                 settings, logger)
    assert result["status"] == "ok"
    assert client.calls == 1
    out = settings.catalog / result["file_path"]
    assert out.is_file() and out.stat().st_size > 0
    checked = media.validate_video(settings, out)
    assert checked["ok"] is True
    assert 1.5 <= checked["info"]["duration"] <= 2.5
    assert not list(out.parent.glob(".*.mp4"))
    assert not list(Path(tempfile.gettempdir()).glob("catalog-trailer-nativeok-*"))

    original = out.read_bytes()
    again = media.fetch_trailer(WritingClient(b"must not be used"), "nativeok",
                                "https://example.test/trailer.mp4", settings, logger)
    assert again["status"] == "ok"
    assert out.read_bytes() == original


@pytest.mark.parametrize("key", ["html", "audio", "truncated", "corrupt"])
def test_native_fetch_trailer_rejects_invalid_payloads(tmp_path, real_videos, key):
    settings = _settings(tmp_path)
    logger = logging.getLogger("native-trailer")
    title_id = f"bad{key}"
    result = media.fetch_trailer(WritingClient(real_videos[key]), title_id,
                                 "https://example.test/trailer.mp4", settings, logger)
    assert result["status"] == "failed"
    assert result["error"]
    assert not (settings.catalog / "media" / "trailers" / f"{title_id}.mp4").exists()
    assert not list((settings.catalog / "media" / "trailers").glob(".*.mp4"))
    assert not list(Path(tempfile.gettempdir()).glob(f"catalog-trailer-{title_id}-*"))


def test_native_fetch_trailer_rejects_overlong_video(tmp_path, real_videos):
    settings = _settings(tmp_path)
    settings.trailer_max_duration_s = 1
    result = media.fetch_trailer(WritingClient(real_videos["valid"]), "toolong",
                                 "https://example.test/trailer.mp4", settings,
                                 logging.getLogger("native-trailer"))
    assert result["status"] == "failed"
    assert "probably not a trailer" in result["error"]
    assert not (settings.catalog / "media" / "trailers" / "toolong.mp4").exists()


def test_native_invalid_existing_trailer_is_kept_until_valid_replacement(tmp_path, real_videos):
    settings = _settings(tmp_path)
    logger = logging.getLogger("native-trailer")
    out = settings.catalog / "media" / "trailers" / "replaceme.mp4"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(b"old invalid trailer bytes")
    failed = media.fetch_trailer(WritingClient(real_videos["html"]), "replaceme",
                                 "https://example.test/trailer.mp4", settings, logger)
    assert failed["status"] == "failed"
    assert out.read_bytes() == b"old invalid trailer bytes"
    fixed = media.fetch_trailer(WritingClient(real_videos["valid"]), "replaceme",
                                "https://example.test/trailer.mp4", settings, logger)
    assert fixed["status"] == "ok"
    assert media.validate_video(settings, out)["ok"] is True


def test_native_interrupted_compression_cleans_temp_and_keeps_no_partial(tmp_path, real_videos,
                                                                       monkeypatch):
    settings = _settings(tmp_path)
    logger = logging.getLogger("native-trailer")
    attempts = {"n": 0}

    def interrupted(settings_arg, raw, out, **kwargs):
        attempts["n"] += 1
        Path(out).write_bytes(b"partial compressed data")
        raise MediaError("simulated interruption during compression")

    monkeypatch.setattr(media, "compress", interrupted)
    settings.trailer_max_output_mb = 1 / (1024 * 1024)  # force >20MB conversion path
    result = media.fetch_trailer(WritingClient(real_videos["valid"]), "interrupted",
                                 "https://example.test/trailer.mp4", settings, logger)
    assert result["status"] == "failed"
    assert attempts["n"] == 2  # audio retry also failed
    trailers = settings.catalog / "media" / "trailers"
    assert not (trailers / "interrupted.mp4").exists()
    assert not list(trailers.glob(".interrupted-*.mp4"))
    assert not list(Path(tempfile.gettempdir()).glob("catalog-trailer-interrupted-*"))


def test_native_compress_keeps_720p_and_lowers_bitrate(tmp_path, real_videos):
    settings = _settings(tmp_path)
    out = tmp_path / "compressed-720.mp4"
    result = media.compress(settings, real_videos["hd"], out, crf=30,
                            max_width=1280, max_height=720, fps=25,
                            max_bitrate_kbps=1600, logger=logging.getLogger("native-hd"))
    assert result["bytes"] == out.stat().st_size
    raw_probe = media.probe(settings, real_videos["hd"])
    out_probe = media.probe(settings, out)
    assert out_probe["width"] == 1280 and out_probe["height"] == 720
    assert out_probe["duration"] >= 2.5
    assert out.stat().st_size < real_videos["hd"].stat().st_size
    assert 0 < out_probe["bit_rate"] < raw_probe["bit_rate"]
    assert out_probe["bit_rate"] <= 1_800_000  # 1600 kbps cap plus container overhead


def test_native_fetch_trailer_keeps_small_file_unchanged(tmp_path, real_videos):
    settings = _settings(tmp_path)
    raw_bytes = real_videos["hd_bytes"]
    result = media.fetch_trailer(WritingClient(raw_bytes), "hd720",
                                 "https://example.test/trailer.mp4", settings,
                                 logging.getLogger("native-hd"))
    assert result["status"] == "ok"
    out = settings.catalog / result["file_path"]
    # <=20MB: no transcode, no bitrate/resolution change, identical bytes.
    assert out.read_bytes() == raw_bytes
    assert result["bytes_compressed"] == result["bytes_raw"] == len(raw_bytes)
    assert result["crf"] is None
    assert "\"transcoded\": false" in (result.get("processing") or "")
    out_probe = media.probe(settings, out)
    assert out_probe["width"] == 1280 and out_probe["height"] == 720


def test_native_fetch_trailer_over_limit_is_downscaled_to_480p(tmp_path, real_videos):
    settings = _settings(tmp_path)
    settings.trailer_max_output_mb = 0.2  # 200KB limit forces conversion
    raw_bytes = real_videos["hd_bytes"]
    assert len(raw_bytes) > settings.trailer_max_output_mb * 1024 * 1024
    result = media.fetch_trailer(WritingClient(raw_bytes), "hd720big",
                                 "https://example.test/trailer.mp4", settings,
                                 logging.getLogger("native-hd"))
    assert result["status"] == "ok", result.get("error")
    assert result["width"] <= 854 and result["height"] <= 480
    out = settings.catalog / result["file_path"]
    assert out.stat().st_size <= int(settings.trailer_max_output_mb * 1024 * 1024)
    assert result["bytes_compressed"] < result["bytes_raw"]
    assert out.stat().st_size < len(raw_bytes)
    assert "\"transcoded\": true" in (result.get("processing") or "")
    out_probe = media.probe(settings, out)
    assert out_probe["width"] <= 854 and out_probe["height"] <= 480
    # Re-run must reuse the converted file and not transcode/download again.
    again = media.fetch_trailer(WritingClient(b"must not be used"), "hd720big",
                                "https://example.test/trailer.mp4", settings,
                                logging.getLogger("native-hd"))
    assert again["status"] == "ok" and out.stat().st_size == result["bytes_compressed"]


def test_fetch_trailer_retry_reduces_bitrate_for_large_file(monkeypatch, tmp_path):
    settings = _settings(tmp_path)
    settings.trailer_max_output_mb = 1 / (1024 * 1024)  # 1 byte limit forces retries
    monkeypatch.setattr(media.shutil, "which", lambda name: f"/fake/{name}")

    def fake_probe(settings_arg, path):
        data = Path(path).read_bytes()
        if data == b"raw":
            return {"duration": 2.0, "video_duration": 2.0, "width": 1280,
                    "height": 720, "fps": 25.0, "bit_rate": 1000000}
        return {"duration": 2.0, "video_duration": 2.0, "width": 854,
                "height": 480, "fps": 25.0, "bit_rate": 500000}

    calls = []

    def fake_compress(settings_arg, raw, out, **kwargs):
        calls.append(dict(kwargs))
        Path(out).write_bytes(b"x")
        size = 2 * 1024 * 1024 if len(calls) == 1 else 1
        return {"bytes": size, "crf": kwargs.get("crf", 30),
                "width": kwargs.get("max_width"), "height": kwargs.get("max_height"),
                "max_bitrate_kbps": kwargs.get("max_bitrate_kbps")}

    monkeypatch.setattr(media, "probe", fake_probe)
    monkeypatch.setattr(media, "compress", fake_compress)
    result = media.fetch_trailer(WritingClient(b"raw"), "retry720",
                                 "https://example.test/trailer.mp4", settings,
                                 logging.getLogger("native-hd"))
    assert result["status"] == "ok"
    assert len(calls) == 2
    for call in calls:
        assert call["max_width"] == 854 and call["max_height"] == 480
        assert call["max_bitrate_kbps"] <= 1500
    assert calls[0]["crf"] == 30 and calls[1]["crf"] == 31
    assert calls[1]["with_audio"] is False
    assert result["width"] == 854 and result["height"] == 480


@pytest.mark.skipif(sys.platform != "win32", reason="native Windows lock test")
def test_native_persistent_lock_blocks_replacement_until_release(tmp_path):
    src = tmp_path / "src.tmp"
    dest = tmp_path / "dest.bin"
    src.write_bytes(b"new")
    dest.write_bytes(b"old")
    handle = open(dest, "rb")
    try:
        with pytest.raises(integrity.FileReplacementError) as excinfo:
            integrity.atomic_replace(src, dest, retries=3, delay=0.02)
        token = str(excinfo.value)
        assert "WinError 32" in token or "WinError 5" in token
        assert dest.read_bytes() == b"old"
        assert src.read_bytes() == b"new"
    finally:
        handle.close()
    integrity.atomic_replace(src, dest, retries=3, delay=0.02)
    assert dest.read_bytes() == b"new"
    assert not src.exists()


@pytest.mark.skipif(sys.platform != "win32", reason="native Windows lock test")
def test_native_locked_temp_cleanup_is_safe_and_reported(tmp_path, caplog):
    logger = logging.getLogger("native-cleanup")
    temp = tmp_path / "locked.tmp"
    temp.write_bytes(b"partial")
    handle = open(temp, "rb")
    try:
        with caplog.at_level(logging.WARNING):
            assert integrity.safe_unlink(temp, logger) is False
        assert "cleanup failed" in caplog.text
        assert temp.exists()
    finally:
        handle.close()
    assert integrity.safe_unlink(temp, logger) is True
    assert not temp.exists()
