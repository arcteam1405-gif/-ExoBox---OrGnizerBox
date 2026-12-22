"""The anti-download guard: no film, no episode, ever."""

from __future__ import annotations

import logging

import pytest
import requests

from catalog_scraper.config import Settings
from catalog_scraper.http import (
    DownloadRefused,
    GeoBlocked,
    HttpClient,
    is_movie_download,
)

FILM_URLS = [
    "https://bnrhd3fvb374s4bkwzxm54xf.abrtech.top/pnot/Movie/2026/Verity.2026/"
    "RDUB/Verity.2026.1080p.WEB-DL.Farsi.Dubbed.Film2Media.mkv?v=191274527636",
    "https://bvxbbajdhgxd9g87jwb463wx.abrtech.top/yA3f/Series/Young.and.Hungry/"
    "Young.and.Hungry.S01E01.720p.WEB-DL.PaHe.Farsi.Sub.Film2Media.mkv",
    "https://xy9z.gapfilm.ir/download/ZARDFILM/7788?format=mp4&quality=4&src=abc",
]
TRAILER_URL = ("https://bnrhd3fvb374s4bkwzxm54xf.abrtech.top/pnot/Movie/2026/Verity.2026/"
               "CAMDUB/Verity.2026_t.mp4")


@pytest.mark.parametrize("url", FILM_URLS)
def test_film_urls_are_recognised(url):
    assert is_movie_download(url) is True


def test_trailer_url_is_allowed():
    assert is_movie_download(TRAILER_URL) is False


@pytest.fixture()
def client(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    return HttpClient(settings.site("f2m"), settings, logging.getLogger("test"))


@pytest.mark.parametrize("url", FILM_URLS)
def test_download_refuses_film(client, url, tmp_path):
    with pytest.raises(DownloadRefused):
        client.download(url, tmp_path / "film.mkv")


def test_trailer_download_does_not_refuse_before_network(client, tmp_path):
    # a closed local port: fails fast, proves the guard is not what rejects it
    client.settings.max_retries = 1
    client.settings.timeout = 2
    with pytest.raises(Exception) as excinfo:
        client.download("https://127.0.0.1:9/trailer_t.mp4", tmp_path / "t.mp4", max_bytes=1024)
    assert not isinstance(excinfo.value, DownloadRefused)


def test_geo_block_451(client):
    response = requests.Response()
    response.status_code = 451
    response.url = "https://zardfilm.in/movie/"
    with pytest.raises(GeoBlocked):
        client._classify(response, "<html>not available</html>")
