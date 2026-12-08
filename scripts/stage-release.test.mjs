import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { stage } from './stage-release.mjs';
function setup(signed) {
  const dir = mkdtempSync(join(tmpdir(), 'stage-'));
  mkdirSync(join(dir, 'b', 'nsis'), { recursive: true });
  writeFileSync(join(dir, 'b', 'nsis', 'SpiceConex_1.0.0_x64-setup.exe'), 'x');
  writeFileSync(join(dir, 'b', 'ignored.txt'), 'y');
  const names = stage({ bundleDir: join(dir, 'b'), outDir: join(dir, 'o'), os: 'windows', arch: 'x64', version: '1.0.0', signed });
  return { dir, names };
}
test('unsigned staging labels the installer and writes the notes', () => {
  const { dir, names } = setup(false);
  try {
    assert.deepEqual(names, ['SpiceConex_1.0.0_windows_x64_UNSIGNED.exe']);
    assert.deepEqual(readdirSync(join(dir, 'o')).sort(), ['RELEASE_NOTES_UNSIGNED.txt', 'SpiceConex_1.0.0_windows_x64_UNSIGNED.exe']);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
test('signed staging drops the label and writes the marker', () => {
  const { dir, names } = setup(true);
  try {
    assert.deepEqual(names, ['SpiceConex_1.0.0_windows_x64.exe']);
    assert.ok(existsSync(join(dir, 'o', 'SIGNED')));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
