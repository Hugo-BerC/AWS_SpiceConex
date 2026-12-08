import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import { scan, scanText } from './scan-secrets.mjs';
const REPO = join(dirname(fileURLToPath(import.meta.url)), '..');
// Seeds are assembled at run time so this file contains no secret-shaped value.
const PEM = '-----BEGIN ' + 'RSA PRIVATE KEY-----';
const KEY = 'AK' + 'IA' + 'QRSTUVWXYZ012345';
const BLOB = 'QUJD'.repeat(30);
function withFiles(files, fn) {
  const dir = mkdtempSync(join(tmpdir(), 'scan-secrets-'));
  try {
    for (const [name, text] of Object.entries(files)) {
      const full = join(dir, name);
      mkdirSync(dirname(full), { recursive: true });
      writeFileSync(full, text);
    }
    return fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
test('each seeded secret shape fails', () => {
  const found = withFiles({ 'a/pem.txt': `${PEM}\n`, 'b/key.yml': `k: ${KEY}\n`, 'c/blob.txt': `${BLOB}\n` }, (d) =>
    scan(d).map((f) => `${f.file}:${f.cls}`).sort(),
  );
  assert.deepEqual(found, ['a/pem.txt:pem', 'b/key.yml:key', 'c/blob.txt:blob']);
});
test('secret names, documented fakes, lockfiles and node_modules pass', () => {
  const ok = withFiles(
    {
      'wf.yml': 'env:\n  KEY: ${{ secrets.SIGNING_KEY }}\n',
      'doc.txt': 'AKIAIOSFODNN7EXAMPLE and AKIACANARY0000000000\n',
      'package-lock.json': `{"integrity":"${BLOB}"}`,
      'node_modules/x/i.js': `${PEM}\n`,
    },
    (d) => scan(d),
  );
  assert.deepEqual(ok, []);
});
test('scanText reports line numbers', () => {
  assert.equal(scanText(`ok\n${PEM}\n`)[0].line, 2);
});
test('the repository is clean', () => {
  assert.deepEqual(scan(REPO), []);
});
