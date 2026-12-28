# AGENTS.md — notes for coding agents

Before you start work on this project, read the private change log:

- Local clone (ignored by git): `.vibe-changes/`
- Remote: `https://github.com/arcteam1405-gif/exobox-vibe-changes.git` (private)

Read `STATE.md`, `NEXT.md`, and the newest file in `changes/`.

After every change, update `changes/YYYY-MM-DD.md`, `STATE.md`, and `NEXT.md`
in `.vibe-changes/`, then commit and push that repository. Write the exact
version, commit hash, files touched, checks run, and what was not verified.

Rules that always apply:

- Windows local builds only. Never change `main`, force-push, or reset.
- Work on your own `agent/<name>/<topic>` branch in an isolated worktree and
  open a pull request into `integration`. Rebase/cherry-pick the integration
  base only if the owner asks; never rewrite shared history.
- Do not touch the real library database, the real catalog selected by
  `settings.json`, or the real media archive in tests. Use point-in-time
  copies under `EXOBOX-LAB` for experiments.
- Report a version in every status message. Current version: `1.2.1`.

## Agent roster

- web — web coding agent on the cloud VM; branch `agent/web/<topic>`; works only
  in its own isolated worktree.
- windows/Freebuff — Windows local agent; owns `codex/organizer-intelligence`
  and Windows builds. Do not push to that branch.
- codex/Astra — Windows local agent; organizer recognition and reliability work;
  branch `agent/astra/offline-first-organizer`.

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
- Known integration state: `agent/astra/offline-first-organizer` (`823e351`),
  web fixes (`agent/web/organizer-media-fixes`) and the Windows catalog
  recovery branch `agent/windows/catalog-recovery`.
