# 02 — CI build, pre-release and updater path

DATE (UTC): 2026-12-28
AGENT: web
BRANCH: agent/web/organizer-media-fixes
BASE SHA: c2f01d80d47bb06bdc1d832651c2c9c3551ee018
MY SHA: 3e1e3cc0a7256d736bc8b5a04b9dea29bcdf3266
PREVIOUS: roadmap/2026-12-28-web-01-organizer-media-fixes.md @ c2f01d80d47bb06bdc1d832651c2c9c3551ee018
STATUS: TESTED

## What I was asked to do
Add a CI workflow on `agent/web/**` that compiles and tests the app on
windows-latest, builds NSIS + MSI, writes `SHA256SUMS.txt` and
`release-metadata.json` with the proven schema, and publishes a per-run
prerelease `web-build-<run_number>`. Make the updater path consume that release.
Then download the built installer and verify its SHA-256.

## What I actually changed
| File | What changed | Why |
|---|---|---|
| .github/workflows/build-agent-web.yml | new workflow: on push `agent/web/**`, `contents: write`, windows-latest job that copies the proven setup (Node 22, GNU Rust host, MSYS2 MinGW, npm ci guard, subst X:), installs ffmpeg, runs transfer_engine tests, main `--lib --test-threads=1`, lint + build:web, 7 existing + 6 new TS checks, builds NSIS + optional MSI, writes metadata/sums with the exact existing fields, publishes prerelease `web-build-<run>` with title `EXOBOX web agent build <run> (1.2.1)` using `gh` | CI build + pre-release |
| src-tauri/transfer_engine/src/lib.rs | removed source-must-exist check from `enqueue_previewed` (directory previews and command-layer validation stay); `source_check_before_start` now skips the same-volume crash-recovery case where the verified file already sits at the destination | fix 7 failing transfer_engine scenarios from run 1 |
| scripts/update-exobox.ps1 | new optional `-Tag`; default picks the newest non-draft prerelease that carries `release-metadata.json` (tags `windows-latest` or `web-build-<n>`); metadata channel check stays `windows-latest` | updater consumes the new release |
| UPDATE-EXOBOX.cmd | fetches `scripts/update-exobox.ps1` from `agent/web/organizer-media-fixes` | so the cmd uses the updater that knows `web-build-*` |

## Evidence
- Run 1 `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/52253014704` (commit 1636700): FAILED at TransferEngine tests; 23 passed / 7 failed (enqueue source check rejected directory previews; preflight blocked same-volume crash recovery).
- Run 2 `.../runs/52254419328` (commit 8b692e7): TransferEngine tests passed; main lib tests 316 passed / 3 failed (`ffmpeg`/`ffprobe` not found in runner PATH).
- Run 3 `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/actions/runs/52256032816` (commit 3e1e3cc): **success**; steps 10–20 all success (ffmpeg install, transfer_engine tests, main lib tests, lint + build:web, 7 + 6 TS checks, NSIS, MSI, metadata, artifact, publish).
- Release: `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/tag/web-build-3` — tag `web-build-3`, title `EXOBOX web agent build 3 (1.2.1)`, prerelease=true, draft=false, target 3e1e3cc0a7256d736bc8b5a04b9dea29bcdf3266.
- Asset URLs:
  - `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/download/web-build-3/EXOBOX-Setup-windows-x64.exe`
  - `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/download/web-build-3/EXOBOX-Setup-windows-x64.msi`
  - `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/download/web-build-3/SHA256SUMS.txt`
  - `https://github.com/arcteam1405-gif/-ExoBox---OrGnizerBox/releases/download/web-build-3/release-metadata.json`
- Downloaded both assets to this VM: `sha256sum` exe `4f82d21a3fd28b5cf59052387084304fc69c2b17f80eb982409c8ca7d8e5c2c5`, msi `09a95fb46230c45707b0036087525ba75751f5cfcd8ca088c14123036df7be34`; `sha256sum -c SHA256SUMS.txt` → both OK; matches `installerSha256` / `msiSha256` in `release-metadata.json`; exe is a PE32 NSIS installer, msi is an MSI database (Cinematec Mac, x64).
- Metadata schema equals the existing workflow fields (schemaVersion 1, channel windows-latest, repository, productName, identifier, version 1.2.1, buildNumber 3, commitSha, buildDate, prerelease true, installer/msi name+sha256+size, workflowRunUrl).
- `git ls-remote origin refs/heads/agent/web/organizer-media-fixes` after handoff push = handoff commit on top of 3e1e3cc.

## What is still broken
- GUI / installer run / USB: NOT_RUN. The exe was only hashed and identified, never executed on Windows.
- `UPDATE-EXOBOX.cmd` and `scripts/update-exobox.ps1` were NOT run (no PowerShell on this VM): updater change is IMPLEMENTED only.
- `UPDATE-EXOBOX.cmd` now fetches the updater script from `agent/web/organizer-media-fixes`; if this branch is merged elsewhere, point `BRANCH` at the merged branch. The new release tag is `web-build-3`; the rolling `windows-latest` release is untouched.
- MSI step is optional (same as the existing workflow); in run 3 it succeeded.
- New TS checks still use synthetic fixtures and source-wiring assertions, not a running GUI.

## What I did NOT touch
`main`, `feature/storage-completion`, `codex/organizer-intelligence`, `.github/workflows/windows-release.yml`,
version files (1.2.1), DB schema, `catalog_scraper/`, real DB/media, existing tests, existing release workflow.

## For the next agent
FOR: windows
DO THIS FIRST: install/run `web-build-3` from the release link on Windows with isolated AppData and run the GUI smoke (animation tab, offline poster, local trailer, queue needs_review, year warning); then run `UPDATE-EXOBOX.cmd -InfoOnly` to check the updater path.
DO NOT: treat this as VERIFIED for GUI/USB/updater; do not push `feature/storage-completion`; do not merge existing duplicates.

## If I ran out of budget
Clean tree; handoff commit follows 3e1e3cc with `[skip ci]`; release `web-build-3` stays published.
