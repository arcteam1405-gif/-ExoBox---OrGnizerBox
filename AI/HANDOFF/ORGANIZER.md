# Organizer update · Astra · 2026-12-28

See [offline completion](OFFLINE_ENRICHMENT.md) for the current import and repair workflow and [data map](../DATA_MAP.md) for catalog selection. The former Freebuff record below describes the preserved baseline.

# EXOBOX ORGANIZER — Astra Handoff Stabilization (Freebuff)

Version: 1.2.1. Branch: `codex/organizer-intelligence`. Windows local, GNU target
`x86_64-pc-windows-gnu`. No production database or real archive was opened.

## 1. Original Astra state

- Worktree: `G:\ExoBox\exobox apps 2\orgnizerbox`
- Branch: `codex/organizer-intelligence`
- HEAD: `12e9244e55525ac771be2e1ff63e5a2512f010cf` (Guard transfer publication, persist rename evidence and validate subtitle previews)
- Base branch commit: `d35d9c04458db55dbbf1b62da810dfd139bcf585`
- Windows LAB safety commit: `bbe0f156c4a5a53d0f4a3dd7a089c624b2e41f23`
- Astra evidence confirmed: `SCHEMA_VERSION = 6`, `episode_numbers_json`, `episode_date`,
  `enqueue_previewed`, `publish_new`, `recognitionBand`, all requested
  `intelligence_*` tests, and standalone `recognition_benchmark.rs`.
- Uncommitted Astra work: 33 modified files + 1 untracked
  `src-tauri/src/commands/organizer/recognition_benchmark.rs`.
- Interruption patch (Phase B): `series.rs` season-zero change WAS applied;
  `drives.rs` `.filter(|value| *value > 0)` was NOT applied; benchmark doc header
  was NOT corrected.

Recovery snapshot (verified, bundle `git bundle verify` okay):
`G:\EXOBOX-LAB\recovery\astra-handoff\20261227-190708\`
(branch/HEAD, refs, all-ref bundle, binary-safe unstaged patch, untracked copy,
inventory, SHA-256 list, vibe-changes bundle). Secrets scan: no credentials found.

## 2. Commits

| Commit | Meaning |
|---|---|
| `fa6895c` | `chore(organizer): preserve Astra recognition and reliability work before stabilization` (Astra work only) |
| `dac3577` | `fix(database): complete schema v6 migration for legacy and existing libraries` |
| `4a86a3b` | `test(data): isolate volume identity mismatch from catalog discovery` |
| `b3c9dc2` | `fix(organizer): preserve season zero folders, high episode numbers and verify two-drive grouping` |
| docs commit | this document |

## 3. Freebuff changes

- `src-tauri/src/db/mod.rs`: `ensure_existing_f2m_columns` adds missing legacy
  `f2m_items` columns before `002_film2media.sql`. Fixes real failure: a bare
  legacy scraper-only database failed with `no such column: year`.
- `src-tauri/src/storage_tests.rs`: new isolated tests for schema 5→6, 4→6,
  schema 6 with missing optional columns (repaired), schema 6 with missing
  required column (rejected, file unchanged), legacy scraper-only upgrade.
  Checks real field values, cast, seasons, transfer queue rows, integrity and FK.
- `src-tauri/src/commands/data_manager.rs`: `volume_identity_mismatch_blocks_catalog_use`
  now saves settings explicitly, because a source checkout exposes a discoverable
  project catalog. The assertion (mismatch blocks binding) is unchanged.
- `src-tauri/src/commands/drives.rs`: destination folder keeps `Season 00`
  (`0..=99`); negative/out-of-range seasons invent no folder.
- `src-tauri/src/commands/organizer/series.rs`: transfer gate allows season 0,
  blocks season outside `0..=99`, blocks only negative episode numbers (no small
  upper cap), still blocks missing episode.
- `src-tauri/src/commands/organizer/normalize.rs`: explicit episode bound raised
  from 999 to `EPISODE_MAX = 9999`; absolute anime numbering accepts non-year
  numbers up to 9999. Bare unlabelled numbers stay `1..=99`.
- `src-tauri/src/commands/organizer/recognition_benchmark.rs`: standalone doc
  fixed; added `handoff_movies_series_persian_and_edges` (required movies,
  series, Persian, season zero, folders, numeric titles, anime absolute, >999,
  date-based, adaptations, missing year, non-video/audio containers).
- `src-tauri/src/commands/organizer.rs`: destination-plan test covers Season 00;
  new integration test `handoff_two_drive_series_grouping_is_stable_across_rescans`
  (two drives, 4 videos + subtitle, 10 rescans alternating order, DB reopen,
  missing drive, reconnect).

## 4. Verified test results

| Check | Result |
|---|---|
| Serial Rust `--lib -- --test-threads=1` | PASSED 318 passed, 0 failed |
| Parallel Rust `--lib` | PASSED 318 passed, 0 failed |
| TransferEngine `cargo test` | PASSED 5 unit + 30 scenarios, 0 failed |
| Recognition benchmark (standalone rustc) | PASSED 16 tests: 1048 labeled, 13 holdout, new handoff cases; 100k synthetic ≈ 5.2 s |
| Python `pytest catalog_scraper/tests -q` | PASSED 289 passed |
| TS scripts (7 organizer/library-health) | PASSED 68 checks |
| `npm run lint` (`tsc --noEmit`) | PASSED |
| `npm run build:web` | PASSED |
| Initial failure in this session | `volume_identity_mismatch_blocks_catalog_use` (test isolation), now PASS |
| Migration test failure found and fixed | `legacy_scraper_only_database_is_upgraded_to_v6`, now PASS |

Logs: `G:\EXOBOX-LAB\logs\freebuff-*.log`.

## 5. Windows installer

PASSED. `npx tauri build --target x86_64-pc-windows-gnu --bundles nsis,msi`
exited 0 (release build 14m45s, 2 bundles). See section 7.
Native GUI smoke test: NOT_RUN.

## 6. Not verified / remaining

- Native GUI smoke test: NOT_RUN (WebView2 profile isolation not guaranteed;
  data isolation exists via `EXOBOX_DEBUG_ROOT` only).
- Real hardware tests (USB unplug, drive-letter change): NOT_RUN.
- Installer not installed over the production app.
- `Specials` folder name is not parsed as season 0 (explicit `Season 00`/`S00`
  are supported).
- Parser absolute anime numbers are capped at 9999.
- Frontend grouping is verified by TS checks and Rust persistence tests, not by
  a running Tauri window.
- Season 0 folder naming is `Season 00` (no separate "Specials" label).

## 7. Build artifacts

Directory: `G:\EXOBOX-LAB\builds\organizer-astra-stabilized\20261227-201526\`

| File | Bytes | SHA-256 |
|---|---|---|
| `EXOBOX-Setup-windows-x64.exe` (NSIS) | 10,074,189 | `e529c7dac8197557f64818183a53d1aa17c0b74d2db15782039cfe3069fe9c43` |
| `EXOBOX-Setup-windows-x64.msi` | 11,608,064 | `7a24dadd0ce1e2806aac1d8d3c25fcf84c7543d981efc7a53ad6e8b5234cc474` |

Also: `SHA256SUMS.txt`, `BUILD_METADATA.txt`, `BUILD_LOG.txt`.
Installer was not installed. The app was not run against real AppData.

## 8. Next action for Astra

Review the three Freebuff commits, then run native GUI smoke testing with an
isolated AppData + WebView2 profile, and decide whether `Specials` folders should
map to season 0.
