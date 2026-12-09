// B2 connectivity preset mock (spec connectivity-preset 6.4): one static file, no network, a strict
// CSP, the four theme buttons and the production toggle.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const mock = readFileSync(join(root, '.kiro/specs/connectivity-preset/mock.html'), 'utf8');

test('mock_has_five_controls_csp_and_no_external_resource', () => {
  for (const t of ['t-light', 't-dark', 't-grid', 't-glow']) {
    assert.ok(mock.includes(`data-t="${t}"`), t);
  }
  assert.ok(mock.includes('id="prodbtn"'), 'production toggle');
  assert.equal([...mock.matchAll(/<button[^>]*data-t=/g)].length + [...mock.matchAll(/id="prodbtn"/g)].length, 5);
  assert.match(mock, /<meta http-equiv="Content-Security-Policy" content="default-src 'none';/);
  for (const bad of ['http:', 'https:', 'src=', '@import']) {
    assert.equal(mock.split(bad).length - 1, 0, `${bad} appears in the mock`);
  }
});