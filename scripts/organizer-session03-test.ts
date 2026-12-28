/**
 * EXOBOX 1.2.1 — Web session 03 checks (F1 UI fallback, F2 artwork scope wiring,
 * F4 library version grouping). Pure model + SSR render + source-wiring
 * assertions. Synthetic only; no real archive, no database, no network.
 * Run: npx tsx scripts/organizer-session03-test.ts
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { MediaGrid } from '../src/components/MediaGrid';
import { TrailerModal } from '../src/components/TrailerModal';
import { groupLibraryVersions, versionsOfWork, workIdentityKey } from '../src/utils/libraryVersions';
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

const root = new URL('../', import.meta.url);
function source(path: string): string {
  return readFileSync(new URL(path, root), 'utf8');
}

function item(overrides: Partial<MediaItem> & { id: string }): MediaItem {
  return {
    mediaType: 'movie',
    title: 'Sample',
    originalTitle: 'Sample',
    year: 2024,
    rating: 7.5,
    director: '',
    cast: [],
    genres: [],
    overview: '',
    posterUrl: '',
    trailerUrl: '',
    customOrder: 1,
    createdAt: 1,
    ...overrides,
  };
}

const movieA = item({ id: 'm-a', tmdbId: 100, mediaFiles: { primaryFileName: 'Movie.2024.1080p.mkv', format: 'mkv', sourcePathHint: 'J:/A/Movie.2024.1080p.mkv' }, sourcePath: 'J:/A/Movie.2024.1080p.mkv' });
const movieB = item({ id: 'm-b', tmdbId: 100, mediaFiles: { primaryFileName: 'Movie.2024.720p.mkv', format: 'mkv', sourcePathHint: 'J:/B/Movie.2024.720p.mkv' }, sourcePath: 'J:/B/Movie.2024.720p.mkv' });

check('F4: two qualities of one movie group into one card with badge 2', () => {
  const groups = groupLibraryVersions([movieA, movieB]);
  assert.equal(groups.length, 1);
  assert.equal(groups[0].items.length, 2);
  assert.equal(groups[0].primary.id, 'm-a');
  const html = renderToStaticMarkup(createElement(MediaGrid, {
    items: [movieA, movieB],
    selectedId: null,
    viewMode: 'grid',
    sortField: 'custom',
    onSelect: () => undefined,
    onMoveItem: () => undefined,
    onOpenHtmlImport: () => undefined,
    onOpenTmdb: () => undefined,
    onQuickPlayTrailer: () => undefined,
    onPlayItem: () => undefined,
    onEditItem: () => undefined,
    onOpenFolder: () => undefined,
    onCopyItem: () => undefined,
    onSendToExtension: () => undefined,
    onDeleteItem: () => undefined,
  }));
  assert.ok(html.includes('2 نسخه'), 'one card renders the N versions badge');
  assert.equal((html.match(/group relative flex cursor-pointer/g) || []).length, 1, 'one card per work');
});

check('F4: movie and series with the same numeric id never group', () => {
  const movie = item({ id: 'mv', tmdbId: 123 });
  const series = item({ id: 'sr', mediaType: 'series', tmdbId: 123, seriesId: 'tmdb:tv:123', mediaRole: 'episode', seasonNumber: 1, episodeNumber: 1 });
  assert.notEqual(workIdentityKey(movie), workIdentityKey(series));
  assert.equal(groupLibraryVersions([movie, series]).length, 2);
});

check('F4: movie without catalog id groups by normalized title + year only', () => {
  const a = item({ id: 't1', title: 'The. Movie', originalTitle: 'The Movie', year: 2020 });
  const b = item({ id: 't2', title: 'the movie', originalTitle: 'The Movie', year: 2020 });
  const c = item({ id: 't3', title: 'The Movie', originalTitle: 'The Movie', year: 2021 });
  assert.equal(groupLibraryVersions([a, b]).length, 1);
  assert.equal(groupLibraryVersions([a, c]).length, 2);
});

check('F4: series versions of one numbered episode group, different episodes stay separate', () => {
  const ep1a = item({ id: 'e1a', mediaType: 'series', seriesId: 'tv-9', mediaRole: 'episode', seasonNumber: 1, episodeNumber: 1, sourcePath: 'J:/S/S01E01.1080p.mkv', mediaFiles: { primaryFileName: 'S01E01.1080p.mkv' } });
  const ep1b = item({ id: 'e1b', mediaType: 'series', seriesId: 'tv-9', mediaRole: 'episode', seasonNumber: 1, episodeNumber: 1, sourcePath: 'J:/S/S01E01.720p.mkv', mediaFiles: { primaryFileName: 'S01E01.720p.mkv' } });
  const ep2 = item({ id: 'e2', mediaType: 'series', seriesId: 'tv-9', mediaRole: 'episode', seasonNumber: 1, episodeNumber: 2, sourcePath: 'J:/S/S01E02.1080p.mkv', mediaFiles: { primaryFileName: 'S01E02.1080p.mkv' } });
  assert.equal(groupLibraryVersions([ep1a, ep1b]).length, 1);
  assert.equal(groupLibraryVersions([ep1a, ep2]).length, 2);
  assert.equal(versionsOfWork([ep1a, ep1b, ep2], ep1b).length, 2);
});

check('F4: MediaGrid groups cards and details drawer lists physical versions', () => {
  const grid = source('src/components/MediaGrid.tsx');
  assert.ok(grid.includes('groupLibraryVersions'));
  assert.ok(grid.includes('نسخه'));
  const drawer = source('src/components/MovieDetailsDrawer.tsx');
  assert.ok(drawer.includes('versions'));
  assert.ok(drawer.includes('onSelectVersion'));
  const app = source('src/App.tsx');
  assert.ok(app.includes('versionsOfWork'));
  assert.ok(app.includes('onSelectVersion'));
});

check('F1 UI: embed-only trailer renders iframe plus visible Persian external fallback row', () => {
  const html = renderToStaticMarkup(createElement(TrailerModal, {
    item: item({ id: 'tr', title: 'نمونه', trailerUrl: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ' }),
    onClose: () => undefined,
  }));
  assert.ok(html.includes('<iframe'));
  assert.ok(html.includes('https://www.youtube.com/watch?v=dQw4w9WgXcQ'));
  assert.ok(/باز کردن تریلر|پنجره/.test(html), 'visible Persian fallback text');
  assert.ok(html.includes('target="_blank"'));
  const modal = source('src/components/TrailerModal.tsx');
  assert.ok(modal.includes('ExternalLink'));
});

check('F2 wiring: the three read paths grant validated local artwork scope', () => {
  const media = source('src-tauri/src/commands/media.rs');
  assert.ok(media.includes('fn artwork_path_allowed'));
  assert.ok(media.includes('allow_library_artwork'));
  const loadLibrary = media.slice(media.indexOf('pub async fn load_library'), media.indexOf('pub async fn load_library_archive'));
  assert.ok(loadLibrary.includes('allow_library_artwork'));
  const searchMedia = media.slice(media.indexOf('pub async fn search_media'), media.indexOf('pub async fn reorder_media'));
  assert.ok(searchMedia.includes('allow_library_artwork'));
  const playback = source('src-tauri/src/commands/playback.rs');
  const loadPath = playback.slice(playback.indexOf('pub async fn resolve_playback_sources'), playback.indexOf('#[cfg(test)]'));
  assert.ok(loadPath.includes('load_item'));
  assert.ok(loadPath.includes('allow_library_artwork'));
});

check('F1 wiring: catalog trailer is source-confirmed only inside catalog media/trailers', () => {
  const playback = source('src-tauri/src/commands/playback.rs');
  assert.ok(playback.includes('fn is_catalog_trailer_path'));
  assert.ok(playback.includes('"trailers"'));
  assert.ok(playback.includes('validate_source_confirmed_trailer'));
  assert.ok(playback.includes('fn trailer_in_folder'));
});

check('F3 wiring: backfill command is registered and exposed to the desktop API', () => {
  const backfill = source('src-tauri/src/commands/backfill.rs');
  assert.ok(backfill.includes('pub async fn backfill_library_from_catalog'));
  assert.ok(backfill.includes('VACUUM INTO'));
  assert.ok(backfill.includes('dry_run'));
  const lib = source('src-tauri/src/lib.rs');
  assert.ok(lib.includes('backfill_library_from_catalog'));
  const api = source('src/lib/desktop/api.ts');
  assert.ok(api.includes('backfill_library_from_catalog'));
});

console.log(`\n${passed} checks passed`);
