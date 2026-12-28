# Offline completion · 1.2.1

Start with [the data map](../DATA_MAP.md). The development baseline is `agent/web/organizer-media-fixes` at `fe988b6`.

## Operation

Open Library → تکمیل و اصلاح خودکار اطلاعات. Select a scope and choose بررسی بدون تغییر. This reads the library, catalog and existing cache. The separate TMDb preparation button can populate the cache. Review field changes before applying a single title or the safe subset. Recheck after a manual edit. A multi-row apply creates a validated SQLite backup. Review ambiguous matches in Organizer.

Registration queues stable IDs after the library save. The automatic worker processes up to 100 IDs at once. Pending IDs can resume on a later save or restart. A manual preview uses batches of 500. No full-library startup sweep runs. Cancellation takes effect between phases or batches. A running database transaction is atomic.

## Implementation

- `commands/backfill.rs` indexes provider IDs by kind and normalized names and aliases by year and kind. Conflicting evidence blocks automatic selection. `enrich_library_view` applies the same unique matching in memory (no database write) for the library view, including animation kind alignment and filling empty/broken poster, banner and trailer paths. `resolve_playback_sources` enriches a copy and checks each catalog trailer candidate through the probe cache before use.
- Unique matches by `series_id`, TMDb, IMDb or normalized title+year+kind now also fill local trailer paths and align `media_type='animation'` with `animation_format` (`movie` or `series`). The movie/series identity never changes. Invalid local poster/backdrop/trailer paths are replaced; dry-run writes nothing. The new IPC entry point is `complete_metadata` in `commands/backfill/completion.rs`.
- The planner reads verified catalog data first. Local values win. Missing fields and proven invalid paths can be proposed. TMDb uses typed IDs, a private cache and bounded requests. TMDb votes do not populate the catalog IMDb field. Images use temporary files and rename. Network calls run outside library transactions.
- The backend recomputes the plan, verifies the preview fingerprint and checks the records again inside a write transaction. It accepts IDs and proofs only. The UI updates unchanged objects by field. The transfer engine remains separate.
- Run `cargo test --locked --lib commands::backfill` and `cargo test --locked --lib provider_tests` under src-tauri on Windows. Run `node --import tsx scripts/local-media-ui-test.ts` for the local artwork/trailer contract and duplicate/version display checks. The lab-only report test is `cargo test --locked --lib lab_dataset_backfill_report -- --ignored` with `EXOBOX_LAB_CATALOG_DIR` and `EXOBOX_LAB_LIBRARY_DB` pointing at snapshot copies. Run `node --import tsx scripts/astra-identity-test.ts` and `node scripts/astra-completion-ui-test.cjs` from the repository root. The latter uses a fresh Chromium profile and mock IPC. Set CHROME_PATH if needed.

## Boundaries

The full repair workflow requires an available catalog. Unresolved works and conflicting values require review. The schema lacks a general IMDb ID column, per-field origin flags and a movie catalog ID column. The planner retains nonempty plausible values. It cannot infer all historical manual decisions. Cached provider metadata is reused without a periodic refresh. Image validation checks headers and file structure. It does not decode every pixel. File paths in library rows remain absolute. After remapping a drive, verify asset references before repair. Background retry uses the UI queue. Native WebView, external hardware, production data and live provider access require separate verification.
