/**
 * EXOBOX 1.2.1 — READ-ONLY library duplicate report (N4).
 *
 * Groups library records by:
 *   1) kind + normalized title + year
 *   2) kind + tmdbId
 *   3) identical physical path
 *
 * This script NEVER writes, merges, deletes or modifies anything. It opens a
 * SQLite library strictly read-only (`readOnly: true`) or reads a JSON export.
 *
 * Usage:
 *   npx tsx scripts/library-duplicates-report.ts <library.json | library.db>
 */
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { pathToFileURL } from 'node:url';

export interface DuplicateItem {
  id: string;
  /** Pre-computed kind (`movie`, `series`, `animation_movie`, `animation_series`). */
  kind?: string;
  mediaType?: string;
  animationFormat?: string | null;
  title: string;
  originalTitle?: string | null;
  year?: number | null;
  tmdbId?: number | null;
  path?: string | null;
  sourcePath?: string | null;
  primaryFilePath?: string | null;
  sourcePathHint?: string | null;
}

export interface DuplicateGroup {
  key: string;
  ids: string[];
  paths: string[];
}

export interface DuplicateReport {
  totalItems: number;
  titleYear: DuplicateGroup[];
  tmdb: DuplicateGroup[];
  physicalPath: DuplicateGroup[];
}

function normalizeText(value: string): string {
  return value
    .normalize('NFC')
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[._\-\s\u200c]+/g, ' ')
    .trim()
    .toLowerCase();
}

function normalizePathText(value: string): string {
  return value
    .trim()
    .replace(/\\/g, '/')
    .replace(/\/+$/, '')
    .toLowerCase();
}

export function kindOf(
  item: Pick<DuplicateItem, 'kind' | 'mediaType' | 'animationFormat'>
): string {
  const explicit = item.kind?.trim().toLowerCase();
  if (explicit) return explicit;
  const mediaType = (item.mediaType ?? 'movie').trim().toLowerCase();
  if (mediaType === 'animation') {
    const format = (item.animationFormat ?? 'movie').trim().toLowerCase() || 'movie';
    return `animation_${format}`;
  }
  return mediaType;
}

function titleOf(item: DuplicateItem): string {
  return item.originalTitle?.trim() || item.title?.trim() || '';
}

function pathOf(item: DuplicateItem): string {
  const raw = item.path || item.sourcePath || item.primaryFilePath || item.sourcePathHint || '';
  return raw ? normalizePathText(raw) : '';
}

function groupBy(items: DuplicateItem[], keyOf: (item: DuplicateItem) => string | null): DuplicateGroup[] {
  const groups = new Map<string, DuplicateItem[]>();
  for (const item of items) {
    const key = keyOf(item);
    if (!key) continue;
    const bucket = groups.get(key);
    if (bucket) bucket.push(item);
    else groups.set(key, [item]);
  }
  return Array.from(groups.entries())
    .filter(([, members]) => members.length > 1)
    .map(([key, members]) => ({
      key,
      ids: members.map((member) => member.id),
      paths: members.map((member) => pathOf(member) || '(no path)'),
    }))
    .sort((left, right) => left.key.localeCompare(right.key));
}

export function buildDuplicateReport(items: DuplicateItem[]): DuplicateReport {
  return {
    totalItems: items.length,
    titleYear: groupBy(items, (item) => {
      const title = normalizeText(titleOf(item));
      if (!title) return null;
      return `${kindOf(item)}|${title}|${item.year ?? ''}`;
    }),
    tmdb: groupBy(items, (item) => {
      if (!item.tmdbId || item.tmdbId <= 0) return null;
      return `${kindOf(item)}|${item.tmdbId}`;
    }),
    physicalPath: groupBy(items, (item) => pathOf(item) || null),
  };
}

function parseJsonItems(raw: string): DuplicateItem[] {
  const parsed = JSON.parse(raw) as unknown;
  if (!Array.isArray(parsed)) throw new Error('JSON input must be an array of library items.');
  return parsed.map((entry) => {
    const item = entry as Record<string, unknown>;
    const mediaFiles = (item.mediaFiles ?? {}) as Record<string, unknown>;
    const mediaType = String(item.mediaType ?? item.media_type ?? 'movie');
    const animationFormat = String(item.animationFormat ?? item.animation_format ?? '');
    const kind = mediaType === 'animation' ? `animation_${animationFormat || 'movie'}` : mediaType;
    return {
      id: String(item.id ?? ''),
      kind,
      title: String(item.title ?? ''),
      originalTitle: item.originalTitle ? String(item.originalTitle) : null,
      year: typeof item.year === 'number' ? item.year : null,
      tmdbId: typeof item.tmdbId === 'number' ? item.tmdbId : null,
      path: item.sourcePath ? String(item.sourcePath) : null,
      primaryFilePath: mediaFiles.primaryFilePath ? String(mediaFiles.primaryFilePath) : null,
      sourcePathHint: mediaFiles.sourcePathHint ? String(mediaFiles.sourcePathHint) : null,
    };
  });
}

function readSqliteItems(dbPath: string): DuplicateItem[] {
  const db = new DatabaseSync(dbPath, { readOnly: true });
  try {
    const rows = db.prepare('SELECT * FROM media_items ORDER BY id').all() as Array<Record<string, unknown>>;
    return rows.map((row) => {
      const mediaType = String(row.media_type ?? 'movie');
      const animationFormat = String(row.animation_format ?? '');
      const kind = mediaType === 'animation' ? `animation_${animationFormat || 'movie'}` : mediaType;
      let mediaFiles: Record<string, unknown> = {};
      if (typeof row.media_files_json === 'string' && row.media_files_json.trim()) {
        try {
          mediaFiles = JSON.parse(row.media_files_json) as Record<string, unknown>;
        } catch {
          mediaFiles = {};
        }
      }
      return {
        id: String(row.id ?? ''),
        kind,
        title: String(row.title ?? ''),
        originalTitle: row.original_title ? String(row.original_title) : null,
        year: typeof row.year === 'number' ? row.year : null,
        tmdbId: typeof row.tmdb_id === 'number' ? row.tmdb_id : null,
        path: row.source_path ? String(row.source_path) : null,
        primaryFilePath: mediaFiles.primaryFilePath ? String(mediaFiles.primaryFilePath) : null,
        sourcePathHint: mediaFiles.sourcePathHint ? String(mediaFiles.sourcePathHint) : null,
      };
    });
  } finally {
    db.close();
  }
}

export function formatDuplicateReport(report: DuplicateReport): string {
  const lines: string[] = [];
  lines.push(`READ-ONLY duplicate report — items: ${report.totalItems}`);
  const sections: Array<[string, DuplicateGroup[]]> = [
    ['kind + normalized title + year', report.titleYear],
    ['kind + tmdbId', report.tmdb],
    ['identical physical path', report.physicalPath],
  ];
  for (const [label, groups] of sections) {
    lines.push(`\n[${label}] groups: ${groups.length}`);
    for (const group of groups) {
      lines.push(`  key: ${group.key}`);
      group.ids.forEach((id, index) => {
        lines.push(`    - ${id}  ${group.paths[index]}`);
      });
    }
  }
  lines.push('\nNo changes were made.');
  return lines.join('\n');
}

function main(argv: string[]) {
  const target = argv[2];
  if (!target) {
    console.error('Usage: npx tsx scripts/library-duplicates-report.ts <library.json | library.db>');
    process.exitCode = 2;
    return;
  }
  const items = target.toLowerCase().endsWith('.json')
    ? parseJsonItems(readFileSync(target, 'utf8'))
    : readSqliteItems(target);
  console.log(formatDuplicateReport(buildDuplicateReport(items)));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv);
}
