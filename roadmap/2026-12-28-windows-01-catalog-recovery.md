# 01 — Central integration and real catalog recovery

DATE (UTC): 2026-12-28
AGENT: windows
BRANCH: agent/windows/catalog-recovery
BASE SHA: 823e35177fa9b6bad2aa8952d86d3f48af10b0e1 (`integration`)
PREVIOUS: 2026-12-28-astra-01-offline.md @ 394cce1db7d18dbad26f02ba1831e32ae7c15466
STATUS: TESTED (lab and synthetic); native GUI NOT VERIFIED

## What I was asked to do

Integrate the existing web, Astra and Windows fixes into a central `integration`
branch, measure the real catalog/library state from copies, fix missing local
artwork/trailer/duplicate/state behavior with minimal reuse, add a read-only CI
gate, and report without touching production data, `main` or
`feature/storage-completion`.

## What actually changed

| File | What changed | Why |
|---|---|---|
| `src/utils/mediaState.ts`, `completeness.ts`, `imageResolver.ts`, `libraryVersions.ts`, `types/media.ts` | Unified local/remote/missing/offline/invalid states; local video source; physical-version grouping and artwork fallback | A local poster/trailer must count as complete and display; duplicate rows for one file must not repeat as versions |
| `PosterImage.tsx`, `MediaGrid.tsx`, `PreviewInspector.tsx`, `TrailerModal.tsx`, `MovieDetailsDrawer.tsx` | Retry on path/focus/online, local trailer button/playback, yt-dlp/TMDb fallback, version labels | UI matches the shared state contract |
| `models.rs`, `commands/media.rs`, `commands/playback.rs`, `commands/organizer.rs` | Poster/trailer state fields, drive-offline detection, safe scope grants, probe-cached trailer verification, title-id trailer file scan | Backend supplies truthful state and verifies clips |
| `commands/backfill.rs`, `commands/backfill/completion.rs` | Read-only view enrichment; unique-match animation alignment; replace invalid local paths; series-id matching; lab report test | Old rows can recover from catalog without writing; classification works without TMDb ID |
| `scripts/local-media-ui-test.ts`, `scripts/library-merge-dryrun.ts` | 13 local media UI checks; read-only duplicate report and guarded lab merge | Tests and a safe duplicate tool |
| `.github/workflows/integration-checks.yml` | Read-only checks for `integration` and PRs into it | Central verification without release or write permissions |
| `AGENTS.md`, `AI/START_HERE.md`, `AI/DATA_MAP.md`, `AI/HANDOFF/*`, `ROADMAP.md` | Branch flow, data map and handoff notes | Next agent can continue |

## Evidence

- Duplicate dry-run on the library snapshot copy: 1,433 rows, 93 physical-path
  duplicate groups, 113 duplicate rows beyond survivors, 42 same-title groups
  with different physical files (real versions, not merged), 0 drive-shift
  groups. Report: `EXOBOX-LAB/datasets/catalog-recovery/duplicate-dryrun.json`.
- Guarded merge on a lab copy (`library.merged.sqlite3`): 93 groups merged,
  113 rows removed (1,433 -> 1,320), 0 remaining physical-path duplicate groups,
  `PRAGMA integrity_check = ok`. Dependent rows re-pointed: transfer_journal
  99, storage_reservations 129, transfer_jobs 15, trash_items 8, health records
  5, health files 5, health events 464; key conflicts kept the survivor row.
  Report: `duplicate-merge-applied.json`.
- TypeScript: `npm run lint` passed; `npm run build:web` passed (33 s); TS
  checks passed: local-media-ui 13, organizer-animation-kind 7,
  artwork-offline 7, session03 9, trailer-priority 4, path-integrity 17,
  series-architecture 10, library-health-ui 9, astra-identity 13 (+ scale).
- Rust (Windows GNU, local lab): `cargo check --lib --tests --locked` passed.
  `commands::playback::` 7 passed, `commands::media::` 2 passed,
  `commands::backfill::` 9 passed (1 lab-only ignored test run separately).
  The full library suite and CI run are not claimed here; CI runs the filtered
  integration gate.
- Lab report on snapshot copies (`lab-backfill-report.json` dry run,
  `lab-backfill-applied.json` apply on a separate copy): active view 271 rows;
  animation classification in the view grew from 3 to 58 (all 58 are animation
  movies); local poster available 169 before and after; local trailer 1 before
  and after. Backfill planned 77 rows (18 by ID, 59 by title/year): 77
  `media_type` changes and 71 `animation_format` changes; no poster/trailer
  fields (matched rows already had valid local art/clips). Dry-run DB SHA-256
  did not change. Apply created and verified a pre-backfill backup, produced
  `integrity_check = ok`, and a second plan proposed 0 changes. Animation rows
  in the whole table changed from 3 to 80; animation_format null rows dropped
  from 1,422 to 1,351.
- Production check: the library file (90,599,424 bytes, mtime 2026-12-28
  15:14:26) and the production catalog file selected by settings (452,362,240
  bytes, mtime 2026-12-24 11:31:26) were not modified; the running app (PID
  16916) was not closed.

## What is still broken / not verified

- Native GUI interaction on the lab profile was NOT VERIFIED (not observed).
- Real hardware offline/permission/drive-letter tests not run.
- External patch `EXOBOX-local-media-823e351.patch` and the original
  `scripts/local-media-ui-test.ts` were missing on disk; SHA-256 could not be
  verified. Parity was implemented manually and tested with a new script.
- Full Rust suite was not rerun locally; only focused filters and lab report.

## What I did NOT touch

No production database write, no media move/delete/rename, no `main` change, no
push to `feature/storage-completion`, no release/workflow release trigger.

## For the next agent

FOR: windows/Freebuff
DO THIS FIRST: Run the built app in an isolated profile with a synthetic or lab
catalog and observe poster/trailer/version behavior in the real WebView.
DO NOT: Use production data or push release-triggering branches.
