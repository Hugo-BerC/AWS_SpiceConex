import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { checkMap } from './check-criteria-map.mjs';

function repo() {
  const root = mkdtempSync(join(tmpdir(), 'cmap-'));
  mkdirSync(join(root, '.kiro', 'specs', 'demo'), { recursive: true });
  mkdirSync(join(root, 'docs', 'release'), { recursive: true });
  mkdirSync(join(root, 'tests'), { recursive: true });
  writeFileSync(join(root, '.kiro', 'specs', 'demo', 'requirements.md'), '**1.1** one\n**1.2** two\n');
  writeFileSync(join(root, 'tests', 'a.rs'), 'fn first_test() {}\n');
  writeFileSync(join(root, 'docs', 'release', 'm4-checklist.md'), '## Real window\n- [ ] x\n');
  return root;
}
const mvp = Array.from({ length: 16 }, (_, i) => `| mvp/${i + 1} | c | tests/a.rs | first_test | unit | covered |`);
const head = '| key | c | file | names | level | status |\n|---|---|---|---|---|---|\n';
const good = [
  ...mvp,
  '| demo/1.1 | one | tests/a.rs | first_test | unit | covered |',
  '| demo/1.2 | two | - | - | e2e | new test (layer D) |',
];
const map = (rows) => head + rows.join('\n') + '\n';

test('accepts a good map and an open gap without --final', () => {
  assert.deepEqual(checkMap(repo(), map(good)), []);
});
test('rejects a missing test name', () => {
  const rows = good.map((r) => r.replace('demo/1.1 | one | tests/a.rs | first_test', 'demo/1.1 | one | tests/a.rs | no_such_test'));
  assert.ok(checkMap(repo(), map(rows)).some((e) => /does not contain "no_such_test"/.test(e)));
});
test('rejects a missing test file', () => {
  const rows = good.map((r) => r.replace('demo/1.1 | one | tests/a.rs', 'demo/1.1 | one | tests/zzz.rs'));
  assert.ok(checkMap(repo(), map(rows)).some((e) => /does not exist/.test(e)));
});
test('rejects a missing criterion id and a row for an unknown id', () => {
  const rows = good.filter((r) => !r.startsWith('| demo/1.2')).concat('| demo/9.9 | x | tests/a.rs | first_test | unit | covered |');
  const errors = checkMap(repo(), map(rows));
  assert.ok(errors.some((e) => /demo\/1\.2 is missing/.test(e)));
  assert.ok(errors.some((e) => /demo\/9\.9 matches no criterion/.test(e)));
});
test('rejects a row with no status or an unknown status', () => {
  const none = good.map((r) => r.replace('| unit | covered |', '| unit |  |'));
  assert.ok(checkMap(repo(), map(none)).some((e) => /no status/.test(e)));
  const bad = good.map((r) => r.replace('| unit | covered |', '| unit | done |'));
  assert.ok(checkMap(repo(), map(bad)).some((e) => /unknown status/.test(e)));
});
test('rejects an unresolved gap in --final only', () => {
  const root = repo();
  assert.deepEqual(checkMap(root, map(good), { final: false }), []);
  assert.ok(checkMap(root, map(good), { final: true }).some((e) => /unresolved/.test(e)));
});
test('rejects a covered row that names no test', () => {
  const rows = good.map((r) => r.replace('demo/1.1 | one | tests/a.rs | first_test', 'demo/1.1 | one | - | -'));
  assert.ok(checkMap(repo(), map(rows)).some((e) => /names no test/.test(e)));
});
test('blocked rows must name an existing checklist and heading', () => {
  const root = repo();
  const ok = good.map((r) => r.replace('| e2e | new test (layer D) |', '| manual | blocked by manual checklist (m4-checklist.md: Real window) |'));
  assert.deepEqual(checkMap(root, map(ok), { final: true }), []);
  const noHeading = ok.map((r) => r.replace('Real window', 'Other'));
  assert.ok(checkMap(root, map(noHeading)).some((e) => /no heading/.test(e)));
  const noFile = ok.map((r) => r.replace('m4-checklist.md', 'm9-checklist.md'));
  assert.ok(checkMap(root, map(noFile)).some((e) => /does not exist/.test(e)));
});
test('out of M5 rows need no test', () => {
  const rows = good.map((r) => r.replace('demo/1.2 | two | - | - | e2e | new test (layer D)', 'demo/1.2 | two | - | - | release | out of M5, M7'));
  assert.deepEqual(checkMap(repo(), map(rows), { final: true }), []);
});
