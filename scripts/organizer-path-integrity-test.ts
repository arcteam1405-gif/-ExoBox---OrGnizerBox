/**
 * EXOBOX 1.2.0 — Organizer path integrity regression checks.
 *
 * Pure logic checks for the frontend path validation and transfer gate.
 * Uses synthetic data only; no real archive, no real database, no Tauri.
 *
 * Run: npx tsx scripts/organizer-path-integrity-test.ts
 */
import assert from 'node:assert/strict';
import {
  evaluateTransferGate,
  fileStateFromStatus,
  isRemainingEntry,
  resolveEntry,
  type Entry,
  type OrganizerRawEntry,
} from '../src/components/organizer/model';
import type { PathStatus } from '../src/lib/desktop/types';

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

function status(path: string, state: PathStatus['state'], extra: Partial<PathStatus> = {}): PathStatus {
  return {
    path,
    exists: state === 'available',
    isDirectory: false,
    isFile: state === 'available',
    state,
    message: `state=${state}`,
    ...extra,
  };
}

const validPath = 'J:\\Movies\\Cloud Girl\\Cloud Girl.mkv';
const tempValid = status(validPath, 'available', { sizeBytes: 1000 });

check('1. valid file is available and passes the transfer gate', () => {
  assert.equal(fileStateFromStatus(tempValid), 'available');
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [tempValid]);
  assert.equal(gate.ok, true);
  assert.equal(gate.issues.length, 0);
});

check('2. deleted file stays known but is missing and blocks transfer', () => {
  const raw: OrganizerRawEntry = {
    file: {
      path: validPath,
      fileName: 'Cloud Girl.mkv',
      root: 'J:\\Movies',
      relativePath: 'Cloud Girl/Cloud Girl.mkv',
      sizeBytes: 1000,
      modifiedMs: null,
    },
    result: null,
    error: null,
    decision: { action: 'confirm', title: { id: 't1', titleFa: 'دختر ابری' } as never, at: 1, manual: true },
    queuedJobId: null,
    queueError: null,
  };
  const missing = status(validPath, 'missing');
  assert.equal(fileStateFromStatus(missing), 'missing');
  // Identification and manual decision survive even though the file is missing.
  const resolved = resolveEntry(raw, []);
  assert.equal(resolved.status, 'identified');
  assert.equal(resolved.chosen?.id, 't1');
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [missing]);
  assert.equal(gate.ok, false);
  assert.equal(gate.issues[0].state, 'missing');
});

check('3. missing parent folder is missing and blocks transfer', () => {
  const gate = evaluateTransferGate(
    [{ path: 'J:\\Movies\\Gone Folder\\Cloud Girl.mkv', expectedSize: 10 }],
    [status('J:\\Movies\\Gone Folder\\Cloud Girl.mkv', 'missing')]
  );
  assert.equal(gate.ok, false);
  assert.equal(gate.issues[0].state, 'missing');
});

check('4. detached drive is offline and blocks transfer', () => {
  const offline = status(validPath, 'offline');
  assert.equal(fileStateFromStatus(offline), 'offline');
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [offline]);
  assert.equal(gate.ok, false);
  assert.equal(gate.issues[0].state, 'offline');
});

check('5. reconnected drive becomes available again (no state or decision loss)', () => {
  const offline = status(validPath, 'offline');
  assert.equal(evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [offline]).ok, false);
  const back = status(validPath, 'available', { sizeBytes: 1000 });
  assert.equal(evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [back]).ok, true);
});

check('6. drive letter change does not guess a new path (old path stays invalid)', () => {
  const moved = status('K:\\Movies\\Cloud Girl\\Cloud Girl.mkv', 'available', { sizeBytes: 1000 });
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [moved]);
  assert.equal(gate.ok, false, 'old path must not be auto-rewritten');
  assert.equal(gate.issues.length, 1);
});

check('7. path with spaces and Persian letters is available', () => {
  const persian = 'J:\\فیلم‌های من\\دختر ابری\\Cloud Girl.mkv';
  const statusText = status(persian, 'available', { sizeBytes: 55 });
  assert.equal(fileStateFromStatus(statusText), 'available');
  assert.equal(evaluateTransferGate([{ path: persian, expectedSize: 55 }], [statusText]).ok, true);
});

check('8. permission denied blocks transfer', () => {
  const denied = status(validPath, 'permission_denied');
  assert.equal(fileStateFromStatus(denied), 'permission_denied');
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [denied]);
  assert.equal(gate.ok, false);
  assert.equal(gate.issues[0].state, 'permission_denied');
});

check('9. unknown / uninspected status blocks transfer', () => {
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], []);
  assert.equal(gate.ok, false);
  assert.equal(gate.issues[0].state, 'unknown');
});

check('10. unreadable status (unknown) blocks transfer', () => {
  const unknown = status(validPath, 'unknown');
  assert.equal(fileStateFromStatus(unknown), 'unknown');
  assert.equal(evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [unknown]).ok, false);
});

check('11. changed file size blocks transfer', () => {
  const changed = status(validPath, 'available', { sizeBytes: 999 });
  const gate = evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [changed]);
  assert.equal(gate.ok, false);
  assert.match(gate.issues[0].message, /حجم فایل/);
});

check('12. one invalid file stops the whole group before any queue write', () => {
  const second = 'J:\\Movies\\Second\\Second.mkv';
  const gate = evaluateTransferGate(
    [
      { path: validPath, expectedSize: 1000 },
      { path: second, expectedSize: 2000 },
    ],
    [tempValid, status(second, 'missing')]
  );
  assert.equal(gate.ok, false);
  assert.equal(gate.issues.length, 1);
  assert.equal(gate.issues[0].path, second);
});

check('13. restart: persisted entries keep manual decisions; path state is recomputed', () => {
  const saved = JSON.stringify({
    decisions: {
      [validPath.toLowerCase()]: {
        action: 'confirm',
        title: { id: 't1', titleFa: 'دختر ابری' },
        at: 1,
        manual: true,
        season: null,
        episode: null,
      },
    },
    entries: [
      {
        file: {
          path: validPath,
          fileName: 'Cloud Girl.mkv',
          root: 'J:\\Movies',
          relativePath: 'Cloud Girl/Cloud Girl.mkv',
          sizeBytes: 1000,
          modifiedMs: null,
        },
        result: null,
        error: null,
        queuedJobId: null,
        queueError: null,
      },
    ],
  });
  const parsed = JSON.parse(saved) as {
    decisions: Record<string, OrganizerRawEntry['decision']>;
    entries: Array<Omit<OrganizerRawEntry, 'decision'>>;
  };
  const raw: OrganizerRawEntry = {
    ...parsed.entries[0],
    decision: parsed.decisions[validPath.toLowerCase()] ?? null,
  };
  // Offline after restart: decision must remain, transfer must stay blocked.
  const resolved = resolveEntry(raw, []);
  assert.equal(resolved.status, 'identified');
  assert.equal(raw.decision?.manual, true);
  assert.equal(
    evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [status(validPath, 'offline')]).ok,
    false
  );
  // Reconnected after restart: same decision still valid, transfer allowed.
  assert.equal(
    evaluateTransferGate([{ path: validPath, expectedSize: 1000 }], [tempValid]).ok,
    true
  );
});

check('14. legacy "ok" backend state is treated as available', () => {
  assert.equal(fileStateFromStatus(status(validPath, 'ok')), 'available');
});

function entryFrom(raw: OrganizerRawEntry): Entry {
  const resolved = resolveEntry(raw, []);
  return {
    ...raw,
    status: resolved.status,
    chosen: resolved.chosen,
    confidence: resolved.confidence,
    fileState: 'available',
    fileMessage: '',
    pathStatus: tempValid,
  };
}

check('15. unmatched or suspected entries stay in remaining until a manual decision', () => {
  const unmatchedRaw: OrganizerRawEntry = {
    file: {
      path: validPath,
      fileName: 'Cloud.Girl.2020.mkv',
      root: 'J:\\Movies',
      relativePath: 'Cloud.Girl.2020.mkv',
      sizeBytes: 1000,
      modifiedMs: null,
    },
    result: { state: 'unmatched', confidence: 0, candidates: [], title: null, reason: '' } as never,
    error: null,
    decision: null,
    queuedJobId: null,
    queueError: null,
  };
  const unmatched = entryFrom(unmatchedRaw);
  assert.equal(unmatched.status, 'unknown');
  assert.equal(isRemainingEntry(unmatched), true);
  // Suspected match (multiple candidates) is never auto-confirmed.
  const suspectedRaw: OrganizerRawEntry = {
    ...unmatchedRaw,
    result: {
      state: 'needs_review',
      confidence: 0.4,
      candidates: [{}, {}],
      title: null,
      reason: '',
    } as never,
  };
  const suspected = entryFrom(suspectedRaw);
  assert.equal(suspected.status, 'multiple_matches');
  assert.equal(suspected.chosen, null);
  assert.equal(isRemainingEntry(suspected), true);
});

check('16. manual confirmation removes an entry from remaining and is preserved', () => {
  const manualRaw: OrganizerRawEntry = {
    file: {
      path: validPath,
      fileName: 'Cloud Girl.mkv',
      root: 'J:\\Movies',
      relativePath: 'Cloud Girl/Cloud Girl.mkv',
      sizeBytes: 1000,
      modifiedMs: null,
    },
    result: null,
    error: null,
    decision: { action: 'confirm', title: { id: 't1', titleFa: 'دختر ابری' } as never, at: 1, manual: true },
    queuedJobId: null,
    queueError: null,
  };
  const manual = entryFrom(manualRaw);
  assert.equal(manual.status, 'identified');
  assert.equal(isRemainingEntry(manual), false);
  assert.equal(manual.decision?.manual, true);
});

check('17. ignored files are not remaining; rejected entries remain for review', () => {
  const base: OrganizerRawEntry = {
    file: {
      path: validPath,
      fileName: 'Cloud Girl.mkv',
      root: 'J:\\Movies',
      relativePath: 'Cloud Girl/Cloud Girl.mkv',
      sizeBytes: 1000,
      modifiedMs: null,
    },
    result: null,
    error: null,
    decision: { action: 'ignore', at: 1 },
    queuedJobId: null,
    queueError: null,
  };
  assert.equal(isRemainingEntry(entryFrom(base)), false);
  const rejected: OrganizerRawEntry = {
    ...base,
    decision: { action: 'reject', at: 2, manual: true },
  };
  assert.equal(isRemainingEntry(entryFrom(rejected)), true);
});

console.log(`\n${passed} path integrity checks passed.`);
