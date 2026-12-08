// M5 layer A: closes two release-packaging criteria that had no test (1.1 gate list, 1.3 default permissions).
// Reads .github/workflows/ci.yml only. No network.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const ci = readFileSync(join(root, '.github', 'workflows', 'ci.yml'), 'utf8').replace(/\r\n/g, '\n');
const gates = [
  ['fmt', 'cargo fmt --all -- --check'],
  ['clippy', 'cargo clippy --workspace --all-targets -- -D warnings'],
  ['tests including the canary tests', 'cargo test --workspace -- --test-threads=1'],
  ['cargo deny', 'cargo deny check'],
  ['cargo audit', 'cargo audit'],
  ['npm audit', 'npm audit --audit-level=high'],
  ['dependency-rule check', 'node scripts/check-deps.mjs'],
  ['aws endpoint scan', 'node scripts/scan-aws-endpoints.mjs'],
];
for (const [name, line] of gates) {
  test(`ci_runs_gate: ${name}`, () => {
    assert.ok(ci.split('\n').some((l) => l.trim() === `run: ${line}`), `ci.yml lacks "run: ${line}"`);
  });
}
test('ci_matrix_has_three_operating_systems', () => {
  assert.match(ci, /os: \[windows-latest, macos-latest, ubuntu-latest\]/);
});
test('ci_default_permissions_are_contents_read', () => {
  assert.match(ci, /^permissions:\n {2}contents: read\n/m);
});

const read = (f) => readFileSync(join(root, '.github', 'workflows', f), 'utf8').replace(/\r\n/g, '\n');
const audit = read('audit.yml');
for (const [name, line] of [
  ['cargo deny', 'cargo deny check'],
  ['cargo audit', 'cargo audit'],
  ['npm audit', 'npm audit --audit-level=high'],
  ['npm ci without scripts', 'npm ci --ignore-scripts'],
]) {
  test(`audit_runs_gate: ${name}`, () => {
    assert.ok(audit.split('\n').some((l) => l.trim() === `run: ${line}`), `audit.yml lacks "run: ${line}"`);
  });
}
test('audit_runs_daily', () => {
  assert.match(audit, /^ {2}schedule:\n {4}- cron: /m);
});
test('ci_keeps_the_secret_scan_step', () => {
  assert.ok(ci.split('\n').some((l) => l.trim() === 'run: node scripts/scan-secrets.mjs'));
});
test('ci_keeps_all_pre_existing_gates', () => {
  assert.equal(gates.length, 8);
  for (const [, line] of gates) assert.ok(ci.includes(`run: ${line}`));
});
