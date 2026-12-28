# SKILL — Multi-Agent Handoff Protocol

Version: 1
Scope: any repository worked on by more than one AI agent.
Copy this file unchanged into every project.
Project-specific facts belong in AGENTS.md, never here.

## 0. Why this exists

Work has been lost twice:
1. Agents wrote reports but never pushed code. The next agent built on air.
2. Agents were told "do not push", so their commits died with the session.

This protocol makes every session inherit the previous one, and makes an
unpushed claim impossible to disguise as progress.

## 1. Four files, four jobs

| File | Job | Must never do |
|---|---|---|
| `AGENTS.md` | Facts about THIS repo: agent names, branches, forbidden paths | General rules |
| `SKILL.md` | This protocol. Identical in every project | Project facts |
| `ROADMAP.md` (repo root) | Routing table: who / what / which file / which SHA | Long explanations |
| `roadmap/*.md` | One file per session: what actually happened | Priority planning |

`ROADMAP.md` lives OUTSIDE the `roadmap/` folder, at repo root.
Existing `docs/` keeps its own role. Do not duplicate it.

## 2. Reading budget — hard limit

Per session read exactly these five files:

1. `AGENTS.md`
2. `SKILL.md`
3. `ROADMAP.md`
4. Your assigned handoff in `roadmap/`
5. The file named in its `PREVIOUS:` field

That is the whole budget.
Reading the entire `roadmap/` folder is a violation.
Auditing the whole repository is a violation.
Read source files only when the assigned task requires them.
Need more context? State which file and why in one line, then continue.
Never silently expand scope.

## 3. File naming

```
roadmap/<YYYY-MM-DD>-<agent>-<NN>-<slug>.md
```

- Date: UTC, from `date -u +%F`
- `<agent>`: your name exactly as listed in AGENTS.md
- `<NN>`: `01`, `02`, … your sequence for that day
- `<slug>`: 2–4 lowercase words, hyphens

Example: `roadmap/2026-12-28-linux-01-workflow-split.md`

Date alone collides when two agents work the same day. Never omit agent or NN.

## 4. Claim before code

1. Open `ROADMAP.md`. Find a row where `FOR` = your name and `STATUS` = `OPEN`.
2. Change that row: `STATUS` → `IN-PROGRESS`, `OWNER` → your name.
3. Commit and push **that one-line change alone**, nothing else.
4. Push rejected? Someone claimed it first. Return to step 1, pick another row.
5. Only after the claim push succeeds may you touch source code.

Never edit a row whose `OWNER` is another agent. Never claim two rows at once.

## 5. Verify the past before trusting it

A handoff is a claim, not proof. Before building on it:

```
git cat-file -t <PREVIOUS_SHA>
git show --stat <PREVIOUS_SHA>
```

- Both succeed and the file list matches the handoff → proceed.
- Either fails, or the SHA is unreachable → **STOP**. Write your handoff with
  `STATUS: BLOCKED`, name the missing SHA, report it.

Do not reimplement the missing work silently. Do not assume it existed.
Do not guess an equivalent commit.

## 6. Append-only

- Never edit or delete another agent's handoff file.
- Disagree with one? Write a new file and reference it in `PREVIOUS:`.
- `ROADMAP.md`: append new rows to the END only.
- Merge conflict in `ROADMAP.md` → **keep BOTH rows**. Never drop a row.
- Never rewrite history: no force-push, no rebase, no reset, no branch deletion.

## 7. Evidence rules

Use only these words, and only with the proof listed:

| Status | Required proof |
|---|---|
| `VERIFIED` | Ran on the target OS, saw the result. Paste the output. |
| `TESTED` | Unit / fixture / simulated only. Say which, and what it does NOT cover. |
| `IMPLEMENTED` | Code written, never executed. |
| `BLOCKED` | Name the exact blocker and the exact next command. |
| `FAILED` | Paste the failing output. |

Hard distinctions:
- Compiling is not running.
- A green CI is not a working GUI.
- A helper function existing is not a feature being connected.
- A filtered test run is not the full suite.
- Zero tests executed is not a pass.

If nothing ran, write literally: `NOTHING EXECUTED`.

## 8. Push rules

- Push only to your own branch: `agent/<name>/<topic>`
- Never push to the branch marked `RELEASE-TRIGGERING` in AGENTS.md.
  Pushing there may publish a release and overwrite or delete existing artifacts.
- Never touch `main` without explicit owner permission.
- Never commit: secrets, tokens, cookies, real databases, media files,
  installers, `node_modules`, build output, personal paths.
- A local commit is not a delivery. Say "committed locally, not pushed" if so.

## 9. Handoff template — copy exactly

```
# <NN> — <title>

DATE (UTC):
AGENT:
BRANCH:
BASE SHA:
MY SHA:
PREVIOUS: <filename> @ <sha>
STATUS: VERIFIED | TESTED | IMPLEMENTED | BLOCKED | FAILED

## What I was asked to do
One paragraph. No more.

## What I actually changed
| File | What changed | Why |
|---|---|---|

## Evidence
Command → exit code → key output lines.
If nothing ran: NOTHING EXECUTED.

## What is still broken
Bullet list, specific. This is the most important section.
Name the file and the symptom, not a vague area.

## What I did NOT touch
Files and areas deliberately left alone, so the next agent does not redo them.

## For the next agent
FOR: <agent name>
DO THIS FIRST: <one exact action or command>
DO NOT: <the trap you already found>

## If I ran out of budget
Half-finished files. Uncommitted state. Exact resume point.
```

Target length: under 150 lines. Code first, handoff last.

## 10. ROADMAP.md row format

Append one line. Keep it under 200 characters.

```
| DATE | FOR | STATUS | OWNER | FILE | SHA | ONE-LINE SUMMARY |
```

Example:
```
| 2026-12-28 | linux | OPEN | — | roadmap/2026-12-28-linux-01-workflow-split.md | — | separate CI from release; stop auto-publish |
```

`SHA` is `—` until the work is pushed. A row whose SHA does not exist on the
remote is invalid and must be marked `BLOCKED`.

## 11. Failure is a valid deliverable

Out of tokens? Blocked? Failed? Mid-edit?
You still write the handoff before the session ends.
A partial honest handoff is worth more than a silent session.
Never end without writing it. Never end with only a plan.

## 12. Anti-loop

- Do not retry a failed command without a new hypothesis.
- After three failed attempts: stop, write `BLOCKED`, record what you learned.
- Do not introduce new architecture unless the existing one demonstrably
  cannot support the required behaviour.
- Do not spend the session writing documentation.
- Do not weaken, skip or delete a test to make a run green.
- Do not create a second implementation of something that already exists.

## 13. Session start — exact order

1. Read the five files in section 2. Nothing else.
2. Verify repo state:
   `git rev-parse --show-toplevel`
   `git branch --show-current`
   `git rev-parse HEAD`
   `git status --short --branch`
   Mismatch with AGENTS.md → report it, do not auto-switch branches.
3. Verify the previous SHA per section 5.
4. Claim your row per section 4.
5. Write a failing test that reproduces the problem.
6. Implement the smallest fix.
7. Run the specific test, then the broader suite.
8. Push to your own branch.
9. Write your handoff. Append your row.
10. Report in under 200 words: what is verified, what is broken, next exact step.
