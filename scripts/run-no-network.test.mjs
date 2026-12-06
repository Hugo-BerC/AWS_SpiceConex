import assert from 'node:assert/strict';
import test from 'node:test';
import { NOT_SUPPORTED, run, wrapArgv } from './run-no-network.mjs';

test('no_network_argv_is_passed_through_unchanged', () => {
  const argv = ['/tmp/e2e host', '--demo', '--data-dir', '/tmp/a b;rm -rf'];
  const w = wrapArgv(argv, 1000, 1001);
  assert.deepEqual(w.slice(-argv.length), argv, 'the program and its arguments are one vector, not a string');
  assert.deepEqual(w.slice(0, 5), ['sudo', '-n', 'unshare', '--net', '--']);
  assert.ok(w.includes('--reuid=1000') && w.includes('--regid=1001'));
});

test('no_network_refuses_an_empty_argv', () => {
  assert.throws(() => wrapArgv([], 1, 1), /usage/);
  assert.throws(() => wrapArgv([''], 1, 1), /usage/);
  assert.equal(run([], 'linux', 1, 1), 2);
});

test('no_network_exits_3_on_non_linux', () => {
  for (const p of ['win32', 'darwin']) assert.equal(run(['echo', 'x'], p, 1, 1), NOT_SUPPORTED);
});
