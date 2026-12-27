/**
 * EXOBOX 1.2.0 — Stage C (phase 2) identity checks.
 *
 * C1: Series → Season → Episode → Physical file identities are independent.
 * C2: Similar title/year never merges different series, episodes or files.
 * C3: Manual decisions and existing information survive a rescan.
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/organizer-stage-c-identity-test.ts
 */
import assert from 'node:assert/strict';
import {
  aggregateSeries,
  analyzeVersions,
  buildMediaItem,
  mediaIdentityKeys,
  mergeDecision,
  resolveEntry,
  seriesIdentityOf,
  type Entry,
} from '../src/components/organizer/model';
import type {
  OrganizerIdentifiedTitle,
  OrganizerIdentifyResult,
  OrganizerRawEntry,
  OrganizerScannedFile,
} from '../src/lib/desktop/types';
import type { MediaItem } from '../src/types/media';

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

check('multi-episode files count once physically and appear under each episode', () => {
  const first = itemOf(entryFor('Dark/Dark.S01E01-E03.mkv',result(dark,{parsedSeason:1,parsedEpisode:1})),0);
  const tree = aggregateSeries([{...first,episodeNumbers:[1,2,3]}, {...first,id:'variant',episodeNumber:2}])[0];
  assert.equal(tree.filesCount,2);
  assert.deepEqual(tree.seasons[0].episodes.map(e=>[e.episode,e.files.length]),[[1,1],[2,2],[3,1]]);
});

check('movie variants retain catalog artwork and group without marking editions duplicate', () => {
  const movie = {...dark,kind:'movie',posterPath:'G:/catalog/p.jpg',bannerPath:'G:/catalog/b.jpg'};
  const entries = ['Film.1080p.mkv','Film.Extended.Cut.1080p.mkv'].map(name=>entryFor(name,result(movie)));
  const versions = analyzeVersions(entries);
  assert.equal(versions.groups.length,1);
  assert.equal(versions.duplicateCount,0);
  assert.equal(itemOf(entries[0],0).backdropUrl,movie.bannerPath);
});

check('C1: series, season, episode and file identities are independent', () => {
  const first = itemOf(entryFor('Dark/Season 01/Dark.S01E01.1080p.mkv', result(dark, {
    parsedSeason: 1,
    parsedEpisode: 1,
  })), 0);
  const secondVersion = itemOf(entryFor('Dark/Season 01/Dark.S01E01.720p.Dubbed.mkv', result(dark, {
    parsedSeason: 1,
    parsedEpisode: 1,
  })), 1);
  const otherEpisode = itemOf(entryFor('Dark/Season 01/Dark.S01E02.1080p.mkv', result(dark, {
    parsedSeason: 1,
    parsedEpisode: 2,
  })), 2);
  const otherSeason = itemOf(entryFor('Dark/Season 02/Dark.S02E01.1080p.mkv', result(dark, {
    parsedSeason: 2,
    parsedEpisode: 1,
  })), 3);

  const a = mediaIdentityKeys(first);
  const b = mediaIdentityKeys(secondVersion);
  const c = mediaIdentityKeys(otherEpisode);
  const d = mediaIdentityKeys(otherSeason);

  assert.equal(a.seriesKey, b.seriesKey);
  assert.equal(a.seasonKey, b.seasonKey);
  assert.equal(a.episodeKey, b.episodeKey, 'two versions share one episode identity');
  assert.notEqual(a.fileKey, b.fileKey, 'each physical file keeps its own identity');
  assert.notEqual(first.id, secondVersion.id);

  assert.equal(a.seriesKey, c.seriesKey);
  assert.equal(a.seasonKey, c.seasonKey);
  assert.notEqual(a.episodeKey, c.episodeKey, 'two episodes never share an episode key');
  assert.notEqual(c.fileKey, a.fileKey);

  assert.equal(a.seriesKey, d.seriesKey);
  assert.notEqual(a.seasonKey, d.seasonKey, 'two seasons never share a season key');
  assert.notEqual(a.episodeKey, d.episodeKey);
});

check('C1: Series → Season → Episode → Versions tree keeps every version file', () => {
  const entries = [
    entryFor('Dark/Season 01/Dark.S01E01.1080p.mkv', result(dark, { parsedSeason: 1, parsedEpisode: 1 })),
    entryFor('Dark/Season 01/Dark.S01E01.720p.Dubbed.mkv', result(dark, { parsedSeason: 1, parsedEpisode: 1 })),
    entryFor('Dark/Season 02/Dark.S02E01.1080p.mkv', result(dark, { parsedSeason: 2, parsedEpisode: 1 })),
  ];
  const items = entries.map((entry, index) => itemOf(entry, index));
  const tree = aggregateSeries(items)[0];
  assert.equal(tree.seriesId, 't-dark');
  assert.equal(tree.filesCount, 3);
  assert.equal(tree.episodesCount, 2);
  assert.equal(tree.seasons.length, 2);
  assert.equal(tree.seasons[0].episodes[0].files.length, 2);
  assert.equal(tree.seasons[1].episodes[0].files.length, 1);
  assert.equal(new Set(tree.seasons.flatMap((season) => season.episodes.map((episode) => episode.key))).size, 2);
});

check('C2: same title and year never merges two independent series', () => {
  const otherShow = title({ id: 't-dark-remake', titleEn: 'Dark', titleFa: 'تاریک (بازسازی)', year: 2017 });
  const original = itemOf(entryFor('Dark/Season 01/Dark.S01E01.mkv', result(dark, { parsedSeason: 1, parsedEpisode: 1 })), 0);
  const remake = itemOf(entryFor('Dark Remake/Season 01/Dark.S01E01.mkv', result(otherShow, { parsedSeason: 1, parsedEpisode: 1 })), 1);
  assert.notEqual(seriesIdentityOf(original), seriesIdentityOf(remake));
  const trees = aggregateSeries([original, remake]);
  assert.equal(trees.length, 2, 'two catalog ids with the same title stay two series');

  // Fallback identity (no catalog id) adds the year so different years stay apart.
  const noId2020: MediaItem = { ...original, seriesId: null, year: 2020 };
  const noId2021: MediaItem = { ...original, seriesId: null, year: 2021 };
  assert.notEqual(seriesIdentityOf(noId2020), seriesIdentityOf(noId2021));
  assert.equal(aggregateSeries([noId2020, noId2021]).length, 2);
});

check('C2: unknown-episode files never collapse into one episode or one version group', () => {
  const first = entryFor('Dark/Season 01/video-a.mkv', result(dark, {
    parsedSeason: 1,
    parsedEpisode: null,
    mediaRole: 'episode',
  }));
  const second = entryFor('Dark/Season 01/video-b.mkv', result(dark, {
    parsedSeason: 1,
    parsedEpisode: null,
    mediaRole: 'episode',
  }));
  const firstItem = itemOf(first, 0);
  const secondItem = itemOf(second, 1);
  assert.equal(firstItem.episodeNumber, null);
  assert.equal(secondItem.episodeNumber, null);
  assert.notEqual(mediaIdentityKeys(firstItem).episodeKey, mediaIdentityKeys(secondItem).episodeKey);
  const tree = aggregateSeries([firstItem, secondItem])[0];
  assert.equal(tree.episodesCount, 2);
  assert.equal(tree.seasons[0].episodes.every((episode) => episode.episode === null), true);
  const versions = analyzeVersions([first, second]);
  assert.equal(versions.groups.length, 2);
  assert.equal(
    versions.groups.every((group) => group.items.length === 1),
    true,
    'two unnumbered files are not versions of each other'
  );
});

check('C2: two episodes and two series with similar names keep separate version groups', () => {
  const darkEntries = [
    entryFor('Dark/Season 01/Dark.S01E01.1080p.mkv', result(dark, { parsedSeason: 1, parsedEpisode: 1 })),
    entryFor('Dark/Season 01/Dark.S01E02.1080p.mkv', result(dark, { parsedSeason: 1, parsedEpisode: 2 })),
  ];
  const otherShow = title({ id: 't-dark-2', titleEn: 'Dark Matter', titleFa: 'ماده تاریک' });
  const otherEntries = [
    entryFor('Dark Matter/Season 01/Dark.Matter.S01E01.1080p.mkv', result(otherShow, { parsedSeason: 1, parsedEpisode: 1 })),
  ];
  const versions = analyzeVersions([...darkEntries, ...otherEntries]);
  assert.equal(versions.groups.length, 3, 'three distinct episode/series identities');
  const darkKeys = darkEntries.map((entry) =>
    mediaIdentityKeys(itemOf(entry, 0)).episodeKey
  );
  assert.equal(new Set(darkKeys).size, 2);
  assert.equal(
    versions.groups.some((group) => group.key === darkKeys[0]),
    true,
    'version group key matches tree episode identity'
  );
});

check('C3: manual episode identity survives a rescan and is never replaced by fake data', () => {
  const relative = 'Old Series/01.mkv';
  const first = entryFor(relative, result(dark, { parsedSeason: null, parsedEpisode: null, mediaRole: 'unknown' }));
  const decision = mergeDecision(null, {
    manual: true,
    season: 1,
    episode: 7,
    mediaRole: 'episode',
    at: 100,
  });
  const saved = JSON.parse(JSON.stringify({ decisions: { [first.file.path]: decision } })) as {
    decisions: Record<string, typeof decision>;
  };
  const rescanned = entryFor(relative, result(dark, { parsedSeason: null, parsedEpisode: null, mediaRole: 'unknown' }), saved.decisions[first.file.path]);
  const item = itemOf(rescanned, 0);
  assert.equal(item.seasonNumber, 1);
  assert.equal(item.episodeNumber, 7);
  assert.equal(item.mediaRole, 'episode');
  assert.equal(item.sourcePath, first.file.path, 'rescan never changes the physical path');
  const tree = aggregateSeries([item])[0];
  assert.equal(tree.seasons[0].season, 1);
  assert.equal(tree.seasons[0].episodes[0].episode, 7);

  const unnumbered = entryFor(relative, result(dark, { parsedSeason: null, parsedEpisode: null, mediaRole: 'unknown' }), mergeDecision(null, {
    manual: true,
    season: null,
    episode: null,
    keepUnnumbered: true,
    at: 101,
  }));
  const kept = itemOf(unnumbered, 0);
  assert.equal(kept.episodeNumber, null, 'unnumbered decision does not fabricate an episode');
  assert.equal(kept.seasonNumber, null, 'unnumbered decision does not fabricate a season');
  assert.equal(mediaIdentityKeys(kept).episodeKey.includes('|file:'), true);
});

console.log(`\n${passed} Stage C identity checks passed.`);
