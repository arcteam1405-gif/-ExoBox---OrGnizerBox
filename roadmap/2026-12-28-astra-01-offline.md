# 01 — Offline-first Organizer

DATE (UTC): 2026-12-28
AGENT: astra
BRANCH: agent/astra/offline-first-organizer
BASE SHA: fe988b67e96a5a54c07a6201f96b81a4b67f413b
MY SHA: 394cce1db7d18dbad26f02ba1831e32ae7c15466
PREVIOUS: 2026-12-28-web-03-gaps.md @ 7f694e6284658647848d83dbb678de86f1f63218
STATUS: TESTED

## What I was asked to do

Preserve identity and local data, unify catalog selection and add automatic metadata completion and controlled library repair on Windows. Version 1.2.1, schema 6.

## What I actually changed

| File | What changed | Why |
|---|---|---|
| organizer/model.ts, App.tsx, libraryVersions.ts | Batch registration, stable IDs, episode sets, dates, guarded transfer scheduling | Protect manual and physical file data |
| catalog.rs, organizer.rs, playback.rs, media.rs | Respect verified volume resolution, validate linked media | Reject unavailable sources and invalid clips |
| backfill.rs and backfill/completion.rs | Indexed typed matching, scoped field plans, revalidation, transactional writes and checked backups | Keep ambiguous records out of automatic repair |
| enrichment.rs, tmdb.rs, scanner.rs, inbox.rs | Local-first scan previews, unique matches, bounded retries and typed metadata cache | Avoid repeated remote lookups |
| MetadataCompletion.tsx and desktop/persistence.ts | Pending ID queue, Persian previews, safe subset and per-title apply | Separate repair from transfers and serialize saves |

[Data map](../AI/DATA_MAP.md) · [Operations and limits](../AI/HANDOFF/OFFLINE_ENRICHMENT.md) · [Draft PR](https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/pull/1)

## Evidence

Local Windows GNU checks on the application code at 394cce1. Test and data map follow-up a8c2eea.

- `cargo test --locked --lib -- --test-threads=2 --nocapture` → 0 → 336 passed, 205.05 s. Serial rerun with one thread → 0 → 336 passed, 195.29 s. A fresh-batch synopsis regression was found and fixed before both runs.
- `cargo test --manifest-path transfer_engine/Cargo.toml --locked -- --test-threads=2` → 0 → 5 unit and 30 scenario tests.
- `rustc -O --edition 2021 --test src/commands/organizer/recognition_benchmark.rs` and test binary → 0 → 18 passed. All five fields correct on 1048 generated and 13 holdout cases. All 10948 expected pairs correct on generated cases. 100k virtual filenames in 1211 ms.
- Indexed synthetic Rust matching in the parallel run → 10000 rows matched against 10000 and 100000 catalog entries in 461 and 693 ms respectively. Includes index creation. Excludes SQLite reads, rendering and disk validation.
- Integration fixture → 100 episode rows across two synthetic roots, one cached series record, zero HTTP requests, 100 cache uses. Repeating the plan after apply proposed no changes. Provider tests use loopback fixtures.
- `node --import tsx` over all 15 TypeScript test scripts, `npm run lint`, `npm run build:web` → 0. `node --import tsx scripts/astra-identity-test.ts --scale` → 0 → 100k reimports 607 ms, grouping 149 ms, 108 MiB JS heap sampled at end.
- `node scripts/astra-completion-ui-test.cjs` → 0 → isolated Chrome interactions verified preview, individual apply and automatic processing with mock IPC.
- `python -m pytest -q -p no:cacheprovider catalog_scraper/tests` → 0 → 289 passed.
- `npm run desktop:build -- --target x86_64-pc-windows-gnu --bundles nsis,msi` → 0 using the already built web output via a local beforeBuildCommand override. Two bundles copied and SHA-256 verified. Vite configuration and bundle size warnings and Rust warnings remain.
- NSIS SHA-256 `D36CE03976F2C12EA2D387897CA72F30AE28799B519335C71090056452E4C1AF`
- MSI SHA-256 `8E603936DFDE09D6EDB79B16DD0E97FD9CC84F9EE89FA8B8BBFC3BBC00317EB4`

## What is still broken

- No native GUI or installer execution, live provider, production catalog inspection or external drive unplug test. Real-catalog tests can return early when no catalog copy exists. The branch does not trigger the web build or release workflows.
- Missing typed IDs, unavailable catalogs and conflicting evidence may require review. The schema cannot distinguish every historical manual correction from machine output. Asset paths in the library are absolute. Linked trailer playback is guarded, but invalid linked nonempty paths may require manual repair.
- Cancellation works between UI stages. The queue is tied to WebView storage. Repeated provider failures may require a retry. There is no exhaustive simulation of write failures or network interruptions.

## What I did NOT touch

No production application profile, personal media or release branches were changed. No installer was run.

## For the next agent

FOR: astra
DO THIS FIRST: Run the completion smoke test in a disposable Windows profile with a synthetic catalog and isolated WebView2 storage.
DO NOT: Launch the release executable in an owner's live profile for testing.

## If I ran out of budget

Application changes, tests and data map pushed. The remaining coverage gaps are above.
