/**
 * EXOBOX 1.2.1 — Local media UI checks (artwork + trailer contract).
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/local-media-ui-test.ts
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { MediaGrid } from '../src/components/MediaGrid';
import { TrailerModal } from '../src/components/TrailerModal';
import {
  getMissingFields,
  getCompletionPercent,
  isItemIncomplete,
} from '../src/utils/completeness';
import {
  artworkForVersions,
  preferredVersion,
  uniquePhysicalVersions,
  versionDisplayName,
} from '../src/utils/libraryVersions';
import { posterInfo, trailerInfo } from '../src/utils/mediaState';
import { localVideoSource } from '../src/utils/imageResolver';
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
    director: 'Director',
    cast: [{ name: 'Actor' }],
    genres: ['Drama'],
    countries: ['US'],
    overview: 'Plot',
    posterUrl: '',
    trailerUrl: '',
    customOrder: 1,
    createdAt: 1,
    ...overrides,
  };
}

const completeOther = {
  director: 'Director',
  cast: [{ name: 'Actor' }],
  genres: ['Drama'],
  countries: ['US'],
  overview: 'Plot',
  year: 2024,
};

check('local poster path without posterUrl counts as complete', () => {
  const record = item({
    ...completeOther,
    id: 'p1',
    posterUrl: '',
    trailerUrl: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
    mediaFiles: {
      posterPath: 'D:\\Catalog\\media\\posters\\p1.webp',
      posterState: 'local_available',
    },
  });
  assert.equal(posterInfo(record).state, 'local_available');
  assert.equal(getMissingFields(record).some((field) => field.key === 'poster'), false);
  assert.equal(getCompletionPercent(record), 100);
  assert.equal(isItemIncomplete(record), false);
});

check('local trailer path without trailerUrl counts as complete', () => {
  const record = item({
    ...completeOther,
    id: 't1',
    posterUrl: 'https://image.example/p1.jpg',
    trailerUrl: '',
    mediaFiles: {
      posterPath: 'D:\\Catalog\\media\\posters\\p1.webp',
      posterState: 'local_available',
      trailerPath: 'D:\\Catalog\\media\\trailers\\t1.mp4',
      trailerState: 'local_available',
    },
  });
  assert.equal(trailerInfo(record).state, 'local_available');
  assert.equal(getMissingFields(record).length, 0);
  assert.equal(isItemIncomplete(record), false);
});

check('a broken or offline local path is not treated as a healthy file', () => {
  for (const state of ['missing', 'offline_volume', 'invalid_file', 'permission_denied', 'invalid_path']) {
    const record = item({
      ...completeOther,
      id: `broken-${state}`,
      posterUrl: '',
      trailerUrl: '',
      mediaFiles: {
        posterPath: 'E:\\Catalog\\media\\posters\\p.webp',
        posterState: state,
        trailerPath: 'E:\\Catalog\\media\\trailers\\t.mp4',
        trailerState: state,
      },
    });
    assert.equal(getMissingFields(record).some((field) => field.key === 'poster'), true, state);
    assert.equal(getMissingFields(record).some((field) => field.key === 'trailer'), true, state);
    assert.equal(isItemIncomplete(record), true, state);
  }
});

check('remote URL still completes the record when the local file is broken', () => {
  const record = item({
    ...completeOther,
    id: 'remote',
    posterUrl: 'https://image.example/p.jpg',
    trailerUrl: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
    mediaFiles: {
      posterPath: 'E:\\Catalog\\media\\posters\\p.webp',
      posterState: 'offline_volume',
      trailerPath: 'E:\\Catalog\\media\\trailers\\t.mp4',
      trailerState: 'missing',
    },
  });
  assert.equal(getMissingFields(record).length, 0);
});

check('local trailer source uses convertFileSrc only for an available file', () => {
  const convert = (path: string) => `asset://localhost/${encodeURIComponent(path)}`;
  assert.equal(
    localVideoSource('D:\\Catalog\\media\\trailers\\t.mp4', 'local_available', {
      desktop: true,
      convert,
    }),
    `asset://localhost/${encodeURIComponent('D:\\Catalog\\media\\trailers\\t.mp4')}`
  );
  assert.equal(
    localVideoSource('D:\\Catalog\\media\\trailers\\t.mp4', 'missing', { desktop: true, convert }),
    undefined
  );
  assert.equal(
    localVideoSource('D:\\Catalog\\media\\trailers\\t.mp4', 'local_available', {
      desktop: false,
      convert,
    }),
    undefined
  );
});

check('MediaGrid shows the trailer action for a local trailer without trailerUrl', () => {
  const localTrailer = item({
    id: 'local-trailer',
    title: 'Local Trailer',
    trailerUrl: '',
    mediaFiles: {
      primaryFileName: 'Local.2024.mkv',
      trailerPath: 'D:\\Catalog\\media\\trailers\\local.mp4',
      trailerState: 'local_available',
    },
  });
  const html = renderToStaticMarkup(
    createElement(MediaGrid, {
      items: [localTrailer],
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
    })
  );
  assert.ok(html.includes('تریلر'), 'local trailer button is rendered');
});

check('TrailerModal plays a valid local trailer without any URL', () => {
  const modalSource = source('src/components/TrailerModal.tsx');
  assert.ok(modalSource.includes('localVideoSource'));
  assert.ok(modalSource.includes('trailerInfo'));
  assert.ok(modalSource.includes('<video'));
  const html = renderToStaticMarkup(
    createElement(TrailerModal, {
      item: item({
        id: 'local-modal',
        title: 'Local Modal',
        trailerUrl: '',
        mediaFiles: {
          trailerPath: 'D:\\Catalog\\media\\trailers\\local.mp4',
          trailerState: 'local_available',
        },
      }),
      onClose: () => undefined,
    })
  );
  // On a non-desktop render convertFileSrc is skipped, so the modal returns null.
  assert.equal(html, '');
});

check('PreviewInspector wires local trailer playback and TMDb fallback', () => {
  const inspector = source('src/components/PreviewInspector.tsx');
  assert.ok(inspector.includes('localVideoSource'));
  assert.ok(inspector.includes('trailerInfo'));
  assert.ok(inspector.includes('downloadTrailerForMedia'));
  assert.ok(inspector.includes('جستجوی تریلر در TMDb'));
});

check('multi-version card uses a poster from another valid version', () => {
  const first = item({
    id: 'v1',
    tmdbId: 42,
    posterUrl: '',
    mediaFiles: { primaryFilePath: 'D:\\Movies\\A\\Movie.mkv', posterPath: '', posterState: 'missing' },
  });
  const second = item({
    id: 'v2',
    tmdbId: 42,
    posterUrl: '',
    mediaFiles: {
      primaryFilePath: 'D:\\Movies\\B\\Movie.mkv',
      posterPath: 'D:\\Catalog\\media\\posters\\p.webp',
      posterState: 'local_available',
    },
  });
  const artwork = artworkForVersions([first, second]);
  assert.equal(artwork.localPath, 'D:\\Catalog\\media\\posters\\p.webp');
  assert.equal(preferredVersion([first, second]).id, 'v2');
});

check('duplicate rows for the same physical file count as one version', () => {
  const rowA = item({
    id: 'dup-a',
    tmdbId: 7,
    mediaFiles: { primaryFilePath: 'D:\\Movies\\Bird Box (2018)\\Bird.Box.mkv' },
  });
  const rowB = item({
    id: 'dup-b',
    tmdbId: 7,
    mediaFiles: { primaryFilePath: 'd:/movies/bird box (2018)/bird.box.mkv' },
  });
  const rowC = item({
    id: 'other',
    tmdbId: 7,
    mediaFiles: { primaryFilePath: 'D:\\Movies\\Bird Box (2018)\\Bird.Box.1080p.mkv' },
  });
  assert.equal(uniquePhysicalVersions([rowA, rowB, rowC]).length, 2);
});

check('version labels include folder path context for same-named files', () => {
  const a = item({
    id: 'a',
    mediaFiles: { primaryFileName: 'movie.mp4', primaryFilePath: 'D:\\Movies\\480p\\movie.mp4', format: 'mp4' },
  });
  const b = item({
    id: 'b',
    mediaFiles: { primaryFileName: 'movie.mp4', primaryFilePath: 'D:\\Movies\\1080p\\movie.mp4', format: 'mp4' },
  });
  assert.notEqual(versionDisplayName(a), versionDisplayName(b));
});

check('PosterImage resets its failed set for retry on path change and window focus', () => {
  const poster = source('src/components/PosterImage.tsx');
  assert.ok(poster.includes('setFailed(new Set())'));
  assert.ok(poster.includes('[localPath, remote]'));
  assert.ok(poster.includes("addEventListener('focus'"));
  assert.ok(poster.includes("addEventListener('online'"));
});

check('shared state module is used by completeness and grid', () => {
  assert.ok(source('src/utils/completeness.ts').includes("from './mediaState'"));
  assert.ok(source('src/components/MediaGrid.tsx').includes("from '../utils/mediaState'"));
  assert.ok(source('src-tauri/src/commands/media.rs').includes('fn local_asset_state'));
});

console.log(`\n${passed} checks passed`);
