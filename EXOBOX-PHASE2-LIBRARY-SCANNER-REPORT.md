# EXOBOX 1.2.0 — Phase 2 Report: Incremental Library Scanner

Date: 2026-12-24 · Branch: `feature/storage-completion` · App version: `1.2.0`
Start HEAD: `500c52c3e3e94c11d6c2b75fd7c5d630837c6bf9` (`500c52c`). `main` untouched (`9e490bf`).

## 1. Phase name

Phase 2 — Incremental Library Scanner (persistent scan state, size/mtime cache, volume identity, offline handling, scan history, progress metrics, cancellation and resume).

Status: **IMPLEMENTED / TESTED (automated)**. GUI and real-hardware tests: **NOT VERIFIED**.

## 2. Audit of the existing scanner

| Existing module | What it does | Gap for Phase 2 |
|---|---|---|
| `commands/organizer.rs::scan_sources_with` | Read-only walk for Organizer UI; returns file list up to 20,000; progress event `organizer-scan-progress`; cancel flag `ORGANIZER_SCAN_CANCEL` | No persistent state, no scan history, no per-file cache, no volume identity, no offline distinction |
| `commands/scanner.rs::scan_folder_cached` | Folder grouping + FFprobe through `probe_cache` | FFprobe cache per file exists, but no library inventory state |
| `commands/probe_cache.rs` | `video_probe_cache(path, size_bytes, modified_ms)`; bounded probe concurrency (2); FFprobe counter | Reused unchanged; Phase 2 scanner does not call FFprobe |
| `commands/disk_identity.rs` | `probe_root` → `vol:<guid>` / `serial:<hex>`; `check_saved_identity` from Phase 1 | Reused for root volume identity |
| Library DB (`cinematec.db`) | `media_items`, `storage_drives`, `transfer_queue` tables | New additive tables for scan state |

No second scanner or transfer engine was added. The new module uses the existing `jwalk` walker, `video_role` classifier, `disk_identity` probe and the existing Library SQLite pool.

## 3. Scanner architecture

New module: `src-tauri/src/commands/library_scanner.rs`.

Tables (additive `CREATE TABLE IF NOT EXISTS`, created in `db::init` and lazily by `ensure_schema`):

- `library_scan_roots` — one row per root: path, normalized path, volume id, status (`never`/`ok`/`offline`/`volume_mismatch`/`scanning`), last run id, last scan time, last error.
- `library_scan_runs` — scan history: root, volume id, status (`running`/`completed`/`cancelled`/`offline`/`volume_mismatch`/`interrupted`/`failed`), timings, discovered/processed/unchanged/added/modified/removed/skipped/errors, current directory, last progress path, message.
- `library_scan_files` — per-file cache keyed by normalized path: path, root, relative path, volume id, file name, size, modified ms, role, status (`present`/`removed`), first/last seen, last run id, removed time. Indexed by `(root_path, status)` and `status`.

Flow for one root (`scan_root_at`):

1. Offline check: if the root/drive is not available, create an `offline` run, mark the root `offline`, and **never** mark files removed.
2. Volume identity: probe the volume; compare with the saved root volume id via `check_saved_identity`. A mismatch fails closed with `volume_mismatch` and no removals.
3. Read-only walk (`jwalk`): skips excluded directories, non-video files, `.part`, sample and trailer names; counts skipped and walk errors; stops safely on cancel or at the 200,000-file limit (a truncated scan never removes files).
4. Cache load: one query loads all cached rows for the root into memory (no per-file query).
5. Processing: chunks are classified with bounded concurrency (`SCAN_CONCURRENCY = 4`, `JoinSet`), `video_role::classify` without FFprobe. Each file is `unchanged` (same size and modified time, status present), `modified`, or `added`.
6. Writes: SQLite upserts in transactions of `SCAN_BATCH_SIZE = 200` rows. Every batch updates the run progress row (discovered, processed, remaining, added/modified/unchanged, files per second, current directory).
7. Removed files: only after a complete online scan of a verified volume, cached `present` files not seen in this scan become `removed` with a timestamp. Source files on disk are never touched.
8. Finalize: run status `completed`/`cancelled`, root status `ok`, history row is queryable.
9. Restart recovery: `recover_interrupted_runs` marks stale `running` rows `interrupted` and roots `scanning` → `ok`. File state is untouched, so the next scan continues incrementally.

Source files are opened read-only or not at all: scanning only reads metadata.

## 4. Commands (registered in `lib.rs`)

- `library_scan_start(request)` — starts a background scan for `roots`/`excludes`; emits `library-scan-progress` events; returns current status. Rejects a second concurrent scan.
- `library_scan_cancel()` — sets the cancel flag; current scan stops safely.
- `library_scan_status(run_id?)` — active flag, latest/selected run with metrics, roots summary.
- `library_scan_history(limit?)` — scan history rows.
- `library_scan_files(root_path?, status?, limit?)` — cached inventory rows.

Frontend API wrappers were added in `src/lib/desktop/types.ts` and `src/lib/desktop/api.ts` (`startLibraryScan`, `cancelLibraryScan`, `getLibraryScanStatus`, `getLibraryScanHistory`, `getLibraryScanFiles`, `listenLibraryScanProgress`). The Organizer UI was not changed to use them yet.

## 5. Files changed (hardening + Phase 2)

- `src-tauri/src/commands/data_manager.rs` — Phase 1 hardening (fail-closed identity, remap, backup checks, tests).
- `src-tauri/src/commands/catalog.rs` — legacy storage-dir selection validates through Data Manager.
- `src-tauri/src/commands/library_scanner.rs` — new Phase 2 module + 7 tests.
- `src-tauri/src/commands/disk_identity.rs` — test-only volume id hook for multi-volume tests.
- `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/db/mod.rs` — module, commands, schema init.
- `src/lib/desktop/types.ts`, `src/lib/desktop/api.ts` — scanner types and wrappers.
- `src/components/OrganizerWorkspace.tsx` — `volume_unverified` and `configured-remapped` labels.
- `EXOBOX-PHASE1-DATA-MANAGER-REPORT.md`, `EXOBOX-PHASE2-LIBRARY-SCANNER-REPORT.md`, `STORAGE-1.2.0.md`, `.vibe-changes/*`.

## 6. Tests (Phase 2, temporary directories only)

`src-tauri/src/commands/library_scanner.rs` — 7 tests:

1. `first_full_scan_records_all_files` — first scan adds all video files, skips non-video, sets metrics.
2. `incremental_second_scan_detects_unchanged_modified_new_and_removed` — unchanged, modified (size change), new, and removed-while-online files.
3. `offline_drive_does_not_mark_files_removed_and_reconnect_keeps_them` — offline root keeps files `present`; reconnected root counts them unchanged.
4. `cancellation_stops_safely_and_keeps_state` — cancelled scan does not remove files; next scan resumes.
5. `recovery_after_restart_marks_interrupted_and_resumes` — stale `running` run becomes `interrupted`; next scan completes.
6. `multiple_volumes_are_tracked_separately` — two roots with different stable volume ids; a different volume on the same root fails closed with `volume_mismatch`.
7. `large_directory_tree_is_scanned_completely` — 100 files in 5 season folders; second scan unchanged; history and root counts correct.

## 7. Test and build results

| Check | Result |
|---|---|
| `cargo test --lib library_scanner` | 7 passed, 0 failed (exit 0) |
| `cargo test --lib data_manager` | 16 passed, 0 failed (exit 0) |
| `cargo test --lib organizer` | 38 passed, 0 failed (exit 0) |
| `npx tsc --noEmit` | exit 0 |
| `npm run build:web` | exit 0 |
| Windows CI for `500c52c` (run 51602620202) | completed, success: organizer/scanner/video-role tests, cargo check, NSIS + MSI, artifact upload, rolling prerelease |
| Windows GUI / real hardware | **NOT VERIFIED** |

## 8. Remaining blockers

- Real Windows GUI and real hardware (unplug/replug a physical drive) are **NOT VERIFIED**.
- Phase 2 commands are not connected to the Organizer UI yet.
- Phases 3–16 are **NOT STARTED**.
