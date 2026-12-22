"""Phase 1: controlled mocked HTTP responses for source failure isolation."""

from __future__ import annotations

import logging

import pytest
import requests

from catalog_scraper.config import Settings
from catalog_scraper.http import Blocked, GeoBlocked, HttpClient, HttpError
from catalog_scraper.parsers import zard

BASE = "https://zardfilm.in"


def _client(tmp_path, max_retries=2):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    settings.delay_min = settings.delay_max = 0.0
    settings.max_retries = max_retries
    settings.timeout = 1
    return HttpClient(settings.site("zard"), settings, logging.getLogger("test"))


def _response(body: str, status: int = 200):
    response = requests.Response()
    response.status_code = status
    response.url = BASE + "/movie/test/"
    response._content = body.encode("utf-8")
    response.encoding = "utf-8"
    response.headers["Content-Type"] = "text/html; charset=utf-8"
    return response


def _patch(monkeypatch, client, handler):
    calls = {"n": 0}

    def fake_request(*args, **kwargs):
        calls["n"] += 1
        return handler(calls["n"])

    monkeypatch.setattr(client.session, "request", fake_request)
    monkeypatch.setattr("catalog_scraper.http.time.sleep", lambda _s: None)
    return calls


def test_http_200_valid_content_is_returned(tmp_path, monkeypatch):
    client = _client(tmp_path)
    _patch(monkeypatch, client, lambda n: _response(
        "<html><body><h1>Valid Title</h1></body></html>"))
    result = client.get(BASE + "/movie/test/")
    assert result.status == 200 and "Valid Title" in result.text


def test_http_200_empty_response_is_returned_without_crash(tmp_path, monkeypatch):
    client = _client(tmp_path)
    _patch(monkeypatch, client, lambda n: _response(""))
    result = client.get(BASE + "/movie/test/")
    assert result.status == 200 and result.text == ""
    data = zard.parse_detail("", BASE + "/movie/test/", BASE)
    assert data["type"] in ("movie", "series")


def test_http_200_malformed_html_does_not_crash_parser(tmp_path, monkeypatch):
    client = _client(tmp_path)
    _patch(monkeypatch, client, lambda n: _response(
        "<html><body><div class='zh-title'><h1>Broken<<<</body>"))
    result = client.get(BASE + "/movie/test/")
    data = zard.parse_detail(result.text, BASE + "/movie/test/", BASE)
    assert isinstance(data, dict) and "title_en" in data


@pytest.mark.parametrize("status", [404, 403])
def test_http_4xx_non_challenge_raises_http_error_without_endless_retry(tmp_path, monkeypatch, status):
    client = _client(tmp_path)
    calls = _patch(monkeypatch, client, lambda n: _response("<html>missing</html>", status))
    with pytest.raises(HttpError):
        client.get(BASE + "/movie/test/")
    assert calls["n"] == 1


def test_http_403_challenge_page_is_blocked(tmp_path, monkeypatch):
    client = _client(tmp_path)
    calls = _patch(monkeypatch, client, lambda n: _response(
        "<html><title>Just a moment...</title><div id='cf-chl'></div></html>", 403))
    with pytest.raises(Blocked):
        client.get(BASE + "/movie/test/")
    assert calls["n"] == client.settings.max_retries


@pytest.mark.parametrize("status", [429, 500, 503])
def test_http_retryable_status_is_bounded_and_blocked(tmp_path, monkeypatch, status):
    client = _client(tmp_path)
    calls = _patch(monkeypatch, client, lambda n: _response("<html>busy</html>", status))
    with pytest.raises(Blocked):
        client.get(BASE + "/movie/test/")
    assert calls["n"] == client.settings.max_retries


def test_http_451_is_geo_blocked_immediately(tmp_path, monkeypatch):
    client = _client(tmp_path)
    calls = _patch(monkeypatch, client, lambda n: _response("<html>legal</html>", 451))
    with pytest.raises(GeoBlocked):
        client.get(BASE + "/movie/test/")
    assert calls["n"] == 1


def test_connection_timeout_is_bounded_and_raises_http_error(tmp_path, monkeypatch):
    client = _client(tmp_path)
    calls = _patch(monkeypatch, client, lambda n: (_ for _ in ()).throw(
        requests.Timeout("timed out")))
    with pytest.raises(HttpError, match="network error"):
        client.get(BASE + "/movie/test/")
    assert calls["n"] == client.settings.max_retries


def test_http_200_cloudflare_challenge_is_not_accepted_as_content(tmp_path, monkeypatch):
    client = _client(tmp_path)
    calls = _patch(monkeypatch, client, lambda n: _response(
        "<html><title>Just a moment...</title><div id='cf-chl'></div></html>"))
    with pytest.raises(Blocked):
        client.get(BASE + "/movie/test/")
    assert calls["n"] == client.settings.max_retries


def test_http_200_anubis_challenge_is_not_accepted_as_content(tmp_path, monkeypatch):
    client = _client(tmp_path)
    _patch(monkeypatch, client, lambda n: _response(
        "<html><script id='anubis_challenge' type='application/json'>not-json</script></html>"))
    with pytest.raises(Blocked):
        client.get(BASE + "/movie/test/")
