"""Regression tests for bugs seen in the live catalog log (2026-12-20)."""

from __future__ import annotations

import io
import json
import logging
import subprocess
from pathlib import Path

import pytest
from PIL import Image

from catalog_scraper import integrity, media, runner as runner_module
from catalog_scraper.config import Settings
from catalog_scraper.http import DownloadRefused, classify_error, is_movie_download
from catalog_scraper.runner import Runner


def _png() -> bytes:
    buffer = io.BytesIO()
    Image.new("RGB", (60, 90), (30, 120, 180)).save(buffer, "PNG")
    return buffer.getvalue()


def _settings(tmp_path) -> Settings:
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    return settings


# -- anti-download guard: images and trailer name variants -----------------
@pytest.mark.parametrize("url", [
    "https://zardfilm.in/wp-content/uploads/2026/10/shah-gol-s01e07-h-zardfilm.webp",
    "https://zardfilm.in/wp-content/uploads/2026/10/shah-gol-s01e07-v-zardfilm.webp",
    "https://zardfilm.in/wp-content/uploads/2019/02/Ideh_Asli_Poster.jpg",
    "https://img.test/Show.S01E01.poster.png",
])
def test_image_urls_with_episode_markers_are_not_film_files(url):
    assert is_movie_download(url) is False


@pytest.mark.parametrize("url", [
    "https://cdn.test/Film/2024/Gelin.Takimi.2024/SUB/Gelin.Takimi.2024.Fragman.mp4",
    "https://cdn.test/Film/2019/Booksmart.2019/SUB/Booksmart.2019.trailar.mp4",
    "https://cdn.test/Film/2025/Askin.Yuzu.2025/Askin.Yuzu.2025.tt.mp4",
    "https://cdn.test/Film/2004/Birth.2004/SUB/Birth.2004.ttt.mp4",
    "https://cdn.test/Film/2016/Fences.2016/SUB/Fences.2016.t.mp4",
])
def test_trailer_name_variants_are_allowed(url):
    assert is_movie_download(url) is False


@pytest.mark.parametrize("url", [
    "https://cdn.test/Film/2026/Fist.to.Fist.2026/NOSUB/Fist.to.Fist.2026.mp4",
    "https://bnrhd3fvb374s4bkwzxm54xf.abrtech.top/pnot/Movie/2026/Verity.2026/DUB/Verity.2026.mp4",
    "https://cdn.test/Series/Show/Show.S01E01.720p.WEB-DL.mkv",
])
def test_real_film_files_are_still_refused(url):
    assert is_movie_download(url) is True


def test_fetch_image_allows_guarded_download_for_episode_named_image(tmp_path):
    settings = _settings(tmp_path)
    calls = []

    class GuardClient:
        def download(self, url, dest, **kwargs):
            calls.append(kwargs)
            if is_movie_download(url) and not kwargs.get("allow_movie_file"):
                raise DownloadRefused(f"refusing to download a film/episode file: {url}")
            Path(dest).write_bytes(_png())
            return {"bytes": Path(dest).stat().st_size, "content_type": "image/png", "url": url}

    url = "https://zardfilm.in/wp-content/uploads/2026/10/shah-gol-s01e07-h-zardfilm.webp"
    info = media.fetch_image(GuardClient(), url, "banner", "shahgol", settings,
                             logging.getLogger("t"))
    assert info["status"] == "ok"
    assert info["format"] == "webp"
    assert calls and calls[0].get("allow_movie_file") is True


# -- error classification ---------------------------------------------------
def test_live_error_messages_are_classified_correctly():
    ytdlp_404 = ("yt-dlp error: ERROR: [generic] Prathichaya.2026.t: Unable to download "
                 "webpage: HTTP Error 404: Not Found (caused by <HTTPError 404: Not Found>)")
    assert classify_error(ytdlp_404, 0) == "permanent"
    assert classify_error("ffmpeg error: Conversion failed!", 0) == "permanent"
    assert classify_error("ffmpeg error: [mp4] Error opening output | Conversion failed!", 0) \
        == "permanent"
    assert classify_error("ffmpeg error: Error opening output: No space left on device | "
                          "Conversion failed!", 0) == "temporary"
    assert classify_error("downloaded image is invalid: not an image (text/HTML/JSON content)",
                          0) == "permanent"
    assert classify_error("cannot identify image file 'catalog-img-x'", 0) == "permanent"
    assert classify_error("database is locked", 0) == "temporary"
    assert classify_error("permission denied while replacing file", 0) == "temporary"


def test_invalid_html_image_failure_is_permanent(tmp_path):
    settings = _settings(tmp_path)

    class HtmlClient:
        def download(self, url, dest, **kwargs):
            Path(dest).write_bytes(b"<html><body>not an image</body></html>")
            return {"bytes": 39, "content_type": "text/html", "url": url}

    info = media.fetch_image(HtmlClient(), "https://zardfilm.in/wp-content/uploads/x.jpg",
                             "poster", "badimg", settings, logging.getLogger("t"))
    assert info["status"] == "failed"
    assert info["error_kind"] == "permanent"


def test_ffmpeg_error_keeps_real_reason_not_progress_noise(tmp_path, monkeypatch):
    settings = _settings(tmp_path)
    raw = tmp_path / "raw.mp4"
    raw.write_bytes(b"raw-data")
    out = tmp_path / "out.mp4"
    stderr = (
        "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'raw.mp4':\r"
        "  Duration: 00:01:30.00, start: 0.000000, bitrate: 844 kb/s\r"
        "frame=  125 fps=0.0 q=28.0 size=     256kB time=00:00:05.00 bitrate= 419.4kbits/s\r"
        "[mp4 @ 000001e008873480] Error opening output ./out.mp4: No space left on device\r"
        "Error opening output file ./out.mp4.\r"
        "Conversion failed!\r"
        "u: 27% 25% 15%  4%  7%  7%  6%  5%  4%\r"
        "[libx264 @ 000001e008873480] kb/s:291.58\r"
    )

    def fake_run(cmd, **kwargs):
        return subprocess.CompletedProcess(cmd, 1, stdout="", stderr=stderr)

    monkeypatch.setattr(media.subprocess, "run", fake_run)
    with pytest.raises(media.MediaError) as excinfo:
        media.compress(settings, raw, out, crf=30, max_width=640, max_height=360,
                       fps=25.0, max_bitrate_kbps=900)
    text = str(excinfo.value)
    assert "No space left on device" in text
    assert "Conversion failed" in text
    assert "u: 27%" not in text


def test_ffmpeg_conversion_failure_in_fetch_trailer_is_permanent(tmp_path, monkeypatch):
    settings = _settings(tmp_path)
    out = settings.catalog / "media" / "trailers" / "t-ffmpeg.mp4"
    client = type("C", (), {
        "download": lambda self, url, dest, **kwargs: Path(dest).write_bytes(b"VALID-RAW"),
    })()
    monkeypatch.setattr(media.shutil, "which", lambda name: f"/fake/{name}")
    monkeypatch.setattr(media, "probe", lambda s, p: {
        "duration": 30.0, "video_duration": 30.0, "width": 640, "height": 360,
        "fps": 25.0, "bit_rate": 500000})
    def fail_compress(settings_arg, raw, out_path, **kwargs):
        raise media.MediaError("ffmpeg error: Error while encoding | Conversion failed!")
    monkeypatch.setattr(media, "compress", fail_compress)
    # The >20MB rule: force the conversion path for this tiny fake file.
    settings.trailer_max_output_mb = 1 / (1024 * 1024)
    info = media.fetch_trailer(client, "t-ffmpeg", "https://cdn.test/Fences.2016.t.mp4",
                               settings, logging.getLogger("t"), kind="direct")
    assert info["status"] == "failed"
    assert info["error_kind"] == "permanent"
    assert not out.exists()


# -- single engine lock -----------------------------------------------------
def test_engine_lock_is_exclusive_and_reusable(tmp_path):
    state = tmp_path / "state"
    first = integrity.acquire_engine_lock(state)
    assert first is not None
    assert integrity.acquire_engine_lock(state) is None
    integrity.release_engine_lock(first)
    second = integrity.acquire_engine_lock(state)
    assert second is not None
    integrity.release_engine_lock(second)
    assert integrity.acquire_engine_lock(state) is not None


# -- status writing never silently disappears ------------------------------
def test_status_write_survives_busy_database(tmp_path):
    settings = _settings(tmp_path)
    settings.load_sites()
    runner = Runner(settings, logging.getLogger("t"))
    try:
        runner._write_status("fetching", "", {"stage": "trailer"})
        first = json.loads((settings.state / "catalog_status.json").read_text("utf-8"))
        assert first["state"] == "fetching"
        assert first["stats"]["titles"] == 0

        def locked():
            raise RuntimeError("database is locked")

        runner.store.stats = locked
        runner.store.queue_counts = locked
        runner._write_status("repairing", "", {"stage": "images"})
        second = json.loads((settings.state / "catalog_status.json").read_text("utf-8"))
        assert second["state"] == "repairing"
        assert second["progress"]["stage"] == "images"
        # previous stats are kept instead of vanishing from the app view
        assert second["stats"]["titles"] == 0
    finally:
        runner.close()


def test_status_write_retries_transient_replace_error(tmp_path, monkeypatch):
    settings = _settings(tmp_path)
    runner = Runner(settings, logging.getLogger("t"))
    calls = {"count": 0}
    real_write = runner_module.write_json_atomic

    def flaky_write(path, payload):
        if str(path).endswith("catalog_status.json"):
            calls["count"] += 1
            if calls["count"] < 3:
                raise PermissionError(13, "Access is denied")
        return real_write(path, payload)

    monkeypatch.setattr(runner_module, "write_json_atomic", flaky_write)
    try:
        runner._write_status("fetching", "", {"stage": "fetch"})
    finally:
        runner.close()
    assert calls["count"] == 3
    data = json.loads((settings.state / "catalog_status.json").read_text("utf-8"))
    assert data["state"] == "fetching"
    assert data["progress"]["stage"] == "fetch"
