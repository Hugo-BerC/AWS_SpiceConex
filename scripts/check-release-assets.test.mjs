import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, unlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { checkAssets } from './check-release-assets.mjs';
import { writeChecksums } from './make-checksums.mjs';
const bom = (names) => JSON.stringify({ bomFormat: 'CycloneDX', components: names.map((name) => ({ name })) });
function build(mut = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'assets-'));
  const files = {
    'SpiceConex_1.0.0_windows_x64_UNSIGNED-setup.exe': 'x',
    'sbom-rust.cdx.json': bom(['tauri', 'aws-sdk-ssm']),
    'sbom-npm.cdx.json': bom(['react']),
    THIRD_PARTY_NOTICES: 'tauri MIT',
    'RELEASE_NOTES_UNSIGNED.txt': 'development build, not a release candidate',
    ...mut,
  };
  for (const [n, t] of Object.entries(files)) if (t !== null) writeFileSync(join(dir, n), t);
  writeChecksums(dir);
  return dir;
}
function check(mut, after) {
  const dir = build(mut);
  try {
    if (after) after(dir);
    return checkAssets(dir, 'windows');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
test('a complete unsigned directory passes', () => {
  assert.deepEqual(check({}), []);
});
test('missing SBOM fails', () => {
  const e = check({ 'sbom-rust.cdx.json': null, 'sbom-npm.cdx.json': null });
  assert.ok(e.some((x) => x.includes('no CycloneDX SBOM')));
});
test('SBOM without aws-sdk-ssm fails', () => {
  const e = check({ 'sbom-rust.cdx.json': bom(['tauri']) });
  assert.ok(e.some((x) => x.includes('aws-sdk-ssm')));
});
test('unsigned installer without UNSIGNED label fails', () => {
  const e = check({ 'SpiceConex_1.0.0_windows_x64_UNSIGNED-setup.exe': null, 'SpiceConex_1.0.0_windows_x64-setup.exe': 'x' });
  assert.ok(e.some((x) => x.includes('lacks UNSIGNED')));
});
test('a signed marker allows a plain installer name', () => {
  const e = check({ 'SpiceConex_1.0.0_windows_x64_UNSIGNED-setup.exe': null, 'SpiceConex_1.0.0_windows_x64-setup.exe': 'x', SIGNED: 'ok', 'RELEASE_NOTES_UNSIGNED.txt': null });
  assert.deepEqual(e, []);
});
test('missing unsigned notes fail', () => {
  assert.ok(check({ 'RELEASE_NOTES_UNSIGNED.txt': null }).some((x) => x.includes('RELEASE_NOTES_UNSIGNED')));
});
test('a bad checksum fails', () => {
  const e = check({}, (dir) => writeFileSync(join(dir, 'THIRD_PARTY_NOTICES'), 'tampered'));
  assert.ok(e.some((x) => x.includes('checksum mismatch')));
});
test('missing installer and empty notices fail', () => {
  const e = check({ 'SpiceConex_1.0.0_windows_x64_UNSIGNED-setup.exe': null, THIRD_PARTY_NOTICES: ' ' });
  assert.ok(e.some((x) => x.includes('no installer')));
  assert.ok(e.some((x) => x.includes('THIRD_PARTY_NOTICES')));
});
test('a missing file listed in SHA256SUMS fails', () => {
  const e = check({}, (dir) => unlinkSync(join(dir, 'sbom-npm.cdx.json')));
  assert.ok(e.some((x) => x.includes('missing file')));
});
