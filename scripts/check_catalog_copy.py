"""Rehearse Store migration on an isolated SQLite backup. Never open the source for writes."""
import argparse
import json
import logging
import sqlite3
import sys
import tempfile
from contextlib import closing
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from catalog_scraper.config import Settings
from catalog_scraper.matchdoc import write_integration_md
from catalog_scraper.store import SCHEMA_VERSION, Store


def snapshot(db):
    db.execute("PRAGMA cache_size=-262144")
    counts = {
        name: db.execute(f'SELECT count(*) FROM "{name}"').fetchone()[0]
        for (name,) in db.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"
            " AND name NOT LIKE 'titles_fts%'")
        if name.isidentifier()
    }
    result = {
        "schema": db.execute("SELECT value FROM meta WHERE key='schema_version'").fetchone()[0],
        "integrity": [r[0] for r in db.execute("PRAGMA integrity_check")],
        "foreign_key_violations": len(db.execute("PRAGMA foreign_key_check").fetchall()),
        "counts": counts,
    }
    if result["integrity"] != ["ok"] or result["foreign_key_violations"]:
        raise RuntimeError(result)
    return result


def check(source):
    source = source.resolve(strict=True)
    with tempfile.TemporaryDirectory() as work:
        settings = Settings(root=Path(work))
        settings.catalog.mkdir()
        with closing(sqlite3.connect(source.as_uri() + "?mode=ro", uri=True)) as src:
            with closing(sqlite3.connect(settings.db_path)) as db:
                src.backup(db)
                before = snapshot(db)
        with closing(Store(settings, logging.getLogger("copy"))) as store:
            after = snapshot(store.conn)
            view = store.conn.execute("SELECT count(*) FROM v_catalog").fetchone()[0]
            store.conn.execute("INSERT INTO titles_fts(titles_fts,rank) VALUES('integrity-check',1)")
            manifest = settings.catalog / "manifest.json"
            store.export_manifest(manifest)
            data = json.loads(manifest.read_text(encoding="utf-8"))
            integration = write_integration_md(store, settings)
            if not integration.stat().st_size:
                raise RuntimeError("Empty integration guide")
        with closing(Store(settings, logging.getLogger("reopen"))) as store:
            if store.get_meta("schema_version") != str(SCHEMA_VERSION) or store.conn.execute(
                    "SELECT count(*) FROM titles").fetchone()[0] != view:
                raise RuntimeError("Reopen mismatch")
        if (any(after["counts"].get(k) != v for k, v in before["counts"].items() if k != "meta")
                or view != before["counts"]["titles"] or data["schema_version"] != SCHEMA_VERSION):
            raise RuntimeError("Migration changed row counts or manifest version")
        return {"source": source.name, "checked_at": datetime.now().astimezone().isoformat(),
                "before": before, "after": after, "v_catalog": view, "fts": "ok",
                "manifest_schema": data["schema_version"], "scraper": data["scraper_version"],
                "reopen": "ok", "integration": "generated"}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    print(json.dumps(check(parser.parse_args().source), indent=2))
