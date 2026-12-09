import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { buildNotices, licenceAllowed, packageAllowed } from './make-notices.mjs';
import { npmProdPackages } from './npm-licenses.mjs';
const here = fileURLToPath(new URL('.', import.meta.url));
const script = join(here, 'make-notices.mjs');
test('allow list accepts the deny.toml set and rejects others', () => {
  assert.ok(licenceAllowed('MIT'));
  assert.ok(licenceAllowed('Apache-2.0 OR MIT'));
  assert.ok(licenceAllowed('(MIT OR GPL-3.0-only)'));
  assert.ok(!licenceAllowed('GPL-3.0-only'));
  assert.ok(!licenceAllowed('MIT AND GPL-3.0-only'));
  assert.ok(!licenceAllowed(null));
});
test('the real ui lock yields react and tauri api, and notices name them', () => {
  const npm = npmProdPackages(join(here, '..', 'ui'));
  assert.ok(npm.some((p) => p.name === 'react'));
  const text = buildNotices({ license: 'MIT License', rust: 'tauri 2.0.0 MIT', npm });
  assert.match(text, /\btauri\b/);
  assert.match(text, /^react \d/m);
});
function fakeRoot(license) {
  const root = mkdtempSync(join(tmpdir(), 'notices-'));
  mkdirSync(join(root, 'ui', 'node_modules', 'bad'), { recursive: true });
  writeFileSync(join(root, 'LICENSE'), 'MIT License');
  writeFileSync(join(root, 'ui', 'package.json'), JSON.stringify({ dependencies: { bad: '1.0.0' } }));
  writeFileSync(join(root, 'ui', 'package-lock.json'), JSON.stringify({ packages: { 'node_modules/bad': { version: '1.0.0', license } } }));
  writeFileSync(join(root, 'ui', 'node_modules', 'bad', 'package.json'), JSON.stringify({ name: 'bad', version: '1.0.0', license }));
  writeFileSync(join(root, 'rust.txt'), 'tauri 2.0.0 MIT');
  return root;
}
function run(root) {
  return spawnSync(process.execPath, [script, '--root', root, '--rust', join(root, 'rust.txt'), '--out', join(root, 'N')], { encoding: 'utf8' });
}
test('a production dependency with a disallowed licence fails the build', () => {
  const root = fakeRoot('GPL-3.0-only');
  try {
    const r = run(root);
    assert.equal(r.status, 1);
    assert.match(r.stderr, /disallowed licence: bad@1\.0\.0/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
test('an allowed licence writes the notices file', () => {
  const root = fakeRoot('MIT');
  try {
    const r = run(root);
    assert.equal(r.status, 0, r.stderr);
    assert.match(readFileSync(join(root, 'N'), 'utf8'), /bad 1\.0\.0 \(MIT\)/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('OFL-1.1 is allowed for the bundled font only, and its licence text reaches the notices', () => {
  assert.ok(!licenceAllowed('OFL-1.1'));
  assert.ok(packageAllowed({ name: '@fontsource/chakra-petch', license: 'OFL-1.1' }));
  assert.ok(!packageAllowed({ name: 'other-font', license: 'OFL-1.1' }));
  assert.ok(!packageAllowed({ name: '@fontsource/chakra-petch', license: 'GPL-3.0-only' }));
  const npm = npmProdPackages(join(here, '..', 'ui'));
  const font = npm.find((p) => p.name === '@fontsource/chakra-petch');
  assert.ok(font && packageAllowed(font));
  assert.match(buildNotices({ license: 'MIT', rust: 'x', npm }), /SIL OPEN FONT LICENSE Version 1\.1/i);
});
