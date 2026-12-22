"""Media/download state rules (Phase 3.4).

Separates listed states so a disconnected drive or a temporarily locked file
is never treated as a deletion request or an automatic re-download trigger.
No function here deletes a file, rewrites catalog rows, or downloads media.
"""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
from typing import Any, Callable

from .integrity import FileReplacementError, destination_lock
from .utils import stable_id

STATE_VERIFIED = "verified_available"
STATE_MISSING = "missing"
STATE_CORRUPT = "corrupt"
STATE_DISCONNECTED = "disconnected_drive"
STATE_INACCESSIBLE = "temporarily_inaccessible"
STATE_UNVERIFIED = "unverified"
ALL_STATES = (
    STATE_VERIFIED, STATE_MISSING, STATE_CORRUPT, STATE_DISCONNECTED,
    STATE_INACCESSIBLE, STATE_UNVERIFIED,
)

# Logical availability components (kept separate from file-state values above).
STATE_METADATA_AVAILABLE = "metadata_available"
STATE_METADATA_MISSING = "metadata_missing"
STATE_LINK_AVAILABLE = "link_available"
DOWNLOAD_NOT_STARTED = "not_started"
DOWNLOAD_IN_PROGRESS = "in_progress"
DOWNLOAD_INTERRUPTED = "interrupted"
DOWNLOAD_FAILED = "failed"
DOWNLOAD_COMPLETED = "completed"
ALL_DOWNLOAD_STATES = (
    DOWNLOAD_NOT_STARTED, DOWNLOAD_IN_PROGRESS, DOWNLOAD_INTERRUPTED,
    DOWNLOAD_FAILED, DOWNLOAD_COMPLETED,
)


def version_identity(title_id: str, audio: str, season: int | None = None,
                     quality: str | int | None = None) -> str:
    """Stable identity for one version; qualities of one version share it."""
    return stable_id("version", title_id, audio, season or 0)


def root_connected(root: Path | str, *, is_dir: Callable[[Path], bool] | None = None) -> bool:
    checker = is_dir or (lambda p: p.is_dir())
    path = Path(root)
    try:
        # A disconnected Windows drive or unreachable SMB root raises or is False.
        return bool(checker(path))
    except OSError:
        return False


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def classify_media(path: Path | str, *, root: Path | str | None = None,
                   drive_connected: bool | None = None,
                   expected_sha256: str = "", expected_size: int | None = None,
                   probe: Callable[[Path], dict[str, Any]] | None = None,
                   sha_calculator: Callable[[Path], str] | None = None) -> dict[str, Any]:
    """Inspect one listed media file and return an explicit state."""
    media_root = Path(root) if root is not None else None
    if drive_connected is None:
        if media_root is not None:
            drive_connected = root_connected(media_root)
        else:
            drive_connected = True
    if not drive_connected:
        return {"state": STATE_DISCONNECTED, "reason": "storage root is not connected",
                "keep_reference": True, "auto_redownload": False}
    file_path = Path(path)
    if media_root is not None and not file_path.is_absolute():
        file_path = media_root / file_path
    try:
        stat = file_path.stat()
    except FileNotFoundError:
        return {"state": STATE_MISSING, "reason": "file not found",
                "keep_reference": True, "auto_redownload": False}
    except (PermissionError, OSError) as exc:
        if getattr(exc, "errno", None) in (13, 16, 26) or getattr(exc, "winerror", None) in (5, 32, 33):
            return {"state": STATE_INACCESSIBLE,
                    "reason": f"temporarily inaccessible: {exc}",
                    "keep_reference": True, "auto_redownload": False}
        return {"state": STATE_INACCESSIBLE, "reason": str(exc),
                "keep_reference": True, "auto_redownload": False}
    if not file_path.is_file():
        return {"state": STATE_INACCESSIBLE, "reason": "path is not a regular file",
                "keep_reference": True, "auto_redownload": False}
    try:
        if expected_size is not None and int(stat.st_size) != int(expected_size):
            return {"state": STATE_CORRUPT,
                    "reason": f"size mismatch: {stat.st_size} != {expected_size}",
                    "keep_reference": True, "auto_redownload": False}
        if expected_sha256:
            calc = sha_calculator or _sha256
            actual = calc(file_path)
            if actual.lower() != str(expected_sha256).lower():
                return {"state": STATE_CORRUPT, "reason": "sha256 mismatch",
                        "keep_reference": True, "auto_redownload": False}
        if probe is not None:
            try:
                info = probe(file_path) or {}
            except Exception as exc:  # probe failure is evidence, not an exception
                return {"state": STATE_CORRUPT, "reason": f"probe failed: {exc}",
                        "keep_reference": True, "auto_redownload": False}
            if not info.get("ok", True):
                return {"state": STATE_CORRUPT,
                        "reason": str(info.get("error") or "invalid media"),
                        "keep_reference": True, "auto_redownload": False}
            return {"state": STATE_VERIFIED, "reason": "probe and checks passed",
                    "keep_reference": True, "auto_redownload": False}
        if expected_sha256 or expected_size is not None:
            return {"state": STATE_VERIFIED, "reason": "size/checksum verified",
                    "keep_reference": True, "auto_redownload": False}
        return {"state": STATE_UNVERIFIED, "reason": "file exists, not validated",
                "keep_reference": True, "auto_redownload": False}
    except (PermissionError, OSError) as exc:
        return {"state": STATE_INACCESSIBLE, "reason": f"temporarily inaccessible: {exc}",
                "keep_reference": True, "auto_redownload": False}


def classify_download_state(link_status: str = "", download_status: str = "",
                            local_state: str = "") -> str:
    """Normalize download lifecycle fields without starting any download."""
    if local_state in (STATE_VERIFIED, STATE_UNVERIFIED):
        return DOWNLOAD_COMPLETED
    status = str(download_status or "").strip().lower()
    if status in ("downloading", "in_progress", "running"):
        return DOWNLOAD_IN_PROGRESS
    if status in ("interrupted", "paused", "stopped", "cancelled"):
        return DOWNLOAD_INTERRUPTED
    if status in ("failed", "error"):
        return DOWNLOAD_FAILED
    if status in ("completed", "done", "ok"):
        return DOWNLOAD_COMPLETED
    link = str(link_status or "").strip().lower()
    if link in ("failed", "dead", "removed", "permanent"):
        return DOWNLOAD_FAILED
    if link in ("downloading", "in_progress"):
        return DOWNLOAD_IN_PROGRESS
    return DOWNLOAD_NOT_STARTED


def classify_availability(*, metadata_present: bool, link: dict[str, Any] | None = None,
                          download_status: str = "", local_state: str = "",
                          storage_connected: bool = True,
                          explicit_request: bool = False) -> dict[str, Any]:
    """Return explicit metadata/link/download/file availability for one work.

    This helper only reports state and a safe next action. It never downloads,
    deletes or clears a database reference.
    """
    metadata_available = bool(metadata_present)
    url = ""
    link_status = ""
    if isinstance(link, dict):
        url = str(link.get("url") or link.get("url_canonical") or link.get("url_raw") or "")
        link_status = str(link.get("status") or "")
    link_available = bool(url or link_status in ("ok", "available", "verified", "unverified"))
    if not storage_connected:
        file_state = STATE_DISCONNECTED
    else:
        file_state = local_state or ""
    if file_state in (STATE_DISCONNECTED, STATE_INACCESSIBLE):
        download_state = DOWNLOAD_INTERRUPTED if download_status else DOWNLOAD_NOT_STARTED
    else:
        download_state = classify_download_state(link_status, download_status, file_state)
    if not metadata_available:
        action = "no_metadata_no_action"
    elif not link_available:
        action = "no_link_no_action"
    elif file_state in (STATE_VERIFIED, STATE_UNVERIFIED):
        action = "keep_valid_no_download"
    elif file_state in (STATE_DISCONNECTED, STATE_INACCESSIBLE):
        action = "keep_reference_no_action"
    elif download_state in (DOWNLOAD_IN_PROGRESS, DOWNLOAD_INTERRUPTED):
        action = "keep_reference_no_action"
    elif file_state == STATE_CORRUPT:
        action = "explicit_repair_only" if explicit_request else "keep_reference_no_action"
    elif file_state == STATE_MISSING:
        action = ("download_to_unique_temp_then_atomic_replace" if explicit_request
                  else "keep_reference_no_action")
    else:
        action = download_action(file_state or STATE_UNVERIFIED, explicit_request=explicit_request)
    return {
        "metadata_available": metadata_available,
        "metadata_state": STATE_METADATA_AVAILABLE if metadata_available else STATE_METADATA_MISSING,
        "link_available": link_available,
        "link_state": STATE_LINK_AVAILABLE if link_available else "link_missing",
        "download_state": download_state,
        "file_state": file_state,
        "storage_connected": bool(storage_connected),
        "keep_reference": True,
        "auto_redownload": False,
        "action": action,
    }


def download_action(state: str, *, explicit_request: bool = False,
                    already_present: bool = False) -> str:
    """Decide what a download manager may do for a catalog media state.

    A valid file is never re-downloaded. A disconnected or temporarily
    inaccessible file keeps its reference; no automatic replace or delete.
    """
    if state in (STATE_VERIFIED, STATE_UNVERIFIED) or already_present:
        return "keep_valid_no_download"
    if state in (STATE_DISCONNECTED, STATE_INACCESSIBLE):
        return "keep_reference_no_action"
    if state == STATE_CORRUPT:
        return "explicit_repair_only" if explicit_request else "keep_reference_no_action"
    if state == STATE_MISSING:
        if explicit_request:
            return "download_to_unique_temp_then_atomic_replace"
        return "keep_reference_no_action"
    return "keep_reference_no_action"


def run_locked_download(destination: Path | str,
                        download: Callable[[Path], Any],
                        *, is_valid: Callable[[Path], bool] | None = None) -> dict[str, Any]:
    """Run one download under a per-destination lock; skip if valid file exists.

    ``download`` receives a unique temporary path in the destination folder.
    The destination is atomically replaced only after validation succeeds.
    """
    from .integrity import atomic_replace, safe_unlink, unique_temp_path

    dest = Path(destination)
    validator = is_valid or (lambda p: p.exists() and p.stat().st_size > 0)
    with destination_lock(dest):
        if dest.exists() and validator(dest):
            return {"downloaded": False, "state": STATE_VERIFIED,
                    "download_state": DOWNLOAD_NOT_STARTED, "already_present": True,
                    "keep_reference": True, "auto_redownload": False, "path": str(dest)}
        temp = unique_temp_path(dest.parent, prefix="catalog-dl-")
        try:
            download(temp)
            if not temp.exists() or not validator(temp):
                safe_unlink(temp)
                return {"downloaded": False, "state": STATE_CORRUPT,
                        "download_state": DOWNLOAD_FAILED, "keep_reference": True,
                        "auto_redownload": False, "path": str(dest)}
            atomic_replace(temp, dest)
            return {"downloaded": True, "state": STATE_VERIFIED,
                    "download_state": DOWNLOAD_COMPLETED, "keep_reference": True,
                    "auto_redownload": False, "path": str(dest)}
        except Exception as exc:
            safe_unlink(temp)
            transient = isinstance(exc, (FileReplacementError, PermissionError)) or (
                getattr(exc, "winerror", None) in (5, 32, 33)
                or getattr(exc, "errno", None) in (13, 16, 26))
            if transient:
                state = STATE_INACCESSIBLE
                if not dest.exists():
                    state = STATE_INACCESSIBLE  # destination locked/denied, not confirmed missing
            elif dest.exists():
                state = STATE_CORRUPT
            else:
                state = STATE_MISSING
            return {"downloaded": False, "state": state,
                    "download_state": DOWNLOAD_FAILED,
                    "keep_reference": True, "auto_redownload": False,
                    "path": str(dest), "error": str(exc)}
