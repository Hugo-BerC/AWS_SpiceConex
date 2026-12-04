import test from 'node:test';
import assert from 'node:assert/strict';
import { checkWorkflow } from './check-workflows.mjs';

const SHA = 'a'.repeat(40);
const base = (uses) =>
  `permissions:\n  contents: read\njobs:\n  b:\n    steps:\n      - uses: ${uses}\n`;

test('accepts a SHA-pinned action', () => {
  assert.deepEqual(checkWorkflow('x.yml', base(`actions/checkout@${SHA} # v1`)), []);
});

test('rejects a tag-pinned action', () => {
  assert.equal(checkWorkflow('x.yml', base('actions/checkout@v4')).length, 1);
});

test('ci.yml must list three operating systems', () => {
  const errs = checkWorkflow('ci.yml', base(`actions/checkout@${SHA}`));
  assert.equal(errs.length, 3);
});
