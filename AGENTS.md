# AGENTS.md — notes for coding agents

Before you start work on this project, read the private change log:

- Local clone (ignored by git): `.vibe-changes/`
- Remote: `https://github.com/arcteam1405-gif/exobox-vibe-changes.git` (private)

Read `STATE.md`, `NEXT.md`, and the newest file in `changes/`.

After every change, update `changes/YYYY-MM-DD.md`, `STATE.md`, and `NEXT.md`
in `.vibe-changes/`, then commit and push that repository. Write the exact
version, commit hash, files touched, checks run, and what was not verified.

Rules that always apply:

- Windows local builds only. Stay on `feature/storage-completion`; never
  change `main`, force-push, or reset.
- Do not touch the real database (`%APPDATA%\com.cinematec.organizer\cinematec.db`)
  or the real archive in tests.
- Report a version in every status message. Current version: `1.2.1`.

## Agent roster

- web — web coding agent on the cloud VM; branch `agent/web/<topic>`; works only
  in its own isolated worktree.
- windows/Freebuff — Windows local agent; owns `codex/organizer-intelligence`
  and Windows builds. Do not push to that branch.
- codex/Astra — Windows local agent; organizer recognition and reliability work.

`feature/storage-completion` is RELEASE-TRIGGERING: pushing to it publishes the
`windows-latest` prerelease. Push is forbidden for every agent except the owner.
`main` is forbidden without explicit owner permission.
