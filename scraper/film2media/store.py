"""JSON library storage (resumable and idempotent).

فایل JSON مرکزی: هر فیلم با ``id`` یکتا، عکس‌ها و تریلرها با ``id``
خودشان و ارجاع از فیلم به آن‌ها. نوشتن اتمیک است تا داده از دست نرود.
"""

from __future__ import annotations

import logging
from datetime import datetime, timezone
from pathlib import Path

from .config import Settings
from .utils import read_json, write_json_atomic

SCHEMA_VERSION = 1


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


class Library:
    """In-memory view of ``library.json`` with atomic saves."""

    def __init__(self, settings: Settings, logger: logging.Logger) -> None:
        self.settings = settings
        self.logger = logger
        self.path = settings.library_path
        self.data = read_json(self.path, default=None) or {}
        self._prepare()

    # ------------------------------------------------------------------
    def _prepare(self) -> None:
        if not isinstance(self.data, dict):
            self.data = {}
        self.data.setdefault(
            "meta",
            {
                "source": self.settings.base_url,
                "username": self.settings.username,
                "schema_version": SCHEMA_VERSION,
                "created_at": utc_now(),
            },
        )
        self.data.setdefault("movies", {})
        self.data.setdefault("assets", {"images": {}, "trailers": {}})
        self.data["meta"]["updated_at"] = utc_now()
        self.data["meta"]["movie_count"] = len(self.data["movies"])

    # ------------------------------------------------------------------
    @property
    def movies(self) -> dict[str, dict]:
        return self.data["movies"]

    @property
    def image_index(self) -> dict[str, dict]:
        return self.data["assets"]["images"]

    @property
    def trailer_index(self) -> dict[str, dict]:
        return self.data["assets"]["trailers"]

    def get(self, movie_id: str) -> dict | None:
        return self.movies.get(movie_id)

    def find_by_url(self, url: str) -> dict | None:
        for record in self.movies.values():
            if record.get("source_url") == url:
                return record
        return None

    def upsert(self, record: dict) -> None:
        record["updated_at"] = utc_now()
        self.movies[record["id"]] = record
        self.data["meta"]["movie_count"] = len(self.movies)
        self.data["meta"]["updated_at"] = utc_now()

    def register_asset(self, kind: str, asset: dict) -> None:
        index = self.image_index if kind == "image" else self.trailer_index
        index[asset["id"]] = asset

    # ------------------------------------------------------------------
    def _asset_path(self, asset: dict) -> Path | None:
        raw = asset.get("abs_path") or asset.get("file_path")
        if not raw:
            return None
        path = Path(raw)
        if not path.is_absolute():
            path = self.settings.output_dir / path
        return path

    def files_present(self, record: dict) -> bool:
        """True when every image/trailer file of the record exists."""
        for group in ("images", "trailers"):
            for asset in record.get(group, []):
                if asset.get("status") not in {"ok", "cached"}:
                    if asset.get("status") == "external":
                        continue
                    return False
                path = self._asset_path(asset)
                if path is None or not path.exists() or path.stat().st_size == 0:
                    return False
        return True

    def is_complete(self, record: dict) -> bool:
        """True when the record is done and every referenced file exists."""
        if record.get("status") not in {"ok", "restricted"}:
            return False
        return self.files_present(record)

    def summary(self) -> dict:
        records = list(self.movies.values())
        return {
            "movies": len(records),
            "ok": sum(1 for r in records if r.get("status") == "ok"),
            "failed": sum(1 for r in records if r.get("status") == "failed"),
            "partial": sum(1 for r in records if r.get("status") == "partial"),
            "restricted": sum(1 for r in records if r.get("status") == "restricted"),
            "images": len(self.image_index),
            "trailers": len(self.trailer_index),
        }

    # ------------------------------------------------------------------
    def save(self) -> None:
        self.data["meta"]["updated_at"] = utc_now()
        self.data["meta"]["movie_count"] = len(self.movies)
        try:
            # نسخه‌ی پشتیبان از محتوای سالم قبلی، پیش از بازنویسی فایل اصلی.
            backup = Path(str(self.path) + ".bak")
            if self.path.exists():
                backup.write_bytes(self.path.read_bytes())
            write_json_atomic(self.path, self.data)
        except OSError as exc:
            self.logger.error("Could not save library JSON: %s", exc)
