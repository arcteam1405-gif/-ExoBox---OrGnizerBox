# EXOBOX 1.2.0 — Phase 1 Report: Central Data Manager (Hardened)

Date: 2026-12-24 · Branch: `feature/storage-completion` · App version: `1.2.0`
Phase 1 implementation commit: `500c52c3e3e94c11d6c2b75fd7c5d630837c6bf9` (`500c52c`).
`main` untouched (`9e490bf`).

## 1. Phase name

Phase 1 — Central Catalog and Data Management (EXOBOX Data Manager).

Status: **IMPLEMENTED / TESTED (automated)**. Windows GUI and real-hardware tests: **NOT VERIFIED** (see section 10).

## 2. Problems discovered (audit of the starting `152f4f3`)

| # | Problem | Root cause | Risk |
|---|---|---|---|
| 1 | Configured storage drive missing (offline) silently fell back to the app folder or the project `catalog/` (5-title sample) | `organizer::resolve_catalog_dir` returned the first existing DB among configured → app default → project | Organizer could identify files against the wrong catalog |
| 2 | Drive letter was the only memory of the catalog location | `settings.json` stored only `storage_dir` | Same letter re-mounted to another disk could point to the wrong catalog |
| 3 | No integrity check, no catalog backup workflow, no clear storage status in Organizer | Not implemented | Corrupt catalog or missing backup |
| 4 | A missing catalog had no distinction between missing/invalid/offline | Single `exists` flag | User could not tell "drive unplugged" from "empty catalog" |
| 5 | Legacy `catalog_set_storage_dir` copies/moves catalog files and did not record the volume identity | Legacy catalog screen behavior | Legacy selection bypassed Data Manager validation |

### Current execution path

- Organizer commands → `catalog_read_location` → `data_manager::resolve_catalog` → `open_catalog_ro` (read-only) → SQLite catalog.
- `lib.rs::initialize` → `resolve_catalog_dir` for the asset protocol scope (same resolution).
- Library DB stays separate in `%APPDATA%\com.cinematec.organizer\cinematec.db`.
- Real catalog on this machine: `D:\DOWNBOX\data\catalog.sqlite3` (452 MB). It was not modified.

## 3. Root causes (fixed in `500c52c` + hardening)

- Fallback replaced by explicit states: `ok` / `missing` / `offline` / `volume_mismatch` / `volume_unverified`.
- Configured storage directory is authoritative. A missing drive root is `offline`; a different stable volume id is `volume_mismatch`; an **unverifiable** identity (`unknown:` / empty / not confirmed) is `volume_unverified` and fails closed.
- Drive letter change with the same saved stable identity: pure `remap_catalog_dir` keeps the path tail and moves the resolved catalog directory to the new mount root of the same volume (`source = configured-remapped`). The catalog bytes are never changed.
- Stable volume identity (`storage_volume_id` in `settings.json`) uses `disk_identity::probe_root` (`vol:<guid>` / `serial:<hex>`).
- Read-only access for status, integrity, selection and backup. No `catalog.sqlite3` is created by these functions.
- Backup: source title count is read first (a failed query is an error, not zero); `VACUUM INTO` on a read-only connection; `PRAGMA quick_check` on the copy; backup title count compared with source; size > 0 and SHA-256 checked; the incomplete copy is removed on any failure; the source is never modified.
- Legacy `catalog_set_storage_dir` / `catalog_pick_storage_dir` (UI path: `Film2MediaWorkspace.tsx` → `api.ts::pickCatalogStorageDir`) now validate the resulting catalog through `data_manager::select_catalog_at` and record `storage_volume_id`. On validation failure the previous settings are restored. Legacy commands are kept because this UI still calls them.

## 4. Files changed (Phase 1 + hardening)

| File | Change |
|---|---|
| `src-tauri/src/commands/data_manager.rs` | New module: resolution, status, integrity check, directory selection, volume binding, verified backup; hardening: fail-closed identity, remap, backup regression checks; 16 unit tests |
| `src-tauri/src/commands/settings.rs` | Additive field `storage_volume_id` (serde default) |
| `src-tauri/src/commands/mod.rs` | `pub mod data_manager`, `pub mod library_scanner` |
| `src-tauri/src/lib.rs` | Register Data Manager commands and Phase 2 scanner commands |
| `src-tauri/src/commands/organizer.rs` | `resolve_catalog_dir` delegates to Data Manager; catalog-reading commands refuse to read when not `ok` |
| `src-tauri/src/commands/catalog.rs` | Legacy `set_storage_dir_impl` validates through Data Manager and restores previous settings on failure |
| `src/lib/desktop/types.ts`, `src/lib/desktop/api.ts` | Data Manager types/functions (+ Phase 2 scanner types/functions) |
| `src/components/OrganizerWorkspace.tsx` | "مدیریت داده مرکزی" panel: state badge (including `volume_unverified`), path, schema, titles, integrity, volume id, free space, actions |

## 5. Backend commands (registered in `lib.rs`)

- `data_manager_status` — status without heavy checks.
- `data_manager_check_integrity` — adds `PRAGMA quick_check` (read-only).
- `data_manager_select_catalog_dir` — accepts a folder with `catalog.sqlite3` (or `Catalog/`), validates SQLite header + `titles` table + `quick_check`, saves `storage_dir` and `storage_volume_id`.
- `data_manager_pick_catalog_dir` — folder dialog wrapper.
- `data_manager_bind_volume` — records the stable volume id of the current valid catalog drive.
- `data_manager_backup_catalog` — verified backup copy in `<catalog_dir>/Backups/`.

## 6. Database changes

None in Phase 1. No migration and no write to `catalog.sqlite3` or `cinematec.db` by Phase 1.

## 7. Automated tests (temporary directories only)

`src-tauri/src/commands/data_manager.rs` — 16 tests:

1. `volume_root_extracts_drive_or_root`
2. `configured_path_is_authoritative_and_never_falls_back`
3. `status_reports_valid_catalog_and_integrity_without_writes`
4. `unconfigured_detects_app_default_catalog`
5. `garbage_catalog_is_invalid_and_not_rewritten`
6. `select_catalog_rejects_missing_and_invalid_without_creating`
7. `backup_catalog_creates_verified_copy_and_keeps_source`
8. `volume_identity_mismatch_blocks_catalog_use`
9. `saved_identity_matching_allows_catalog_use`
10. `saved_identity_mismatch_blocks_catalog_use`
11. `saved_identity_with_unavailable_current_identity_fails_closed`
12. `offline_drive_is_reported_and_never_falls_back`
13. `changed_drive_letter_with_same_identity_remaps_catalog`
14. `backup_fails_without_titles_table_and_cleans_up`
15. `backup_missing_source_creates_nothing`
16. `backup_verification_rejects_title_count_mismatch`

Result: `cargo test --lib data_manager` — see the final message for the exact pass count from the last run.

## 8. Separate test classes

| Class | What it covers | Status |
|---|---|---|
| Automated Rust unit tests | Resolution, fail-closed identity, offline, remap, backup failure cleanup, legacy validation | See final test output |
| Automated TypeScript check / web build | Types and frontend compile | `npx tsc --noEmit` exit 0; `npm run build:web` exit 0 |
| Windows CI workflow | Organizer/scanner/video-role tests, cargo check, NSIS + MSI build, artifact upload, rolling prerelease | Run `51602620202` for `500c52c`: **completed, success** (all steps success; artifact `windows-release`, 20,933,885 bytes) |
| GUI tests | Panel view, folder dialog, state badges in the running Windows app | **NOT VERIFIED** |
| Real-hardware tests | Physical drive unplug/replug, drive-letter change on a real disk | **NOT VERIFIED** (logic tested with injected volume snapshots) |

## 9. Git commit and push

- Phase 1 implementation: `500c52c3e3e94c11d6c2b75fd7c5d630837c6bf9` on `feature/storage-completion` (fast-forward push, no force). `main` at `9e490bf`.
- Note: an earlier draft of this report named a different commit; `500c52c` is the actual Phase 1 implementation commit. Hardening and Phase 2 are in later commits on the same branch.

## 10. Remaining risks

- `storage_volume_id` did not exist in old settings on the shop PC until the user clicks "ثبت هویت درایو" or selects the data folder once. Until then only `offline`/`missing` protect against drive-letter reuse.
- `quick_check` on a 452 MB catalog takes noticeable time; it runs only on explicit request.
- Catalog backups keep every copy (no retention policy yet).
- Legacy catalog screen still keeps its copy/move behavior; it now validates and records volume identity after a successful copy.
- UI panel and real-hardware behavior were not tested in a running Windows GUI.

## Phase report status table

| Phase | Status |
|---|---|
| 0 — Audit / baseline | IMPLEMENTED |
| 1 — Central catalog & data management | TESTED (automated) / Windows CI success; GUI and real hardware NOT VERIFIED |
| 2 — Incremental library scanner | See `EXOBOX-PHASE2-LIBRARY-SCANNER-REPORT.md` |
| 3–16 | NOT STARTED |
