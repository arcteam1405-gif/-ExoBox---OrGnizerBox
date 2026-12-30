"""Move season-level sidecars (`metadata.json` / `tvshow.nfo`) to the series root.

Dry-run by default. With `--apply` it first copies every affected sidecar into a
backup directory and writes a manifest JSON, then moves the first copy to the
series root and removes duplicates from the remaining season folders.

Usage:
    python scripts/cleanup_season_sidecars.py --root "D:\\DOWNBOX"
    python scripts/cleanup_season_sidecars.py --root "D:\\DOWNBOX" --apply \
        --backup-dir "D:\\DOWNBOX-sidecars-backup" \
        --manifest docs/qa/season-sidecar-cleanup.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import sys
from datetime import datetime, timezone
from pathlib import Path

SIDECAR_FILES = ("metadata.json", "tvshow.nfo")
SEASON_DIR_RE = re.compile(r"^\s*season\s+\d{1,3}\s*$", re.IGNORECASE)


def is_season_dir(path: Path) -> bool:
    return path.is_dir() and bool(SEASON_DIR_RE.match(path.name))


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def build_plan(root: Path) -> list[dict[str, str]]:
    """Return ordered entries: first season copy per sidecar moves to root."""
    entries: list[dict[str, str]] = []
    seen_targets: set[Path] = set()
    for directory, _subdirs, _files in sorted(os.walk(root)):
        path = Path(directory)
        if not is_season_dir(path):
            continue
        for name in SIDECAR_FILES:
            source = path / name
            if not source.is_file():
                continue
            target = path.parent / name
            if target in seen_targets or target.exists():
                action = "delete"
            else:
                action = "move"
                seen_targets.add(target)
            entries.append(
                {
                    "seasonDir": str(path),
                    "source": str(source),
                    "target": str(target),
                    "action": action,
                }
            )
    return entries


def leftover_sidecars(root: Path) -> list[str]:
    return [
        entry["source"]
        for entry in build_plan(root)
        if entry["action"] in {"move", "delete"}
    ]


def rewrite_series_metadata(source: Path, target: Path) -> None:
    """Move a season metadata file to the series root with root-relative paths."""
    try:
        data = json.loads(source.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        shutil.move(str(source), str(target))
        return
    organization = data.get("organization")
    if isinstance(organization, dict):
        organization["folderPath"] = str(target.parent)
        season = source.parent.name
        videos = organization.get("videoFiles")
        if isinstance(videos, list):
            organization["videoFiles"] = [
                video if str(video).startswith(f"{season}/") else f"{season}/{video}"
                for video in videos
            ]
        primary = organization.get("primaryVideoFile")
        if isinstance(primary, str) and primary and not primary.startswith(f"{season}/"):
            organization["primaryVideoFile"] = f"{season}/{primary}"
    target.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    source.unlink()


def apply_plan(
    plan: list[dict[str, str]],
    backup_dir: Path,
    manifest_path: Path | None,
) -> dict:
    backup_dir.mkdir(parents=True, exist_ok=True)
    backup_records: list[dict[str, str]] = []
    for entry in plan:
        source = Path(entry["source"])
        relative = Path(*source.parts[1:]) if source.anchor else source
        backup_target = backup_dir / relative
        backup_target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, backup_target)
        backup_records.append(
            {
                **entry,
                "backup": str(backup_target),
                "sha256": sha256_file(source),
            }
        )

    applied = 0
    for entry in plan:
        source = Path(entry["source"])
        target = Path(entry["target"])
        if entry["action"] == "move":
            target.parent.mkdir(parents=True, exist_ok=True)
            if source.name == "metadata.json":
                rewrite_series_metadata(source, target)
            else:
                shutil.move(str(source), str(target))
        else:
            source.unlink()
        applied += 1

    report = {
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "applied": applied,
        "entries": backup_records,
    }
    if manifest_path is not None:
        manifest_path.parent.mkdir(parents=True, exist_ok=True)
        manifest_path.write_text(
            json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
        )
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True, help="Media archive root to inspect")
    parser.add_argument("--apply", action="store_true", help="Apply changes (default: dry-run)")
    parser.add_argument("--backup-dir", default="", help="Directory for sidecar backups")
    parser.add_argument("--manifest", default="", help="Where to write the JSON manifest")
    args = parser.parse_args(argv)

    root = Path(args.root)
    if not root.is_dir():
        print(f"root not found: {root}", file=sys.stderr)
        return 2
    plan = build_plan(root)
    moves = sum(1 for entry in plan if entry["action"] == "move")
    deletes = sum(1 for entry in plan if entry["action"] == "delete")
    print(
        f"planned: {len(plan)} files ({moves} move to series root, {deletes} duplicate deletes)"
    )
    for entry in plan[:10]:
        print(f"  {entry['action']:6} {entry['source']} -> {entry['target']}")
    if len(plan) > 10:
        print(f"  ... and {len(plan) - 10} more")
    if not args.apply:
        print("dry-run: nothing changed (pass --apply to execute)")
        return 0

    stamp = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
    backup_dir = Path(args.backup_dir) if args.backup_dir else root.parent / f"sidecars-backup-{stamp}"
    manifest = Path(args.manifest) if args.manifest else None
    report = apply_plan(plan, backup_dir, manifest)
    remaining = leftover_sidecars(root)
    print(f"applied: {report['applied']} files; backup: {backup_dir}")
    if remaining:
        print(f"still present inside season dirs: {len(remaining)}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
