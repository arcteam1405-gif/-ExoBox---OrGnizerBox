# EXOBOX Phase 1 — Persistent Checklist

Updated: 2026-12-19 (local time)

## Environment / safety
- [x] Local working copy: `C:\Users\Ehsan\AppData\Local\Temp\exobox_phase1\work`
- [x] Production DB read-only audit only; not modified
- [x] Native backup verified (`docs/qa/backups/catalog_before_phase1_20261219-205403.sqlite3`, sha256 `591a0509...`)
- [x] No production repair applied

## Database identity investigation
- [x] Config/log/settings inspected: `catalog/catalog.sqlite3` is the configured catalog DB
- [x] Only two SQLite files exist in project: production DB and the Phase 1 backup
- [x] No `.env`; desktop app DB `cinematec.db` not present in laptop AppData
- [x] Historical 16,215 / 11,157 / 9,928 / 4,994 / 124 figures: not present in any project file; NOT REPRODUCED
- [x] Current catalog DB has 5 titles / 4 sources from pilot runs (`per_site` 2–3); stale manifest schema 1

## Baseline tests
- [x] Baseline preserved: 53 passed, 4 failed
- [x] Exact failures recorded in report (f2m date, jalali conversion, zard age badge, zard cast)

## Bug fixes (regression test written before fix)
- [x] 1 Statistics reconciliation (`stats()` new fields, `coverage()` distinct titles) — PASS
- [x] 2 Schema version guard (reject newer schema; v3→v4 upgrade still works) — PASS
- [x] 3 Documentary classification (genre-only; Zard + plugins + repair script) — PASS
- [x] 4 IMDb rating extraction (legacy + f2m + zard; audit script) — PASS
- [x] 5 Zard link extraction (audio boxes, seasons, episodes, 1080 excluded) — PASS
- [x] 6 HTTP 200 challenge / Anubis detection — PASS

## Verification
- [x] New regression file: 10 passed
- [x] Full suite: 63 passed, 4 pre-existing failed
- [x] Repair/audit scripts tested on local DB copy only (dry-run, apply + backup path)
- [x] Verified changes on shared project; production DB and backup hashes checked

## Open / unverified
- [ ] HexDL source absent — NOT REPRODUCED; mapped to real f2m/zard parsers
- [ ] Dexter 68-link historical count vs 66 links in fixture — NOT REPRODUCED
- [ ] Source-failure isolation: code review only, no new regression test — NOT TESTED
- [ ] 16,215-title historical catalog belongs to another component/external install — unverified
