import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkVersions, label, readVersions } from './release-version.mjs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
test('matching versions pass', () => {
  const r = checkVersions({ a: '1.2.3', b: '1.2.3', c: '1.2.3' });
  assert.deepEqual(r.errors, []);
  assert.equal(r.version, '1.2.3');
});
test('seeded mismatch fails', () => {
  const r = checkVersions({ a: '1.2.3', b: '1.2.4', c: '1.2.3' });
  assert.ok(r.errors.some((e) => e.includes('mismatch')));
});
test('missing or malformed version fails', () => {
  assert.ok(checkVersions({ a: null, b: '1.0.0' }).errors.length > 0);
  assert.ok(checkVersions({ a: 'v1', b: 'v1' }).errors.length > 0);
});
test('label carries UNSIGNED unless signed', () => {
  assert.equal(label('1.0.0', { os: 'windows', arch: 'x64', signed: false }), 'SpiceConex_1.0.0_windows_x64_UNSIGNED');
  assert.equal(label('1.0.0', { os: 'linux', arch: 'arm64', signed: true }), 'SpiceConex_1.0.0_linux_arm64');
});
test('the repository versions agree', () => {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  assert.deepEqual(checkVersions(readVersions(root)).errors, []);
});
