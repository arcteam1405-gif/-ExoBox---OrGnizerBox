/**
 * EXOBOX 1.2.0 — Organizer & Series Intelligence architecture checks.
 *
 * Pure logic checks for Series → Season → Episode → File aggregation, version
 * grouping, series transfer guard and preview destination parity. Synthetic
 * data only; no real archive, no real database, no Tauri.
 *
 * Run: npx tsx scripts/organizer-series-architecture-test.ts
 */
import assert from 'node:assert/strict';
import {
  aggregateSeries,
  analyzeVersions,
  buildMediaItem,
  mediaIdForPath,
  parseTech,
  resolveEntry,
  seriesTransferBlockReason,
  type Entry,
  type OrganizerRawEntry,
} from '../src/components/organizer/model';
import {
  buildPlanForDrive,
  destinationFileFor,
  sanitizePathPart,
  sameDestinationPath,
} from '../src/utils/destinationPlan';
import type { MediaItem, StorageDrive } from '../src/types/media';
import type {
  OrganizerIdentifiedTitle,
  OrganizerIdentifyResult,
  OrganizerScannedFile,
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

function title(overrides: Partial<OrganizerIdentifiedTitle> = {}): OrganizerIdentifiedTitle {
  return {
    id: 't-dark',
    kind: 'series',
    titleFa: 'تاریک',
    titleEn: 'Dark',
    aka: [],
    year: 2017,
    imdbId: null,
    tmdbId: null,
    genres: [],
    countries: ['Germany'],
    imdbRating: 8.8,
    synopsisShort: '',
    posterPath: null,
    hasDub: false,
    hasHardsub: false,
    hasSub: false,
    latestSeason: 3,
    latestEpisode: 30,
    seasons: [],
    directors: [],
    cast: [],
    synopsisFull: '',
    bannerPath: null,
    versions: [],
    qualities: [],
    ...overrides,
  };
}

function result(
  target: OrganizerIdentifiedTitle,
  parsed: Partial<OrganizerIdentifyResult> = {}
): OrganizerIdentifyResult {
  return {
    state: 'matched',
    confidence: 0.98,
    reason: 'matched',
    matchedBy: 'title_en_norm',
    title: target,
    candidates: [],
    parsedTitle: target.titleEn,
    parsedYear: target.year,
    parsedSeason: null,
    parsedEpisode: null,
    episodeKnown: true,
    source: 'catalog.sqlite3',
    explanation: 'test',
    warnings: [],
    conflicts: [],
    mediaRole: 'episode',
    ...parsed,
  };
}

function entryFor(
  relative: string,
  resultValue: OrganizerIdentifyResult | null,
  decision: OrganizerRawEntry['decision'] = null
): Entry {
  const fileName = relative.split('/').pop() || relative;
  const file: OrganizerScannedFile = {
    path: `J:/Archive/${relative}`,
    fileName,
    root: 'J:/Archive',
    relativePath: relative,
    sizeBytes: 1_000_000,
    modifiedMs: null,
  };
  const raw: OrganizerRawEntry = {
    file,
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

function itemOf(entry: Entry, order: number): MediaItem {
  const item = buildMediaItem(entry, null, order);
  assert.ok(item, `item for ${entry.file.fileName}`);
  return item;
}

const dark = title();
const drive: StorageDrive = {
  id: 'drive-series',
  name: 'هارد سریال',
  rootLabel: 'D:\\Archive',
  capacityGB: 4000,
  usedGB: 1000,
  allowedCategories: ['movie', 'series', 'animation_movie', 'animation_series'],
  preferredCountries: [],
  pathTemplate: '{type}/{subtype}/{country}/{title}',
  isDefault: true,
  createdAt: 1,
};

check('1. Dark: five files become five stable identities under one series with two seasons', () => {
  const files = [
    'Dark/Season 01/01.mkv',
    'Dark/Season 01/02.mkv',
    'Dark/Season 01/03.mkv',
    'Dark/Season 02/01.mkv',
    'Dark/Season 02/02.mkv',
  ];
  const entries = files.map((relative) => entryFor(relative, result(dark)));
  const items = entries.map((entry, index) => itemOf(entry, index));

  const ids = new Set(items.map((item) => item.id));
  assert.equal(ids.size, 5, 'each episode file keeps its own MediaItem id');
  for (const item of items) {
    assert.equal(item.mediaType, 'series');
    assert.equal(item.seriesId, 't-dark', 'one shared series identity');
    assert.ok(item.seriesId && item.seriesId.length > 0);
  }
  const expected: Array<[number, number]> = [
    [1, 1],
    [1, 2],
    [1, 3],
    [2, 1],
    [2, 2],
  ];
  items.forEach((item, index) => {
    assert.equal(item.seasonNumber, expected[index][0]);
    assert.equal(item.episodeNumber, expected[index][1]);
    assert.equal(item.mediaRole, 'episode');
    assert.equal(item.seasons?.length, 1);
    assert.equal(item.seasons?.[0].seasonNumber, expected[index][0]);
    assert.deepEqual(item.seasons?.[0].episodeFiles, [entries[index].file.fileName]);
    assert.equal(item.id, mediaIdForPath(entries[index].file.path));
  });

  const trees = aggregateSeries(items);
  assert.equal(trees.length, 1, 'one logical series');
  const tree = trees[0];
  assert.equal(tree.seriesId, 't-dark');
  assert.equal(tree.filesCount, 5);
  assert.equal(tree.episodesCount, 5, 'five logical episodes, no duplicates');
  assert.deepEqual(
    tree.seasons.map((season) => season.season),
    [1, 2]
  );
  assert.deepEqual(
    tree.seasons[0].episodes.map((episode) => episode.episode),
    [1, 2, 3]
  );
  assert.deepEqual(
    tree.seasons[1].episodes.map((episode) => episode.episode),
    [1, 2]
  );
  const keys = tree.seasons.flatMap((season) => season.episodes.map((episode) => episode.key));
  assert.equal(new Set(keys).size, 5, 'no duplicate episode identity');
  assert.equal(tree.extras.length, 0);
});

check('2. rebuilding in another order keeps the same ids, identities and counts', () => {
  const files = [
    'Dark/Season 02/01.mkv',
    'Dark/Season 01/03.mkv',
    'Dark/Season 01/01.mkv',
    'Dark/Season 02/02.mkv',
    'Dark/Season 01/02.mkv',
  ];
  const forward = [
    'Dark/Season 01/01.mkv',
    'Dark/Season 01/02.mkv',
    'Dark/Season 01/03.mkv',
    'Dark/Season 02/01.mkv',
    'Dark/Season 02/02.mkv',
  ].map((relative) => itemOf(entryFor(relative, result(dark)), 0));
  const reversed = files.map((relative) => itemOf(entryFor(relative, result(dark)), 0));
  const bySource = new Map(forward.map((item) => [item.sourcePath, item.id]));
  for (const item of reversed) {
    assert.equal(item.id, bySource.get(item.sourcePath), 'id depends only on the path');
  }
  const tree = aggregateSeries(reversed)[0];
  assert.equal(tree.seasons.length, 2);
  assert.equal(tree.episodesCount, 5);
});

check('3. two versions of episode 1 and one version of episode 2: 2 episodes, 3 files', () => {
  const files = [
    'Dark/Season 01/Dark.S01E01.1080p.Dubbed.mkv',
    'Dark/Season 01/Dark.S01E01.720p.Sub.mkv',
    'Dark/Season 01/Dark.S01E02.1080p.mkv',
  ];
  const entries = files.map((relative) => entryFor(relative, result(dark)));
  const items = entries.map((entry, index) => itemOf(entry, index));

  const tree = aggregateSeries(items)[0];
  assert.equal(tree.filesCount, 3);
  assert.equal(tree.episodesCount, 2, 'versions are not separate episodes');
  assert.equal(tree.seasons.length, 1);
  const [episode1, episode2] = tree.seasons[0].episodes;
  assert.equal(episode1.episode, 1);
  assert.equal(episode1.files.length, 2, 'two versions attached to episode 1');
  assert.deepEqual(episode1.files.map((file) => file.audio).sort(), ['dubbed', 'sub']);
  assert.deepEqual(episode1.files.map((file) => file.quality).sort((a, b) => (a ?? 0) - (b ?? 0)), [720, 1080]);
  assert.equal(episode2.episode, 2);
  assert.equal(episode2.files.length, 1);

  const versions = analyzeVersions(entries);
  assert.equal(versions.groups.length, 2);
  assert.equal(versions.duplicateCount, 0, 'different quality/audio is not a duplicate');
  const group = versions.groups.find((candidate) => candidate.episode === 1);
  assert.ok(group);
  assert.equal(group.items.length, 2);
  assert.deepEqual(group.audios.sort(), ['dubbed', 'sub']);
});

check('4. unknown season is kept separate and never becomes Season 01', () => {
  const known = entryFor('Dark/Season 01/01.mkv', result(dark));
  const unknownSeason = entryFor(
    'Dark/Dark.E05.mkv',
    result(dark, { parsedEpisode: 5, parsedSeason: null, episodeSource: 'filename' })
  );
  const items = [itemOf(known, 0), itemOf(unknownSeason, 1)];
  assert.equal(items[1].seasonNumber, null);
  assert.equal(items[1].episodeNumber, 5);

  const tree = aggregateSeries(items)[0];
  assert.deepEqual(
    tree.seasons.map((season) => season.season),
    [1, null],
    'known season first, unknown-season bucket last'
  );
  assert.equal(tree.seasons[0].episodes.length, 1);
  assert.equal(tree.seasons[0].episodes[0].episode, 1);
  assert.equal(tree.seasons[1].episodes[0].episode, 5);
  assert.equal(tree.episodesCount, 2);

  const knownPlan = buildPlanForDrive(items[0], drive, 'manual', 'series');
  const unknownPlan = buildPlanForDrive(items[1], drive, 'manual', 'series');
  assert.equal(knownPlan.relativeFolderPath, 'سریال/Germany/Dark (2017)/Season 01');
  assert.equal(unknownPlan.relativeFolderPath, 'سریال/Germany/Dark (2017)');
  assert.ok(!unknownPlan.fullDisplayPath.includes('Season 01'));
});

check('5. files with unknown episode number do not collapse into one episode or version group', () => {
  const first = entryFor(
    'Dark/Season 01/extra-note-a.mkv',
    result(dark, { parsedSeason: 1, parsedEpisode: null, mediaRole: 'episode' })
  );
  const second = entryFor(
    'Dark/Season 01/extra-note-b.mkv',
    result(dark, { parsedSeason: 1, parsedEpisode: null, mediaRole: 'episode' })
  );
  const items = [itemOf(first, 0), itemOf(second, 1)];
  assert.equal(items[0].episodeNumber, null);
  assert.equal(items[1].episodeNumber, null);
  const tree = aggregateSeries(items)[0];
  assert.equal(tree.episodesCount, 2, 'two unnumbered files stay two separate entries');
  assert.equal(tree.seasons[0].episodes.every((episode) => episode.episode === null), true);
  assert.equal(analyzeVersions([first, second]).groups.length, 2);
});

check('6. extras/trailers are not episodes', () => {
  const episode = entryFor('Dark/Season 01/01.mkv', result(dark));
  const extra = entryFor(
    'Dark/Extras/Behind the Scenes.mkv',
    result(dark, { mediaRole: 'extra' }),
    { action: 'confirm', title: dark, at: 1, manual: true, mediaRole: 'extra' }
  );
  const items = [itemOf(episode, 0), itemOf(extra, 1)];
  assert.equal(items[1].mediaRole, 'extra');
  const tree = aggregateSeries(items)[0];
  assert.equal(tree.episodesCount, 1);
  assert.equal(tree.extras.length, 1);
  assert.equal(tree.filesCount, 2);
});

check('7. series transfer guard stops uncertain series files, allows unknown season', () => {
  const okItem = itemOf(entryFor('Dark/Season 01/01.mkv', result(dark)), 0);
  const okTech = parseTech('01.mkv', result(dark), 'Dark/Season 01/01.mkv', null);
  assert.equal(seriesTransferBlockReason(okItem, okTech), null);

  const unknownSeason = entryFor(
    'Dark/Dark.E05.mkv',
    result(dark, { parsedEpisode: 5, parsedSeason: null })
  );
  const unknownSeasonItem = itemOf(unknownSeason, 1);
  assert.equal(
    seriesTransferBlockReason(unknownSeasonItem, parseTech('Dark.E05.mkv', unknownSeason.result, 'Dark/Dark.E05.mkv', null)),
    null
  );

  const noEpisode = entryFor(
    'Dark/Dark.mkv',
    result(dark, { parsedSeason: null, parsedEpisode: null, mediaRole: 'episode' }),
    { action: 'confirm', title: dark, at: 2, manual: true, mediaRole: 'episode' }
  );
  const noEpisodeItem = itemOf(noEpisode, 2);
  const reason = seriesTransferBlockReason(
    noEpisodeItem,
    parseTech('Dark.mkv', noEpisode.result, 'Dark/Dark.mkv', noEpisode.decision)
  );
  assert.ok(reason && reason.includes('شماره قسمت'), `reason: ${reason}`);

  const noIdentity: MediaItem = { ...okItem, seriesId: null };
  assert.ok(seriesTransferBlockReason(noIdentity, { ...okTech, season: 1, episode: 1, mediaRole: 'episode' }));

  const extraItem: MediaItem = { ...okItem, mediaRole: 'extra' };
  assert.ok(seriesTransferBlockReason(extraItem, { ...okTech, season: 1, episode: 1, mediaRole: 'extra' }));

  const movie: MediaItem = { ...okItem, mediaType: 'movie', seriesId: null, mediaRole: 'movie' };
  assert.equal(seriesTransferBlockReason(movie, { ...okTech, season: null, episode: null, mediaRole: 'movie' }), null);
});

check('8. preview destination mirrors backend rules for series, movies and sanitised titles', () => {
  const darkItem = itemOf(entryFor('Dark/Season 01/01.mkv', result(dark)), 0);
  const plan = buildPlanForDrive(darkItem, drive, 'manual', 'series');
  assert.equal(plan.relativeFolderPath, 'سریال/Germany/Dark (2017)/Season 01');
  assert.equal(plan.fullDisplayPath, 'D:\\Archive\\سریال\\Germany\\Dark (2017)\\Season 01');
  assert.equal(
    destinationFileFor(plan, '01.mkv'),
    'D:\\Archive\\سریال\\Germany\\Dark (2017)\\Season 01\\01.mkv'
  );

  const kizilcik: MediaItem = {
    ...darkItem,
    title: 'شربت زغال‌اخته',
    originalTitle: 'Kizilcik Serbeti',
    year: 2023,
    countries: ['Turkey'],
    seasonNumber: 5,
    episodeNumber: 139,
  };
  assert.equal(
    buildPlanForDrive(kizilcik, drive, 'manual', 'series').relativeFolderPath,
    'سریال/Turkey/Kizilcik Serbeti (2023)/Season 05'
  );

  const twoSeasons = [
    { ...darkItem, seasonNumber: 1 },
    { ...darkItem, seasonNumber: 2 },
  ].map((item) => buildPlanForDrive(item, drive, 'manual', 'series').relativeFolderPath);
  assert.equal(twoSeasons[0].replace(/\/Season 01$/, ''), twoSeasons[1].replace(/\/Season 02$/, ''));

  const movie: MediaItem = {
    ...darkItem,
    mediaType: 'movie',
    title: 'Verity',
    originalTitle: 'Verity',
    year: 2026,
    countries: ['United States'],
    seasonNumber: null,
    episodeNumber: null,
    seriesId: null,
    mediaRole: 'movie',
  };
  const moviePlan = buildPlanForDrive(movie, drive, 'manual', 'movie');
  assert.equal(moviePlan.relativeFolderPath, 'فیلم سینمایی/United States/Verity (2026)');
  assert.ok(!moviePlan.relativeFolderPath.includes('Season'));

  const noYear: MediaItem = { ...movie, year: 0 };
  assert.equal(buildPlanForDrive(noYear, drive, 'manual', 'movie').relativeFolderPath, 'فیلم سینمایی/United States/Verity');

  // Same rules as Rust `fsutil::sanitize_path_part`.
  assert.equal(sanitizePathPart('Part/Two: Test...'), 'Part Two Test');
  assert.equal(sanitizePathPart('  A   B  '), 'A B');
  assert.equal(Array.from(sanitizePathPart('x'.repeat(150))).length, 100);

  assert.equal(sameDestinationPath('D:\\Archive\\سریال\\Dark (2017)\\Season 01', 'd:/archive/سریال/dark (2017)/season 01/'), true);
  assert.equal(sameDestinationPath('D:\\Archive\\سریال\\Dark (2017)\\Season 01', 'D:\\Archive\\سریال\\Dark (2017)\\Season 02'), false);
  assert.equal(sameDestinationPath('', 'D:\\Archive'), false);
  assert.equal(sameDestinationPath('D:\\A\\\\B', 'd:/a/b'), true);
});

check('9. dot folders are read as seasons only when the folder really is a season folder', () => {
  const s01 = parseTech('01.mkv', result(dark, { parsedSeason: null, parsedEpisode: null }), 'Dark.S01/01.mkv', null);
  assert.equal(s01.season, 1);
  assert.equal(s01.episode, 1);
  assert.equal(s01.mediaRole, 'episode');
  const yearFolder = parseTech('01.mkv', result(dark, { parsedSeason: null, parsedEpisode: null, mediaRole: 'unknown' }), 'Dark.2024/01.mkv', null);
  assert.equal(yearFolder.season, null, 'a year folder is not a season');
  assert.equal(yearFolder.episode, null, 'bare number without a season context stays unknown');
});

check('10. manual season/episode override wins over folder and filename', () => {
  const override = entryFor(
    'Dark/Season 01/01.mkv',
    result(dark, { parsedSeason: 1, parsedEpisode: 1 }),
    { action: 'confirm', title: dark, at: 5, manual: true, season: 2, episode: 7 }
  );
  const item = itemOf(override, 0);
  assert.equal(item.seasonNumber, 2);
  assert.equal(item.episodeNumber, 7);
  const tree = aggregateSeries([item])[0];
  assert.equal(tree.seasons.length, 1);
  assert.equal(tree.seasons[0].season, 2);
  assert.equal(tree.seasons[0].episodes[0].episode, 7);
});

console.log(`\n${passed} series architecture checks passed.`);
