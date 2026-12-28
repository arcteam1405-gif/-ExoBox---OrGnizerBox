/**
 * EXOBOX 1.2.1 — Duplicate registration & read-only report checks (N4).
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/library-duplicate-registration-test.ts
 */
import assert from 'node:assert/strict';
import {
  analyzeVersions,
  buildMediaItem,
  isSeriesMediaItem,
  registerLibraryItem,
  titleIsInLibrary,
  type Entry,
} from '../src/components/organizer/model';
import { buildDuplicateReport, formatDuplicateReport } from './library-duplicates-report';
import type { MediaItem } from '../src/types/media';
import type {
  OrganizerIdentifiedTitle,
  OrganizerIdentifyResult,
  OrganizerRawEntry,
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
    id: 't-film',
    kind: 'movie',
    titleFa: 'نمونه',
    titleEn: 'Film',
    aka: [],
    year: 2026,
    imdbId: null,
    tmdbId: '42',
    genres: [],
    countries: [],
    imdbRating: 7,
    synopsisShort: '',
    posterPath: null,
    hasDub: false,
    hasHardsub: false,
    hasSub: false,
    latestSeason: null,
    latestEpisode: null,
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

function result(target: OrganizerIdentifiedTitle, parsed: Partial<OrganizerIdentifyResult> = {}): OrganizerIdentifyResult {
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
    mediaRole: 'movie',
    ...parsed,
  };
}

function entryFor(relative: string, resultValue: OrganizerIdentifyResult): Entry {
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
    decision: null,
    queuedJobId: null,
    queueError: null,
  };
  return {
    ...raw,
    chosen: resultValue.title,
    status: 'identified',
    fileState: 'available',
    fileMessage: '',
    pathStatus: null,
  } as Entry;
}

function itemOf(relative: string, target: OrganizerIdentifiedTitle, parsed: Partial<OrganizerIdentifyResult> = {}): MediaItem {
  const built = buildMediaItem(entryFor(relative, result(target, parsed)), null, 0);
  assert.ok(built);
  return built;
}

const film = title({ id: 't-film', kind: 'movie', titleEn: 'Film', titleFa: 'فیلم', year: 2026, tmdbId: '42' });

check('N4: re-registering the same physical file 10x yields exactly ONE record with a stable id', () => {
  const first = itemOf('Film (2026)/Film.2026.1080p.mkv', film);
  let list: MediaItem[] = [];
  let firstId = '';
  for (let index = 0; index < 10; index += 1) {
    const incoming = {
      ...first,
      id: index === 0 ? first.id : `org-reimport-${index}`,
      createdAt: first.createdAt + index * 1000,
    };
    const registered = registerLibraryItem(list, incoming);
    list = registered.list;
    if (index === 0) firstId = registered.item.id;
    assert.equal(registered.item.id, firstId, 'id stays stable across re-registrations');
  }
  assert.equal(list.length, 1);
  assert.equal(list[0].id, firstId);
  assert.equal(list[0].customOrder, first.customOrder);
});

check('N4: re-registering the same file with replaceExisting still keeps one record', () => {
  const first = itemOf('Film (2026)/Film.2026.1080p.mkv', film);
  const updated = { ...first, rating: 9.1 };
  const once = registerLibraryItem([], first).list;
  const twice = registerLibraryItem(once, updated, true).list;
  assert.equal(twice.length, 1);
  assert.equal(twice[0].id, first.id);
  assert.equal(twice[0].rating, 9.1);
});

check('N4: two qualities of one movie stay two versions, zero duplicates', () => {
  const hd = entryFor('Film (2026)/Film.2026.1080p.mkv', result(film));
  const sd = entryFor('Film (2026)/Film.2026.720p.mkv', result(film));
  const versions = analyzeVersions([hd, sd]);
  assert.equal(versions.duplicateCount, 0);
  assert.equal(versions.groups.length, 1, 'one movie title');
  assert.equal(versions.groups[0].items.length, 2, 'two versions');
  const a = buildMediaItem(hd, null, 0)!;
  const b = buildMediaItem(sd, null, 1)!;
  assert.notEqual(a.id, b.id);
  const list = registerLibraryItem(registerLibraryItem([], a).list, b).list;
  assert.equal(list.length, 2, 'different physical files keep their own records');
});

check('N4: movie and series with the same numeric TMDb id are never merged', () => {
  const series = title({ id: 't-series-42', kind: 'series', titleEn: 'Film', titleFa: 'فیلم', year: 2026, tmdbId: '42' });
  const movieItem = itemOf('Film (2026)/Film.2026.1080p.mkv', film);
  const seriesItem = itemOf('Film Series/Season 01/Film.S01E01.mkv', series, { parsedSeason: 1, parsedEpisode: 1, mediaRole: 'episode' });
  assert.equal(isSeriesMediaItem(movieItem), false);
  assert.equal(isSeriesMediaItem(seriesItem), true);
  const list = registerLibraryItem(registerLibraryItem([], movieItem).list, seriesItem).list;
  assert.equal(list.length, 2);
  assert.equal(titleIsInLibrary(film, [seriesItem]), false);
  assert.equal(titleIsInLibrary(series, [movieItem]), false);
});

check('N4: read-only report groups title+year, tmdb id and identical path without changing data', () => {
  const first = itemOf('Film (2026)/Film.2026.1080p.mkv', film);
  const duplicateSameFile = {
    ...first,
    id: 'legacy-duplicate-id',
  };
  const secondMovie = {
    ...itemOf('Film (2026)/Film.2026.720p.mkv', title({ id: 't-film-2', titleEn: 'Film', tmdbId: '77' })),
    id: 'legacy-other-id',
  };
  const items = [first, duplicateSameFile, secondMovie];
  const snapshot = JSON.stringify(items);
  const report = buildDuplicateReport(items);
  assert.equal(JSON.stringify(items), snapshot, 'report must not mutate input');
  assert.equal(report.totalItems, 3);
  assert.equal(report.titleYear.length, 1);
  assert.deepEqual(report.titleYear[0].ids.sort(), [first.id, 'legacy-duplicate-id', 'legacy-other-id'].sort());
  assert.deepEqual(report.titleYear[0].ids.includes(first.id), true);
  assert.equal(report.physicalPath.length, 1);
  assert.deepEqual(report.physicalPath[0].ids.sort(), [first.id, 'legacy-duplicate-id'].sort());
  assert.equal(report.tmdb.length, 1, 'same kind + tmdbId is reported separately from title/year');
  assert.deepEqual(report.tmdb[0].ids.sort(), [first.id, 'legacy-duplicate-id'].sort());
  const text = formatDuplicateReport(report);
  assert.ok(text.includes('READ-ONLY'));
  assert.ok(text.includes('No changes were made.'));
});

console.log(`\n${passed} checks passed`);
