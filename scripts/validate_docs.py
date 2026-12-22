"""Validate EXOBOX references against this checkout and disposable SQLite databases."""
import ast
import json
import logging
import re
import sys
import tempfile
from collections import Counter
from contextlib import closing
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from catalog_scraper.config import Settings
from catalog_scraper.store import Store

DOC = ROOT / "docs"
QA = DOC / "qa"
REQUIRED = {
    "project": "PROJECT_OVERVIEW PROJECT_HISTORY PROJECT_REQUIREMENTS PROJECT_CURRENT_STATE PROJECT_ROADMAP",
    "architecture": "SYSTEM_ARCHITECTURE PROJECT_STRUCTURE MODULE_REFERENCE DATA_FLOW DEPENDENCIES ARCHITECTURE_DECISIONS",
    "instructions": "PHASE_01 PHASE_02 PHASE_03 PHASE_04",
    "database": "DESKTOP_SCHEMA DATABASE_OVERVIEW DATABASE_SCHEMA DATABASE_RELATIONSHIPS DATABASE_MIGRATIONS DATABASE_STATISTICS DATABASE_INTEGRITY DATABASE_BACKUP_AND_RESTORE",
    "scrapers": "SCRAPER_ARCHITECTURE HEXDL FILM2MEDIA ZARDFILM SOURCE_INTEGRATION_GUIDE",
    "metadata": "METADATA_PIPELINE IMDB_EXTRACTION AGE_RATINGS CONTENT_WARNINGS DOCUMENTARY_CLASSIFICATION",
    "media": "MEDIA_PIPELINE POSTERS_AND_BANNERS TRAILER_PROCESSING MEDIA_VALIDATION DOWNLOAD_MANAGEMENT STORAGE_MANAGEMENT",
    "development": "DEVELOPMENT_SETUP WINDOWS_ENVIRONMENT CONFIGURATION TROUBLESHOOTING",
    "history": "CHANGELOG FILE_CHANGE_HISTORY ENGINEERING_DECISIONS SESSION_HISTORY",
    "handover": "AI_HANDOVER DEVELOPER_HANDOVER NEXT_ACTIONS RESUME_INSTRUCTIONS",
    "qa": "DUPLICATE_REVIEW TESTING_GUIDE TEST_RESULTS BUG_REGISTER REGRESSION_TESTS KNOWN_ISSUES EXOBOX_CURRENT_STATE EXOBOX_AUTONOMOUS_TASK_QUEUE DOCUMENTATION_AUDIT EXOBOX_FINAL_ENGINEERING_REPORT EXOBOX_PHASE_01_REPORT EXOBOX_PHASE_02_REPORT EXOBOX_PHASE_03_REPORT EXOBOX_PHASE_04_REPORT",
}
errors = []
counts = Counter()


def read(path):
    return path.read_text(encoding="utf-8-sig")


def check(ok, label):
    if not ok:
        errors.append(label)


def schema():
    doc = read(DOC / "database/DATABASE_SCHEMA.md")
    blocks = dict(re.findall(r"^## [0-9]+\. `(\w+)`(.*?)(?=^## |\Z)", doc, re.S | re.M))
    with tempfile.TemporaryDirectory() as work, closing(
        Store(Settings(root=Path(work)), logging.getLogger("audit"))
    ) as store:
        db = store.conn
        tables = {r[0] for r in db.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'"
            " AND name NOT LIKE 'titles_fts%'")}
        check(tables == blocks.keys(), f"tables: {tables ^ blocks.keys()}")
        for name in sorted(tables):
            rows = {r[0]: r[1:] for r in re.findall(
                r"^\| `(\w+)` \| (\w+) \| (.*?) \| (.*?) \| ([^|]+)\|", blocks.get(name, ""), re.M)}
            columns = list(db.execute(f'PRAGMA table_info("{name}")'))
            check(rows.keys() == {r[1] for r in columns}, f"{name}: column list")
            for _, col, kind, nn, default, pk in columns:
                if col not in rows:
                    continue
                dtype, null, value, key = rows[col]
                check(dtype == kind and null.split()[0] == ("NOTNULL" if nn else "NULL")
                      and value.strip("`") == str(default)
                      and (not pk or "PK" in null or key.strip() == f"pk{pk}"), f"{name}.{col}")
            counts["columns"] += len(columns)
        indexes = {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='index' AND sql IS NOT NULL")}
        check(set(re.findall(r"`(idx_\w+)`", doc)) == indexes, "index list")
        for (obj,) in db.execute("SELECT name FROM sqlite_master WHERE type IN ('trigger','view')"):
            check(f"`{obj}`" in doc, obj)
        view = [r[1] for r in db.execute("PRAGMA table_info(v_catalog)")]
        check(", ".join(view) in " ".join(doc.split()), "v_catalog columns")
        counts.update(tables=len(tables), indexes=len(indexes))


def main():
    index = read(DOC / "README.md")
    paths = [DOC / "README.md"]
    for folder, titles in REQUIRED.items():
        for title in titles.split():
            path = DOC / folder / (title + ".md")
            check(path.is_file() and path.stat().st_size > 80, f"missing {title}")
            check(f"({folder}/{title}.md)" in index, f"index: {title}")
            if path.exists():
                paths.append(path)
    scripts = json.loads(read(ROOT / "package.json"))["scripts"]
    tests, methods = {}, set()
    for path in (ROOT / "catalog_scraper").rglob("*.py"):
        tree = ast.parse(read(path))
        if path.name.startswith("test_"):
            tests[path.name] = {node.name for node in ast.walk(tree)
                                if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
                                and node.name.startswith("test_")}
        for node in tree.body:
            if isinstance(node, ast.ClassDef):
                methods.update(f"{node.name}.{n.name}" for n in node.body if hasattr(n, "name"))
                methods.update(f"{node.name}.{n.target.id}" for n in node.body
                               if isinstance(n, ast.AnnAssign) and isinstance(n.target, ast.Name))
    names = set().union(*tests.values())
    for path in paths:
        body = read(path)
        file = path.name
        counts["docs"] += 1
        for link in re.findall(r"\]\(([^)]+)\)", body):
            if link.startswith(("http:", "https:", "#", "mailto:")):
                continue
            target = (path.parent / unquote(link.partition("#")[0])).resolve()
            check(target.is_relative_to(ROOT) and target.exists(), f"{file}: link {link}")
            counts["links"] += 1
        for graph in re.findall(r"^```mermaid\s*\n(.*?)^```", body, re.S | re.M):
            check(graph.startswith(("flowchart", "graph", "sequenceDiagram", "erDiagram", "stateDiagram"))
                  and len(graph.splitlines()) > 2, f"{file}: Mermaid")
            counts["diagrams"] += 1
        if re.match("EXOBOX_PHASE_0[123]_REPORT", file):
            continue  # Preserve historical references as recorded.
        for value in re.findall(r"(?<!`)`([^`\n]+)`(?!`)", body):
            if re.fullmatch(r"(?:catalog_scraper|src-tauri|src|scripts|docs|extension|scraper)/[\w./-]+\.(?:py|rs|ts|tsx|md|json|yaml|log|sqlite3|sql|toml)", value):
                check((ROOT / value).is_file(), f"{file}: path {value}")
                counts["files"] += 1
            if re.fullmatch(r"(?:Store|Runner|Settings|HttpClient|SiteConfig|LoginManager)\.\w+", value):
                check(value in methods, f"{file}: symbol {value}")
                counts["symbols"] += 1
            if re.fullmatch(r"test_\w+(?:\.py(?:::\w+)?)?", value) and "phaseN" not in value:
                name, _, func = value.partition("::")
                check((name in tests and (not func or func in tests[name])) if name.endswith(".py")
                      else name in names, f"{file}: {value}")
                counts["test_refs"] += 1
        for cmd in re.findall(r"npm run ([\w:-]+)", body):
            check(cmd in scripts, f"{file}: npm {cmd}")
    for path in DOC.rglob("*.md"):
        check(not re.search(r"(?im)^\s*(?:F2M_(?:USERNAME|PASSWORD)|TMDB_API_KEY)\s*=\s*['\"]?[a-z0-9_@.-]{5,}|-----BEGIN (?:RSA |EC )?PRIVATE KEY-----", read(path)),
              f"{path.name}: inspect credential assignment")
    settings = Settings()
    check(not settings.f2m_username and not settings.f2m_password, "credential defaults")
    check(counts["diagrams"] >= 9, "missing diagrams")
    bugs = read(QA / "BUG_REGISTER.md")
    blocks = re.findall(r"^## (EXO-BUG-\d{4})(.*?)(?=^## |\Z)", bugs, re.S | re.M)
    ids = {i for i, _ in blocks}
    fixed = sum("FIXED VERIFIED" in body for _, body in blocks)
    counts["fixed"] = fixed
    for ident, body in blocks:
        status = next((line for line in body.splitlines() if "Severity" in line), "")
        check(("OPEN" in status) != ("FIXED VERIFIED" in status), f"{ident}: ambiguous status")
    check(len(ids) == len(blocks) >= 21, "bug ids")
    for ident, body in blocks:
        for field in ("Severity", "Priority", "Status", "Affected", "Original behavior", "Expected behavior",
                      "Reproduction", "Root cause", "correction", "Compatibility", "Regression",
                      "command", "Before", "After", "Remaining risks", "Rollback", "Evidence"):
            check(field.lower() in body.lower(), f"{ident}: {field}")
        if "FIXED VERIFIED" in body:
            check(any(t in body for t in names) or "rust_after.log" in body, f"{ident}: test evidence")
    counts["bugs"] = len(ids)
    queue = read(QA / "EXOBOX_AUTONOMOUS_TASK_QUEUE.md")
    tasks = re.findall(r"^\| (TASK-\d+) \|.*", queue, re.M)
    check(len(tasks) == len(set(tasks)) >= 20, "queue ids")
    counts["tasks"] = len(tasks)
    statuses = Counter()
    for row in queue.splitlines():
        if not row.startswith("| TASK-"):
            continue
        fields = [v.strip() for v in row.split("|")[1:-1]]
        check(len(fields) == 9 and all(fields), fields[0])
        if len(fields) == 9:
            statuses[fields[6]] += 1
    valid = "PENDING IN_PROGRESS TESTING VERIFIED PARTIALLY_VERIFIED FAILED BLOCKED NOT_REPRODUCED DEFERRED"
    check(set(statuses) <= set(valid.split()), "task status")
    report = read(QA / "EXOBOX_FINAL_ENGINEERING_REPORT.md") if (QA / "EXOBOX_FINAL_ENGINEERING_REPORT.md").exists() else ""
    for state, total in statuses.items():
        check(f"| {state} | {total} |" in report, f"report: {state}")
    check(all(set(re.findall(r"EXO-BUG-\d{4}", read(p))) <= ids for p in paths), "unknown bug reference")
    check(all(set(re.findall(r"TASK-\d{3}", read(p))) <= set(tasks) for p in paths), "unknown task reference")
    web = "\n".join(read(p) for p in (ROOT / "src").rglob("*.ts*") if p.is_file())
    ipc = set(re.findall(r"""invokeCommand(?:<[^;()]*?>)?\(\s*['"](\w+)['"]""", web))
    rust = read(ROOT / "src-tauri/src/lib.rs").split("invoke_handler")[-1]
    handlers = set(re.findall(r"commands::\w+::(\w+)", rust))
    check(ipc and ipc <= handlers, f"missing IPC: {ipc - handlers}")
    counts["ipc"] = len(ipc)
    for p in (QA / "final_python.log", QA / "rust_after.log"):
        if not p.exists():
            check(False, str(p))
            continue
        log = read(p)
        total = re.search(r"(\d+) passed", log)
        passed = len(re.findall(r" PASSED\s+\[|^test .* \.\.\. ok$", log, re.M))
        check(total and passed == int(total[1]) and f"{passed} passed" in report, p.name)
    for filename in ("migration_pilot.json", "migration_snapshot.json"):
        result = json.loads(read(QA / filename))
        for phase in ("before", "after"):
            record = result[phase]
            check(record["integrity"] == ["ok"] and not record["foreign_key_violations"]
                  and record["counts"]["titles"] == result["v_catalog"], filename)
        check(result["fts"] == result["reopen"] == "ok", filename)
    print(dict(statuses))
    stats = json.loads(read(QA / "phase3_production_snapshot.json"))["counts"]
    dictionary = read(DOC / "database/DATABASE_STATISTICS.md")
    for key, n in stats.items():
        if isinstance(n, int) and key != "meta":
            check(f"`{key}` | {n:,}" in dictionary, f"stats: {key}")
    schema()
    print(dict(counts))
    for error in sorted(set(errors)):
        print(error)
    print("FAILED" if errors else "PASS")
    return int(bool(errors))


if __name__ == "__main__":
    sys.exit(main())
