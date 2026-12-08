import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkRequired, checkWorkflow } from './check-workflows.mjs';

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

const wf = (body, perms = 'permissions:\n  contents: read\n') => `name: x\non:\n  workflow_dispatch:\n${perms}jobs:\n  b:\n    runs-on: ubuntu-latest\n${body}`;
const step = (run) => `    steps:\n      - run: ${run}\n`;
test('a minimal read-only workflow passes', () => {
  assert.deepEqual(checkWorkflow('x.yml', wf(step('echo ok'))), []);
});
test('missing top-level permissions fails', () => {
  const errs = checkWorkflow('x.yml', 'name: x\non: push\njobs:\n  b:\n    steps: []\n');
  assert.ok(errs.some((e) => /no top-level permissions/.test(e)));
});
test('top-level permissions with write or extra scopes fail', () => {
  assert.ok(checkWorkflow('x.yml', wf(step('echo'), 'permissions:\n  contents: write\n')).length >= 1);
  assert.ok(checkWorkflow('x.yml', wf(step('echo'), 'permissions:\n  contents: read\n  id-token: write\n')).length >= 1);
});
test('job-level write needs a justification comment', () => {
  const bare = wf('    permissions:\n      id-token: write\n' + step('echo'));
  assert.ok(checkWorkflow('x.yml', bare).some((e) => /justification/.test(e)));
  const noted = wf('    permissions:\n      # justification: attestation needs an OIDC token\n      id-token: write\n' + step('echo'));
  assert.deepEqual(checkWorkflow('x.yml', noted), []);
});
test('publish commands fail, a comment mentioning them does not', () => {
  for (const cmd of ['gh release create v1', 'npm publish', 'cargo publish', 'docker push img']) {
    assert.ok(checkWorkflow('x.yml', wf(step(cmd))).some((e) => /publish pattern/.test(e)), cmd);
  }
  assert.ok(checkWorkflow('x.yml', wf(`    steps:\n      - uses: softprops/action-gh-release@${SHA}\n`)).length >= 1);
  assert.deepEqual(checkWorkflow('x.yml', wf(`    # never run: gh release\n${step('echo ok')}`)), []);
});
test('release.yml rejects tag and push triggers', () => {
  const tagged = 'name: r\non:\n  push:\n    tags: ["v*"]\npermissions:\n  contents: read\njobs:\n  b:\n    steps: []\n';
  assert.equal(checkWorkflow('release.yml', tagged).filter((e) => /push or tag trigger/.test(e)).length, 2);
  assert.deepEqual(checkWorkflow('release.yml', wf(step('echo ok'))), []);
});
test('pull_request_target fails', () => {
  const t = 'name: x\non:\n  pull_request_target:\npermissions:\n  contents: read\njobs:\n  b:\n    steps: []\n';
  assert.ok(checkWorkflow('x.yml', t).some((e) => /pull_request_target/.test(e)));
});
test('required workflow files are enforced', () => {
  assert.deepEqual(checkRequired(['ci.yml', 'audit.yml', 'contract-nightly.yml', 'release.yml']), []);
  assert.deepEqual(checkRequired(['ci.yml']), [
    'required workflow missing: audit.yml',
    'required workflow missing: contract-nightly.yml',
    'required workflow missing: release.yml',
  ]);
});
test('the repository workflows pass every check', () => {
  const dir = join(dirname(fileURLToPath(import.meta.url)), '..', '.github', 'workflows');
  const files = readdirSync(dir).filter((f) => f.endsWith('.yml'));
  assert.deepEqual(checkRequired(files), []);
  for (const f of files) assert.deepEqual(checkWorkflow(f, readFileSync(join(dir, f), 'utf8')), [], f);
});
