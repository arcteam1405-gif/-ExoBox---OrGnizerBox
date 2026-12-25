/**
 * EXOBOX 1.2.0 — Organizer debugging regression checks.
 *
 * Covers the reported bugs on the frontend/model side:
 * - series title from the parent folder, not from `Season 01`
 * - two independent series with equal season folder names stay separate
 * - numbered files alone are not a certain series; they need review
 * - explicit S01E01 markers, mixed formats and original numbers are kept
 * - Persian/English names and Persian/Arabic digits stay intact
 * - manual decisions survive a rescan snapshot
 * - read-only preview never changes source paths or decisions
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/organizer-debug-regression-test.ts
 */
import assert from 'node:assert/strict';
import {
  buildReadOnlyPreview,
  legacyFolderGroups,
  mergeDecision,
  naturalCompare,
  parseTech,
  resolveEntry,
  type Decision,
  type Entry,
  type OrganizerRawEntry,
} from '../src/components/organizer/model';
import type {
  OrganizerFolderGroup,
  OrganizerIdentifyResult,
} from '../src/lib/desktop/types';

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

function legacyResult(
  folderGroup?: Partial<OrganizerFolderGroup> | null,
  overrides: Partial<OrganizerIdentifyResult> = {}
): OrganizerIdentifyResult {
  return {
    state: 'unmatched',
    confidence: 0,
    reason: 'test',
    matchedBy: '',
    title: null,
    candidates: [],
    parsedTitle: '',
    parsedYear: null,
    parsedSeason: null,
    parsedEpisode: null,
    episodeKnown: null,
    source: 'catalog.sqlite3',
    explanation: 'test',
    warnings: [],
    conflicts: [],
    mediaRole: 'unknown',
    folderGroup: folderGroup
      ? {
          folder: '',
          folderTitle: null,
          videoCount: 1,
          extensions: [],
          mixedExtensions: false,
          pattern: 'unnumbered',
          naturalOrder: [],
          originalNumbers: [],
          proposedEpisodes: [],
          season: null,
          jalaliYear: null,
          largeFileHint: false,
          seriesLikely: false,
          reason: 'test',
          ...folderGroup,
        }
      : null,
    ...overrides,
  };
}

function entryFor(
  relative: string,
  resultValue: OrganizerIdentifyResult | null,
  decision: Decision | null = null,
  sizeBytes = 1_000_000
): Entry {
  const fileName = relative.split('/').pop() || relative;
  const raw: OrganizerRawEntry = {
    file: {
      path: `J:/Archive/${relative}`,
      fileName,
      root: 'J:/Archive',
      relativePath: relative,
      sizeBytes,
      modifiedMs: null,
    },
    result: resultValue,
    error: null,
    decision,
    queuedJobId: null,
    queueError: null,
  };
  const resolved = resolveEntry(raw, []);
  return {
    ...raw,
    ...resolved,
    fileState: 'available',
    fileMessage: '',
    pathStatus: null,
  };
}

check('BUG-1: series title comes from the parent folder, never from Season 01', () => {
  const entries = [
    entryFor(
      'Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E04.mkv',
      legacyResult(null, { parsedTitle: 'Sevdigim Sensin', parsedSeason: 1, parsedEpisode: 4 })
    ),
    entryFor(
      'Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E05.mkv',
      legacyResult(null, { parsedTitle: 'Sevdigim Sensin', parsedSeason: 1, parsedEpisode: 5 })
    ),
    entryFor(
      'Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E06.mkv',
      legacyResult(null, { parsedTitle: 'Sevdigim Sensin', parsedSeason: 1, parsedEpisode: 6 })
    ),
  ];
  const group = legacyFolderGroups(entries)[0];
  assert.equal(group.folderTitle, 'Sevdigim Sensin (2026)');
  assert.equal(group.originalFolderName, 'Sevdigim-Sensin-2026');
  assert.notEqual(group.folderTitle, 'Season 01');
  assert.equal(group.season, 1, 'season comes from the explicit Season 01 folder');
  assert.deepEqual(
    group.files.map((file) => file.name),
    ['Sevdigim.Sensin.S01E04.mkv', 'Sevdigim.Sensin.S01E05.mkv', 'Sevdigim.Sensin.S01E06.mkv']
  );
  for (const entry of entries) {
    const tech = parseTech(
      entry.file.fileName,
      entry.result,
      entry.file.relativePath,
      entry.decision
    );
    assert.equal(tech.season, 1);
    assert.equal(tech.episode, Number(entry.file.fileName.match(/S01E0(\d)/)?.[1]));
  }
});

check('BUG-1: season folders, technical folders and generic Series folders are skipped', () => {
  const cases: Array<[string, string, number | null]> = [
    ['Dark/Season 01/Dark.S01E01.mkv', 'Dark', 1],
    ['Dark.S01/Dark.S01E01.mkv', 'Dark', 1],
    ['Breaking Bad/Season 02/Breaking.Bad.S02E01.mkv', 'Breaking Bad', 2],
    ['Turkish/Sevdigim Sensin/Season 01/episode1.mkv', 'Sevdigim Sensin', 1],
    ['Series/Dark/Season 01/01.mkv', 'Dark', 1],
  ];
  for (const [relative, expectedTitle, expectedSeason] of cases) {
    const entry = entryFor(relative, legacyResult());
    const group = legacyFolderGroups([entry])[0];
    assert.equal(group.folderTitle, expectedTitle, `title for ${relative}`);
    assert.equal(group.season, expectedSeason, `season for ${relative}`);
  }
  // A generic Series folder is never the series title.
  const generic = entryFor('Series/Season 01/01.mkv', legacyResult());
  const genericGroup = legacyFolderGroups([generic])[0];
  assert.equal(genericGroup.folderTitle, 'Season 01', 'original folder name is kept as fallback');
  assert.equal(genericGroup.needsReview, true);
  assert.equal(genericGroup.seriesLikely, false);
});

check('BUG-1: two independent series with Season 01 stay separate', () => {
  const entries = [
    entryFor('A/Show/Season 01/Show.S01E01.mkv', legacyResult()),
    entryFor('A/Second/Season 01/Second.S01E01.mkv', legacyResult()),
    entryFor('B/Show/Season 01/Show.S01E01.mkv', legacyResult()),
  ];
  const groups = legacyFolderGroups(entries);
  assert.equal(groups.length, 3, 'equal season folder names never merge');
  assert.equal(new Set(groups.map((group) => group.folderKey)).size, 3);
  assert.deepEqual(groups.map((group) => group.folderTitle).sort(), ['Second', 'Show', 'Show']);
  for (const group of groups) assert.equal(group.files.length, 1);
});

check('BUG-2: bare numbered files without folder identity are not a certain series', () => {
  const entries = [
    entryFor('Folder/01.mp4', legacyResult(null, { parsedSeason: null, parsedEpisode: null }), null, 900_000_000),
    entryFor('Folder/02.mp4', legacyResult(null, { parsedSeason: null, parsedEpisode: null }), null, 900_000_000),
    entryFor('Folder/03.mp4', legacyResult(null, { parsedSeason: null, parsedEpisode: null }), null, 900_000_000),
  ];
  const group = legacyFolderGroups(entries)[0];
  assert.equal(group.folderTitle, 'Folder');
  assert.equal(group.pattern, 'numbered');
  assert.equal(group.seriesLikely, false);
  assert.equal(group.needsReview, true);
  assert.deepEqual(group.files.map((file) => file.originalNumber), [1, 2, 3]);
  assert.equal(group.files.some((file) => file.proposedEpisode !== null), false);
  assert.equal(group.season, null);
  for (const entry of entries) {
    const tech = parseTech(entry.file.fileName, entry.result, entry.file.relativePath, entry.decision);
    assert.equal(tech.episode, null, 'bare number is not a certain episode');
    assert.equal(tech.season, null);
  }
});

check('BUG-2: explicit S01E01, named numbered folder, mixed formats and unrelated files', () => {
  // B: explicit episode marker is real series evidence.
  const explicit = ['Show.S01E01.mkv', 'Show.S01E02.mkv', 'Show.S01E03.mkv'].map((name) =>
    entryFor(`Folder/${name}`, legacyResult())
  );
  const explicitGroup = legacyFolderGroups(explicit)[0];
  assert.equal(explicitGroup.pattern, 'explicit');
  assert.equal(explicitGroup.seriesLikely, true);
  assert.equal(explicitGroup.files[0].proposedEpisode, null, 'no fake episode in legacy group');

  // C: numbered files in a named folder are a possible series group, but the
  // numbers are not certain episode numbers.
  const named = ['1.mp4', '2.mp4', '3.mp4'].map((name) => entryFor(`Show/${name}`, legacyResult()));
  const namedGroup = legacyFolderGroups(named)[0];
  assert.equal(namedGroup.folderTitle, 'Show');
  assert.equal(namedGroup.seriesLikely, true);
  assert.deepEqual(namedGroup.files.map((file) => file.originalNumber), [1, 2, 3]);
  assert.deepEqual(namedGroup.files.map((file) => file.proposedEpisode), [null, null, null]);
  assert.equal(namedGroup.needsReview, true);

  // D: mixed formats stay in one group with original names and numbers.
  const mixed = ['01.mp4', '02.mkv', '03.avi'].map((name) => entryFor(`Show/${name}`, legacyResult()));
  const mixedGroup = legacyFolderGroups(mixed)[0];
  assert.equal(mixedGroup.files.length, 3);
  assert.deepEqual(mixedGroup.extensions, ['avi', 'mkv', 'mp4']);
  assert.equal(mixedGroup.mixedExtensions, true);
  assert.deepEqual(mixedGroup.files.map((file) => file.name), ['01.mp4', '02.mkv', '03.avi']);

  // E: unrelated files are not a certain series.
  const unrelated = ['01.mp4', '02.mkv', 'Trailer.avi'].map((name) =>
    entryFor(`Collection/${name}`, legacyResult())
  );
  const unrelatedGroup = legacyFolderGroups(unrelated)[0];
  assert.equal(unrelatedGroup.folderTitle, 'Collection');
  assert.equal(unrelatedGroup.pattern, 'mixed');
  assert.equal(unrelatedGroup.seriesLikely, false);
  assert.equal(unrelatedGroup.needsReview, true);
});

check('REGRESSION: Persian/English names, digits, missing numbers and order stay intact', () => {
  const entries = [
    entryFor('سریال قدیمی ۱۳۷۵/1.mkv', legacyResult()),
    entryFor('سریال قدیمی ۱۳۷۵/2.mp4', legacyResult()),
    entryFor('سریال قدیمی ۱۳۷۵/4.avi', legacyResult()),
    entryFor('سریال قدیمی ۱۳۷۵/۵.mkv', legacyResult()),
  ];
  const group = legacyFolderGroups(entries)[0];
  assert.equal(group.folderTitle, 'سریال قدیمی');
  assert.equal(group.jalaliYear, 1375);
  assert.deepEqual(group.files.map((file) => file.name), ['1.mkv', '2.mp4', '4.avi', '۵.mkv']);
  assert.deepEqual(group.files.map((file) => file.originalNumber), [1, 2, 4, 5]);
  assert.deepEqual(group.missingNumbers, [3]);
  assert.equal(group.season, null);
  assert.equal(group.files.every((file) => file.proposedEpisode === null), true);
  assert.ok(naturalCompare('قسمت ۲', 'قسمت ۱۰') < 0);
  assert.ok(naturalCompare('قسمت ١٠', 'قسمت ٢') > 0);
  assert.ok(naturalCompare('Episode 2.mkv', 'Episode 10.mkv') < 0);
});

check('REGRESSION: manual decisions survive rescan and file paths never change', () => {
  const relative = 'Sevdigim-Sensin-2026/Season 01/Sevdigim.Sensin.S01E04.mkv';
  const first = entryFor(relative, legacyResult());
  const decision: Decision = mergeDecision(null, {
    manual: true,
    season: 1,
    episode: 4,
    mediaRole: 'episode',
    groupTitle: 'سریال دستی',
    at: 100,
  });
  const saved = JSON.parse(JSON.stringify({ decisions: { [first.file.path]: decision } })) as {
    decisions: Record<string, Decision>;
  };
  const rescanned = entryFor(relative, legacyResult(), saved.decisions[first.file.path] ?? null);
  assert.equal(rescanned.decision?.season, 1);
  assert.equal(rescanned.decision?.episode, 4);
  assert.equal(rescanned.decision?.manual, true);
  assert.equal(rescanned.file.path, first.file.path);
  const tech = parseTech(
    rescanned.file.fileName,
    rescanned.result,
    rescanned.file.relativePath,
    rescanned.decision
  );
  assert.equal(tech.season, 1);
  assert.equal(tech.episode, 4);

  const preview = buildReadOnlyPreview([first, rescanned]);
  assert.ok(preview.filesFound >= 1);
  const allPaths = preview.legacyGroups.flatMap((group) => group.sourcePaths);
  for (const path of allPaths) {
    assert.equal(path.startsWith('J:/Archive/'), true, 'preview keeps original source paths');
  }
  assert.equal(first.file.path, rescanned.file.path, 'preview never renames or moves paths');
});

console.log(`\n${passed} Organizer debugging regression checks passed.`);
