"""M3 - discovery: preflight, sitemap/wp-json probing, listing crawl, counters.

Frontier lives in SQLite (``items_state``), so a re-run continues where the
previous run stopped.
"""

from __future__ import annotations

import logging
import re
from datetime import datetime, timedelta, timezone
from typing import Any
from urllib.parse import urlparse

from .config import Settings, SiteConfig
from .http import GeoBlocked, HttpClient, HttpError
from .parsers import PARSERS
from .store import Store
from .utils import clean_text, normalize_digits, normalize_url, url_key

_LOC = re.compile(r"<loc>\s*([^<\s]+)\s*</loc>", re.I)
_LASTMOD = re.compile(r"<lastmod>\s*([^<\s]+)\s*</lastmod>", re.I)
SITEMAP_LIMIT = 300  # zardfilm has ~74 child sitemaps; 40 used to cut the catalog short


class DiscoveryError(RuntimeError):
    pass


# ---------------------------------------------------------------------------
# preflight
# ---------------------------------------------------------------------------
def preflight(client: HttpClient, site: SiteConfig, logger: logging.Logger) -> str:
    """Check the site answers and is not geo/pay blocked. Returns the base URL."""
    try:
        response = client.get(site.base_url + "/", allow_login_form=True)
    except GeoBlocked:
        raise
    except HttpError as exc:
        raise DiscoveryError(f"[{site.key}] site is not reachable: {exc}") from exc
    final_host = urlparse(response.url).netloc.lower()
    logger.info("[%s] preflight OK (final host %s)", site.key, final_host)
    if (site.requires_login or site.login_optional) and client.is_login_form_for(response.text):
        logger.info("[%s] login form present on home page - login is required", site.key)

    # The home page can be open while the content pages are geo-blocked
    # (zardfilm.in returns 200 on / and 451 on /movie/). Probe one content page.
    if site.listing_pages:
        probe_url = site.absolute(site.listing_pages[0])
        try:
            client.get(probe_url, allow_login_form=True)
            logger.info("[%s] content page reachable: %s", site.key, probe_url)
        except GeoBlocked:
            raise
        except Exception as exc:
            logger.warning("[%s] content probe failed (%s): %s", site.key, probe_url, exc)
    return site.base_url


# ---------------------------------------------------------------------------
# sitemaps
# ---------------------------------------------------------------------------
def _probe_sitemap(client: HttpClient, site: SiteConfig, logger: logging.Logger) -> list[tuple[str, str]]:
    """Return [(url, lastmod)] from sitemap.xml, or [] when it is unusable."""
    try:
        sitemap_path = site.sitemap_url or "/sitemap.xml"
        sitemap_url = sitemap_path if sitemap_path.startswith("http") else site.base_url + sitemap_path
        response = client.get(sitemap_url, allow_login_form=True)
    except (HttpError, GeoBlocked) as exc:
        logger.info("[%s] sitemap not usable: %s", site.key, exc)
        return []
    if response.status != 200 or "<" not in response.text[:200]:
        return []
    body = response.text
    children = _LOC.findall(body)
    entries: list[tuple[str, str]] = []
    if "<sitemapindex" in body:
        children = [url for url in children if url.endswith(".xml")][:SITEMAP_LIMIT]
        logger.info("[%s] sitemap index with %s child sitemaps", site.key, len(children))
        for child in children:
            try:
                sub = client.get(child, allow_login_form=True)
            except (HttpError, GeoBlocked):
                continue
            entries.extend(_parse_sitemap_urls(sub.text))
    else:
        entries.extend(_parse_sitemap_urls(body))
    return entries


def _parse_sitemap_urls(xml: str) -> list[tuple[str, str]]:
    """Tiny regex parser: no external XML dependency, tolerant to namespaces."""
    out: list[tuple[str, str]] = []
    for block in re.findall(r"<url>(.*?)</url>", xml or "", re.S | re.I):
        loc = _LOC.search(block)
        if not loc:
            continue
        lastmod = _LASTMOD.search(block)
        out.append((loc.group(1).strip(), lastmod.group(1).strip() if lastmod else ""))
    return out


def _within_since(lastmod: str, since_hours: int) -> bool:
    if not since_hours or not lastmod:
        return True
    try:
        stamp = datetime.fromisoformat(lastmod.replace("Z", "+00:00"))
        if stamp.tzinfo is None:
            stamp = stamp.replace(tzinfo=timezone.utc)
    except ValueError:
        return True
    return stamp >= datetime.now(timezone.utc) - timedelta(hours=since_hours)


def _keep_url(site: SiteConfig, url: str) -> bool:
    path = urlparse(url).path
    if not re.search(site.item_path_regex, path, re.I):
        return False
    if site.skip_path_regex and re.search(site.skip_path_regex, path, re.I):
        # /movie/<slug>/ is a real item; /movie/ and /series/ archives are not.
        return False
    return True


# ---------------------------------------------------------------------------
# listing crawl (fallback when sitemaps are unusable)
# ---------------------------------------------------------------------------
def _crawl_listings(client: HttpClient, site: SiteConfig, settings: Settings,
                    logger: logging.Logger, limit_pages: int = 0) -> list[str]:
    parser = PARSERS.get(site.key)
    if parser is None:
        raise DiscoveryError(f"[{site.key}] no parser registered")
    urls: list[str] = []
    for seed in site.listing_pages:
        page = 1
        while True:
            if limit_pages and page > limit_pages:
                break
            if settings.max_pages and page > settings.max_pages:
                break
            target = site.absolute(seed) if page == 1 else site.absolute(
                site.pagination.format(path=seed, page=page))
            try:
                response = client.get(target, allow_login_form=False)
            except GeoBlocked:
                raise
            except Exception as exc:
                logger.warning("[%s] listing %s failed: %s", site.key, target, exc)
                break
            items = parser.parse_listing(response.text, response.url, site.item_path_regex)
            fresh = [item["url"] for item in items if _keep_url(site, item["url"])]
            known = set(urls)
            new = [url for url in fresh if url not in known]
            urls.extend(new)
            logger.info("[%s] listing %s -> %s items (%s new)", site.key, target, len(items), len(new))
            if not items or not new:
                break
            page += 1
    return urls


# ---------------------------------------------------------------------------
# counters (coverage check)
# ---------------------------------------------------------------------------
def parse_counters(html: str, site: SiteConfig) -> dict[str, int]:
    """Read the site's own section counters, e.g. زردفیلم: 5,003 / 3,744 / ..."""
    from .parsers.common import soup_of

    soup = soup_of(html)
    counters: dict[str, int] = {}
    if site.key == "zard":
        for anchor in soup.select("a[href]"):
            count_node = anchor.select_one(".zn-path-c")
            if not count_node:
                continue
            label = clean_text(" ".join(
                node.get_text(" ") for node in anchor.select(".zn-path-t, .zn-path-n")
            )) or clean_text(anchor.get_text(" "))
            value = re.sub(r"[^\d]", "", normalize_digits(count_node.get_text(" ")))
            if value:
                counters[label[:60]] = int(value)
        if not counters:
            for anchor in soup.find_all("a", href=True):
                match = re.search(r"(.{3,60}?)\s*([\d٬,۰-۹]{3,})", clean_text(anchor.get_text(" ")))
                if match:
                    counters[match.group(1).strip()[:60]] = int(
                        re.sub(r"[^\d]", "", normalize_digits(match.group(2))))
    else:
        for anchor in soup.find_all("a", href=True):
            text = clean_text(anchor.get_text(" "))
            match = re.match(r"(.{2,40}?)\s*\(([\d,۰-۹]+)\)$", text)
            if match:
                counters[match.group(1).strip()] = int(
                    re.sub(r"[^\d]", "", normalize_digits(match.group(2))))
    return counters


# ---------------------------------------------------------------------------
# entry point
# ---------------------------------------------------------------------------
def seed(client: HttpClient, site: SiteConfig, store: Store, settings: Settings,
         logger: logging.Logger) -> dict[str, Any]:
    """Fill the frontier for one site. Returns a short report."""
    preflight(client, site, logger)
    report: dict[str, Any] = {"site": site.key, "sitemap": False, "listing": 0, "queued": 0}

    entries: list[tuple[str, str]] = []
    try:
        entries = _probe_sitemap(client, site, logger)
    except Exception as exc:  # a broken sitemap must never stop the run
        logger.warning("[%s] sitemap probe failed: %s", site.key, exc)
    if entries:
        report["sitemap"] = True
        filtered = [(url, lastmod) for url, lastmod in entries
                    if _keep_url(site, url) and _within_since(lastmod, settings.since_hours)]
        skipped = len(entries) - len(filtered)
        logger.info("[%s] sitemap -> %s item urls (%s kept, %s filtered out)",
                    site.key, len(entries), len(filtered), skipped)
        added = store.queue_urls(site.key, [(url, "detail") for url, _ in filtered])
        report["queued"] = added
    else:
        urls = _crawl_listings(client, site, settings, logger)
        report["listing"] = len(urls)
        report["queued"] = store.queue_urls(site.key, [(url, "detail") for url in urls])

    # counters from the home page
    try:
        home = client.get(site.base_url + "/", allow_login_form=True)
        counters = parse_counters(home.text, site)
        if counters:
            store.set_counters(site.key, counters)
            logger.info("[%s] site counters: %s", site.key, len(counters))
    except Exception as exc:
        logger.warning("[%s] could not read counters: %s", site.key, exc)

    store.mark_items(site.key, [], "discovered")
    report["queue"] = store.item_status_counts(site.key)
    return report


def seed_url(url: str, site: SiteConfig, store: Store) -> int:
    """Queue a single URL (``refresh --url``)."""
    key = url_key(url)
    return store.queue_urls(site.key, [(key if key.startswith("http") else url, "detail")])


def pending(store: Store, site: SiteConfig, limit: int) -> list[str]:
    rows = store.next_urls(site.key, limit)
    return [row["url"] for row in rows]
