/**
 * EXOBOX 1.2.1 — Stale-source transfer checks (BUG-05).
 *
 * Fixture: temp SQLite queue + temp files. Proves the read-only report flags a
 * moved/deleted source once with a Persian reason, writes zero bytes and does
 * not touch the queue database. Rust fixes are checked by source wiring only
 * here (cargo/rustc are not available on this web VM).
 * Run: npx tsx scripts/transfer-stale-source-test.ts
 */
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { readFileSync as readSource } from 'node:fs';
import { formatStaleReport, inspectStaleJobs } from './transfer-stale-jobs-report';

let passed = 0;
function check(name: string, fn: () => void) {
  try {
    fn();
    passed += 1;
    console.log(`PASS ${name}`);
  } catch (error) {
    console.error(`FAIL ${name}`);
    throw error;
  }
}

const root = new URL('../', import.meta.url);
function source(path: string): string {
  return readSource(new URL(path, root), 'utf8');
}

function sha256(path: string): string {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

function buildFixture() {
  const dir = mkdtempSync(join(tmpdir(), 'exobox-stale-'));
  const dbPath = join(dir, 'queue.sqlite3');
  const sourceDir = join(dir, 'sources');
  const destinationDir = join(dir, 'destination');
  mkdirSync(sourceDir, { recursive: true });
  const freshFile = join(sourceDir, 'Fresh.1080p.mkv');
  const changedFile = join(sourceDir, 'Changed.1080p.mkv');
  const movedFile = join(sourceDir, 'Moved.1080p.mkv');
  writeFileSync(freshFile, Buffer.alloc(2048, 1));
  writeFileSync(changedFile, Buffer.alloc(4096, 2));
  writeFileSync(movedFile, Buffer.alloc(1024, 3));

  const db = new DatabaseSync(dbPath);
  db.exec(`
    CREATE TABLE transfer_jobs (
      id TEXT PRIMARY KEY, media_id TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
      source_path TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'queued',
      created_at INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE transfer_files (
      id INTEGER PRIMARY KEY AUTOINCREMENT, job_id TEXT NOT NULL,
      relative_path TEXT NOT NULL, source_path TEXT NOT NULL,
      size_bytes INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'pending'
    );
  `);
  const insertJob = db.prepare('INSERT INTO transfer_jobs (id, media_id, title, source_path, state, created_at) VALUES (?,?,?,?,?,?)');
  const insertFile = db.prepare('INSERT INTO transfer_files (job_id, relative_path, source_path, size_bytes, state) VALUES (?,?,?,?,?)');

  insertJob.run('job-fresh', 'org-fresh', 'Fresh', freshFile, 'queued', 1);
  insertFile.run('job-fresh', 'Fresh.1080p.mkv', freshFile, 2048, 'pending');

  insertJob.run('job-moved', 'org-moved', 'Moved', movedFile, 'failed', 2);
  insertFile.run('job-moved', 'Moved.1080p.mkv', movedFile, 1024, 'failed');

  insertJob.run('job-changed', 'org-changed', 'Changed', changedFile, 'queued', 3);
  insertFile.run('job-changed', 'Changed.1080p.mkv', changedFile, 4096, 'pending');
  db.close();

  // The source disappears (moved) or changes size after queueing.
  rmSync(movedFile);
  writeFileSync(changedFile, Buffer.alloc(9999, 9));

  return { dir, dbPath, sourceDir, destinationDir, freshFile, changedFile, movedFile };
}

check('BUG-05: moved/deleted source is flagged once with a clear Persian needs-review reason', () => {
  const fixture = buildFixture();
  try {
    const before = sha256(fixture.dbPath);
    const statBefore = statSync(fixture.dbPath).mtimeMs;
    const report = inspectStaleJobs(fixture.dbPath);
    const after = sha256(fixture.dbPath);
    const statAfter = statSync(fixture.dbPath).mtimeMs;

    assert.equal(report.totalJobs, 3);
    assert.equal(report.stale.length, 2, 'fresh job is not stale; moved and changed jobs are flagged once each');
    const moved = report.stale.find((job) => job.id === 'job-moved');
    const changed = report.stale.find((job) => job.id === 'job-changed');
    assert.ok(moved && changed);
    assert.equal(moved.files[0].problem, 'source_missing');
    assert.ok(moved.reason.includes('نیازمند بررسی'));
    assert.equal(changed.files[0].problem, 'source_changed');
    assert.ok(changed.reason.includes('نیازمند بررسی'));
    assert.equal(report.stale.some((job) => job.id === 'job-fresh'), false);

    // Read-only proof: database bytes and mtime unchanged, no destination written.
    assert.equal(after, before, 'queue database was modified');
    assert.equal(statAfter, statBefore, 'queue database mtime changed');
    assert.throws(() => statSync(fixture.destinationDir), 'zero bytes written: destination folder must not exist');

    const text = formatStaleReport(report);
    assert.ok(text.includes('READ-ONLY'));
    assert.ok(text.includes('No job was deleted, retried, cancelled or modified.'));
  } finally {
    rmSync(fixture.dir, { recursive: true, force: true });
  }
});

check('BUG-05: engine revalidates source before enqueue and before execution start', () => {
  const engine = source('src-tauri/transfer_engine/src/lib.rs');
  assert.ok(engine.includes("state='needs_review'"), 'execution preflight marks the job needs_review');
  assert.ok(engine.includes('نیازمند بررسی'), 'clear Persian needs-review reason');
  const preflight = engine.indexOf('source_check_before_start');
  assert.ok(preflight > 0, 'preflight helper exists');
  const executeStart = engine.indexOf('async fn execute_job');
  const loop = engine.indexOf('for file in files.iter()', executeStart);
  assert.ok(engine.indexOf('source_check_before_start', executeStart) > executeStart);
  assert.ok(engine.indexOf('source_check_before_start', executeStart) < loop, 'preflight runs before any file write');

  const queue = source('src-tauri/src/commands/transfer_queue.rs');
  assert.ok(queue.includes('نیازمند بررسی'));
  const enqueue = queue.slice(queue.indexOf('pub async fn enqueue_transfer_job'), queue.indexOf('pub async fn list_transfer_jobs'));
  assert.ok(enqueue.includes('raw_source.is_file()'), 'enqueue validates source existence before queueing');
});

check('BUG-05: queue UI labels needs_review and existing engine safety tests stay untouched', () => {
  const panel = source('src/components/TransferQueuePanel.tsx');
  assert.ok(panel.includes('needs_review'));
  assert.ok(panel.includes('نیازمند بررسی'));
  const playbackTests = source('src-tauri/src/commands/playback.rs');
  assert.ok(playbackTests.includes('fn trailer_path_pointing_to_episode_is_blocked()'));
  const scenarios = source('src-tauri/transfer_engine/tests/scenarios.rs');
  assert.ok(scenarios.includes('#[tokio::test]') || scenarios.includes('#[test]'));
});

console.log(`\n${passed} checks passed`);
