"""Season sidecar cleanup: dry-run planning, apply with backup, idempotency."""

from __future__ import annotations

from scripts import cleanup_season_sidecars as cleanup


def _write(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(path.name, encoding="utf-8")


def test_plan_moves_first_season_and_deletes_duplicates(tmp_path):
    show = tmp_path / "Show (2020)"
    s1 = show / "Season 01"
    s2 = show / "Season 02"
    for season in (s1, s2):
        _write(season / "metadata.json")
        _write(season / "tvshow.nfo")
    _write(tmp_path / "Movie (2024)" / "metadata.json")

    plan = cleanup.build_plan(tmp_path)
    assert len(plan) == 4
    assert [entry["action"] for entry in plan].count("move") == 2
    assert [entry["action"] for entry in plan].count("delete") == 2

    backup = tmp_path.parent / f"{tmp_path.name}-backup"
    report = cleanup.apply_plan(plan, backup, tmp_path / "manifest.json")
    assert report["applied"] == 4
    assert (show / "metadata.json").is_file()
    assert (show / "tvshow.nfo").is_file()
    assert not (s1 / "metadata.json").exists()
    assert not (s2 / "tvshow.nfo").exists()
    assert cleanup.build_plan(tmp_path) == []
    assert (tmp_path / "manifest.json").is_file()
    assert len(list(backup.rglob("metadata.json"))) == 2
    assert len(list(backup.rglob("tvshow.nfo"))) == 2


def test_dry_run_main_does_not_modify(tmp_path):
    season = tmp_path / "Show" / "Season 01"
    _write(season / "tvshow.nfo")
    rc = cleanup.main(["--root", str(tmp_path)])
    assert rc == 0
    assert (season / "tvshow.nfo").is_file()
    assert not (tmp_path / "Show" / "tvshow.nfo").exists()


def test_rewrite_series_metadata_uses_series_root(tmp_path):
    import json

    season = tmp_path / "Show (2020)" / "Season 01"
    source = season / "metadata.json"
    source.parent.mkdir(parents=True)
    source.write_text(
        json.dumps(
            {
                "title": "Show",
                "organization": {
                    "folderPath": str(season),
                    "videoFiles": ["episode01.mkv"],
                    "primaryVideoFile": "episode01.mkv",
                },
            }
        ),
        encoding="utf-8",
    )
    target = tmp_path / "Show (2020)" / "metadata.json"
    cleanup.rewrite_series_metadata(source, target)
    assert not source.exists()
    data = json.loads(target.read_text(encoding="utf-8"))
    assert data["organization"]["folderPath"] == str(target.parent)
    assert data["organization"]["videoFiles"] == ["Season 01/episode01.mkv"]
    assert data["organization"]["primaryVideoFile"] == "Season 01/episode01.mkv"
