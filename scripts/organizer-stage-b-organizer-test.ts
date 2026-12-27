/**
 * EXOBOX 1.2.0 — Stage B Organizer UI/model checks.
 *
 * Pure model, persistence and server-rendered UI checks for the Organizer
 * series tree, legacy groups, manual controls and read-only preview.
 * Synthetic data only; no real archive, no real database, no Tauri.
 *
 * Run: npx tsx scripts/organizer-stage-b-organizer-test.ts
 */
import assert from 'node:assert/strict';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import {
  buildMediaItem,
  buildReadOnlyPreview,
  legacyFolderGroups,
  mergeDecision,
  missingOriginalNumbers,
  parseTech,
  resolveEntry,
  seriesTreesFromEntries,
  validateSeasonEpisode,
  type Decision,
  type Entry,
  type ManualGroupMap,
  type OrganizerRawEntry,
} from '../src/components/organizer/model';
import {
  ReadOnlyPreviewPanel,
  SeriesOrganizationPanel,
} from '../src/components/organizer/SeriesOrganizationPanel';
import type {
  OrganizerFolderGroup,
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
  overrides: Partial<OrganizerIdentifyResult> = {}
): OrganizerIdentifyResult {
  return {
    state: 'matched',
    confidence: 0.98,
    reason: 'matched title',
    matchedBy: 'title_en_norm',
    title: title(),
    candidates: [],
    parsedTitle: 'Dark',
    parsedYear: 2017,
    parsedSeason: null,
    parsedEpisode: null,
    episodeKnown: true,
    source: 'catalog.sqlite3',
    titleSource: 'filename',
    explanation: 'test',
    warnings: [],
    conflicts: [],
    mediaRole: 'episode',
    release: {
      quality: null,
      source: null,
      audio: null,
      subtitle: null,
      language: null,
      releaseGroup: null,
      container: null,
      edition: null,
    },
    ...overrides,
  };
}

function entryFor(
  relative: string,
  resultValue: OrganizerIdentifyResult | null,
  decision: Decision | null = null,
  fileOverrides: Partial<OrganizerScannedFile> = {}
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
      ...fileOverrides,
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

function legacyResult(
  folderGroup?: Partial<OrganizerFolderGroup> | null
): OrganizerIdentifyResult {
  return result({
    state: 'unmatched',
    confidence: 0,
    reason: 'no catalog match',
    matchedBy: '',
    title: null,
    parsedTitle: '',
    parsedYear: null,
    parsedSeason: null,
    parsedEpisode: null,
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
  });
}

check('UI-1: series tree renders Series → Season → Episode → Versions and Unassigned Episodes', () => {
  const entries: Entry[] = [
    entryFor(
      'Dark/Season 01/01.1080p.mkv',
      result({
        titleSource: 'parent_folder',
        parsedSeason: 1,
        parsedEpisode: 1,
        release: { quality: 1080 },
      })
    ),
    entryFor(
      'Dark/Season 01/01.720p.mkv',
      result({
        titleSource: 'parent_folder',
        parsedSeason: 1,
        parsedEpisode: 1,
        release: { quality: 720 },
      })
    ),
    entryFor(
      'Dark/Season 02/01.mkv',
      result({
        titleSource: 'parent_folder',
        parsedSeason: 2,
        parsedEpisode: 1,
        release: { quality: 1080 },
      })
    ),
    entryFor(
      'Dark/Dark.special.mkv',
      result({
        titleSource: 'parent_folder',
        parsedSeason: null,
        parsedEpisode: null,
        mediaRole: 'unknown',
      })
    ),
  ];
  const trees = seriesTreesFromEntries(entries);
  assert.equal(trees.length, 1, 'all files belong to one series');
  const tree = trees[0];
  assert.equal(tree.filesCount, 4);
  assert.equal(tree.seasons.length, 3, 'season 1, season 2 and unknown-season bucket');
  const season1 = tree.seasons.find((season) => season.season === 1);
  assert.ok(season1);
  assert.equal(season1.episodes.length, 1, 'two versions collapse into one episode');
  assert.equal(season1.episodes[0].files.length, 2);
  const unknownSeason = tree.seasons.find((season) => season.season === null);
  assert.ok(unknownSeason, 'unknown season is kept in Unassigned Episodes');
  assert.equal(unknownSeason.episodes[0].episode, null, 'never invented as Episode 01');
  const markup = renderToStaticMarkup(
    React.createElement(SeriesOrganizationPanel, {
      entries,
      seriesTrees: trees,
      legacyGroups: [],
      manualGroups: {},
      onDecision: () => undefined,
      onManualGroup: () => undefined,
      onSelectEntry: () => undefined,
    })
  );
  for (const expected of [
    'Season 01',
    'Season 02',
    'Episode 01',
    'Version 1080p',
    'Version 720p',
    'Unassigned Episodes',
    'ترتیب پیشنهادی',
    'نام سریال',
    'اصلاح نام',
    'تأیید گروه',
    'ذخیره فصل/قسمت',
    'بدون شماره نگه دار',
    'J:/Archive/Dark/Season 01/01.1080p.mkv',
  ]) {
    assert.ok(markup.includes(expected), `rendered UI should include ${expected}`);
  }
  assert.ok(markup.includes('aria-expanded="true"'), 'tree starts expanded with real toggle control');
});

check('UI-2: legacy mixed-format folder shows natural order, missing numbers, formats and manual guards', () => {
  const files = [
    'سریال قدیمی ۱۳۷۵/1.mkv',
    'سریال قدیمی ۱۳۷۵/2.mp4',
    'سریال قدیمی ۱۳۷۵/4.avi',
    'سریال قدیمی ۱۳۷۵/5.mkv',
  ];
  const entries = files.map((relative) => entryFor(relative, legacyResult()));
  const groups = legacyFolderGroups(entries);
  assert.equal(groups.length, 1);
  const group = groups[0];
  assert.equal(group.folderTitle, 'سریال قدیمی');
  assert.equal(group.jalaliYear, 1375);
  assert.deepEqual(group.missingNumbers, [3]);
  assert.equal(group.files.length, 4);
  assert.deepEqual(group.extensions, ['avi', 'mkv', 'mp4']);
  assert.equal(group.mixedExtensions, true);
  assert.equal(group.season, null);
  assert.equal(group.numberedEpisodeCount, 0, 'bare numbers are not episode numbers');
  assert.equal(group.unnumberedEpisodeCount, 4);
  assert.equal(group.needsReview, true, 'low-confidence group needs manual review');
  const markup = renderToStaticMarkup(
    React.createElement(SeriesOrganizationPanel, {
      entries,
      seriesTrees: [],
      legacyGroups: groups,
      manualGroups: {},
      onDecision: () => undefined,
      onManualGroup: () => undefined,
      onSelectEntry: () => undefined,
    })
  );
  for (const expected of [
    'سریال قدیمی',
    'سال شمسی 1375',
    'شماره‌های گمشده',
    'ترتیب پیشنهادی',
    'بدون شماره',
    'جعلی ساخته نمی‌شود',
    'انتقال به گروه',
    'خارج کردن از گروه',
    'J:/Archive/سریال قدیمی ۱۳۷۵/4.avi',
    'نیازمند بررسی',
  ]) {
    assert.ok(markup.includes(expected), `legacy UI should include ${expected}`);
  }
});

check('UI-3: manual rename, confirm, ignore and rescan persistence for legacy groups', () => {
  const files = ['سریال قدیمی/1.mkv', 'سریال قدیمی/2.mp4'];
  const first = files.map((relative) => entryFor(relative, legacyResult()));
  const initial = legacyFolderGroups(first)[0];
  const manualGroups: ManualGroupMap = {
    [initial.folderKey]: {
      title: 'سریال دستی',
      confirmed: true,
      ignored: false,
      updatedAt: 1,
    },
  };
  const saved = JSON.parse(
    JSON.stringify({ decisions: {}, manualGroups })
  ) as { manualGroups: ManualGroupMap };
  const rescanned = files.map((relative) =>
    entryFor(relative, legacyResult(), null)
  );
  const afterRescan = legacyFolderGroups(rescanned, saved.manualGroups)[0];
  assert.equal(afterRescan.folderTitle, 'سریال دستی');
  assert.equal(afterRescan.manualTitle, 'سریال دستی');
  assert.equal(afterRescan.originalFolderName, 'سریال قدیمی');
  assert.equal(afterRescan.confirmed, true);
  assert.equal(afterRescan.needsReview, false);
  assert.equal(afterRescan.titleSource, 'manual');

  const ignoredGroups: ManualGroupMap = {
    [initial.folderKey]: { ignored: true, confirmed: false, updatedAt: 2 },
  };
  const ignored = legacyFolderGroups(first, ignoredGroups);
  assert.equal(ignored.length, 1, 'ignored group stays restorable');
  assert.equal(ignored[0].ignored, true);
  const preview = buildReadOnlyPreview(first, ignoredGroups);
  assert.equal(
    preview.legacyGroups.some((group) => group.folderKey === initial.folderKey),
    false,
    'ignored group is excluded from the read-only preview'
  );
  const ignoredMarkup = renderToStaticMarkup(
    React.createElement(SeriesOrganizationPanel, {
      entries: first,
      seriesTrees: [],
      legacyGroups: ignored,
      manualGroups: ignoredGroups,
      onDecision: () => undefined,
      onManualGroup: () => undefined,
      onSelectEntry: () => undefined,
    })
  );
  assert.ok(ignoredMarkup.includes('بازگردانی گروه'), 'ignored group keeps a real restore control');
  assert.ok(ignoredMarkup.includes('نادیده‌گرفته‌شده'));
});

check('UI-4: move file to existing group, new group, remove from group and restore', () => {
  const entries = [
    entryFor('Group A/1.mkv', legacyResult()),
    entryFor('Group A/2.mp4', legacyResult()),
    entryFor('Group B/1.mkv', legacyResult()),
  ];
  assert.equal(legacyFolderGroups(entries).length, 2);

  const moved = entries.map((entry) =>
    entry.file.relativePath === 'Group A/2.mp4'
      ? {
          ...entry,
          decision: mergeDecision(entry.decision, {
            groupKey: 'Group B',
            groupTitle: 'Group B',
            at: 1,
          }),
        }
      : entry
  );
  const afterMove = legacyFolderGroups(moved);
  assert.equal(afterMove.length, 2, 'moving to an existing group does not duplicate the group');
  const groupA = afterMove.find((group) => group.folderTitle === 'Group A');
  const groupB = afterMove.find((group) => group.folderTitle === 'Group B');
  assert.ok(groupA && groupB);
  assert.deepEqual(groupA.files.map((file) => file.name), ['1.mkv']);
  assert.deepEqual(groupB.files.map((file) => file.name), ['1.mkv', '2.mp4']);

  const newGroup = entries.map((entry) =>
    entry.file.relativePath === 'Group A/2.mp4'
      ? {
          ...entry,
          decision: mergeDecision(entry.decision, {
            groupKey: 'گروه جدید',
            groupTitle: 'گروه جدید',
            at: 2,
          }),
        }
      : entry
  );
  const newGroups = legacyFolderGroups(newGroup);
  assert.ok(newGroups.some((group) => group.folderTitle === 'گروه جدید'));

  const removed = entries.map((entry) =>
    entry.file.relativePath === 'Group A/2.mp4'
      ? {
          ...entry,
          decision: mergeDecision(entry.decision, { removedFromGroup: true, at: 3 }),
        }
      : entry
  );
  const afterRemove = legacyFolderGroups(removed);
  assert.deepEqual(
    afterRemove.find((group) => group.folderTitle === 'Group A')?.files.map((file) => file.name),
    ['1.mkv']
  );
  const preview = buildReadOnlyPreview(removed);
  assert.equal(preview.removedFromGroup.length, 1);
  const restored = removed.map((entry) =>
    entry.file.relativePath === 'Group A/2.mp4'
      ? {
          ...entry,
          decision: mergeDecision(entry.decision, { removedFromGroup: false, at: 4 }),
        }
      : entry
  );
  assert.deepEqual(
    legacyFolderGroups(restored).find((group) => group.folderTitle === 'Group A')?.files.map((file) => file.name),
    ['1.mkv', '2.mp4']
  );
});

check('UI-5: set season/episode, keep unnumbered and validation are real model decisions', () => {
  const fileEntry = entryFor(
    'Dark/Season 01/01.mkv',
    result({ parsedSeason: 1, parsedEpisode: 1, titleSource: 'parent_folder' })
  );
  const manual = {
    ...fileEntry,
    decision: mergeDecision(fileEntry.decision, {
      manual: true,
      season: 2,
      episode: 10,
      mediaRole: 'episode',
      keepUnnumbered: false,
      at: 5,
    }),
  };
  const tech = parseTech(
    manual.file.fileName,
    manual.result,
    manual.file.relativePath,
    manual.decision
  );
  assert.equal(tech.season, 2);
  assert.equal(tech.episode, 10);
  assert.equal(tech.mediaRole, 'episode');

  const kept = {
    ...fileEntry,
    decision: mergeDecision(fileEntry.decision, {
      manual: true,
      season: null,
      episode: null,
      mediaRole: 'unknown',
      keepUnnumbered: true,
      at: 6,
    }),
  };
  const keptTech = parseTech(
    kept.file.fileName,
    kept.result,
    kept.file.relativePath,
    kept.decision
  );
  assert.equal(keptTech.season, null, 'keep-unnumbered clears parsed season');
  assert.equal(keptTech.episode, null, 'no episode number is kept');
  assert.equal(keptTech.mediaRole, 'unknown');

  assert.equal(validateSeasonEpisode('', '').ok, true);
  const persian = validateSeasonEpisode('۲', '۱۰');
  assert.equal(persian.ok, true);
  assert.equal(persian.season, 2);
  assert.equal(persian.episode, 10);
  assert.equal(validateSeasonEpisode('abc', '3').ok, false);
  assert.match(validateSeasonEpisode('abc', '3').error ?? '', /شماره فصل/);
  assert.equal(validateSeasonEpisode('0', '1').season, 0, 'specials use season zero');
  assert.equal(validateSeasonEpisode('1', '0').ok, false);
  assert.equal(validateSeasonEpisode('', '1000').ok, false);
});

check('UI-6: manual series rename and decisions survive a rescan snapshot', () => {
  const path = 'Dark/Season 01/01.mkv';
  const first = entryFor(
    path,
    result({ parsedSeason: 1, parsedEpisode: 1, titleSource: 'parent_folder' })
  );
  const renamedTitle = { ...first.chosen!, titleFa: 'سریال اصلاح‌شده دستی' };
  const decision: Decision = {
    action: 'confirm',
    title: renamedTitle,
    manual: true,
    season: 1,
    episode: 1,
    mediaRole: 'episode',
    keepUnnumbered: false,
    at: 7,
  };
  const saved = JSON.parse(JSON.stringify({ decisions: { [path]: decision } })) as {
    decisions: Record<string, Decision>;
  };
  const rescanned = entryFor(
    path,
    result({ parsedSeason: 1, parsedEpisode: 1, titleSource: 'parent_folder' }),
    saved.decisions[path]
  );
  assert.equal(rescanned.status, 'identified');
  assert.equal(rescanned.chosen?.titleFa, 'سریال اصلاح‌شده دستی');
  assert.equal(rescanned.decision?.season, 1);
  assert.equal(rescanned.decision?.episode, 1);
  const trees = seriesTreesFromEntries([rescanned]);
  assert.equal(trees[0].title, 'سریال اصلاح‌شده دستی');
  assert.equal(trees[0].seasons[0].season, 1);
});

check('UI-7: duplicate folder names in different roots and similar movies are not merged', () => {
  const entries = [
    entryFor('Old Series/1.mkv', legacyResult(), null, {
      path: 'C:/archive1/Old Series/1.mkv',
      root: 'C:/archive1',
      relativePath: 'Old Series/1.mkv',
    }),
    entryFor('Old Series/1.mkv', legacyResult(), null, {
      path: 'D:/archive2/Old Series/1.mkv',
      root: 'D:/archive2',
      relativePath: 'Old Series/1.mkv',
    }),
  ];
  const groups = legacyFolderGroups(entries);
  assert.equal(groups.length, 2, 'same folder name under different roots stays separate');
  for (const group of groups) {
    assert.equal(group.files.length, 1);
    assert.equal(group.originalFolderName, 'Old Series');
  }

  const movies = [
    'My Movies/Verity.2026.1080p.mkv',
    'My Movies/Verity.2026.720p.mkv',
    'My Movies/Other.Film.2021.mkv',
    'My Movies/Other.Film.2021.trailer.mp4',
  ].map((relative) => entryFor(relative, legacyResult()));
  const movieGroup = legacyFolderGroups(movies)[0];
  assert.equal(movieGroup.seriesLikely, false, 'movie versions/trailer folder is not a series');
  assert.equal(movieGroup.pattern, 'unnumbered');
});

check('UI-8: read-only preview renders groups, unassigned items, folder-derived info and writes nothing', () => {
  const entries = [
    entryFor(
      'Dark/Season 01/01.mkv',
      result({ parsedSeason: 1, parsedEpisode: 1, titleSource: 'parent_folder' })
    ),
    entryFor('سریال قدیمی/1.mkv', legacyResult()),
    entryFor('سریال قدیمی/4.mkv', legacyResult()),
    entryFor('Unknown/random.bin', {
      ...legacyResult(),
      state: 'unknown' as OrganizerIdentifyResult['state'],
    }),
  ];
  const before = JSON.stringify(entries.map((entry) => entry.decision));
  const summary = buildReadOnlyPreview(entries);
  assert.equal(summary.filesFound, 4);
  assert.equal(summary.identified, 1);
  assert.equal(summary.seriesTrees.length, 1);
  assert.equal(summary.legacyGroups.length, 1);
  assert.equal(summary.unassigned, 3);
  assert.ok(summary.needsReview >= 1);
  assert.ok(summary.folderDerived >= 2);
  assert.equal(JSON.stringify(entries.map((entry) => entry.decision)), before);

  const markup = renderToStaticMarkup(
    React.createElement(ReadOnlyPreviewPanel, { summary, entries })
  );
  for (const expected of [
    'READ ONLY',
    'پیش‌نمایش فقط‌خواندنی نتیجه شناسایی',
    'فایل‌های پیدا‌شده',
    'نیازمند تأیید',
    'اطلاعات از پوشه مادر',
    'سریال‌های شناسایی‌شده',
    'گروه‌های پوشه‌ای',
    'فایل‌های نامشخص یا نیازمند تأیید',
    'فایل‌های شناسایی‌شده و اثر متعلق به هر فایل',
    'نام اصلی پوشه',
    'منبع عنوان',
    'J:/Archive/سریال قدیمی/1.mkv',
  ]) {
    assert.ok(markup.includes(expected), `read-only preview should include ${expected}`);
  }
});

check('UI-9: original numbers, missing numbers and media item fields stay stable', () => {
  assert.deepEqual(missingOriginalNumbers([1, 2, 4, 5]), [3]);
  assert.deepEqual(missingOriginalNumbers([null, null]), []);
  assert.deepEqual(missingOriginalNumbers([2, 4, 6]), [3, 5]);
  const entry = entryFor(
    'Dark/Season 01/01.1080p.mkv',
    result({ parsedSeason: 1, parsedEpisode: 1, release: { quality: 1080 } }),
    mergeDecision(null, { manual: true, season: 4, episode: 7, at: 1 })
  );
  const item = buildMediaItem(entry, null, 0);
  assert.ok(item);
  assert.equal(item.mediaType, 'series');
  assert.equal(item.seasonNumber, 4);
  assert.equal(item.episodeNumber, 7);
  assert.equal(item.mediaRole, 'episode');
});

console.log(`\n${passed} Stage B Organizer UI/model checks passed.`);
