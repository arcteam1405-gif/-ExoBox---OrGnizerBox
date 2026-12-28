# 01 — organizer media fixes

DATE (UTC): 2026-12-28
AGENT: web
BRANCH: agent/web/organizer-media-fixes
BASE SHA: 1a0e6d5f4452a33b4be29c4281566d187189db7e
MY SHA: 2284315b6331909d146d73926181d764704a5bf7
PREVIOUS: AI/HANDOFF/ORGANIZER.md @ 1a0e6d5f4452a33b4be29c4281566d187189db7e
STATUS: TESTED

## What I was asked to do
Fix organizer media issues N1–N4 and BUG-05/06 on branch
`agent/web/organizer-media-fixes` from `codex/organizer-intelligence@1a0e6d5`:
animation/series recognition, offline artwork, local/catalog trailer priority,
duplicate registration report/fix, stale-source transfer jobs, and the
implausible release-year guard. Tests first, no production data, no version bump.

## What I actually changed
| File | What changed | Why |
|---|---|---|
| src/components/organizer/model.ts | `isAnimationTitle`, `registerLibraryItem`, `yearWarning`; `buildMediaItem` maps catalog animation to `animation` + `animationFormat`, links `mediaFiles.trailerPath` | N1/N3/N4/BUG-06 core logic |
| src/lib/desktop/types.ts | optional `isAnimation`, `animationType`, `trailerPath` on `OrganizerIdentifiedTitle` | matches Rust payload |
| src-tauri/src/commands/organizer.rs | read existing `is_animation`/`animation_type` columns and `trailers` table (read-only; no schema change) | N1/N3 catalog data |
| src-tauri/src/commands/playback.rs | suppress `remote_trailer_url` when a local/catalog trailer exists; new unit test | N3 zero YouTube when local exists |
| src-tauri/src/commands/transfer_queue.rs | validate source `is_file()` before enqueue with Persian needs-review message | BUG-05 |
| src-tauri/transfer_engine/src/lib.rs | source existence/size checks at enqueue and `source_check_before_start` preflight that sets state `needs_review` before any write; retry allowed | BUG-05 |
| src/components/TransferQueuePanel.tsx | `needs_review` label + Retry button | BUG-05 UI |
| src/App.tsx | `registerItem` uses `registerLibraryItem` (stable id, no duplicate re-import) | N4 |
| src/utils/imageResolver.ts (new) | one shared artwork chain: local catalog file → posterUrl → placeholder | N2 |
| src/components/PosterImage.tsx, organizer/CatalogPoster.tsx | use shared resolver; failed-URL set avoids loops | N2 |
| src/components/IncompleteOrganizer.tsx, PreviewInspector.tsx | pass `localPath`; non-destructive year warning under year input | N2/BUG-06 |
| src-tauri/src/commands/organizer/recognition_benchmark.rs | N1 fixture test + Mutiny.2026 parser test (not run) | N1/BUG-06 |
| scripts/* (10 new) | 6 test scripts + read-only duplicates report + read-only stale-jobs report | tests/reports |
| ROADMAP.md, AGENTS.md, SKILL.md | protocol bootstrap, roster, claim row | /exobox-handoff |

## Evidence
- `npm run lint` → 0
- `npm run build:web` → 0 (`✓ built in 1.35s`)
- Existing TS tests (path-integrity 17, series-architecture 10, stage-b-identification 8, stage-b-organizer 9, stage-c-identity 8, debug-regression 7, library-health-ui 9) → all exit 0
- New TS tests: organizer-animation-kind (7), organizer-artwork-offline (7), organizer-trailer-priority (4), library-duplicate-registration (5), transfer-stale-source (3), organizer-year-guard (3) → all exit 0 (synthetic fixtures + source-wiring assertions; no GUI)
- READ-ONLY reports run on temp JSON/SQLite fixtures → exit 0; DB bytes+mtime unchanged in test
- `rustc --version` / `cargo --version` → exit 127: `command not found` → Rust compile/tests NOT EXECUTED (BLOCKED)
- Remote tip check: `git ls-remote origin refs/heads/agent/web/organizer-media-fixes` = `2284315…` (first cloud_git push took workspace HEAD `bcaf3aa`; corrected remote branch to base `1a0e6d5` then fast-forwarded to `2284315`)
- Review: self adversarial diff review only (no independent reviewer agent available)

## What is still broken
- Rust not compiled on this VM: organizer.rs fields, playback.rs suppression, transfer_engine.rs `needs_review`, transfer_queue.rs, benchmark tests are IMPLEMENTED only.
- GUI NOT_RUN: library animation tab, artwork rendering, trailer playback, queue panel not viewed in a running app.
- Existing library rows are not migrated to animation mediaType until re-identified/re-registered; no DB migration added (schema v6 unchanged).
- N4 existing duplicate rows are NOT merged (out of scope); only new re-registration duplicate is prevented in frontend state; backend `upsert_item` untouched.
- TransferHistory filter does not yet include `needs_review`; report script tested on fixture, not a real queue DB.
- BUG-06 parser NOT REPRODUCED: normalize.rs bounds year to 1888..=2035; manual-entry guard warns only, real source of "2826" unproven.

## What I did NOT touch
`main`, `feature/storage-completion`, `codex/organizer-intelligence`, `.github/workflows/*`,
version files (1.2.1 unchanged), DB schema/version, `catalog_scraper/`, real database/media,
existing tests, existing transfer engine safety tests.

## For the next agent
FOR: windows
DO THIS FIRST: `git fetch origin && git switch agent/web/organizer-media-fixes && cargo test --manifest-path src-tauri/transfer_engine/Cargo.toml --locked` then `rustc --edition 2021 --test src-tauri/src/commands/organizer/recognition_benchmark.rs -o /tmp/bench && /tmp/bench --nocapture`, then Windows `cargo test --lib` and GUI smoke on isolated AppData.
DO NOT: treat this as VERIFIED for Rust/GUI; do not push `feature/storage-completion`; do not auto-merge existing duplicates; do not add schema v7 for animation.

## If I ran out of budget
Clean tree, all commits pushed to `agent/web/organizer-media-fixes`; no uncommitted state.
