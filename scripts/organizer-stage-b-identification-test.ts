/**
 * EXOBOX 1.2.0 — Stage B (smart identification) checks.
 *
 * Pure logic checks for B1–B6: folder-based title/context, season folder name
 * variants, legacy Iranian series grouping, unnumbered files, natural sort and
 * manual mapping stability. Synthetic data only; no real archive, no real
 * database, no Tauri.
 *
 * Run: npx tsx scripts/organizer-stage-b-identification-test.ts
 */
import assert from 'node:assert/strict';
import {
  embeddedSeasonFromFolderName,
  folderContextForPath,
  legacyFolderGroups,
  naturalCompare,
  parseTech,
  resolveEntry,
  seasonFromFolderName,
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
  decision: Decision | null = null
): Entry {
  const fileName = relative.split('/').pop() || relative;
  const raw: OrganizerRawEntry = {
    file: {
      path: `J:/Archive/${relative}`,
      fileName,
      root: 'J:/Archive',
      relativePath: relative,
      sizeBytes: 1_000_000,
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

check('B2: all season folder name variants are parsed case-insensitively', () => {
  const cases: Array<[string, number]> = [
    ['S1', 1],
    ['S01', 1],
    ['S001', 1],
    ['s001', 1],
    ['Season 1', 1],
    ['Season 01', 1],
    ['Season One', 1],
    ['sEaSoN oNe', 1],
    ['فصل ۱', 1],
    ['فصل اول', 1],
    ['فصل ۰۱', 1],
    ['فصل ٠٢', 2],
  ];
  for (const [folder, expected] of cases) {
    assert.equal(seasonFromFolderName(folder), expected, `season for ${folder}`);
  }
  assert.equal(embeddedSeasonFromFolderName('Dark.S001'), 1);
  assert.equal(embeddedSeasonFromFolderName('Dark Season One'), 1);
  assert.equal(seasonFromFolderName('1080p'), null);
  assert.equal(seasonFromFolderName('WEB-DL'), null);
  assert.equal(seasonFromFolderName('BluRay'), null);
  assert.equal(folderContextForPath('Show/1080p/01.mkv').season, null);
  assert.equal(folderContextForPath('Show/Season One/01.mkv').season, 1);
});

check('B1/B5: bare number gets title context but never an invented episode or season', () => {
  const result = legacyResult(null, {
    parsedTitle: 'Series Name',
    titleSource: 'parent_folder',
  });
  const entry = entryFor('Series Name/01.mkv', result);
  const tech = parseTech('01.mkv', result, entry.file.relativePath || entry.file.path, null);
  assert.equal(tech.season, null);
  assert.equal(tech.episode, null, 'bare number without a season folder is not an episode');
  assert.equal(tech.mediaRole, 'unknown');
});

check('B3/B4/B5: mixed-format legacy numbered files form one group with natural order only', () => {
  const files = [
    'سریال قدیمی/1.mkv',
    'سریال قدیمی/2.mp4',
    'سریال قدیمی/4.avi',
    'سریال قدیمی/5.mkv',
  ];
  const entries = files.map((relative) => entryFor(relative, legacyResult()));
  const groups = legacyFolderGroups(entries);
  assert.equal(groups.length, 1, 'one folder -> one group');
  const group = groups[0];
  assert.equal(group.folderTitle, 'سریال قدیمی');
  assert.equal(group.files.length, 4, 'mixed formats never split the group');
  assert.equal(group.mixedExtensions, true);
  assert.deepEqual(
    group.files.map((file) => file.name),
    ['1.mkv', '2.mp4', '4.avi', '5.mkv']
  );
  assert.deepEqual(
    group.files.map((file) => file.originalNumber),
    [1, 2, 4, 5]
  );
  assert.equal(
    group.files.some((file) => file.proposedEpisode !== null),
    false,
    'no episode number is fabricated from position or bare number'
  );
  assert.equal(
    group.files.find((file) => file.name === '4.avi')?.proposedEpisode,
    null,
    'the third file is not proposed as episode 3'
  );
  assert.equal(group.season, null, 'unknown season stays unknown');
  assert.equal(group.pattern, 'numbered');
  assert.equal(group.seriesLikely, true);
});

check('B5: unnumbered legacy files keep their folder and file names as one unknown group', () => {
  const files = [
    'Old Series/video-b.mp4',
    'Old Series/video-a.mkv',
    'Old Series/video-c.avi',
  ];
  const entries = files.map((relative) => entryFor(relative, legacyResult()));
  const groups = legacyFolderGroups(entries);
  assert.equal(groups.length, 1);
  const group = groups[0];
  assert.equal(group.folderTitle, 'Old Series');
  assert.deepEqual(
    group.files.map((file) => file.name),
    ['video-a.mkv', 'video-b.mp4', 'video-c.avi'],
    'natural order is display order only'
  );
  assert.deepEqual(
    group.files.map((file) => file.originalNumber),
    [null, null, null]
  );
  assert.deepEqual(
    group.files.map((file) => file.proposedEpisode),
    [null, null, null]
  );
  assert.equal(group.season, null);
  assert.equal(group.pattern, 'unnumbered');
  assert.equal(group.seriesLikely, true);
});

check('B4: a folder of different movie files is not forced to be a series', () => {
  const entries = [
    'My Movies/Movie.A.2020.mkv',
    'My Movies/Movie.B.2021.mp4',
  ].map((relative) => entryFor(relative, legacyResult()));
  const group = legacyFolderGroups(entries)[0];
  assert.equal(group.seriesLikely, false);
  assert.equal(group.pattern, 'unnumbered');
  assert.equal(group.season, null);
});

check('B3: Jalali year is preserved and manual mapping stays stable after rescan', () => {
  const raw = entryFor('سریال قدیمی ۱۳۷۵/1.mkv', legacyResult());
  const groups = legacyFolderGroups([raw]);
  assert.equal(groups[0].folderTitle, 'سریال قدیمی');
  assert.equal(groups[0].jalaliYear, 1375);

  const title = {
    id: 't-legacy',
    kind: 'series',
    titleFa: 'سریال قدیمی',
    titleEn: 'Old Iranian Series',
    aka: [],
    year: 1996,
    imdbId: null,
    tmdbId: null,
    genres: [],
    countries: ['Iran'],
    imdbRating: null,
    synopsisShort: '',
    posterPath: null,
    hasDub: false,
    hasHardsub: false,
    hasSub: false,
    latestSeason: 1,
    latestEpisode: 1,
    seasons: [],
    directors: [],
    cast: [],
    synopsisFull: '',
    bannerPath: null,
    versions: [],
    qualities: [],
  };
  const decision: Decision = {
    action: 'confirm',
    title,
    at: 1,
    manual: true,
    season: null,
    episode: null,
  };
  const saved = JSON.stringify({ decisions: { [raw.file.path]: decision }, entries: [raw] });
  const restored = JSON.parse(saved) as {
    decisions: Record<string, Decision>;
    entries: OrganizerRawEntry[];
  };
  const rescanned = entryFor(
    'سریال قدیمی ۱۳۷۵/1.mkv',
    legacyResult(),
    restored.decisions[raw.file.path] ?? null
  );
  assert.equal(rescanned.status, 'identified');
  assert.equal(rescanned.chosen?.id, 't-legacy');
  assert.equal(rescanned.decision?.manual, true);
  assert.equal(restored.decisions[raw.file.path].title?.year, 1996);
});

check('B3: backend folderGroup evidence is preserved by the frontend model', () => {
  const backendGroup: Partial<OrganizerFolderGroup> = {
    folder: 'J:/Archive/سریال قدیمی ۱۳۷۵',
    folderTitle: 'سریال قدیمی',
    videoCount: 4,
    extensions: ['avi', 'mkv', 'mp4'],
    mixedExtensions: true,
    pattern: 'numbered',
    naturalOrder: ['1.mkv', '2.mp4', '4.avi', '5.mkv'],
    originalNumbers: [1, 2, 4, 5],
    proposedEpisodes: [null, null, null, null],
    season: null,
    jalaliYear: 1375,
    largeFileHint: true,
    seriesLikely: true,
    reason: 'legacy numbered folder',
  };
  const entry = entryFor(
    'سریال قدیمی ۱۳۷۵/1.mkv',
    legacyResult(backendGroup, { parsedTitle: 'سریال قدیمی' })
  );
  const group = legacyFolderGroups([entry])[0];
  assert.equal(group.jalaliYear, 1375);
  assert.equal(group.season, null);
  assert.deepEqual(group.files.map((file) => file.name), ['1.mkv', '2.mp4', '4.avi', '5.mkv']);
  assert.deepEqual(group.files.map((file) => file.proposedEpisode), [null, null, null, null]);
  assert.equal(group.mixedExtensions, true);
  assert.equal(group.seriesLikely, true);
});

check('B6: natural sort orders 1,2,3,10,11 and Persian/Arabic digits without renaming', () => {
  const names = ['10.mkv', '2.mkv', '11.mkv', '1.mkv', '3.mkv'];
  const original = [...names];
  const sorted = [...names].sort(naturalCompare);
  assert.deepEqual(sorted, ['1.mkv', '2.mkv', '3.mkv', '10.mkv', '11.mkv']);
  assert.deepEqual(names, original, 'source names are untouched');

  assert.ok(naturalCompare('قسمت ۲', 'قسمت ۱۰') < 0);
  assert.ok(naturalCompare('قسمت ١٠', 'قسمت ٢') > 0);
  assert.ok(naturalCompare('فایل 2', 'فایل 10') < 0);

  const persianNames = ['قسمت ۱۰.mkv', 'قسمت ۲.mkv', 'قسمت ١.mkv'];
  const persianOriginal = [...persianNames];
  const persianSorted = [...persianNames].sort(naturalCompare);
  assert.deepEqual(persianSorted, ['قسمت ١.mkv', 'قسمت ۲.mkv', 'قسمت ۱۰.mkv']);
  assert.deepEqual(persianOriginal, ['قسمت ۱۰.mkv', 'قسمت ۲.mkv', 'قسمت ١.mkv']);
  assert.ok(persianOriginal.every((name) => persianNames.includes(name)));
});

console.log(`\n${passed} Stage B identification checks passed.`);
