# AGENTS.md — notes for coding agents

Version: 1.2.1 (app DB schema 6, catalog scraper schema 5).
Last navigation update: 2026-12-28.

Before you start work on this project, read the private change log:

- Local clone (ignored by git): `.vibe-changes/`
- Remote: `https://github.com/arcteam1405-gif/exobox-vibe-changes.git` (private)

Read `STATE.md`, `NEXT.md`, and the newest file in `changes/`.

After every change, update `changes/YYYY-MM-DD.md`, `STATE.md`, and `NEXT.md`
in `.vibe-changes/`, then commit and push that repository. Write the exact
version, commit hash, files touched, checks run, and what was not verified.

## Start here — where to go for what

This file is the entry point. `SKILL.md` is the multi-agent protocol.
`ROADMAP.md` is the live routing table. `roadmap/*.md` has one handoff per session.
`AI/START_HERE.md` is the short quick-start for the 1.2.1 Organizer work.
`AI/HANDOFF/` has durable handoffs; `AI/DATA_MAP.md` maps data ownership.
`docs/` is the durable reference; `docs/archive/` is history only and is not
current state. `MASTER_INDEX.md` maps every document, including the archive.

Read in this order (the reading budget in `SKILL.md` still applies):

1. `AGENTS.md` (this file)
2. `SKILL.md`
3. `ROADMAP.md`
4. your assigned handoff in `roadmap/` or the relevant file in `AI/HANDOFF/`
5. only the durable docs and source files your task needs.

### Task routing

| I need to... | Go to |
|---|---|
| Quick start for 1.2.1 Organizer and catalog recovery | `AI/START_HERE.md` |
| See current state, limits and next step | `AI/HANDOFF/ORGANIZER.md`, `AI/HANDOFF/CATALOG_RECOVERY.md`, `AI/HANDOFF/OFFLINE_ENRICHMENT.md`, newest `roadmap/*.md` |
| Understand data paths, catalog selection and schema | `AI/DATA_MAP.md`, `docs/database/` |
| Work on Organizer UI, metadata completion or repair | `AI/HANDOFF/OFFLINE_ENRICHMENT.md`, `AI/HANDOFF/CATALOG_RECOVERY.md`, `roadmap/2026-12-28-web-01-organizer-media-fixes.md`, `roadmap/2026-12-28-web-03-gaps.md`, `roadmap/2026-12-28-astra-01-offline.md`, `roadmap/2026-12-28-windows-01-catalog-recovery.md` |
| Work on CI, build, release or updater | `.github/workflows/` (including `integration-checks.yml`), `roadmap/2026-12-28-web-02-ci-build-release.md`, `docs/development/RELEASE_PIPELINE.md` |
| Find known bugs, risks and the work queue | GitHub Issues (labels `p0`, `p1`, `p2`, `security`, `ci`, `data`, `organizer`, `verification`) and `docs/qa/BUG_REGISTER.md` |
| Find old phase/stage/health reports and old handoffs | `docs/archive/reports/` and `docs/archive/handoffs/` (see `MASTER_INDEX.md`) |
| Find durable architecture, database or scraper docs | `docs/README.md` and its map |
| Check branch, push and handoff rules | `SKILL.md` and this file |

### Current branch map (verified 2026-12-28, after PR #2)

- `integration` = `91825b3` is the central read-only test target and the most
  complete branch (1.2.1 Organizer work plus catalog recovery merged in PR #2).
  `agent/windows/catalog-recovery` (`83a0af8`) was merged into `integration`.
- `agent/astra/offline-first-organizer` = `823e351`; PR #1 is still a draft
  (base `agent/web/organizer-media-fixes`, head `agent/astra/offline-first-organizer`).
- `agent/web/organizer-media-fixes` = `fe988b6` is an ancestor of `integration`.
- `codex/organizer-intelligence` = `1a0e6d5` is behind `integration`.
- `main` = `b95e0de` is behind the 1.2.1 work. Do not treat `main` as current.
- `feature/storage-completion` (remote `d35d9c0`) is RELEASE-TRIGGERING.
- Local-only Windows/workspace commits `c817fae` (B1 fix) and `5e14b52` (Stage 0
  docs) are not on GitHub. See issue #3 before touching them.
- Pushes and pull requests into `integration` run
  `.github/workflows/integration-checks.yml` (read-only, no release).

Rules that always apply:

- Windows local builds only. Never change `main`, force-push, or reset.
- Work on your own `agent/<name>/<topic>` branch in an isolated worktree and
  open a pull request into `integration`. Rebase/cherry-pick the integration
  base only if the owner asks; never rewrite shared history.
- Do not touch the real library database, the real catalog selected by
  `settings.json`, or the real media archive in tests. Use point-in-time
  copies under `EXOBOX-LAB` for experiments.
- Report a version in every status message. Current version: `1.2.1`.
- Documentation-only changes are allowed on `agent/<name>/<topic>` branches.
  Never add application code on a docs branch.

## Agent roster

- web — web coding agent on the cloud VM; branch `agent/web/<topic>`; works only
  in its own isolated worktree.
- windows/Freebuff — Windows local agent; owns `codex/organizer-intelligence`
  and Windows builds. Do not push to that branch.
- codex/Astra — Windows local agent; organizer recognition and reliability work;
  branch `agent/astra/offline-first-organizer`.
- buffy — docs/GitHub organization agent (cloud VM); branch `agent/buffy/<topic>`;
  docs, navigation and issue triage only; never writes application code.

`feature/storage-completion` is RELEASE-TRIGGERING: pushing to it publishes the
`windows-latest` prerelease. Push is forbidden for every agent except the owner.
`main` is forbidden without explicit owner permission.

## Integration branch

- `integration` is the central read-only test target. Pushes and pull requests
  into it run `.github/workflows/integration-checks.yml` (no release, no write).
- `.github/workflows/windows-release.yml` triggers only on
  `feature/storage-completion`; `.github/workflows/build-agent-web.yml`
  triggers only on `agent/web/**` and publishes a pre-release. Do not push to
  those branches unless the owner asks.
- Known integration state: `integration` (`91825b3`, merge of PR #2 for
  `agent/windows/catalog-recovery`), Astra offline-first (`823e351`, PR #1
  draft), web fixes (`agent/web/organizer-media-fixes`, `fe988b6`).
