import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { detectPlatform, matchSelfCheck, parseArgs, pickInstaller } from './run.mjs';

const GOOD = [
  'self-check: 34 allowlisted commands',
  'self-check: demo banner state = visible',
  'self-check: context demo 123456789012 us-east-1, fleet 3 of 3 nodes',
  'self-check: preflight connect_allowed = true',
  'self-check: no network: demo wiring names no network adapter and no AWS call was made',
  'self-check: ok',
].join('\r\n');

test('parseArgs reads target, seconds and flags', () => {
  assert.deepEqual(parseArgs(['x.exe']), { target: 'x.exe', seconds: 8, window: true });
  assert.deepEqual(parseArgs(['d', '--seconds', '3', '--no-window']), { target: 'd', seconds: 3, window: false });
});

test('parseArgs rejects bad input', () => {
  assert.throws(() => parseArgs([]), /usage/);
  assert.throws(() => parseArgs(['a', 'b']), /only one/);
  assert.throws(() => parseArgs(['a', '--seconds', '0']), /1 to 600/);
  assert.throws(() => parseArgs(['a', '--bogus']), /unknown option/);
});

test('matchSelfCheck accepts the real output shape (LF and CRLF)', () => {
  assert.deepEqual(matchSelfCheck(GOOD), []);
  assert.deepEqual(matchSelfCheck(GOOD.replaceAll('\r\n', '\n')), []);
});

test('matchSelfCheck flags a missing banner, a wrong command count and a truncated output', () => {
  assert.ok(matchSelfCheck(GOOD.replace('= visible', '= MISSING')).length >= 1);
  assert.ok(matchSelfCheck(GOOD.replace('34 allowlisted', '33 allowlisted')).length === 1);
  assert.ok(matchSelfCheck('self-check: ok').length >= 3);
});

test('detectPlatform accepts the three desktop platforms only', () => {
  for (const p of ['win32', 'darwin', 'linux']) assert.equal(detectPlatform(p), p);
  assert.throws(() => detectPlatform('freebsd'), /unsupported/);
});

test('pickInstaller chooses by platform, version and extension preference', () => {
  const names = [
    'SHA256SUMS',
    'SpiceConex_1.2.3_linux_x64_UNSIGNED.rpm',
    'SpiceConex_1.2.3_linux_x64_UNSIGNED.AppImage',
    'SpiceConex_1.2.3_linux_x64_UNSIGNED.deb',
    'SpiceConex_9.9.9_linux_x64_UNSIGNED.deb',
  ];
  assert.equal(pickInstaller(names, 'linux', '1.2.3'), 'SpiceConex_1.2.3_linux_x64_UNSIGNED.deb');
  assert.equal(pickInstaller(names, 'win32', '1.2.3'), null);
  assert.equal(pickInstaller(['SpiceConex_1.2.3_windows_x64_UNSIGNED.exe'], 'win32', '1.2.3'), 'SpiceConex_1.2.3_windows_x64_UNSIGNED.exe');
});

test('seeded failure: the script exits non-zero for a missing installer', () => {
  const script = join(dirname(fileURLToPath(import.meta.url)), 'run.mjs');
  const r = spawnSync(process.execPath, [script, join(dirname(script), 'no-such-installer.exe')], { encoding: 'utf8' });
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /smoke: FAIL: not found/);
});
