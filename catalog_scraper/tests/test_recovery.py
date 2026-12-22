"""Regression checks for the Windows recovery review."""
import json
import logging
import sqlite3
from contextlib import closing
from pathlib import Path
from unittest.mock import Mock

import pytest

from catalog_scraper.auth import FatalLoginError, LoginManager
from catalog_scraper.config import Settings
from catalog_scraper.runner import Runner
from catalog_scraper.store import Store


@pytest.fixture
def store(tmp_path):
    with closing(Store(Settings(root=tmp_path), logging.getLogger("test"))) as db:
        yield db


def test_transaction_visible_to_other_workers_on_exit(store):
    with store.transaction():
        store.set_meta("worker", "done")
    with closing(sqlite3.connect(store.db_path)) as reader:
        assert reader.execute("SELECT value FROM meta WHERE key='worker'").fetchone() == ("done",)
    assert not store.conn.in_transaction


def test_locked_write_preserves_original_exception(store):
    with pytest.raises(sqlite3.OperationalError, match="locked"):
        with store.tx() as conn:
            conn.execute("INSERT INTO meta VALUES('partial','bad')")
            raise sqlite3.OperationalError("database is locked")
    assert not store.get_meta("partial")


def test_interrupted_migration_is_atomic(tmp_path):
    class Interrupted(Store):
        def _set_meta(self, key, value):
            super()._set_meta(key, value)
            raise RuntimeError("interruption")

    settings = Settings(root=tmp_path)
    with pytest.raises(RuntimeError, match="interruption"):
        Interrupted(settings, logging.getLogger("test"))
    with closing(sqlite3.connect(settings.db_path)) as db:
        assert not db.execute("SELECT name FROM sqlite_master WHERE name='titles'").fetchone()


def test_no_bundled_login_defaults():
    settings = Settings()
    if settings.f2m_username or settings.f2m_password:
        pytest.fail("Credentials must be supplied locally")
    template = Path(__file__).parents[1] / ".env.example"
    for line in template.read_text(encoding="utf-8").splitlines():
        if line.startswith(("F2M_USERNAME=", "F2M_PASSWORD=")) and line.partition("=")[2].strip():
            pytest.fail("Credential examples must be empty")


def test_missing_credentials_stop_before_captcha():
    client = Mock()
    settings = Settings(f2m_username="", f2m_password="")
    login = LoginManager(client, Mock(), settings, Mock(), logging.getLogger("test"))
    with pytest.raises(FatalLoginError, match="F2M_USERNAME"):
        login._login()
    client.get.assert_not_called()


def test_export_handles_empty_and_populated_site_counts(tmp_path):
    settings = Settings(root=tmp_path)
    with closing(Runner(settings, logging.getLogger("test"))) as runner:
        assert runner.export()["jsonl"] == 0
        with runner.store.transaction() as db:
            db.execute("INSERT INTO titles(id,type,title_en_norm) VALUES('t','movie','example')")
            db.execute("INSERT INTO sources(id,site,title_id,url) VALUES('s','zard','t','example')")
        assert runner.export()["jsonl"] == 1
        text = (settings.catalog / "INTEGRATION.md").read_text(encoding="utf-8")
        assert "| titles_by_site.zard | 1 |" in text
        manifest = json.loads((settings.catalog / "manifest.json").read_text(encoding="utf-8"))
        assert manifest["stats"]["titles_by_site"] == {"zard": 1}
