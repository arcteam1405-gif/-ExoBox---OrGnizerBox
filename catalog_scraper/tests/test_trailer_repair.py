import logging
import shutil
import subprocess
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread

import pytest

from catalog_scraper.config import Settings
from catalog_scraper.http import HttpClient
from catalog_scraper.media import fetch_trailer
from catalog_scraper.parsers.common import find_trailers, soup_of
from catalog_scraper.store import Store


LOGGER = logging.getLogger(__name__)


def test_escaped_trailer_url_preserves_signed_query():
    html = r"""<div class="trailer"><video src="//cdn.test/trailer.mp4?token=a%20b&amp;utm_id=c"></video>
      <source src="..\/trailer.m3u8?x=1\u0026sig=b%2fc">
      </div>"""
    trailers = find_trailers(soup_of(html), html, "https://source.test/film/the-title/")
    assert trailers == [
        {"url": "https://cdn.test/trailer.mp4?token=a%20b&utm_id=c", "kind": "direct"},
        {"url": "https://source.test/film/trailer.m3u8?x=1&sig=b%2fc", "kind": "direct"},
    ]


def _settings(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    settings.max_retries = 1
    settings.timeout = 3
    settings.delay_min = settings.delay_max = 0
    return settings


def test_source_selection_and_oversize_refresh(tmp_path):
    settings = _settings(tmp_path)
    store = Store(settings, LOGGER)
    title = store.upsert_title({"title_en": "Sample", "title_en_norm": "sample", "type": "movie"})
    store.upsert_source("f2m", title, "https://f2m.test/sample/")
    store.upsert_source("hexdl_doc", title, "https://hexdl.test/sample/")
    data = {"title_id": title, "source_page": "https://hexdl.test/sample/",
            "source_url": "https://cdn.test/trailer.mp4"}
    store.upsert_trailer({**data, "status": "pending"})
    claimed, = store.claim_media("trailers")
    assert claimed["site"] == "hexdl_doc"
    store.upsert_trailer({**data, "status": "oversize", "file_path": "media/trailers/sample.mp4"})
    store.upsert_trailer({**data, "status": "pending"})
    store.upsert_trailer({**data, "source_url": "https://cdn.test/trailer2.mp4", "status": "pending"})
    assert not store.claim_media("trailers")
    assert store.conn.execute("SELECT status FROM trailers WHERE id = ?", (claimed["id"],)).fetchone()[0] == "oversize"
    store.close()


@pytest.fixture
def public_server(tmp_path):
    class Handler(SimpleHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/redirect":
                self.send_response(302)
                self.send_header("Location", "/trailer.mp4")
                self.end_headers()
            elif self.path == "/trailer-missing.mp4":
                # A valid video body must still fail when served with an error status.
                data = (tmp_path / "trailer.mp4").read_bytes()
                self.send_response(404)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            else:
                super().do_GET()

    with ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory=tmp_path)) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}"
        finally:
            server.shutdown()
            thread.join()


def test_public_http_mp4_hls_and_error_status(tmp_path, public_server):
    settings = _settings(tmp_path)
    if not shutil.which(settings.ffmpeg_bin) or not shutil.which(settings.ffprobe_bin):
        pytest.skip("ffmpeg and ffprobe required")
    mp4 = tmp_path / "trailer.mp4"
    subprocess.run([settings.ffmpeg_bin, "-v", "error", "-f", "lavfi", "-i", "testsrc2=s=160x96:r=24",
                    "-t", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p", str(mp4)],
                   check=True, timeout=20)
    subprocess.run([settings.ffmpeg_bin, "-v", "error", "-i", str(mp4), "-c", "copy", "-f", "hls",
                    str(tmp_path / "trailer.m3u8")], check=True, timeout=20)
    client = HttpClient(settings.site("zard"), settings, LOGGER, load_cookies=False)
    try:
        for title, path in [("direct", "redirect"), ("hls", "trailer.m3u8")]:
            result = fetch_trailer(client, title, f"{public_server}/{path}", settings, LOGGER)
            assert result["status"] == "ok", result
            assert result["bytes_compressed"] > 0
            saved = settings.catalog / result["file_path"]
            assert saved.exists()
            stamp = saved.stat().st_mtime_ns
            reused = fetch_trailer(client, title, f"{public_server}/trailer-missing.mp4", settings, LOGGER)
            assert reused["status"] == "ok" and saved.stat().st_mtime_ns == stamp

        failed = fetch_trailer(client, "missing", f"{public_server}/trailer-missing.mp4", settings, LOGGER)
        assert failed["status"] == "failed" and "HTTP 404" in failed["error"]
        assert failed["error_kind"] == "permanent"
        assert sorted(p.name for p in (settings.catalog / "media/trailers").iterdir()) == [
            "direct.mp4", "hls.mp4"]
    finally:
        client.close()
