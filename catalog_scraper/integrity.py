"""Integrity helpers for media files, atomic replacement and lock retries."""

from __future__ import annotations

import contextlib
import os
import stat
import tempfile
import threading
import time
import uuid
from pathlib import Path
from typing import Iterator

_LOCK_GUARD = threading.Lock()
_LOCKS: dict[str, threading.RLock] = {}


class FileReplacementError(RuntimeError):
    """Replacing a destination file failed after bounded retries."""


def destination_lock(path: Path) -> contextlib.AbstractContextManager:
    """Serialize work on one destination path inside this process."""
    key = str(Path(path).resolve()).lower()
    with _LOCK_GUARD:
        lock = _LOCKS.get(key)
        if lock is None:
            lock = threading.RLock()
            _LOCKS[key] = lock
    return lock


def unique_temp_path(directory: Path | str | None = None, *, prefix: str = "catalog-",
                     suffix: str = ".tmp") -> Path:
    """Create a unique temporary path; the file itself is not left behind."""
    target_dir = Path(directory) if directory else Path(tempfile.gettempdir())
    target_dir.mkdir(parents=True, exist_ok=True)
    handle, name = tempfile.mkstemp(prefix=f"{prefix}{uuid.uuid4().hex[:10]}-", suffix=suffix,
                                    dir=str(target_dir))
    os.close(handle)
    path = Path(name)
    try:
        path.unlink()
    except OSError:
        pass
    return path


def safe_unlink(path: Path, logger=None) -> bool:
    """Remove a file; report failure without masking the original error."""
    try:
        Path(path).unlink(missing_ok=True)
        return True
    except OSError as exc:
        if logger is not None:
            logger.warning("cleanup failed for %s: %s", path, exc)
        return False


def atomic_replace(source: Path, destination: Path, *, retries: int = 5,
                   delay: float = 0.08) -> None:
    """Replace destination with source, retrying transient Windows locks."""
    source = Path(source)
    destination = Path(destination)
    destination.parent.mkdir(parents=True, exist_ok=True)
    last_error: OSError | None = None
    for attempt in range(max(1, int(retries))):
        try:
            os.replace(source, destination)
            return
        except OSError as exc:
            last_error = exc
            winerror = getattr(exc, "winerror", None)
            transient = isinstance(exc, PermissionError) or winerror in (5, 32, 33) or (
                getattr(exc, "errno", None) in (13, 16, 26))
            if not transient or attempt >= retries - 1:
                break
            time.sleep(delay * (attempt + 1))
    raise FileReplacementError(
        f"could not replace {destination} (WinError {getattr(last_error, 'winerror', None)}): "
        f"{last_error}"
    ) from last_error


_ENGINE_LOCKS: set[str] = set()


class EngineLock:
    """Handle for an acquired single-engine lock."""

    def __init__(self, handle, key: str) -> None:
        self.handle = handle
        self.key = key


def acquire_engine_lock(state_dir: Path, name: str = "engine.lock"):
    """Take an exclusive, non-blocking lock for one catalog engine per state dir.

    Returns an :class:`EngineLock` on success, or ``None`` when another engine
    is already running. The OS releases the lock if the process dies, so a crash
    never leaves a permanent lock behind.
    """
    state_dir = Path(state_dir)
    state_dir.mkdir(parents=True, exist_ok=True)
    path = state_dir / name
    key = str(path.resolve()).lower()
    with _LOCK_GUARD:
        if key in _ENGINE_LOCKS:
            return None
        _ENGINE_LOCKS.add(key)
    handle = open(path, "a+", encoding="utf-8")
    try:
        if os.name == "nt":
            import msvcrt

            handle.seek(0)
            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl

            fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        handle.close()
        with _LOCK_GUARD:
            _ENGINE_LOCKS.discard(key)
        return None
    try:
        handle.seek(0)
        handle.truncate()
        handle.write(str(os.getpid()))
        handle.flush()
    except OSError:
        pass
    return EngineLock(handle, key)


def release_engine_lock(lock) -> None:
    """Release a lock returned by :func:`acquire_engine_lock`."""
    if lock is None:
        return
    handle = getattr(lock, "handle", None)
    if handle is not None:
        try:
            if os.name == "nt":
                import msvcrt

                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
            else:
                import fcntl

                fcntl.flock(handle.fileno(), fcntl.LOCK_UN)
        except OSError:
            pass
        finally:
            try:
                handle.close()
            except OSError:
                pass
    key = getattr(lock, "key", "")
    if key:
        with _LOCK_GUARD:
            _ENGINE_LOCKS.discard(key)


def is_runtime_temp(path: Path) -> bool:
    try:
        return stat.S_ISREG(path.stat().st_mode)
    except OSError:
        return False
