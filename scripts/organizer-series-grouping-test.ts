/**
 * EXOBOX 1.2.3 — Series episode rows collapse into one library card.
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/organizer-series-grouping-test.ts
 */
import assert from 'node:assert/strict';
import { groupSeriesRows, uniqueSeriesCount } from '../src/utils/seriesGrouping';
import type { MediaItem } from '../src/types/media';

function episode(overrides: Partial<MediaItem> = {}): MediaItem {
  return {
    id: 'org-row',
    mediaType: 'series',
    title: 'استخوان سوز',
    originalTitle: 'Ostokhan Sooz',
    year: 2025,
    rating: 0,
    director: '',
    cast: [],
    genres: [],
    countries: [],
    overview: '',
    posterUrl: '',
    trailerUrl: '',
    customOrder: 0,
    createdAt: 1,
    seriesId: '2d35d4a0-c9a0-5eab-b4ff-778f227b1b15',
    seasonNumber: 1,
    episodeNumber: 1,
    ...overrides,
  };
}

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

check('nine Ostokhan Sooz episodes become one series card', () => {
  const rows = [2, 3, 5, 6, 7, 1, 4, 8, 9].map((number) =>
    episode({
      id: `org-${number}`,
      episodeNumber: number,
      folderName: `Ostokhan-Sooz-S01-E0${number}-480.mp4`,
      mediaFiles: { primaryFileName: `Ostokhan-Sooz-S01-E0${number}-480.mp4` },
    })
  );
  const groups = groupSeriesRows(rows);
  assert.equal(groups.length, 1);
  const card = groups[0].card;
  assert.equal(card.title, 'استخوان سوز');
  assert.equal(card.episodesCount, 9);
  assert.equal(groups[0].episodes.length, 9);
  assert.deepEqual(
    groups[0].episodes.map((row) => row.episodeNumber),
    [1, 2, 3, 4, 5, 6, 7, 8, 9]
  );
  assert.equal(card.seasons?.length, 1);
  assert.equal(card.seasons?.[0].episodeCount, 9);
  assert.equal(uniqueSeriesCount(rows), 1);
});

check('same title with different series id stays two cards', () => {
  const groups = groupSeriesRows([
    episode({ id: 'a', seriesId: 'series-a' }),
    episode({ id: 'b', seriesId: 'series-b' }),
  ]);
  assert.equal(groups.length, 2);
});

check('rows without series id group by normalized title and year', () => {
  const rows = [
    episode({ id: 'a', seriesId: null, episodeNumber: 1 }),
    episode({ id: 'b', seriesId: null, episodeNumber: 2, originalTitle: 'ostokhan  sooz' }),
    episode({ id: 'c', seriesId: null, year: 2024, episodeNumber: 1 }),
  ];
  const groups = groupSeriesRows(rows);
  assert.equal(groups.length, 2);
});

check('movies pass through unchanged and keep order', () => {
  const movie = { ...episode({ id: 'm1' }), mediaType: 'movie' as const, seriesId: null };
  const groups = groupSeriesRows([episode({ id: 'e1' }), movie, episode({ id: 'e2', episodeNumber: 2 })]);
  assert.deepEqual(groups.map((group) => group.card.id), ['e1', 'm1']);
  assert.equal(groups[1].card, movie);
});

check('multi-season series keeps seasons sorted and counted', () => {
  const rows = [
    episode({ id: 'e2', seasonNumber: 2, episodeNumber: 2 }),
    episode({ id: 'e1', seasonNumber: 1, episodeNumber: 1 }),
    episode({ id: 'e2b', seasonNumber: 2, episodeNumber: 1 }),
  ];
  const card = groupSeriesRows(rows)[0].card;
  assert.deepEqual(card.seasons?.map((season) => season.seasonNumber), [1, 2]);
  assert.equal(card.seasons?.[1].episodeCount, 2);
  assert.equal(card.episodesCount, 3);
});

console.log(`all series grouping checks passed: ${passed}`);
