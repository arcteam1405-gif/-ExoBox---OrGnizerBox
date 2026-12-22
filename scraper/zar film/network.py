"""One-at-a-time website reader with mandatory per-run policy and no persistent session."""
from contextlib import ExitStack
from fnmatch import translate
import re
import time
from urllib.parse import urlsplit, unquote

import httpx
from lxml import etree

from plugins import zarfilm as zf
from storage import MB

BOT = "ExoboxCatalog"
UA = BOT + "/1.0 (metadata collection)"
INDEX = zf.BASE + "/sitemap_index.xml"
MAP_RE = re.compile(r"/(post|series)-sitemap\d*\.xml")
LOGIN = zf.BASE + "/account/?tab=login"


class StopRun(Exception):
    """Stop the entire run, retaining the current queue item."""


class Skip(Exception):
    """An individual URL cannot be used."""


class Policy:
    """Parse relevant robots groups, wildcard paths, end anchors, longest rule & crawl-delay."""
    def __init__(self, source):
        groups, agents, lines = [], [], []
        for raw in source.lstrip("\ufeff").splitlines():
            field, _, value = raw.split("#", 1)[0].partition(":")
            field, value = field.lower().strip(), value.strip()
            if field == "user-agent":
                if lines:
                    groups.append((agents, lines))
                    agents, lines = [], []
                agents.append(value.lower())
            elif agents and field in ("allow", "disallow", "crawl-delay", "request-rate"):
                lines.append((field, value))
        if agents:
            groups.append((agents, lines))
        if not groups and source.strip():
            raise StopRun("robots_unrecognized")
        selected = [lines for agents, lines in groups if BOT.lower() in agents]
        selected = selected or [lines for agents, lines in groups if "*" in agents]
        self.rules = []
        self.delay = 0.0
        for lines in selected:
            for field, value in lines:
                if field == "crawl-delay" and re.fullmatch(r"\d+(?:\.\d+)?", value):
                    self.delay = max(self.delay, float(value))
                elif field == "request-rate" and re.fullmatch(r"\d+/\d+", value):
                    n, seconds = map(int, value.split("/"))
                    self.delay = max(self.delay, seconds / max(n, 1))
                elif field in {"disallow", "allow"} and value:
                    value = unquote(value)
                    end = value.endswith("$")
                    body = value[:-1] if end else value
                    # Escape fnmatch's extra metacharacters, so only '*' acts as a wildcard.
                    glob = "".join({"[": "[[]", "?": "[?]"}.get(c, c) for c in body)
                    self.rules.append((re.compile(translate(glob if end else glob + "*")),
                                       len(body.replace("*", "")), field == "allow"))

    def allows(self, url):
        u = urlsplit(url)
        path = unquote(u.path or "/") + (("?" + unquote(u.query)) if u.query else "")
        return max(((length, allow) for rule, length, allow in self.rules if rule.match(path)),
                   default=(0, True))[1]


def validate_status(code):
    if code in (401, 403, 407, 429, 451, 503):
        raise StopRun(f"access_or_rate_limit_http_{code}")
    if code != 200:
        raise Skip(f"http_{code}")


def check_content(body, expected):
    low = body[:12000].lower()
    if any(x in low for x in (b"<title>just a moment", b"<title>access denied", b"cf-chl-",
                               b"<title>captcha", b"<title>verify you are human")):
        raise StopRun("verification_required")
    if expected in ("html", "player", "sitemap") and (b'id="login_login_form_zarfilm"' in body
                                                     or b"id='login_login_form_zarfilm'" in body):
        raise StopRun("site_requests_login")
    if expected == "robots" and (b"<html" in low or b"<!doctype" in low):
        raise StopRun("robots_unavailable")
    if expected == "html" and not re.search(b"<(?:html|div|article|head|script)[ >\n]", body, re.I):
        raise Skip("unexpected_detail_response")


def bounded(response, limit):
    length = response.headers.get("content-length", "")
    if length.isdigit() and int(length) > limit:
        raise Skip("file_too_large")
    out = bytearray()
    for chunk in response.iter_bytes(65536):
        if len(out) + len(chunk) > limit:
            raise Skip("file_too_large")
        out.extend(chunk)
    return bytes(out)


def validate_target(url, purpose):
    if not url.startswith(zf.BASE + "/") or not zf.site_url(url) or urlsplit(url).fragment:
        raise Skip("not_a_local_public_url")
    path = unquote(urlsplit(url).path)
    if ".." in path or "\\" in path or "//" in path:
        raise Skip("unsafe_path")
    allowed = {
        "robots": path == "/robots.txt",
        "sitemap": url == INDEX or bool(MAP_RE.fullmatch(path)),
        "html": bool(zf.title_url(url, trusted_movie=True)),
        "player": bool(re.fullmatch(r"/play/\d+/trailer/?", path)),
        "image": bool(re.fullmatch(r"/wp-content/uploads/.+\.(?:jpg|jpeg|png|webp)", path, re.I)),
        "clip": bool(re.search(r"(?:^|[/._-])(?:trailers?|teasers?)(?:[/._-]|$)", path, re.I))
                and path.lower().endswith(".mp4") and not path.startswith(("/play/", "/playtvshow/", "/dashboard/")),
    }
    if not allowed.get(purpose):
        raise Skip("out_of_scope")


class Reader:
    def __init__(self, delay=3.0, transport=None):
        self.delay = max(2.0, delay)
        self.stack = ExitStack()
        self.http = self.stack.enter_context(httpx.Client(headers={"User-Agent": UA}, timeout=30,
                                             transport=transport, follow_redirects=False, trust_env=False))
        self.browser_context = None
        self.last = None
        self.policy = None
        self.checked = 0

    def close(self):
        self.stack.close()

    def pace(self):
        if self.last is not None:
            wait = self.delay - (time.monotonic() - self.last)
            if wait > 0:
                time.sleep(wait)
        self.last = time.monotonic()

    def read_policy(self):
        try:
            raw = self.fetch(zf.BASE + "/robots.txt", "robots", MB)
        except Skip as exc:
            raise StopRun("robots_unavailable_" + str(exc)) from exc
        self.policy = Policy(raw.decode("utf-8-sig", "replace"))
        self.delay = max(self.delay, self.policy.delay)
        self.checked = time.monotonic()

    def login(self):
        """The owner enters the credentials and CAPTCHA in an isolated visible browser."""
        if self.policy is None or not self.policy.allows(LOGIN):
            raise StopRun("login_not_allowed")
        try:
            from playwright.sync_api import sync_playwright, Error
        except ImportError as exc:
            raise StopRun("install_playwright_first") from exc
        try:
            driver = self.stack.enter_context(sync_playwright())
            browser = driver.chromium.launch(headless=False)
            self.stack.callback(browser.close)
            ctx = browser.new_context(accept_downloads=False)
            self.stack.callback(ctx.close)
            tab = ctx.new_page()
            self.pace()
            response = tab.goto(LOGIN, wait_until="domcontentloaded", timeout=45000)
            if not response or response.status != 200 or urlsplit(tab.url).netloc != "zarfilm.com":
                raise StopRun("login_page_unavailable")
            if not tab.locator("#login_login_form_zarfilm").count():
                raise StopRun("login_form_changed")
            print("Log in and solve the CAPTCHA in the open browser. Then open https://zarfilm.com/ in that tab.")
            input("Press Enter here only after the signed-in homepage has loaded. ")
            current = urlsplit(tab.url)
            if current.scheme != "https" or current.netloc != "zarfilm.com" or current.path != "/":
                raise StopRun("signed_in_homepage_required")
            if not tab.locator(".zf-mobile-authenticated, header a[href$='/dashboard/']").count():
                raise StopRun("login_not_confirmed")
            self.browser_context = ctx
            self.browser_error = Error
        except Error as exc:
            raise StopRun("browser_error_check_playwright_and_chromium") from exc

    def fetch(self, url, purpose, limit=8 * MB):
        validate_target(url, purpose)
        if purpose != "robots":
            if self.policy is None or time.monotonic() - self.checked >= 6 * 3600:
                self.read_policy()
            if not self.policy.allows(url):
                raise Skip("robots_disallowed")
        self.pace()
        try:
            if self.browser_context is not None and purpose in ("html", "player"):
                # The browser owns its cookies. No cookie export, storage-state files or tracing.
                try:
                    response = self.browser_context.request.get(url, headers={"User-Agent": UA},
                                    max_redirects=0, timeout=30000, fail_on_status_code=False)
                    try:
                        if 300 <= response.status < 400 and "/account" in response.headers.get("location", ""):
                            raise StopRun("site_requests_login")
                        validate_status(response.status)
                        content_type = response.headers.get("content-type", "").lower()
                        if content_type and "html" not in content_type:
                            raise Skip("not_html")
                        body = response.body()
                        if len(body) > limit:
                            raise Skip("response_too_large")
                    finally:
                        response.dispose()
                except self.browser_error as exc:
                    raise StopRun("browser_session_interrupted") from exc
            else:
                with self.http.stream("GET", url) as response:
                    if response.is_redirect and "/account" in response.headers.get("location", ""):
                        raise StopRun("site_requests_login")
                    validate_status(response.status_code)
                    body = bounded(response, limit)
        except httpx.HTTPError as exc:
            raise StopRun("network_" + type(exc).__name__) from exc
        check_content(body, purpose)
        if self.browser_context and purpose == "html" and b"zf-mobile-authenticated" not in body and b"/dashboard/" not in body:
            raise StopRun("signed_in_marker_missing")
        return body


def parse_map(body, index=False):
    """Read only direct loc children. image:loc is never a title."""
    try:
        root = etree.fromstring(body, parser=etree.XMLParser(no_network=True, resolve_entities=False,
                                                           load_dtd=False, huge_tree=False))
    except etree.XMLSyntaxError as exc:
        raise Skip("malformed_sitemap") from exc
    if root.getroottree().docinfo.doctype or etree.QName(root).localname != ("sitemapindex" if index else "urlset"):
        raise Skip("unexpected_sitemap")
    for node in root.findall("{*}sitemap" if index else "{*}url"):
        loc = (node.findtext("{*}loc") or "").strip()
        modified = (node.findtext("{*}lastmod") or "").strip()[:40]
        if loc.startswith(zf.BASE + "/") and zf.site_url(loc):
            yield loc, modified


def discover(store, reader, kind, refresh=False):
    try:
        maps = list(parse_map(reader.fetch(INDEX, "sitemap"), True))
    except Skip as exc:
        raise StopRun("index_" + str(exc)) from exc
    selected = 0
    for url, modified in maps:
        match = MAP_RE.fullmatch(urlsplit(url).path)
        if not match:
            continue
        category = "movie" if match[1] == "post" else "series"
        if kind not in ("both", category):
            continue
        selected += 1
        old = store.db.execute("SELECT * FROM maps WHERE url=?", (url,)).fetchone()
        if not refresh and old and old["state"] == "ok" and modified and old["modified"] == modified:
            continue
        try:
            entries = list(parse_map(reader.fetch(url, "sitemap", 24 * MB)))
            filtered = {}
            for raw, stamp in entries:
                target = zf.title_url(raw, trusted_movie=category == "movie")
                if target and ("/series/" in target) == (category == "series"):
                    filtered[target] = stamp
            if not filtered:
                raise Skip("no_title_urls")
            with store.db:
                for target, stamp in filtered.items():
                    store.queue(target, category, stamp)
                store.db.execute("INSERT OR REPLACE INTO maps VALUES(?,?,'ok',?,'')",
                                 (url, modified, len(filtered)))
            print("Mapped", urlsplit(url).path, len(filtered), flush=True)
        except Skip as exc:
            with store.db:
                store.db.execute("INSERT OR REPLACE INTO maps VALUES(?,?,'failed',0,?)",
                                 (url, modified, str(exc)))
            print("Map skipped", urlsplit(url).path, str(exc), flush=True)
    if not selected:
        raise StopRun("no_matching_maps")


def crawl(store, reader, kind, limit, retry=False, refresh=False, media=True):
    from media import handle_assets
    discover(store, reader, kind, refresh)
    if retry:
        with store.db:
            store.db.execute("""UPDATE queue SET state='pending' WHERE state='failed'
                                    AND (kind=? OR ?='both')""", (kind, kind))
    rows = store.db.execute("""SELECT url FROM queue WHERE state='pending' AND (kind=? OR ?='both')
        ORDER BY modified DESC,url LIMIT ?""", (kind, kind, limit)).fetchall()
    failures = 0
    for idx, item in enumerate(rows, 1):
        url = item["url"]
        try:
            raw = reader.fetch(url, "html")
            data = zf.parse_detail(raw, url)
            if unquote(data["url"]) != unquote(url):
                raise Skip("canonical_mismatch")
        except (Skip, ValueError, TypeError, AttributeError, etree.ParserError) as exc:
            reason = str(exc) if isinstance(exc, Skip) else "parse_" + type(exc).__name__
            with store.db:
                store.mark(url, "failed", reason)
            failures += 1
            if failures >= 3:
                raise StopRun("three_consecutive_page_errors")
            continue
        with store.db:
            store.put(data, "detail")
            store.mark(url, "parsed")
        failures = 0
        if idx == 1 or idx % 10 == 0 or idx == len(rows):
            print(f"Details {idx}/{len(rows)}", flush=True)
        if media:
            handle_assets(store, reader, data["url"])
    return len(rows)
