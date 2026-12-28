/**
 * EXOBOX 1.2.1 — Trailer priority checks (N3).
 *
 * Pure model checks + source-wiring assertions. Synthetic only; no real
 * archive, no real database, no Tauri, no network.
 * Run: npx tsx scripts/organizer-trailer-priority-test.ts
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { buildMediaItem, type Entry } from '../src/components/organizer/model';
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

function title(overrides: Partial<OrganizerIdentifiedTitle> = {}): OrganizerIdentifiedTitle {
  return {
    id: 't-trailer',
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

const catalogTrailer = 'G:\\Catalog\\media\\trailers\\sample_trailer.mp4';

check('N3: registration links the catalog trailer asset into mediaFiles.trailerPath', () => {
  const catalogTitle = title({ trailerPath: catalogTrailer });
  const built = buildMediaItem(entryFor('Sample.2026.mkv', result(catalogTitle)), null, 0);
  assert.ok(built);
  assert.equal(built.mediaFiles?.trailerPath, catalogTrailer);
  assert.equal(built.trailerUrl, '', 'catalog local trailer must not become a remote URL');
});

check('N3: without a catalog trailer, trailerPath stays empty (no episode fallback)', () => {
  const catalogTitle = title({ trailerPath: null });
  const built = buildMediaItem(entryFor('Sample.2026.mkv', result(catalogTitle)), null, 0);
  assert.ok(built);
  assert.equal(built.mediaFiles?.trailerPath, undefined);
  assert.equal(built.trailerUrl, '');
});

check('N3: catalog identification reads trailer assets from the catalog trailers table', () => {
  const organizer = source('src-tauri/src/commands/organizer.rs');
  assert.ok(organizer.includes('trailer_path'));
  assert.ok(organizer.includes('FROM trailers'));
  assert.ok(organizer.includes("status IN ('ok','oversize')"));
  const types = source('src/lib/desktop/types.ts');
  assert.ok(types.includes('trailerPath'));
});

check('N3: playback prefers local and catalog trailers and only falls back to YouTube last', () => {
  const playback = source('src-tauri/src/commands/playback.rs');
  const collectStart = playback.indexOf('pub(crate) fn collect_sources');
  const collectEnd = playback.indexOf('/// مسیرهای واقعی فیلم و تریلر');
  assert.ok(collectStart > 0 && collectEnd > collectStart);
  const collect = playback.slice(collectStart, collectEnd);

  const recorded = collect.indexOf('meta.trailer_path');
  const folderTrailer = collect.indexOf('trailer_in_folder');
  const remote = collect.indexOf('item.trailer_url');
  assert.ok(recorded > 0, 'registered/catalog trailer candidate exists');
  assert.ok(folderTrailer > recorded, 'folder trailer is considered after the linked catalog trailer');
  assert.ok(remote > folderTrailer, 'remote URL is read only after local trailer candidates');
  assert.ok(
    /if\s+trailer\.is_some\(\)\s*\{\s*None\s*\}\s*else/.test(collect),
    'remote trailer URL is suppressed when a local/catalog trailer exists (zero YouTube requests)'
  );
  assert.ok(collect.includes('validate_trailer_candidate(candidate, &protected)'));
  assert.ok(playback.includes('fn trailer_path_pointing_to_episode_is_blocked()'));
  assert.ok(playback.includes('fn valid_trailer_is_selected()'));
});

console.log(`\n${passed} checks passed`);
