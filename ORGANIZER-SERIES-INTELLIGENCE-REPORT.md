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

## Addendum — Real-World Archive Pattern Support

Verified code commit: `c820f64cb6c0db9712fdb9d1d5dc2308b4f5fbab` (feature commit `87fbf95`, test/doc commit `c820f64`). No real archive files were used; all fixtures are isolated temporary directories/databases.

### Supported patterns and exact fixture results

| Pattern / requirement | Fixture(s) | Exact test result |
|---|---|---|
| Full release filename + large episode | `Kizilcik-Serbeti.S05E139.HardSub.540p.WEB-DL.Farsi.Dubbed.Film2Media.mkv` | PASS — title `Kizilcik Serbeti`, S05E139, 540p, WEB-DL, dubbed, hardsub, farsi, Film2Media, MKV; Catalog `t-ks`, episode known, destination `.../Kizilcik Serbeti (2023)/Season 05` |
| Full release filename + Farsi.Sub is not dubbed | `Al.Hashasheen.S01E02.720p.WEBRip.Farsi.Sub.Film2Media.mkv` | PASS — title `Al Hashasheen`, S01E02; audio `None`, subtitle `sub`, language `farsi`; 720p, WEBRip, Film2Media, MKV; same Catalog id from Persian folder variant; destination Season 01 |
| Full release filename + edition token | `Wednesday.S02E01.480p.WEB-DL.Farsi.Dubbed.2Dooble.Film2Media.mkv` | PASS — S02E01 preserved; edition `2Dooble` kept separately; 480p, WEB-DL, dubbed, farsi; does not become an episode/season number |
| Hyphenated title + DUB_480 | `You-Are-The-One-I-Love-S01E11-DUB_480.mp4` | PASS — title `You Are The One I Love`, S01E11, 480p, dubbed, MP4; no language invented |
| Short `sN` folder + numeric episode (MKV) | `Game of Thrones/s1/01.mkv`, `s2/01.mkv`; `GOT/s1/01.mkv` | PASS — two seasons keep the same episode 01 separate; destination Season 01 / Season 02; alias `GoT` matches `t-got` |
| Short `sN` folder + numeric episodes across 4 seasons | `Black Mirror/s1/01.mkv`, `s2/01.mkv`, `s3/04.mkv`, `s4/01.mkv` | PASS — seasons 1–4, episode 4 in s3, destinations Season 01–04; scanner test `short_s1_s2_folders_with_numeric_episodes_are_series` PASS |
| Persian folder + English filename, same Catalog identity | `حشاشین/Al.Hashasheen.S01E01...`, `حشاشین/s1/01.mkv`, `Al Hashasheen/s1/01.mkv` | PASS — all three resolve to `t-hash`; same destination `Al Hashasheen (2024)/Season 01`; no duplicate identity |
| Short folder + full release season conflict | `ونزدی/s1/Wednesday.S02E01...` | PASS — `needs_review`, title `None`, non-empty `conflicts`; no silent choice |
| Short folder + full release season agreement | `ونزدی/s2/Wednesday.S02E01...` | PASS — matched, `seasonAgreement=true`, confidence increased, explanation contains agreement text |
| Persian season/episode paths | `Dark/فصل اول/قسمت ۰۱.mkv`, `Dark/فصل دوم/قسمت ۰۱.mkv`, `Dark/فصل دوم/قسمت ۰۵.mkv`, `Dark/فصل ۲/قسمت ۱۳.mp4`, `Dark/فصل اول/قسمت اول.mkv` | PASS — Persian/Arabic-Indic digits and written Persian numbers parsed; correct seasons/episodes and destinations |
| Metadata sidecars folder | `GT-Series/metadata.json`, `tvshow.nfo`, `poster.jpg`, `poster.webp`, `trailer.mp4`, `MM_PLAY_TIME.ini`, `s1/01.mkv`, `s2/01.mkv` | PASS — scan returns only two episodes; sidecar title/original/year/IMDb/TMDb/type read; `sources` contains `metadata.json` and `tvshow.nfo`; `foundFiles` contains all six sidecars; trailer is `extra`/review, never an episode; sidecar bytes unchanged; title source uses metadata; destination Season 01 |
| Namespaced and malformed sidecars | namespaced `<ns:title>`, invalid JSON, unclosed XML | PASS — namespaced title/year extracted; malformed input returns warnings and no panic |
| Movie containing numbers and `Bolum` | `Verity.2026.Bolum.2.1080p.WEB-DL.Film2Media.mkv` | PASS — matched `t-verity` movie, no season/episode, no conflict, destination has no Season folder |
| Ambiguous numbered video without series context | `01.mkv`, `Unsorted/01.mkv` | PASS — `needs_review`, title `None`, media role `unknown` |
| Two seasons both containing 01.mkv | `Game of Thrones/s1/01.mkv` + `s2/01.mkv`; scanner `short_s1_s2...` + `mixed_archive_root...` | PASS — separate season groups and separate destinations |
| Mixed root archive + standalone movie | `Game of Thrones/s1/01.mkv`, `s2/01.mkv`, `Some.Movie.2020.1080p.mkv` | PASS in scanner — nested numeric episodes stay `episode`; root movie stays `main_movie` |
| Release tags / editions | Parser tests for `2Dubbed`, `3Dubbed`, `4Dooble`, `5Dubbed`, `Original`, `Dual Audio`, `BluRay`, `HDRip` | PASS — all kept as release metadata; none create season/episode numbers |
| FFprobe stream languages | `probe_cache.rs` language normalization; scanner `ScannedFile.audio_languages`/`subtitle_languages` | Implemented; no real media probe in local tests (synthetic files are not valid video), so runtime stream-language extraction is UNVERIFIED on real files |

### Local test results

- `normalize` standalone: 8 passed, 0 failed (including all four real release examples, edition tokens, Bolum).
- `sidecar` standalone: 2 passed, 0 failed (sidecar fields/read-only and malformed/namespaced XML).
- `video_role` standalone: 20 passed, 0 failed (including s1/s2 folder parse and Persian written numbers).
- `npx tsc --noEmit`: zero errors under `src/` (pre-existing errors in Trigger files remain outside this change).
- Vite production build: passed.
- Local full Linux cargo tests remain blocked by missing system `glib-2.0`; Windows CI is the compile/test authority.

### Windows CI and installer result

- Previous code run `51571865892` on `ee5b06c`: success, build 13.
- Addendum run `51578143492` on `87fbf95`: cancelled by the newer commit after its Windows compile and organizer/scanner/video-role tests had passed.
- Final run `51580638777` on `c820f64`: **success**. TypeScript check, web production build, TransferEngine tests, main Tauri Rust check, organizer/scanner/video-role/sidecar Rust tests, NSIS build, MSI build and release publish all passed.
- Published release tag `windows-latest`, build 15, commit `c820f64cb6c0db9712fdb9d1d5dc2308b4f5fbab`:
  - `EXOBOX-Setup-windows-x64.exe` — 9,871,032 bytes — SHA-256 `d651e8c5eb85809a028996ff47ca665b1e140cd175456b12eed00d56d4382d17`
  - `EXOBOX-Setup-windows-x64.msi` — 11,313,152 bytes — SHA-256 `49d5c9cb9c48dcac38c1a479a25d70be447b60030926426a64bcb21b9fc86773`
  - Workflow run: https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/51580638777
- No installer was run or installed over the owner's production app.

### Addendum limitations

- FFprobe language extraction is implemented but was not exercised against a valid real video in this environment.
- `metadata.json` support covers common title/year/external-id fields; arbitrary third-party JSON schemas are not claimed.
- `tvshow.nfo` uses a tolerant minimal XML reader, not a full XML validator; unsupported NFO structure is ignored with a warning.
- `MM_PLAY_TIME.ini` is detected as a sidecar file but its timestamps are not interpreted.
- No real archive test was performed; a real-archive Dry Run is still mandatory before transfer.
