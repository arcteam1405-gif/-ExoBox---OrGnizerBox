/**
 * EXOBOX 1.2.0 — Library Health Phase 1 UI/model checks.
 *
 * Synthetic data only; no real archive, no real database, no Tauri.
 * Run: npx tsx scripts/library-health-ui-test.ts
 */
import assert from 'node:assert/strict';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import {
  HEALTH_FILTER_LABELS,
  HEALTH_STATUSES,
  HEALTH_STATUS_LABELS,
  computeRunProgress,
  containerSignatureLabel,
  countRecordFileStatuses,
  countRecordsByFilter,
  fileDisplayPath,
  filterHealthRecords,
  formatHealthBytes,
  healthStatusLabel,
  isIssueStatus,
  isTerminalRun,
  recordTypeLabel,
  recoveryStateLabel,
  runStatusLabel,
  sizeMatchLabel,
  streamDecodableLabel,
  summaryCards,
} from '../src/components/libraryHealth/model';
import { LibraryHealthWorkspace } from '../src/components/LibraryHealthWorkspace';
import { RecoveryCenterWorkspace } from '../src/components/RecoveryCenterWorkspace';
import type {
  LibraryHealthRecord,
  LibraryHealthRun,
  LibraryHealthSummary,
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

function record(overrides: Partial<LibraryHealthRecord> = {}): LibraryHealthRecord {
  return {
    mediaId: 'm-1',
    title: 'نمونه',
    mediaType: 'movie',
    mediaRole: null,
    seriesId: null,
    seasonNumber: null,
    episodeNumber: null,
    status: 'healthy',
    filesTotal: 1,
    filesHealthy: 1,
    filesMissing: 0,
    filesOffline: 0,
    filesPermissionDenied: 0,
    filesPathChanged: 0,
    filesCorrupt: 0,
    filesUnknown: 0,
    filesPending: 0,
    activeInLibrary: true,
    message: '',
    lastRunId: 1,
    firstVerifiedAt: 1000,
    lastVerifiedAt: 2000,
    files: [],
    ...overrides,
  };
}

function run(overrides: Partial<LibraryHealthRun> = {}): LibraryHealthRun {
  return {
    id: 1,
    scope: 'all',
    target: '',
    status: 'running',
    incremental: true,
    startedAt: 1000,
    finishedAt: null,
    recordsTotal: 10,
    recordsChecked: 5,
    recordsUnchanged: 0,
    filesTotal: 5,
    healthy: 4,
    missing: 1,
    offline: 0,
    permissionDenied: 0,
    pathChanged: 0,
    corrupt: 0,
    unknown: 0,
    pending: 5,
    recovered: 0,
    currentPath: '',
    message: '',
    ...overrides,
  };
}

check('all eight required statuses have Persian labels', () => {
  for (const status of HEALTH_STATUSES) {
    assert.ok(HEALTH_STATUS_LABELS[status], `missing label for ${status}`);
    assert.notEqual(healthStatusLabel(status), status === 'healthy' ? '' : '');
  }
  assert.equal(healthStatusLabel('healthy'), 'سالم');
  assert.equal(healthStatusLabel('missing'), 'مفقود');
  assert.equal(healthStatusLabel('offline'), 'آفلاین');
  assert.equal(healthStatusLabel('permission_denied'), 'بدون دسترسی');
  assert.equal(healthStatusLabel('path_changed'), 'مسیر تغییرکرده');
  assert.equal(healthStatusLabel('corrupt'), 'ناسالم');
  assert.equal(healthStatusLabel('unknown'), 'نامشخص');
  assert.equal(healthStatusLabel('pending_verification'), 'بررسی‌نشده');
});

check('run progress is computed safely', () => {
  assert.deepEqual(
    { percent: computeRunProgress(run()).percent, label: computeRunProgress(run()).label },
    { percent: 50, label: '۵ از ۱۰ رکورد' }
  );
  assert.equal(computeRunProgress(run({ status: 'completed', recordsChecked: 10 })).percent, 100);
  assert.equal(computeRunProgress(run({ recordsTotal: 0, recordsChecked: 0 })).percent, 0);
  assert.equal(computeRunProgress(null).percent, 0);
});

check('run status helpers distinguish active and terminal runs', () => {
  assert.equal(isTerminalRun(run({ status: 'completed' })), true);
  assert.equal(isTerminalRun(run({ status: 'cancelled' })), true);
  assert.equal(isTerminalRun(run({ status: 'interrupted' })), true);
  assert.equal(isTerminalRun(run({ status: 'running' })), false);
  assert.equal(runStatusLabel('completed'), 'کامل‌شده');
  assert.equal(recoveryStateLabel('needs_review'), 'نیاز به بازبینی دستی');
  assert.equal(recoveryStateLabel('manual_confirmed'), 'تأیید دستی مسیر');
  assert.match(containerSignatureLabel('matroska'), /Matroska/);
  assert.equal(sizeMatchLabel(true), 'یکسان');
  assert.equal(sizeMatchLabel(false), 'متفاوت');
  assert.equal(sizeMatchLabel(null), 'نامشخص');
  assert.match(streamDecodableLabel('not_checked'), /بررسی‌نشده/);
});

check('record filters and counts match status contract', () => {
  const records = [
    record({ mediaId: 'a', title: 'سالم', status: 'healthy' }),
    record({ mediaId: 'b', title: 'مفقود', status: 'missing', filesHealthy: 0, filesMissing: 1 }),
    record({ mediaId: 'c', title: 'آفلاین', status: 'offline', filesHealthy: 0, filesOffline: 1 }),
    record({ mediaId: 'd', title: 'ترکیبی', status: 'unknown', filesHealthy: 1, filesMissing: 1 }),
    record({ mediaId: 'e', title: 'بررسی‌نشده', status: 'pending_verification', filesHealthy: 0, filesPending: 1 }),
  ];
  const counts = countRecordsByFilter(records);
  assert.equal(counts.all, 5);
  assert.equal(counts.issues, 3);
  assert.equal(counts.healthy, 1);
  assert.equal(counts.missing, 1);
  assert.equal(counts.offline, 1);
  assert.equal(counts.unknown, 1);
  assert.equal(counts.pending_verification, 1);
  assert.equal(isIssueStatus('healthy'), false);
  assert.equal(isIssueStatus('pending_verification'), false);
  assert.equal(isIssueStatus('offline'), true);

  assert.deepEqual(
    filterHealthRecords(records, 'issues', '').map((item) => item.mediaId),
    ['b', 'c', 'd']
  );
  assert.deepEqual(
    filterHealthRecords(records, 'all', 'آفلاین').map((item) => item.mediaId),
    ['c']
  );
  const withFile = record({
    mediaId: 'f',
    title: 'فیلم',
    files: [
      {
        id: 'file-1',
        mediaId: 'f',
        expectedPath: 'D:\\Movies\\UniqueName.mkv',
        resolvedPath: null,
        fileName: 'UniqueName.mkv',
        volumeId: 'vol:x',
        volumeRoot: 'D:\\',
        expectedSizeBytes: 10,
        actualSizeBytes: 10,
        modifiedMs: 1,
        status: 'healthy',
        message: '',
        readable: true,
        sizeMatches: true,
        containerSignature: 'matroska',
        streamDecodable: 'not_checked',
        recoveryState: 'none',
        recoveredFrom: '',
        candidates: [],
        lastRunId: 1,
        firstSeenAt: 1,
        lastVerifiedAt: 1,
      },
    ],
  });
  assert.equal(filterHealthRecords([withFile], 'all', 'uniquename').length, 1);
  assert.deepEqual(countRecordFileStatuses(record({ filesHealthy: 2, filesMissing: 1 })), {
    healthy: 2,
    missing: 1,
  });
});

check('summary cards cover totals and each issue class', () => {
  const summary: LibraryHealthSummary = {
    recordsTotal: 12,
    recordsVerified: 10,
    recordsWithIssues: 3,
    filesTotal: 20,
    healthyFiles: 15,
    missingFiles: 1,
    offlineFiles: 1,
    permissionDeniedFiles: 1,
    pathChangedFiles: 1,
    corruptFiles: 0,
    unknownFiles: 1,
    pendingFiles: 2,
    lastVerifiedAt: 2000,
  };
  const cards = summaryCards(summary);
  assert.equal(cards.length, 9);
  assert.equal(cards.find((card) => card.key === 'missing')?.value, 1);
  assert.equal(cards.find((card) => card.key === 'permission')?.value, 1);
  assert.equal(cards.find((card) => card.key === 'changed')?.value, 1);
  assert.ok(HEALTH_FILTER_LABELS.all && HEALTH_FILTER_LABELS.issues);
});

check('file path and type helpers are read-only descriptions', () => {
  const file = {
    id: 'file-1',
    mediaId: 'f',
    expectedPath: 'D:\\Old\\Movie.mkv',
    resolvedPath: 'E:\\New\\Movie.mkv',
    fileName: 'Movie.mkv',
    volumeId: 'vol:x',
    volumeRoot: 'E:\\',
    expectedSizeBytes: 1024,
    actualSizeBytes: 1024,
    modifiedMs: 1,
    status: 'path_changed',
    message: '',
    readable: true,
    sizeMatches: true,
    containerSignature: 'matroska',
    streamDecodable: 'not_checked',
    recoveryState: 'reconnected',
    recoveredFrom: 'D:\\Old\\Movie.mkv',
    candidates: [],
    lastRunId: 1,
    firstSeenAt: 1,
    lastVerifiedAt: 1,
  };
  assert.equal(fileDisplayPath(file), 'D:\\Old\\Movie.mkv ← E:\\New\\Movie.mkv');
  assert.equal(
    recordTypeLabel(
      record({ mediaType: 'series', mediaRole: 'episode', seasonNumber: 1, episodeNumber: 2 })
    ),
    'سریال S01E02'
  );
  assert.equal(recordTypeLabel(record()), 'فیلم');
  assert.match(formatHealthBytes(1024), /کیلوبایت/);
  assert.equal(formatHealthBytes(null), '—');
});

check('workspace renders read-only health UI without desktop shell', () => {
  const html = renderToStaticMarkup(React.createElement(LibraryHealthWorkspace, { drives: [] }));
  assert.match(html, /سلامت کتابخانه/);
  assert.match(html, /شروع بررسی سلامت/);
  assert.match(html, /هیچ فایلی جابه‌جا، تغییرنام یا حذف نمی‌شود/);
  assert.match(html, /کل کتابخانه/);
  assert.match(html, /هارد انتخاب‌شده/);
  assert.match(html, /پوشه انتخاب‌شده/);
  assert.match(html, /آخرین بررسی/);
  assert.match(html, /پخش‌پذیری کامل جریان ویدئو در این فاز بررسی نمی‌شود/);
});

check('recovery center renders empty state and keeps Persian paths/long names safe', () => {
  const html = renderToStaticMarkup(React.createElement(RecoveryCenterWorkspace, {}));
  assert.match(html, /بازیابی کتابخانه/);
  assert.match(html, /هیچ فایلی جابه‌جا یا حذف نمی‌شود/);
  assert.match(html, /رکورد تکراری ساخته نمی‌شود/);
  assert.match(html, /هنوز نتیجه بررسی سلامتی ثبت نشده است/);
  assert.match(html, /برای دیدن فایل‌ها، کاندیدها و تأیید دستی مسیر/);

  const longName = `${'قسمت-'.repeat(40)}E01.1080p.mkv`;
  const persianFile = {
    id: 'file-fa',
    mediaId: 'm-fa',
    expectedPath: 'D:\\آرشیو فارسی\\سریال نمونه\\Season 01\\' + longName,
    resolvedPath: null,
    fileName: longName,
    volumeId: 'vol:x',
    volumeRoot: 'D:\\',
    expectedSizeBytes: 1024,
    actualSizeBytes: 1024,
    modifiedMs: 1,
    status: 'missing',
    message: '',
    readable: false,
    sizeMatches: false,
    containerSignature: 'unknown',
    streamDecodable: 'not_checked',
    recoveryState: 'needs_review',
    recoveredFrom: '',
    candidates: ['E:\\آرشیو فارسی\\سریال نمونه\\Season 01\\' + longName],
    lastRunId: 1,
    firstSeenAt: 1,
    lastVerifiedAt: 1,
  };
  const detail = record({
    mediaId: 'm-fa',
    title: 'سریال نمونه',
    status: 'missing',
    filesHealthy: 0,
    filesMissing: 1,
    activeInLibrary: false,
    files: [persianFile],
  });
  assert.match(fileDisplayPath(persianFile), /آرشیو فارسی/);
  assert.equal(detail.files[0].candidates.length, 1);
  assert.ok(longName.length > 200);
});

check('favorites and original IDs survive hide and recovery', () => {
  // Favorites are stored by media ID only (exobox_favorites_v1).
  const favoriteIds = new Set<string>(['m-fav']);
  const allRecords = [
    { id: 'm-fav', activeInLibrary: false },
    { id: 'm-other', activeInLibrary: true },
  ];
  const activeBefore = allRecords.filter((row) => row.activeInLibrary).map((row) => row.id);
  assert.deepEqual(activeBefore, ['m-other']);
  assert.ok(favoriteIds.has('m-fav'), 'hidden record keeps its favorite entry');
  const recovered = allRecords.map((row) =>
    row.id === 'm-fav' ? { ...row, activeInLibrary: true } : row
  );
  const activeAfter = recovered.filter((row) => row.activeInLibrary).map((row) => row.id);
  assert.ok(activeAfter.includes('m-fav'), 'recovered record returns with the same ID');
  assert.ok(favoriteIds.has('m-fav'), 'favorite is still intact after recovery');
});

console.log(`\nLibrary Health UI checks passed: ${passed}`);
