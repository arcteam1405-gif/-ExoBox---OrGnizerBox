import logging
import threading
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from catalog_scraper.config import Settings
from catalog_scraper.http import DownloadRefused, HttpClient, HttpError, TrailerHostCoolingDown
from catalog_scraper.pipeline import Counters, MediaWorkerContext, PARSERS, _refresh_stale_trailer, _trailer_worker
from catalog_scraper.store import Store
from catalog_scraper.tmdb import enrich_title


@pytest.fixture
def catalog(tmp_path):
    settings = Settings(catalog_dir=tmp_path / "catalog", state_dir=tmp_path / "state")
    settings.load_sites()
    settings.ensure_dirs()
    store = Store(settings, logging.getLogger(__name__))
    yield store
    store.close()


def title(store, name, kind="movie"):
    return store.upsert_title(dict(title_en=name, title_en_norm=name.lower(), type=kind,
                                   year=2000, synopsis_short="", synopsis_full="Synopsis",
                                   imdb_rating=8, countries=["US"], genres=["Drama"]))


def candidate(store, title_id, slug, **extra):
    return store.upsert_trailer(dict(title_id=title_id, source_url=f"https://cdn.test/{slug}-trailer.mp4",
                                     kind="direct", status="pending", **extra))


def test_lease_survives_rediscovery_and_excludes_alternatives(catalog):
    first = title(catalog, "First")
    second = title(catalog, "Second")
    a = candidate(catalog, first, "a")
    candidate(catalog, first, "b")
    c = candidate(catalog, second, "c")
    assert [r["id"] for r in catalog.claim_media("trailers", limit=2)] == [a, c]
    other = Store(catalog.settings, logging.getLogger(__name__), init_schema=False)
    try:
        candidate(other, first, "a")
        assert not other.claim_media("trailers")
    finally:
        other.close()
    catalog.conn.execute("UPDATE trailers SET updated_at='2000-01-01' WHERE id = ?", (a,))
    catalog.conn.commit()
    assert catalog.claim_media("trailers")[0]["title_id"] == first


def test_pending_work_precedes_failed_and_movies_only_leaves_series_pending(catalog):
    old = title(catalog, "Old")
    series = title(catalog, "Series", "series")
    new = title(catalog, "New")
    failed = candidate(catalog, old, "old")
    tv = candidate(catalog, series, "series")
    fresh = candidate(catalog, new, "new")
    catalog.conn.execute("UPDATE trailers SET status='failed', updated_at='2000-01-01' WHERE id=?", (failed,))
    catalog.conn.commit()
    assert catalog.claim_media("trailers", movies_only=True)[0]["id"] == fresh
    assert catalog.claim_media("trailers", movies_only=True)[0]["id"] == failed
    assert catalog.conn.execute("SELECT status FROM trailers WHERE id=?", (tv,)).fetchone()[0] == "pending"


def test_resolution_matches_title_errors_without_affecting_other_titles(catalog):
    a = title(catalog, "A")
    b = title(catalog, "B")
    url = "https://cdn.test/shared-trailer.mp4"
    catalog.record_error("trailer", "HTTP 503", title_id=a, site="f2m", url=url)
    catalog.record_error("trailer", "HTTP 503", title_id=b, site="f2m", url=url)
    assert len(catalog.errors_list(status="open")) == 2
    catalog.resolve_error("trailer", title_id=a)
    assert [e["title_id"] for e in catalog.errors_list(status="open")] == [b]


def test_oversize_and_full_synopsis_count_for_completeness(catalog):
    title_id = title(catalog, "Complete")
    for kind in ("poster", "banner"):
        catalog.upsert_asset(dict(title_id=title_id, kind=kind, source_url=f"https://example.test/{kind}",
                                  status="ok", file_path=f"media/{kind}.jpg"))
    catalog.upsert_trailer(dict(title_id=title_id, source_url="https://example.test/trailer.mp4",
                                status="oversize", file_path="media/trailers/complete.mp4"))
    assert catalog.title_is_complete(title_id)
    assert catalog.storage_report()["titles_with_trailer"] == 1
    assert catalog.storage_report()["titles_complete"] == 0
    for path in ("media/poster.jpg", "media/banner.jpg", "media/trailers/complete.mp4"):
        absolute = catalog.settings.catalog / path
        absolute.parent.mkdir(parents=True, exist_ok=True)
        absolute.write_bytes(b"registered file fixture")
    assert catalog.storage_report()["titles_complete"] == 1
    catalog.conn.execute("UPDATE titles SET title_en='' WHERE id=?", (title_id,))
    catalog.conn.commit()
    assert not catalog.title_is_complete(title_id)


def test_same_imdb_id_cannot_override_conflicting_tmdb_id(catalog):
    title_id = title(catalog, "Remake")
    catalog.conn.execute("UPDATE titles SET imdb_id='tt1234567', tmdb_id='12' WHERE id=?", (title_id,))
    catalog.conn.commit()
    assert catalog.find_title("remake", 2000, "movie", imdb_id="tt1234567", tmdb_id="34") is None


@pytest.fixture
def trailer_server():
    servers = []

    def start(reply):
        requests = []

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                requests.append(self.path)
                status, headers, body = reply(self.path)
                self.send_response(status)
                for key, value in headers.items():
                    self.send_header(key, value)
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        servers.append((server, thread))
        return f"http://127.0.0.1:{server.server_port}", requests

    yield start
    for server, thread in servers:
        server.shutdown()
        thread.join()
        server.server_close()


def public_client(catalog):
    settings = catalog.settings
    settings.max_retries = 4
    settings.delay_min = settings.delay_max = 0
    settings.timeout = 2
    return HttpClient(settings.site("f2m"), settings, logging.getLogger(__name__), load_cookies=False)


def test_503_cooldown_shared_after_redirect_and_healthy_host_recovers(catalog, tmp_path, trailer_server, monkeypatch):
    clock = [1000.0]
    monkeypatch.setattr("catalog_scraper.http.time.monotonic", lambda: clock[0])
    outage = [True]
    target, requests = trailer_server(lambda _: (503 if outage[0] else 200, {}, b"video"))
    origin, _ = trailer_server(lambda _: (302, {"Location": target + "/trailer.mp4"}, b""))
    healthy, healthy_requests = trailer_server(lambda _: (200, {}, b"video"))
    one, two = public_client(catalog), public_client(catalog)
    dest = tmp_path / "trailer.mp4"
    try:
        with pytest.raises(HttpError, match="HTTP 503"):
            one.download(origin + "/first-trailer.mp4", dest, public_trailer=True)
        assert len(requests) == 1
        with pytest.raises(TrailerHostCoolingDown):
            two.download(origin + "/second-trailer.mp4", dest, public_trailer=True)
        assert len(requests) == 1 and not dest.exists()
        two.download(healthy + "/other-trailer.mp4", dest, public_trailer=True)
        assert healthy_requests and dest.read_bytes() == b"video"
        outage[0] = False
        clock[0] += 60
        one.download(origin + "/first-trailer.mp4", dest, public_trailer=True)
        assert len(requests) == 2
    finally:
        one.close()
        two.close()


@pytest.mark.parametrize("status", [403, 404, 410, 429])
def test_public_http_status_is_not_retried(catalog, tmp_path, trailer_server, monkeypatch, status):
    clock = [1000.0]
    monkeypatch.setattr("catalog_scraper.http.time.monotonic", lambda: clock[0])
    host, requests = trailer_server(lambda _: (status, {"Retry-After": "240"}, b""))
    url = host + "/trailer.mp4?token=a%2Fb&x=1"
    client = public_client(catalog)
    try:
        with pytest.raises(HttpError) as error:
            client.download(url, tmp_path / "trailer.mp4", public_trailer=True)
        assert error.value.status == status
        assert requests == ["/trailer.mp4?token=a%2Fb&x=1"]
        if status == 429:
            clock[0] += 239
            assert not client.trailer_host_available(url)
            clock[0] += 2
            assert client.trailer_host_available(url)
        assert not list(tmp_path.glob(".*.part"))
    finally:
        client.close()


def test_html_and_truncated_body_leave_existing_file(catalog, tmp_path, trailer_server):
    def reply(path):
        if path == "/html-trailer.mp4":
            return 200, {"Content-Type": "text/html; charset=UTF-8"}, b"<html> error page"
        return 200, {"Content-Length": "500"}, b"truncated"

    host, _ = trailer_server(reply)
    client = public_client(catalog)
    client.settings.max_retries = 1
    dest = tmp_path / "trailer.mp4"
    dest.write_bytes(b"existing")
    try:
        with pytest.raises(DownloadRefused, match="HTML"):
            client.download(host + "/html-trailer.mp4", dest, public_trailer=True)
        with pytest.raises(HttpError):
            client.download(host + "/short-trailer.mp4", dest, public_trailer=True)
        assert dest.read_bytes() == b"existing"
        assert not list(tmp_path.glob(".*.part"))
    finally:
        client.close()


def test_concurrent_claim_and_fallback_resolve_errors_and_reject_stale_write(catalog):
    tid = title(catalog, "Alternatives")
    a = candidate(catalog, tid, "a")
    b = candidate(catalog, tid, "b")
    barrier = threading.Barrier(2)

    def claim():
        db = Store(catalog.settings, logging.getLogger(__name__), init_schema=False)
        try:
            barrier.wait(timeout=3)
            return db.claim_media("trailers")
        finally:
            db.close()

    with ThreadPoolExecutor(max_workers=2) as pool:
        one, two = pool.submit(claim), pool.submit(claim)
        claimed = one.result() + two.result()
    assert [row["id"] for row in claimed] == [a]
    current = claimed[0]
    assert catalog.finish_trailer_claim(current, {"status": "failed", "error": "HTTP 410", "error_kind": "permanent"})
    assert catalog.errors_summary()["open"] == 1
    other, = catalog.claim_media("trailers")
    assert other["id"] == b
    assert catalog.finish_trailer_claim(other, {"status": "oversize", "file_path": "media/trailers/alt.mp4"})
    assert catalog.errors_summary()["open"] == 0
    assert not catalog.finish_trailer_claim(current, {"status": "failed", "error": "late result"})
    assert not catalog.claim_media("trailers")


def test_skip_trailers_does_not_open_store(catalog, monkeypatch):
    catalog.settings.skip_trailers = True
    monkeypatch.setattr("catalog_scraper.pipeline.Store", lambda *_a, **_kw: pytest.fail("worker opened Store"))
    ctx = MediaWorkerContext(catalog.settings, logging.getLogger(__name__), Counters(), 0,
                             threading.Event(), threading.Event())
    _trailer_worker(ctx, 0)


def test_missing_trailer_reconciles_without_touching_a_disconnected_catalog(catalog, monkeypatch):
    tid = title(catalog, "Missing")
    url = "https://cdn.test/missing-trailer.mp4"
    catalog.upsert_trailer(dict(title_id=tid, source_url=url, status="ok", file_path="media/trailers/missing.mp4"))
    from pathlib import Path

    original = Path.is_dir
    with monkeypatch.context() as patch:
        patch.setattr(Path, "is_dir", lambda p: False if str(p) == p.anchor else original(p))
        assert catalog.reconcile_missing_trailers() == 0
    assert catalog.reconcile_missing_trailers() == 1
    row, = catalog.claim_media("trailers")
    assert row["file_path"] == "media/trailers/missing.mp4"


def test_stale_candidate_refresh_checks_title_identity(catalog, monkeypatch):
    tid = title(catalog, "Remake")
    page = "https://f2m.test/remake/"
    catalog.upsert_source("f2m", tid, page)
    catalog.upsert_trailer(dict(title_id=tid, source_page=page, source_url="https://cdn.test/old-trailer.mp4",
                                status="failed", error_kind="permanent"))

    class Parser:
        year = 1978

        def parse_detail(self, *_args):
            return dict(year=self.year, type="movie", title_en="Remake",
                        trailers=[dict(url="https://cdn.test/new-trailer.mp4", kind="direct")])

    parser = Parser()
    monkeypatch.setitem(PARSERS, "f2m", parser)
    client = public_client(catalog)
    monkeypatch.setattr(client, "public_trailer_page", lambda url: (url, "<html>title</html>"))
    try:
        ctx = MediaWorkerContext(catalog.settings, logging.getLogger(__name__), Counters(), 0,
                                 threading.Event(), threading.Event())
        row = dict(site="f2m", source_page=page, title_id=tid)
        _refresh_stale_trailer(ctx, catalog, client, row)
        assert not catalog.claim_media("trailers")
        parser.year = 2000
        ctx.refreshed_trailer_pages.clear()
        _refresh_stale_trailer(ctx, catalog, client, row)
        assert catalog.claim_media("trailers")[0]["source_url"].endswith("new-trailer.mp4")
        assert catalog.conn.execute("SELECT COUNT(*) FROM trailers WHERE status='failed'").fetchone()[0] == 1
    finally:
        client.close()


def test_candidate_from_wrong_source_page_stays_out_of_queue(catalog):
    correct = title(catalog, "2010 Remake")
    original = title(catalog, "1978 Original")
    wrong_page = "https://f2m.test/original-1978/"
    catalog.upsert_source("f2m", original, wrong_page)
    candidate(catalog, correct, "wrong", source_page=wrong_page)
    assert not catalog.claim_media("trailers")


def test_tmdb_preserves_failure_evidence_and_explicit_absence_is_distinct(catalog):
    tid = title(catalog, "Original")
    failed = candidate(catalog, tid, "old")
    catalog.conn.execute("UPDATE trailers SET status='failed', error_kind='permanent' WHERE id=?", (failed,))
    catalog.conn.commit()
    catalog.record_error("trailer", "HTTP 410", title_id=tid, site="f2m", url="https://cdn.test/old-trailer.mp4")

    class FakeTmdb:
        def search(self, *_args, **_kwargs):
            return {"id": 42}

        def enrich(self, *_args):
            return {"tmdb_id": 42, "trailers": [{"kind": "youtube", "url": "https://youtube.test/watch?v=test"}]}

    enrich_title(catalog, catalog.settings, dict(catalog.title_by_id(tid)), FakeTmdb(), logging.getLogger(__name__))
    assert {r[0] for r in catalog.conn.execute("SELECT status FROM trailers WHERE title_id=?", (tid,))} == {
        "failed", "external_only"
    }
    assert catalog.errors_summary()["open"] == 1
    assert catalog.conn.execute("SELECT no_trailer FROM v_catalog WHERE id=?", (tid,)).fetchone()[0] == 0
    absent = title(catalog, "Confirmed absent")
    catalog.mark_no_trailer(absent)
    assert catalog.conn.execute("SELECT no_trailer FROM v_catalog WHERE id=?", (absent,)).fetchone()[0] == 1
    candidate(catalog, absent, "new")
    assert catalog.conn.execute("SELECT no_trailer FROM v_catalog WHERE id=?", (absent,)).fetchone()[0] == 0
