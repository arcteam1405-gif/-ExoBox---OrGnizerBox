"""M10 - QA: parse health, coverage counters, media sanity, final report."""

from __future__ import annotations

import logging
from pathlib import Path
from typing import Any

from .store import Store


class ParseHealthError(RuntimeError):
    """Too many items lost their core fields: stop instead of poisoning the DB."""


def check_parse_health(results: list[dict[str, Any]], threshold: float = 0.2) -> dict[str, Any]:
    """Raise when more than ``threshold`` of the batch lacks title_en."""
    if not results:
        return {"ok": True, "checked": 0, "broken": 0}
    broken = [item for item in results if not item.get("title_en")]
    ratio = len(broken) / len(results)
    report = {
        "ok": ratio <= threshold,
        "checked": len(results),
        "broken": len(broken),
        "ratio": round(ratio, 3),
        "examples": [item.get("url") for item in broken[:5]],
    }
    if not report["ok"]:
        raise ParseHealthError(
            f"{len(broken)}/{len(results)} items have no title_en "
            f"({ratio:.0%} > {threshold:.0%}): the site HTML probably changed"
        )
    return report


def coverage(store: Store, site: str) -> dict[str, Any]:
    counters = store.counters(site)
    collected = store.conn.execute(
        "SELECT COUNT(DISTINCT s.title_id) AS c FROM sources s "
        "JOIN titles t ON t.id = s.title_id WHERE s.site = ?", (site,)
    ).fetchone()["c"]
    complete = store.conn.execute(
        "SELECT COUNT(DISTINCT s.title_id) AS c FROM sources s "
        "JOIN titles t ON t.id = s.title_id WHERE s.site = ? "
        "AND t.title_en IS NOT NULL AND t.year IS NOT NULL", (site,)
    ).fetchone()["c"]
    return {
        "site": site,
        "site_counters": counters,
        "collected": collected,
        "with_title_and_year": complete,
        "sections": len(counters),
    }


def media_summary(store: Store, settings) -> dict[str, Any]:
    assets = store.conn.execute(
        "SELECT kind, status, COUNT(*) AS c, COALESCE(SUM(bytes),0) AS bytes "
        "FROM assets GROUP BY kind, status").fetchall()
    trailers = store.conn.execute(
        "SELECT status, COUNT(*) AS c, COALESCE(SUM(bytes_compressed),0) AS bytes, "
        "COALESCE(AVG(bytes_compressed),0) AS avg FROM trailers GROUP BY status").fetchall()
    media_dir = settings.media_dir
    disk = 0
    if media_dir.exists():
        disk = sum(path.stat().st_size for path in media_dir.rglob("*") if path.is_file())
    return {
        "assets": [dict(row) for row in assets],
        "trailers": [dict(row) for row in trailers],
        "media_bytes": disk,
    }


def failed_items(store: Store, limit: int = 200) -> list[dict[str, Any]]:
    return [dict(row) for row in store.conn.execute(
        "SELECT site, url, status, reason FROM items_state "
        "WHERE status = 'failed' ORDER BY updated_at DESC LIMIT ?", (limit,))]


def build_report(store: Store, settings, logger: logging.Logger) -> dict[str, Any]:
    report = {
        "generated_at": __import__("datetime").datetime.now().isoformat(timespec="seconds"),
        "settings": settings.describe(),
        "stats": store.stats(),
        "queue": store.queue_counts(),
        "coverage": {site.key: coverage(store, site.key) for site in settings.active_sites()},
        "media": media_summary(store, settings),
        "failed": failed_items(store),
        "review_queue": [dict(row) for row in store.conn.execute(
            "SELECT * FROM review_queue LIMIT 100")],
    }
    logger.info("report: titles=%(titles)s links=%(links)s",
                {"titles": report["stats"]["titles"], "links": report["stats"]["links"]})
    return report
