/**
 * EXOBOX 1.2.1 — Organizer animation & series recognition checks (N1).
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/organizer-animation-kind-test.ts
 */
import assert from 'node:assert/strict';
import {
  buildMediaItem,
  isAnimationTitle,
  isSeriesMediaItem,
  mediaIdentityKeys,
  registerLibraryItem,
  titleIsInLibrary,
  type Entry,
} from '../src/components/organizer/model';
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
    id: 't-default',
    kind: 'movie',
    titleFa: 'نمونه',
    titleEn: 'Sample',
    aka: [],
    year: 2026,
    imdbId: null,
    tmdbId: null,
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
    mediaRole: 'movie',
    ...parsed,
  };
}

function entryFor(relative: string, resultValue: OrganizerIdentifyResult | null): Entry {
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
    chosen: resultValue?.title ?? null,
    status: resultValue?.title ? 'identified' : 'unmatched',
    result: resultValue,
    decision: null,
    fileState: 'available',
    fileMessage: '',
    pathStatus: null,
    queuedJobId: null,
    queueError: null,
  } as Entry;
}

const goAwayUnicorn = title({
  id: 't-go-away-unicorn',
  kind: 'series',
  titleEn: 'Go Away Unicorn',
  titleFa: 'برو دیگه تک‌شاخ',
  year: 2018,
  genres: ['انیمیشن', 'خانوادگی'],
  isAnimation: true,
  animationType: 'animation_series',
});
const hoppers = title({
  id: 't-hoppers',
  kind: 'movie',
  titleEn: 'Hoppers',
  titleFa: 'هپرز',
  year: 2026,
  genres: ['انیمیشن', 'ماجراجویی'],
  isAnimation: true,
  animationType: 'animation_movie',
});
const wednesday = title({
  id: 't-wednesday',
  kind: 'series',
  titleEn: 'Wednesday',
  titleFa: 'ونزدی',
  year: 2022,
  genres: ['Mystery', 'Comedy'],
  isAnimation: false,
  animationType: null,
});
const alHashasheen = title({
  id: 't-al-hashasheen',
  kind: 'series',
  titleEn: 'Al Hashasheen',
  titleFa: 'حشاشین',
  year: 2024,
  genres: ['درام', 'تاریخی'],
  isAnimation: false,
  animationType: null,
});

function item(relative: string, target: OrganizerIdentifiedTitle, parsed: Partial<OrganizerIdentifyResult>) {
  const built = buildMediaItem(entryFor(relative, result(target, parsed)), null, 0);
  assert.ok(built, `item for ${relative}`);
  return built;
}

check('N1: Go Away Unicorn (2018) S01E01 is recognized as animation series', () => {
  const built = item('Go Away Unicorn/Season 01/Go Away Unicorn S01E01.mkv', goAwayUnicorn, {
    parsedSeason: 1,
    parsedEpisode: 1,
    mediaRole: 'episode',
  });
  assert.equal(isAnimationTitle(goAwayUnicorn), true);
  assert.equal(built.mediaType, 'animation');
  assert.equal(built.animationFormat, 'series');
  assert.equal(isSeriesMediaItem(built), true);
  assert.equal(built.seriesId, 't-go-away-unicorn');
  assert.equal(built.seasonNumber, 1);
  assert.equal(built.episodeNumber, 1);
  assert.ok(built.genres.includes('انیمیشن'));
});

check('N1: Hoppers (2026) movie is animation movie', () => {
  const built = item('Hoppers (2026)/Hoppers.2026.1080p.mkv', hoppers, { mediaRole: 'movie' });
  assert.equal(isAnimationTitle(hoppers), true);
  assert.equal(built.mediaType, 'animation');
  assert.equal(built.animationFormat, 'movie');
  assert.equal(isSeriesMediaItem(built), false);
});

check('N1: Wednesday.S02E01 stays a plain series, not animation', () => {
  const built = item(
    'Wednesday/Season 02/Wednesday.S02E01.1080p.mkv',
    wednesday,
    { parsedSeason: 2, parsedEpisode: 1, mediaRole: 'episode' }
  );
  assert.equal(isAnimationTitle(wednesday), false);
  assert.equal(built.mediaType, 'series');
  assert.equal(built.animationFormat, undefined);
  assert.equal(isSeriesMediaItem(built), true);
});

check('N1: حشاشین / Al.Hashasheen.S01E01 is a series', () => {
  const built = item(
    'حشاشین/Al.Hashasheen.S01E01.1080p.mkv',
    alHashasheen,
    { parsedSeason: 1, parsedEpisode: 1, mediaRole: 'episode' }
  );
  assert.equal(built.mediaType, 'series');
  assert.equal(built.animationFormat, undefined);
  assert.equal(built.seriesId, 't-al-hashasheen');
});

check('N1: animation flag can be derived from persisted genres when flag is absent', () => {
  const genreOnly = title({
    id: 't-genre-anim',
    kind: 'movie',
    titleEn: 'Genre Only Animation',
    genres: ['Animation', 'Family'],
  });
  assert.equal(isAnimationTitle(genreOnly), true);
  const built = buildMediaItem(entryFor('Genre.Only.2026.mkv', result(genreOnly)), null, 0)!;
  assert.equal(built.mediaType, 'animation');
  assert.equal(built.animationFormat, 'movie');
});

check('N1: same numeric TMDb id for a movie and a series is never merged', () => {
  const movie = title({ id: 't-movie-9', kind: 'movie', titleEn: 'Nine Movie', year: 2020, tmdbId: '9', isAnimation: true, genres: ['انیمیشن'] });
  const show = title({ id: 't-series-9', kind: 'series', titleEn: 'Nine Show', year: 2020, tmdbId: '9', genres: ['Drama'] });
  const movieItem = item('Nine.Movie.2020.mkv', movie, { mediaRole: 'movie' });
  const showItem = item('Nine.Show.S01E01.mkv', show, { parsedSeason: 1, parsedEpisode: 1, mediaRole: 'episode' });
  assert.equal(movieItem.tmdbId, 9);
  assert.equal(showItem.tmdbId, 9);
  assert.equal(isSeriesMediaItem(movieItem), false);
  assert.equal(isSeriesMediaItem(showItem), true);
  assert.notEqual(mediaIdentityKeys(movieItem).seriesKey, mediaIdentityKeys(showItem).seriesKey);
  assert.equal(titleIsInLibrary(movie, [showItem]), false);
  assert.equal(titleIsInLibrary(show, [movieItem]), false);
  const registered = registerLibraryItem([showItem], movieItem).list;
  assert.equal(registered.length, 2, 'movie and series with one TMDb number stay two records');
});

check('N1: catalog kind is authoritative over folder/episode evidence', () => {
  // A movie folder containing an S01E01-looking name still maps to movie when the catalog kind is movie.
  const movie = title({ id: 't-kind-movie', kind: 'movie', titleEn: 'Catalog Movie', genres: ['درام'] });
  const built = item(
    'Catalog Movie/Season 01/Catalog.Movie.S01E01.mkv',
    movie,
    { parsedSeason: 1, parsedEpisode: 1, mediaRole: 'movie' }
  );
  assert.equal(built.mediaType, 'movie');
  assert.equal(isSeriesMediaItem(built), false);
});

console.log(`\n${passed} checks passed`);
