/**
 * EXOBOX 1.2.1 — READ-ONLY stale-source transfer job report (BUG-05).
 *
 * Reports transfer jobs whose source missing/changed so the owner can review
 * them once instead of triggering repeated failed attempts. This script opens
 * the queue database strictly read-only (`readOnly: true`) and NEVER deletes,
 * retries, cancels or modifies anything.
 *
 * Usage:
 *   npx tsx scripts/transfer-stale-jobs-report.ts <queue.sqlite3>
 */
import { statSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { pathToFileURL } from 'node:url';

export interface StaleFile {
  relativePath: string;
  sourcePath: string;
  expectedSize: number | null;
  state: string;
  problem: 'source_missing' | 'source_changed' | 'file_skipped';
  reason: string;
}

export interface StaleJob {
  id: string;
  title: string;
  mediaId: string;
  state: string;
  jobKind: string;
  sourcePath: string;
  files: StaleFile[];
  reason: string;
}

export interface StaleReport {
  totalJobs: number;
  activeStates: string[];
  stale: StaleJob[];
}

const REASON_MISSING = 'فایل منبع پیدا نشد یا در دسترس نیست (هارد قطع شده یا فایل جابه‌جا/حذف شده)؛ این کار نیازمند بررسی است و دوباره تلاش نمی‌شود.';
const REASON_CHANGED = 'حجم فایل منبع پس از صف‌بندی تغییر کرده است؛ این کار نیازمند بررسی است و دوباره تلاش نمی‌شود.';

const TERMINAL_STATES = new Set(['completed', 'cancelled', 'skipped']);

function checkFile(sourcePath: string, expectedSize: number | null): { problem: StaleFile['problem']; reason: string } | null {
  if (!sourcePath) return { problem: 'source_missing', reason: REASON_MISSING };
  let info;
  try {
    info = statSync(sourcePath, { throwIfNoEntry: true });
  } catch {
    return { problem: 'source_missing', reason: REASON_MISSING };
  }
  if (!info.isFile()) return { problem: 'source_missing', reason: REASON_MISSING };
  if (expectedSize !== null && expectedSize > 0 && info.size !== expectedSize) {
    return { problem: 'source_changed', reason: REASON_CHANGED };
  }
  return null;
}

/** Read-only inspection of a transfer queue SQLite database. */
export function inspectStaleJobs(dbPath: string): StaleReport {
  const db = new DatabaseSync(dbPath, { readOnly: true });
  try {
    const jobs = db
      .prepare('SELECT id, media_id, title, state, source_path FROM transfer_jobs ORDER BY created_at, id')
      .all() as Array<Record<string, unknown>>;
    const filesByJob = new Map<string, Array<Record<string, unknown>>>();
    const files = db
      .prepare('SELECT job_id, relative_path, source_path, size_bytes, state FROM transfer_files ORDER BY id')
      .all() as Array<Record<string, unknown>>;
    for (const file of files) {
      const jobId = String(file.job_id ?? '');
      const list = filesByJob.get(jobId);
      if (list) list.push(file);
      else filesByJob.set(jobId, [file]);
    }
    const stale: StaleJob[] = [];
    for (const job of jobs) {
      const id = String(job.id ?? '');
      const state = String(job.state ?? '');
      if (TERMINAL_STATES.has(state)) continue;
      const jobFiles = filesByJob.get(id) ?? [];
      const staleFiles: StaleFile[] = [];
      for (const file of jobFiles) {
        const fileState = String(file.state ?? 'pending');
        if (fileState === 'done') continue;
        const sourcePath = String(file.source_path ?? '');
        const expectedSize =
          typeof file.size_bytes === 'number' && file.size_bytes > 0 ? file.size_bytes : null;
        const checked = checkFile(sourcePath, expectedSize);
        if (checked) {
          staleFiles.push({
            relativePath: String(file.relative_path ?? ''),
            sourcePath,
            expectedSize,
            state: fileState,
            problem: checked.problem,
            reason: checked.reason,
          });
        }
      }
      // A job whose root source path is gone is stale even if file rows are incomplete.
      if (staleFiles.length === 0) {
        const rootSource = String(job.source_path ?? '');
        const rootCheck = checkFile(rootSource, null);
        if (rootCheck) {
          staleFiles.push({
            relativePath: '',
            sourcePath: rootSource,
            expectedSize: null,
            state: 'job',
            problem: rootCheck.problem,
            reason: rootCheck.reason,
          });
        }
      }
      if (staleFiles.length === 0) continue;
      const first = staleFiles[0];
      stale.push({
        id,
        title: String(job.title ?? ''),
        mediaId: String(job.media_id ?? ''),
        state,
        jobKind: 'media',
        sourcePath: first.sourcePath,
        files: staleFiles,
        reason: first.reason,
      });
    }
    return {
      totalJobs: jobs.length,
      activeStates: ['queued', 'running', 'paused', 'finalizing'],
      stale,
    };
  } finally {
    db.close();
  }
}

export function formatStaleReport(report: StaleReport): string {
  const lines: string[] = [];
  lines.push(`READ-ONLY stale-source transfer job preview — jobs: ${report.totalJobs}, stale: ${report.stale.length}`);
  for (const job of report.stale) {
    lines.push('');
    lines.push(`- job: ${job.id}  state: ${job.state}  media: ${job.mediaId}`);
    lines.push(`  title: ${job.title}`);
    lines.push(`  reason: ${job.reason}`);
    for (const file of job.files) {
      lines.push(`  file: ${file.relativePath || '(root)'}  problem: ${file.problem}`);
      lines.push(`  source: ${file.sourcePath}`);
    }
  }
  lines.push('');
  lines.push('No job was deleted, retried, cancelled or modified.');
  return lines.join('\n');
}

function main(argv: string[]) {
  const target = argv[2];
  if (!target) {
    console.error('Usage: npx tsx scripts/transfer-stale-jobs-report.ts <queue.sqlite3>');
    process.exitCode = 2;
    return;
  }
  console.log(formatStaleReport(inspectStaleJobs(target)));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv);
}
