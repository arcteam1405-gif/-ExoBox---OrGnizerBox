# Central integration and real catalog recovery · 1.2.1

Version: 1.2.1. Branch: `agent/windows/catalog-recovery`, based on
`integration` at `823e35177fa9b6bad2aa8952d86d3f48af10b0e1` (Astra offline-first
Organizer). Shared baseline: `agent/web/organizer-media-fixes` at `fe988b6`.

## How the real state was measured (read-only)

1. The installed 1.2.1 app (running exe build `394cce1`, same code as
   `823e351`) stores its settings in the app data folder. `settings.json` has
   `storage_dir` on the archive volume and a `storage_volume_id` matching that
   volume. That path is the single authoritative catalog. This document keeps
   only the method; private paths stay out of public docs.
2. SQLite Online Backup API copied both databases to point-in-time snapshot
   files under `EXOBOX-LAB/datasets/catalog-recovery/` while the app and the
   catalog scraper were running. Source files were not opened for writing.
   `PRAGMA integrity_check` returned `ok`; `foreign_key_check` returned no rows.
3. Library schema 6: `media_items` has 1,433 rows, but the active library shows
   271 rows. `library_health_records.active_in_library = 0` hides the rows whose
   files are missing; that matches the screenshots (258 movie, 10 series,
   2 animation movie, 1 other). Hidden rows stay in the database and are only
   returned by `load_library_archive`.
4. Catalog snapshot: 16,291 titles (12,906 movie, 3,385 series; 828 animation
   entries: 579 animation movie, 249 animation series), 9,676 IMDb IDs,
   1,563 TMDb IDs, 44,313 asset rows (poster/banner only). Trailers live in the
   `trailers` table: 14,043 rows, 6,171 `ok` with a path, 5 `pending` with a
   path, 38 oversize, 130 failed, 7,474 pending, 80 downloading, 122 external
   only, 28 none. `media/posters` has 16,269 files, `media/banners` 16,265,
   `media/trailers` 6,253 files (about 51.6 GB).

## Root causes found

| Symptom | Cause |
|---|---|
| Cards show no poster while the catalog has local poster files | Completeness checked only `posterUrl` and `trailerUrl`; it ignored `mediaFiles.posterPath` and `trailerPath`. 236 of 271 active rows have an empty `poster_url`, while 169 active rows have an available local poster path. |
| Trailer button hidden, modal/preview cannot play local clips | The button required `trailerUrl`; modal and preview handled URLs only. Only 1 active row has a local `trailer_path`, while the catalog has 6,213 valid trailer files. |
| Animation films (Cars, Cars 2, Cars 3, Croods) stay `movie` | Library rows have `media_type='movie'`, `animation_format=NULL`, no TMDb ID. Backfill reclassified animation only with an explicit ID match. Catalog records are `is_animation=1`, `animation_type=animation_movie`, with local poster/banner; trailers are pending. |
| Duplicate cards for one file (Bird Box, Mutiny, ...) | Several `media_items` rows (`org-*`, `inbox-*`, legacy id=path) point to the same physical file. The library shows each row as a separate version. |
| Broken/old rows never repaired from catalog | Old library rows were never backfilled from the catalog; invalid local paths were not treated as missing. |

## Changes in this branch

- **Unified media state** (`src/utils/mediaState.ts`): `local_available`,
  `remote_available`, `missing`, `offline_volume`, `invalid_file`,
  `permission_denied`, `invalid_path`, `unknown`. Used by completeness, grid,
  preview, trailer modal and details. A broken local path is not "available";
  a remote URL can still satisfy completeness.
- **Backend state contract**: `MediaFileMeta.poster_state` and `trailer_state`
  (snake_case in Rust, camelCase in TS); `media::local_asset_state` and
  `drive_is_offline`; `allow_library_artwork` annotates states and grants the
  asset scope only for existing files inside the catalog or registered roots.
- **Local artwork/trailer playback**: `localVideoSource` converts a valid local
  trailer only in the desktop runtime. Grid shows the trailer action for a
  local trailer; modal and preview prefer local video; preview offers yt-dlp
  download and TMDb search. `load_trailer_path` scans trailer files under
  `<catalog>/media/trailers/<title_id>*` after DB rows and validates video
  files.
- **Multi-version handling**: duplicate rows for the same normalized physical
  path count once; poster/backdrop fall back to another valid version; version
  labels include folder context; cards use the preferred version. Real
  physical versions stay separate.
- **Read-only catalog enrichment**: `backfill::enrich_library_view` fills empty
  or invalid poster/banner/trailer paths from the catalog and aligns catalog
  animation classification in memory for the library view. It never writes the
  database. `resolve_playback_sources` enriches a copy and verifies each
  catalog trailer candidate through the probe cache before using it.
- **Safe backfill**: unique matches by `series_id`/TMDb/IMDb or by normalized
  title + year + movie/series kind may now fill poster/banner/trailer and align
  animation kind (`movie` stays a movie work, `series` stays a series). It
  still never deletes or merges rows, backs up with `VACUUM INTO` before write,
  and `dry_run` writes nothing. Broken local poster/backdrop/trailer paths can
  be replaced.
- **Duplicate dry-run/merge tool**: `scripts/library-merge-dryrun.ts` groups
  rows by normalized physical path, reports same-title different-file groups as
  real versions, and keeps the survivor ID. `--apply` needs
  `--confirm-apply` and a lab path; production paths are refused.
- **Tests**: `scripts/local-media-ui-test.ts` (13 checks) covers completeness
  with local poster/trailer, broken/offline states, grid trailer action, local
  modal source, preview wiring, multi-version poster fallback, duplicate
  collapse, path-context version labels and retry behavior.
- **CI**: `.github/workflows/integration-checks.yml` runs read-only checks on
  `integration` pushes and pull requests into `integration`. It has
  `contents: read`, no release step and no write scope.

## Evidence (lab only; production was never written)

See `roadmap/2026-12-28-windows-01-catalog-recovery.md` and the private lab
reports under `EXOBOX-LAB/datasets/catalog-recovery/` for exact command output.
Summary: duplicate dry-run found 93 groups / 113 duplicate rows / 42 same-title
multi-version groups; applying the merge to a lab copy removed 113 rows (1,433
to 1,320) with `integrity ok` and zero remaining duplicate path groups. Backfill
dry-run and applied lab copy results are in `lab-backfill-report.json` and
`lab-backfill-applied.json`: 77 backfill rows (18 by ID, 59 by title/year), all
animation `media_type`/`animation_format` alignment; active-view animation
classification 3 -> 58; dry-run DB hash unchanged; applied lab copy
`integrity_check = ok` with a verified backup and 0 proposed changes on the
second plan.

## Limits

- No native WebView/GUI click was observed on the lab profile; rendering and
  interaction are covered by SSR/static tests and Rust tests, not a screenshot.
- Real unplug/permission/drive-letter hardware tests were not run.
- The external patch `EXOBOX-local-media-823e351.patch` and the original
  `scripts/local-media-ui-test.ts` were not present on disk, so their SHA-256
  could not be verified. Parity was implemented manually and tested with a new
  script of the same name.
- Production databases and media files were only read (snapshots/metadata) and
  were not modified.
