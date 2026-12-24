# EXOBOX Organizer — Series Intelligence & Episode Organization Report

Date: 2026-12-24  
Branch: `feature/storage-completion`  
Starting reference: `8ddfa17`  
Code commits: `4c508b9`, `ee5b06c` (`ee5b06cebbd2f1017134db6ecc5f8e9184fb5d45`)  
Docs commit: the commit that adds this report and the `STORAGE-1.2.0.md` section (docs only; pushed with `[skip ci]`)  
Platform target: Windows 10/11 x64 (Tauri desktop)

## Status summary

| Area | Status | Evidence |
|---|---|---|
| Filename parser | VERIFIED | 6 parser unit tests passed locally and in Windows CI (`organizer::normalize::tests::*`) |
| Folder context | VERIFIED | Organizer context tests + scanner tests in Windows CI |
| Catalog matching | VERIFIED | Catalog + ambiguous + movie/series tests in Windows CI |
| Episode model | PARTIALLY VERIFIED | Additive fields and UI model implemented; restart persistence tested at DB/unit level, not in Windows GUI |
| Version grouping | PARTIALLY VERIFIED | Episode key uses series + season + episode; duplicate label no longer claims exact duplicate without hash |
| Destination planner | PARTIALLY VERIFIED | Season folder planning and conflict warnings implemented; no real transfer performed |
| Transfer integration | PARTIALLY VERIFIED | Existing `enqueue_transfer_job` reused; Windows GUI transfer not tested |

## Component table

| Component | Previous State | Change | Test Result |
|---|---|---|---|
| Filename Parser | `SxxExx`, `NxNN` and limited `S 01 E 01` only; Persian folder/episode patterns and bare-number guard incomplete | Added structured evidence source fields; supports S01E01, S1E1, S01.E01, S01_E01, 1x01/01x01, E01, Episode 01, Season 01 Episode 01, Persian `فصل`/`قسمت`, Persian digits and written numbers; rejects incidental numbers/extras in filename | 6 parser tests passed (local standalone + Windows CI) |
| Folder Context | Batch request carried only `path` + `fileName`; `raw_name` used filename only | `IdentifyMediaRequest` and `OrganizerBatchFile` carry `path`, `root`, `relativePath`; folder parser recognizes explicit seasons, Persian seasons, extras/noise folders; parent series title used only with episode context or scan root context | Organizer folder tests passed in Windows CI |
| Catalog Matching | Movie/series guard and ambiguity margin existed; season conflicts were not surfaced | Folder season conflicts force `needs_review`; movie kind + episode evidence forces review; missing catalog episode stays matched with `episodeKnown=false` and warning; explanation/source fields added | Catalog tests passed in Windows CI |
| Episode Model | Only `parsedSeason`/`parsedEpisode` strings in result; `MediaItem` had no series/episode identity | Added `seriesId`, `seasonNumber`, `episodeNumber`, `episodeTitle`, `mediaRole` to MediaItem/TS; additive nullable DB columns; `parseTech` uses folder context and manual overrides | TypeScript check and DB persistence path verified in CI; Windows GUI restart not tested |
| Version Grouping | Group key was already title+season+episode; duplicate detection used quality+audio and UI called it "real duplicate" | Kept episode-level key; manual season/episode persists; duplicate badge now says same quality/audio needs hash review; no auto deletion anywhere | Not separately tested by hash; PARTIALLY VERIFIED |
| Destination Planner | Destination was type/country/title only; filename stayed original; folder existence check only | Series season gets `Season NN` only when season known; supports optional `{season}` template token; dry-run warns on existing destination file and duplicate destination path; unknown season does not create Season 01 | TypeScript build and Rust check passed; dry-run logic not exercised in Windows GUI |
| Transfer Integration | Organizer wrote library item and enqueued existing transfer job | Unchanged architecture: `upsertLibraryItem` + `enqueueTransferJob` + existing TransferEngine; new identity fields persist before enqueue | Rust check passed; no real transfer performed |

## Reproduced defects and root causes

1. **`Dark/Season 01/01.mkv` and `Dark/Season 02/01.mkv` lost folder context.**  
   Root cause: `identify_batch_with_pool` created `IdentifyMediaRequest { raw_name: Some(filename) }` only. The scanner already produced `relativePath`, but the UI sent only `path` and `fileName`.

2. **Persian season/episode folders were not parsed by the organizer.**  
   Root cause: `normalize::parse_release_name` handled only ASCII `SxxExx`, `NxNN`, or `S 01 E 01`; folder names were never passed to it.

3. **Root-level explicit episodes inside a series folder failed identification.**  
   Root cause found by the first Windows test run: folder title was used only when a season/extras folder was present. Fixed in `ee5b06c` so `Dark/S01E01.mkv` inherits title `Dark` from the parent series folder.

4. **Scanner could turn ambiguous or extras folders into seasons.**  
   Root cause: `parse_season_number` fell back to bare numbers and folder order; video role had no extras-folder context. Added folder-aware season parsing and `in_extras_folder`, and scanner now groups by explicit season number.

5. **Destination planner could not place episodes into season folders.**  
   Root cause: `MediaItem` had no season number and path templates had no season segment. Added additive fields and Season folder planning.

6. **Duplicate label overclaimed.**  
   Root cause: `analyzeVersions` flagged same quality+audio without SHA-256. Wording now asks for hash review; no files are deleted.

## Database changes

Additive nullable columns on `media_items` via `ensure_column` (no destructive migration):

- `series_id TEXT`
- `season_number INTEGER`
- `episode_number INTEGER`
- `episode_title TEXT`
- `media_role TEXT`

Existing movie rows remain valid; missing values read as `None`. No catalog database was modified. Tests used temporary copies of catalogs only.

## Tests executed

- Local parser standalone: 6 passed, 0 failed.
- Local video-role standalone (fsutil stub): 19 passed, 0 failed.
- `npx tsc --noEmit`: zero errors under `src/`; pre-existing errors remain in `server.ts`, `trigger.config.ts`, `trigger/tmdbDetails.ts` for missing `@trigger.dev/sdk`.
- Vite production build: passed.
- First Windows CI run `51569747088`: Rust compile passed; 2 organizer tests failed (root-level SxxExx title inheritance), then fixed.
- Final Windows CI run `51571865892` on `ee5b06c`: **success** (TypeScript check, web production build, TransferEngine tests, main Tauri Rust check, organizer/scanner/video-role Rust tests, NSIS build, MSI build, release publish).
- Windows test step ran the organizer suite (27 tests: parser, ranking, catalog, folder/season/Persian/conflict/Extras scenarios, batch context) plus scanner and video-role tests; all passed.
- Windows installer artifacts from run `51571865892` (published to release tag `windows-latest`, build 13, commit `ee5b06c`):
  - `EXOBOX-Setup-windows-x64.exe` — 9,853,218 bytes — SHA-256 `f1b4ad4ed4c4b292082ae2ca105ba6c5ac38ebcb9a9f0a454572738c0639f950`
  - `EXOBOX-Setup-windows-x64.msi` — 11,288,576 bytes — SHA-256 `e45f5501b75e5491c525ac9fcfbd4103f668e3697273c2fa8f5e652bee758130`
  - Workflow run: https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51571865892
- No installer was run or installed over the owner's production app.

## Defects/limitations still open

- `Show.101.mkv` 3-digit absolute episode convention is NOT enabled (policy not finalized); it stays unrecognized.
- Exact duplicate detection by SHA-256 is not implemented in Organizer UI; only same quality/audio is flagged for review.
- Filenames are preserved as-is during destination planning; episode renaming is not implemented.
- Root-level `E01` files without a season folder may still appear as season 1 in the legacy scanner folder summary; organizer itself does not invent a season folder when season is unknown.
- Bulk actions, saved filter presets, actor/director fields, and full visual redesign of legacy workspaces remain outside this change.
- Performance on a 10,000-file synthetic archive was NOT measured. Status: UNVERIFIED.
- No real archive files were scanned, moved, renamed, or deleted. Real archive test is still required.
- Windows GUI interactive restart persistence and real transfer execution were not tested in this environment.

## Safety assessment

- **Dry Run:** safe for synthetic dry-run testing; run on a copy/read-only test root first.
- **Real transfer:** not approved yet. Run a real-archive scan and dry run, inspect warnings/conflicts, then test one controlled transfer on a copy before using real archive.
