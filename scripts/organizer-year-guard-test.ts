/**
 * EXOBOX 1.2.1 — Implausible release year guard checks (BUG-06).
 *
 * The parser accepts years in 1888..=2035 (see normalize.rs); "Mutiny.2026"
 * parses as 2026, so the parser is NOT REPRODUCED as the source of "2826".
 * The manual-entry form is the remaining hypothesis; the guard WARNS and
 * never silently rewrites the stored year.
 *
 * Synthetic only. Run: npx tsx scripts/organizer-year-guard-test.ts
 */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { yearWarning } from '../src/components/organizer/model';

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

check('BUG-06: implausible year 2826 produces a warning without rewriting the value', () => {
  const warning = yearWarning(2826, 2026);
  assert.ok(warning, '2826 must warn');
  assert.ok(warning!.includes('2826'));
  assert.ok(warning!.includes('بررسی'));
  assert.equal(yearWarning(2026, 2026), null);
  assert.equal(yearWarning(2031, 2026), null, 'current year + 5 is still allowed');
  assert.ok(yearWarning(2032, 2026), 'current year + 6 warns');
  assert.equal(yearWarning(null, 2026), null);
  assert.equal(yearWarning(undefined, 2026), null);
  assert.ok(yearWarning(1800, 2026), 'years before cinema warn');
});

check('BUG-06: parser tests for Mutiny.2026 exist in the standalone benchmark (not run here)', () => {
  const benchmark = source('src-tauri/src/commands/organizer/recognition_benchmark.rs');
  assert.ok(benchmark.includes('Mutiny'));
  assert.ok(benchmark.includes('2826'));
  assert.ok(benchmark.includes('Go Away Unicorn'));
  assert.ok(benchmark.includes('Al.Hashasheen'));
});

check('BUG-06: manual-entry forms warn on the year field and never clamp or rewrite', () => {
  for (const file of ['src/components/IncompleteOrganizer.tsx', 'src/components/PreviewInspector.tsx']) {
    const text = source(file);
    assert.ok(text.includes('yearWarning('), `${file} shows the year warning`);
    assert.ok(/yearWarning\([^)]*\.year\)/.test(text), `${file} passes the current year value`);
    assert.ok(!/Math\.min\([^)]*year/i.test(text), `${file} does not silently clamp the year`);
  }
});

console.log(`\n${passed} checks passed`);
