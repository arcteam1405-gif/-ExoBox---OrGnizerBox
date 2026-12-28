/**
 * EXOBOX 1.2.1 — Library duplicate merge DRY RUN (and guarded lab-only apply).
 *
 * Groups library rows that point at the SAME physical file (normalized path:
 * slashes, drive letter case, repeated separators). The report classifies:
 *   - same physical file with multiple DB rows (merge candidates)
 *   - same relative path on different drive letters (reported, NOT merged)
 *   - same title/year with different physical files (real versions, NOT merged)
 *
 * Dry run is read-only. `--apply` is allowed only with `--confirm-apply` on a
 * database file inside an EXOBOX lab dataset folder (`catalog-recovery` or a
 * filename containing `lab`/`snapshot`/`merged`); production DBs are refused.
 * Merge keeps the survivor id, fills empty fields, appends unique notes and
 * re-points dependent rows. It never touches media files.
 *
 * Usage:
 *   npx tsx scripts/library-merge-dryrun.ts <library.db> [--json out.json]
 *   npx tsx scripts/library-merge-dryrun.ts <lab-copy.db> --apply --confirm-apply
 */
import { writeFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';

interface Row {
  id: string;
  media_type: string | null;
  animation_format: string | null;
  title: string | null;
  original_title: string | null;
  year: number | null;
  tmdb_id: number | null;
  media_role: string | null;
  notes: string | null;
  poster_path: string | null;
  backdrop_url: string | null;
  trailer_path: string | null;
  source_path: string | null;
  primary_file_path: string | null;
  target_folder_path: string | null;
  created_at: number | null;
  [key: string]: unknown;
}

interface MergePlan {
  key: string;
  survivorId: string;
  duplicateIds: string[];
  rows: Array<{ id: string; title: string | null; role: string | null; sourcePath: string | null; primaryPath: string | null }>;
  fieldsFilled: string[];
  notesKept: string[];
  dependentTables: Record<string, number>;
}

function normalizePath(raw: string | null | undefined): string {
  let value = (raw ?? '').trim().replace(/^\\\\\?\\/, '');
  if (!value) return '';
  value = value.replace(/\//g, '\\').replace(/\\+/g, '\\').replace(/\\+$/, '');
  const match = value.match(/^([A-Za-z]):(.*)$/);
  if (match) value = `${match[1].toUpperCase()}:${match[2]}`;
  return value.toLowerCase();
}

function physicalPath(row: Row): string {
  return normalizePath(row.primary_file_path) || normalizePath(row.source_path);
}

function relativeWithoutDrive(path: string): string {
  return path.replace(/^[a-z]:/, '');
}

function score(row: Row): number {
  let value = 0;
  if (row.notes?.trim()) value += 32;
  if (row.media_role && row.media_role !== 'unknown') value += 8;
  if (row.trailer_path?.trim()) value += 8;
  if (row.poster_path?.trim()) value += 4;
  if (row.backdrop_url?.trim()) value += 2;
  if (row.tmdb_id) value += 2;
  if (row.id.startsWith('org-')) value += 1;
  return value;
}

function columnsOf(db: DatabaseSync, table: string): string[] {
  try {
    return (db.prepare(`PRAGMA table_info("${table}")`).all() as Array<{ name: string }>).map((c) => c.name);
  } catch {
    return [];
  }
}

function tablesWithMediaId(db: DatabaseSync): string[] {
  const tables = (db.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").all() as Array<{ name: string }>).map((r) => r.name);
  return tables.filter((t) => columnsOf(db, t).includes('media_id'));
}

function buildPlans(rows: Row[], dependentTables: string[]): { plans: MergePlan[]; driveShift: Array<{ relative: string; groups: string[][] }> } {
  const groups = new Map<string, Row[]>();
  for (const row of rows) {
    const key = physicalPath(row);
    if (!key) continue;
    const bucket = groups.get(key);
    if (bucket) bucket.push(row);
    else groups.set(key, [row]);
  }
  const plans: MergePlan[] = [];
  for (const [key, members] of groups) {
    if (members.length < 2) continue;
    const sorted = [...members].sort((a, b) => score(b) - score(a) || String(a.id).localeCompare(String(b.id)));
    const survivor = sorted[0];
    const duplicates = sorted.slice(1);
    const merged: Row = { ...survivor };
    const fieldsFilled: string[] = [];
    const notes = new Set<string>();
    if (survivor.notes?.trim()) notes.add(survivor.notes.trim());
    for (const dup of duplicates) {
      for (const field of ['title', 'original_title', 'media_type', 'animation_format', 'tmdb_id', 'media_role', 'poster_path', 'backdrop_url', 'trailer_path', 'source_path', 'target_folder_path']) {
        const current = merged[field];
        const candidate = dup[field];
        const empty = current === null || current === undefined || (typeof current === 'string' && !current.trim());
        const good = candidate !== null && candidate !== undefined && !(typeof candidate === 'string' && !candidate.trim());
        if (empty && good) {
          merged[field] = candidate;
          fieldsFilled.push(`${field}<-${dup.id}`);
        }
      }
      if (dup.notes?.trim()) notes.add(dup.notes.trim());
    }
    plans.push({
      key,
      survivorId: survivor.id,
      duplicateIds: duplicates.map((d) => d.id),
      rows: members.map((m) => ({
        id: m.id,
        title: m.title,
        role: m.media_role,
        sourcePath: m.source_path,
        primaryPath: m.primary_file_path,
      })),
      fieldsFilled,
      notesKept: [...notes],
      dependentTables: Object.fromEntries(dependentTables.map((t) => [t, 0])),
    });
  }
  // Same relative path on two drive letters (drive-letter change evidence).
  const byRelative = new Map<string, Row[]>();
  for (const row of rows) {
    const path = physicalPath(row);
    if (!path) continue;
    const relative = relativeWithoutDrive(path);
    const bucket = byRelative.get(relative);
    if (bucket) bucket.push(row);
    else byRelative.set(relative, [row]);
  }
  const driveShift: Array<{ relative: string; groups: string[][] }> = [];
  for (const [relative, members] of byRelative) {
    const drives = new Set(members.map((m) => physicalPath(m).slice(0, 2)));
    if (drives.size > 1) {
      const grouped = new Map<string, string[]>();
      for (const m of members) {
        const drive = physicalPath(m).slice(0, 2);
        const list = grouped.get(drive) ?? [];
        list.push(m.id);
        grouped.set(drive, list);
      }
      driveShift.push({ relative, groups: [...grouped.entries()].map(([drive, ids]) => [`${drive}: ${ids.join(', ')}`]) });
    }
  }
  return { plans, driveShift };
}

function applyPlans(db: DatabaseSync, plans: MergePlan[], dependentTables: string[]): { merged: number; deleted: number; reassigned: Record<string, number>; failures: string[] } {
  const reassigned: Record<string, number> = Object.fromEntries(dependentTables.map((t) => [t, 0]));
  const failures: string[] = [];
  let merged = 0;
  let deleted = 0;
  db.exec('BEGIN IMMEDIATE');
  try {
    for (const plan of plans) {
      const dupIds = plan.duplicateIds;
      for (const dupId of dupIds) {
        const survivor = db.prepare('SELECT * FROM media_items WHERE id = ?').get(plan.survivorId) as Record<string, unknown> | undefined;
        if (!survivor) { failures.push(`missing survivor ${plan.survivorId}`); break; }
        const dup = db.prepare('SELECT * FROM media_items WHERE id = ?').get(dupId) as Record<string, unknown> | undefined;
        if (!dup) continue;
        // Fill empty columns on the survivor (never overwrite a value written by the owner).
        const fillable = ['title_en', 'original_title', 'series_id', 'season_number', 'episode_number', 'episode_title', 'episode_date', 'episode_numbers_json', 'seasons_count', 'episodes_count', 'runtime', 'rating', 'director', 'overview', 'poster_url', 'poster_path', 'backdrop_url', 'trailer_url', 'trailer_path', 'metadata_path', 'age_rating', 'is_kids', 'tmdb_id', 'custom_order'];
        for (const column of fillable) {
          if (!(column in survivor) || !(column in dup)) continue;
          const current = survivor[column];
          const candidate = dup[column];
          const empty = current === null || current === undefined || (typeof current === 'string' && !current.trim());
          const good = candidate !== null && candidate !== undefined && !(typeof candidate === 'string' && !candidate.trim());
          if (empty && good) {
            db.prepare(`UPDATE media_items SET "${column}" = ? WHERE id = ?`).run(candidate as never, plan.survivorId);
            survivor[column] = candidate;
          }
        }
        const notes = new Set<string>();
        for (const value of [survivor.notes, dup.notes]) {
          if (typeof value === 'string' && value.trim()) notes.add(value.trim());
        }
        if (notes.size > 0) {
          db.prepare('UPDATE media_items SET notes = ? WHERE id = ?').run([...notes].join('\n'), plan.survivorId);
        }
        // Re-point dependent rows before removing the duplicate media row.
        for (const table of dependentTables) {
          if (table === 'media_items') continue;
          try {
            const result = db.prepare(`UPDATE "${table}" SET media_id = ? WHERE media_id = ?`).run(plan.survivorId, dupId);
            reassigned[table] += Number(result.changes ?? 0);
          } catch (error) {
            // Primary-key conflict (for example library_health_records) — keep the
            // survivor's row and drop the duplicate's record instead of merging blindly.
            try {
              db.prepare(`DELETE FROM "${table}" WHERE media_id = ?`).run(dupId);
              failures.push(`${table}: duplicate row for ${dupId} dropped on key conflict (${String(error).slice(0, 80)})`);
            } catch (inner) {
              failures.push(`${table}: ${String(inner).slice(0, 80)}`);
            }
          }
        }
        db.prepare('DELETE FROM media_items WHERE id = ?').run(dupId);
        deleted += 1;
      }
      merged += 1;
    }
    db.exec('COMMIT');
  } catch (error) {
    db.exec('ROLLBACK');
    throw error;
  }
  return { merged, deleted, reassigned, failures };
}

function main() {
  const args = process.argv.slice(2);
  const dbPath = args.find((a) => !a.startsWith('--'));
  if (!dbPath) {
    console.error('usage: library-merge-dryrun.ts <library.db> [--json out.json] [--apply --confirm-apply]');
    process.exit(2);
  }
  const apply = args.includes('--apply');
  const confirm = args.includes('--confirm-apply');
  const jsonIndex = args.indexOf('--json');
  const jsonOut = jsonIndex >= 0 ? args[jsonIndex + 1] : null;
  const normalized = dbPath.replace(/\\/g, '/').toLowerCase();
  const labPath = /(^|\/)(exobox-lab\/|.*catalog-recovery\/)/.test(normalized) || /(lab|snapshot|merged)/.test(normalized.split('/').pop() ?? '');
  if (apply && (!confirm || !labPath)) {
    console.error('REFUSED: --apply needs --confirm-apply and a lab dataset path (EXOBOX-LAB/catalog-recovery, name with lab/snapshot/merged).');
    process.exit(3);
  }
  const db = new DatabaseSync(dbPath, { readOnly: !apply });
  const rows = db.prepare('SELECT * FROM media_items').all() as unknown as Row[];
  const dependentTables = tablesWithMediaId(db);
  const { plans, driveShift } = buildPlans(rows, dependentTables);
  const titleYear = new Map<string, Row[]>();
  for (const row of rows) {
    if (row.media_role === 'episode' || row.media_role === 'season') continue;
    const key = `${row.media_type}|${(row.original_title || row.title || '').trim().toLowerCase()}|${row.year ?? ''}`;
    const list = titleYear.get(key) ?? [];
    list.push(row);
    titleYear.set(key, list);
  }
  const multiVersionGroups = [...titleYear.entries()]
    .filter(([, members]) => new Set(members.map((m) => physicalPath(m)).filter(Boolean)).size > 1)
    .map(([key, members]) => ({
      key,
      physicalFiles: [...new Set(members.map((m) => physicalPath(m)).filter(Boolean))],
      ids: members.map((m) => m.id),
    }));
  const report = {
    database: dbPath,
    generatedAt: new Date().toISOString(),
    totals: {
      rows: rows.length,
      duplicateGroups: plans.length,
      duplicateRows: plans.reduce((sum, p) => sum + p.duplicateIds.length, 0),
      multiVersionTitleGroups: multiVersionGroups.length,
      driveShiftGroups: driveShift.length,
    },
    dependentTables,
    plans,
    multiVersionGroups,
    driveShift,
  };
  let applied: ReturnType<typeof applyPlans> | null = null;
  if (apply) {
    applied = applyPlans(db, plans, dependentTables);
    (report as Record<string, unknown>).applied = applied;
  }
  db.close();
  if (jsonOut) writeFileSync(jsonOut, JSON.stringify(report, null, 2), 'utf8');
  console.log(JSON.stringify({
    database: dbPath,
    mode: apply ? 'applied' : 'dry-run',
    totals: report.totals,
    applied,
    firstPlans: plans.slice(0, 5).map((p) => ({
      survivor: p.survivorId,
      duplicates: p.duplicateIds,
      files: p.rows.map((r) => r.primaryPath || r.sourcePath),
      fieldsFilled: p.fieldsFilled,
    })),
  }, null, 2));
}

main();
