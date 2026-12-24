# EXOBOX 1.2.0 — Phase 1 Report: Central Data Manager

Date: 2026-12-24 · Branch: `feature/storage-completion` · App version: `1.2.0`
Start commit (after fetching remote): `152f4f3` (fast-forwarded 6 commits from `origin`).
`main` untouched (`9e490bf`).

## 1. Phase name

Phase 1 — Central Catalog and Data Management (EXOBOX Data Manager).

Status: **IMPLEMENTED / TESTED (automated)**. Windows GUI and installer verification: **NOT VERIFIED** in this session.

## 2. Problems discovered (audit of the starting `152f4f3`)

| # | Problem | Root cause | Risk |
|---|---|---|---|
| 1 | Configured storage drive missing (offline) silently fell back to the app folder or the project `catalog/` (5-title sample) | `organizer::resolve_catalog_dir` returned the first existing DB among configured → app default → project | Organizer could identify files against the wrong (sample) catalog; user sees a different catalog after a drive letter disappears |
| 2 | Drive letter was the only memory of the catalog location | `settings.json` stored only `storage_dir`; no stable volume identity | Same letter re-mounted to another disk could point to the wrong catalog |
| 3 | No integrity check, no catalog backup workflow, no clear storage status in Organizer | Not implemented | Corrupt catalog or missing backup before maintenance |
| 4 | A missing catalog was reported only as "پایگاه‌داده هنوز ساخته نشده" with no distinction between missing/invalid/offline | Single `exists` flag | User could not tell "drive unplugged" from "empty catalog" |
| 5 | The old `catalog_set_storage_dir` command copies/moves catalog files and can create target folders | Legacy catalog screen behavior (left unchanged) | Not used by the new Data Manager; Organizer never calls it |

### Current execution path audited

- Organizer commands → `catalog_read_location` → `data_manager::resolve_catalog` → `open_catalog_ro` (read-only) → SQLite catalog.
- `lib.rs::initialize` → `resolve_catalog_dir` for the asset protocol scope (same resolution).
- Library DB stays separate in `%APPDATA%\com.cinematec.organizer\cinematec.db` (`media_items`).
- Real catalog found on this machine at `D:\DOWNBOX\data\catalog.sqlite3` (452 MB, configured `storage_dir`), sample catalog at project `catalog/` (5 titles). No catalog was modified.

## 3. Root causes (fixed)

- Fallback replaced by an explicit location resolution with states: `ok` / `missing` / `offline` / `volume_mismatch`.
- Configured storage directory is authoritative. When its volume root is missing, the result is `offline`; when the stable volume id differs from the saved one, the result is `volume_mismatch`. Both stop catalog reads instead of switching catalogs.
- New stable volume identity (`storage_volume_id` in `settings.json`) uses the existing `disk_identity::probe_root` (`vol:<guid>` / `serial:<hex>`), not only the drive letter.
- Read-only catalog access is enforced for status, integrity, selection and backup. No `catalog.sqlite3` is ever created by these functions.
- Backup uses `VACUUM INTO` on a read-only connection into a new file under `Backups/`, then `PRAGMA quick_check` on the copy. The source file is byte-identical before/after (tested).

## 4. Files changed

| File | Change |
|---|---|
| `src-tauri/src/commands/data_manager.rs` | New module: resolution, status, integrity check, directory selection, volume binding, verified backup, 8 unit tests |
| `src-tauri/src/commands/settings.rs` | Additive field `storage_volume_id` (serde default, backward compatible) |
| `src-tauri/src/commands/mod.rs` | `pub mod data_manager` |
| `src-tauri/src/lib.rs` | Register 6 commands |
| `src-tauri/src/commands/organizer.rs` | `resolve_catalog_dir` delegates to Data Manager; catalog-reading commands refuse to read when not `ok` (unavailable/empty response with Persian message) |
| `src/lib/desktop/types.ts` | `DataManagerStatus`, `CatalogBackupResult` |
| `src/lib/desktop/api.ts` | `getDataManagerStatus`, `checkCatalogIntegrity`, `selectCatalogDataDir`, `pickCatalogDataDir`, `bindCatalogVolume`, `backupCatalogDatabase` |
| `src/components/OrganizerWorkspace.tsx` | "مدیریت داده مرکزی" panel on Dashboard: state badge, path, schema, titles, integrity, volume id, free space, and 4 actions |

## 5. Backend changes

New Tauri commands (registered in `lib.rs`):

- `data_manager_status` — status without heavy checks.
- `data_manager_check_integrity` — adds `PRAGMA quick_check` (read-only).
- `data_manager_select_catalog_dir` — accepts a folder containing `catalog.sqlite3` (or `Catalog/`), validates SQLite header + `titles` table + `quick_check`, then saves `storage_dir` and `storage_volume_id`. Rejects missing/invalid folders with an error and creates nothing.
- `data_manager_pick_catalog_dir` — Windows folder dialog wrapper for the above.
- `data_manager_bind_volume` — records the stable volume id of the current valid catalog drive.
- `data_manager_backup_catalog` — verified backup copy in `<catalog_dir>/Backups/`.

Organizer guards: `organizer_catalog_info`, `organizer_identify_media`, `organizer_identify_batch`, `organizer_catalog_search`, `organizer_catalog_title` now return an "unavailable" result/message when the catalog location is `offline`, `missing`, `volume_mismatch` or `invalid`.

## 6. Frontend changes

Organizer Dashboard now shows a "مدیریت داده مرکزی" card with:

- state badge (متصل / درایو آفلاین / درایو اشتباه / پیدا نشد / نامعتبر)
- authoritative path, source (configured/app-default/discovered), titles, schema version, integrity result (بررسی نشده unless checked), volume connected state, current and saved volume id, free space, backups/library paths
- buttons: انتخاب پوشه داده، بررسی یکپارچگی، پشتیبان‌گیری کاتالوگ، ثبت هویت درایو (when not bound).

## 7. Database changes

None. No migration, no schema change, no write to `catalog.sqlite3` or `cinematec.db` by this phase.

## 8. Tests added

`src-tauri/src/commands/data_manager.rs` (8 tests, temporary directories only):

1. `volume_root_extracts_drive_or_root`
2. `configured_path_is_authoritative_and_never_falls_back`
3. `status_reports_valid_catalog_and_integrity_without_writes`
4. `unconfigured_detects_app_default_catalog`
5. `garbage_catalog_is_invalid_and_not_rewritten`
6. `select_catalog_rejects_missing_and_invalid_without_creating`
7. `backup_catalog_creates_verified_copy_and_keeps_source`
8. `volume_identity_mismatch_blocks_catalog_use`

## 9. Tests passed / failed

- `cargo test --manifest-path src-tauri/Cargo.toml data_manager` → see "Checks" below.
- `cargo test --manifest-path src-tauri/Cargo.toml organizer` → 38 passed, 0 failed.
- `npx tsc --noEmit` → exit 0.
- `npm run build:web` → exit 0.

## 10. Checks

| Check | Result |
|---|---|
| `cargo test data_manager` | 8 passed, 0 failed (exit 0) |
| `cargo test organizer` | 38 passed, 0 failed (exit 0) |
| `npx tsc --noEmit` | exit 0 |
| `npm run build:web` | exit 0 (existing chunk-size note only) |
| Windows NSIS/MSI installer | NOT rebuilt in this session; source passes tests. GitHub `windows-release` workflow builds on push. |
| GUI / isolated install / real archive | NOT VERIFIED |

## 11. Git commit / push status

Commit `7ebf4fa28956be6793acd9bc4ddc9a64e85edf8c` on `feature/storage-completion`, pushed with fast-forward (ordinary push, no force). `main` unchanged at `9e490bf`.

## 12. Remaining risks

- `volume_mismatch` only triggers when a saved `storage_volume_id` exists. Existing installations (including the current shop PC) have none until the user clicks "ثبت هویت درایو" or re-selects the data folder once. Until then only `offline`/`missing` protect against drive-letter reuse.
- Integrity check (`quick_check`) on a large catalog (452 MB) can take noticeable time; it runs only on explicit request.
- Catalog backup copies the whole SQLite file (hundreds of MB); it is a manual action and keeps every backup (no retention policy for catalog backups yet).
- Legacy catalog screen (`catalog_set_storage_dir` / `catalog_pick_storage_dir`) still has its own copy/move behavior and does not update `storage_volume_id`.
- Organizer UI panel was type-checked and built, not viewed in a running Windows GUI.

## 13. Next phase

Phase 2 — Library scanner and media inventory: incremental scan state (file size/mtime cache, volume availability, scan history), real progress metrics (discovered/processed/remaining/speed/current directory), and continuing the remaining phases.

## Phase report status table

| Phase | Status |
|---|---|
| 0 — Audit / baseline | IMPLEMENTED (this report) |
| 1 — Central catalog & data management | TESTED (automated, local Windows) |
| 2–16 | NOT STARTED in this session (prior partial work from commits `4c508b9`..`152f4f3` and `8ddfa17` remains as reported in `ORGANIZER-SERIES-INTELLIGENCE-REPORT.md` and `STORAGE-1.2.0.md`) |
