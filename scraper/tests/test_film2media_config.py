"""Credential handling for the Film2Media scraper: env vars only, never literals."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

SCRAPER_DIR = Path(__file__).resolve().parents[1]
if str(SCRAPER_DIR) not in sys.path:
    sys.path.insert(0, str(SCRAPER_DIR))

from film2media.config import CredentialsMissing, Settings  # noqa: E402


def test_defaults_carry_no_credentials():
    settings = Settings()
    assert settings.username == ""
    assert settings.password == ""


def test_require_credentials_names_missing_variables():
    settings = Settings()
    with pytest.raises(CredentialsMissing) as exc:
        settings.require_credentials()
    message = str(exc.value)
    assert "FILM2MEDIA_USERNAME" in message
    assert "FILM2MEDIA_PASSWORD" in message


def test_require_credentials_passes_when_both_are_set():
    settings = Settings(username="someone", password="something")
    settings.require_credentials()


def test_from_env_reads_film2media_names(monkeypatch, tmp_path):
    monkeypatch.delenv("F2M_USERNAME", raising=False)
    monkeypatch.delenv("F2M_PASSWORD", raising=False)
    monkeypatch.setenv("FILM2MEDIA_USERNAME", "env-user")
    monkeypatch.setenv("FILM2MEDIA_PASSWORD", "env-pass")
    monkeypatch.setenv("F2M_OUTPUT_DIR", str(tmp_path / "out"))

    settings = Settings.from_env()

    assert settings.username == "env-user"
    assert settings.password == "env-pass"


def test_from_env_still_accepts_legacy_names(monkeypatch, tmp_path):
    monkeypatch.delenv("FILM2MEDIA_USERNAME", raising=False)
    monkeypatch.delenv("FILM2MEDIA_PASSWORD", raising=False)
    monkeypatch.setenv("F2M_USERNAME", "legacy-user")
    monkeypatch.setenv("F2M_PASSWORD", "legacy-pass")
    monkeypatch.setenv("F2M_OUTPUT_DIR", str(tmp_path / "out"))

    settings = Settings.from_env()

    assert settings.username == "legacy-user"
    assert settings.password == "legacy-pass"
