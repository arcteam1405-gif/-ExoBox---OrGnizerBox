/**
 * EXOBOX 1.2.1 — Offline artwork resolver checks (N2).
 *
 * Pure resolver tests + source-wiring assertions. Synthetic only; no real
 * archive, no real database, no Tauri, no network.
 * Run: npx tsx scripts/organizer-artwork-offline-test.ts
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  buildMediaItem,
  type Entry,
} from '../src/components/organizer/model';
import {
  isLocalArtworkPath,
  localArtworkSource,
  resolveArtworkChain,
  resolveArtworkSource,
} from '../src/utils/imageResolver';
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

const root = new URL('../', import.meta.url);
function source(path: string): string {
  return readFileSync(new URL(path, root), 'utf8');
}

const convert = (path: string) => `asset://localhost/${encodeURIComponent(path)}`;
const localPoster = 'G:\\Catalog\\media\\posters\\poster-1.jpg';
const remotePoster = 'https://image.example/poster-1.jpg';
const bannerFile = 'G:/Catalog/media/banners/banner-1.jpg';

function title(overrides: Partial<OrganizerIdentifiedTitle> = {}): OrganizerIdentifiedTitle {
  return {
    id: 't-art',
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

function result(target: OrganizerIdentifiedTitle): OrganizerIdentifyResult {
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

check('N2: local absolute path is detected case-insensitively for Windows and UNC paths', () => {
  assert.equal(isLocalArtworkPath(localPoster), true);
  assert.equal(isLocalArtworkPath('\\\\\\\\server\\\\share\\\\p.jpg'), true);
  assert.equal(isLocalArtworkPath('/catalog/media/posters/p.jpg'), false);
  assert.equal(isLocalArtworkPath('https://image.example/p.jpg'), false);
  assert.equal(isLocalArtworkPath('data:image/png;base64,AAAA'), false);
});

check('N2: desktop chain is validated local file -> posterUrl -> placeholder', () => {
  assert.deepEqual(resolveArtworkChain(localPoster, remotePoster, { desktop: true, convert }), [
    `asset://localhost/${encodeURIComponent(localPoster)}`,
    remotePoster,
  ]);
  assert.deepEqual(resolveArtworkChain(null, remotePoster, { desktop: true, convert }), [remotePoster]);
  assert.deepEqual(resolveArtworkChain(null, null, { desktop: true, convert }), []);
  assert.deepEqual(resolveArtworkChain('', '', { desktop: true, convert }), []);
});

check('N2: web build skips absolute local paths instead of requesting them', () => {
  assert.deepEqual(resolveArtworkChain(localPoster, remotePoster, { desktop: false, convert }), [remotePoster]);
  assert.deepEqual(resolveArtworkChain(localPoster, null, { desktop: false, convert }), []);
});

check('N2: already-failed URLs are skipped and a missing local file never loops requests', () => {
  const chain = resolveArtworkChain(localPoster, remotePoster, { desktop: true, convert });
  assert.equal(resolveArtworkSource(localPoster, remotePoster, new Set([chain[0]]), { desktop: true, convert }), remotePoster);
  assert.equal(
    resolveArtworkSource(localPoster, remotePoster, new Set([chain[0], remotePoster]), { desktop: true, convert }),
    undefined
  );
  // Same inputs with the failed set unchanged resolve to the same list (no retry drift).
  assert.deepEqual(
    resolveArtworkChain(localPoster, remotePoster, { desktop: true, convert }),
    chain
  );
  const webRelative = localArtworkSource('/catalog/media/posters/p.jpg', { desktop: false, convert });
  assert.equal(webRelative, '/catalog/media/posters/p.jpg');
});

check('N2: registration from a synthetic catalog fills poster and banner without manual entry', () => {
  const catalogTitle = title({ posterPath: localPoster, bannerPath: bannerFile });
  const built = buildMediaItem(entryFor('Sample.2026.mkv', result(catalogTitle)), null, 0);
  assert.ok(built);
  assert.equal(built.posterUrl, '');
  assert.equal(built.mediaFiles?.posterPath, localPoster);
  assert.equal(built.backdropUrl, bannerFile);
});

check('N2: grid, table, details and organizer forms pass the shared localPath resolver', () => {
  const grid = source('src/components/MediaGrid.tsx');
  assert.ok((grid.match(/<PosterImage/g) || []).length >= 2);
  assert.equal(
    (grid.match(/localPath=\{item\.mediaFiles\?\.posterPath\}/g) || []).length,
    (grid.match(/<PosterImage/g) || []).length,
    'every MediaGrid PosterImage (card + table) receives localPath'
  );
  const details = source('src/components/PreviewInspector.tsx');
  assert.equal(
    (details.match(/localPath=\{/g) || []).length,
    (details.match(/<PosterImage/g) || []).length,
    'every PreviewInspector PosterImage receives localPath'
  );
  const organizer = source('src/components/IncompleteOrganizer.tsx');
  assert.ok(
    organizer.includes('localPath={activeItem.mediaFiles?.posterPath}'),
    'the organizer detail card passes the local poster path'
  );
});

check('N2: PosterImage and CatalogPoster use the one shared resolver, not a second one', () => {
  const poster = source('src/components/PosterImage.tsx');
  assert.ok(poster.includes("from '../utils/imageResolver'"));
  assert.ok(poster.includes('resolveArtworkSource'));
  assert.ok(poster.includes('onError'));
  assert.ok(!poster.includes('convertFileSrc('), 'convertFileSrc lives only in imageResolver');
  const catalogPoster = source('src/components/organizer/CatalogPoster.tsx');
  assert.ok(catalogPoster.includes("from '../../utils/imageResolver'"));
  assert.ok(!catalogPoster.includes('convertFileSrc('));
  assert.ok(!source('src/components/organizer/model.ts').includes("node:fs"), 'no file I/O in model/render');
});

console.log(`\n${passed} checks passed`);
