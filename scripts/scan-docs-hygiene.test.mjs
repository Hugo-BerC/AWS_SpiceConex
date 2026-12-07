import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import { scan } from './scan-docs-hygiene.mjs';

const REPO = join(dirname(fileURLToPath(import.meta.url)), '..');
// Seeds are assembled at run time so this file contains no real-looking value.
const KEY = 'AK' + 'IA' + 'ABCDEFGHIJKLMNOP';
const ACCOUNT = '4' + '38765012947';
const SECRET = 'wJalrXUtnFEMI' + 'K7MDENGbPxRfiCYzq8v3Hs2Lp0Q';
const USERPATH = 'C:' + '\\Users\\' + 'jsmith' + '\\x';
const NAME = 'Zorgcorp';

function withDocs(files, fn, env = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'docs-hyg-'));
  try {
    for (const [name, text] of Object.entries(files)) {
      const full = join(dir, name);
      mkdirSync(dirname(full), { recursive: true });
      writeFileSync(full, text);
    }
    return fn(dir, env);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
const classes = (docs, env = {}) => withDocs(docs, (d, e) => scan(d, { env: e }).map((f) => f.cls), env);

test('each violation class fails', () => {
  assert.deepEqual(classes({ 'a.md': `account ${ACCOUNT}\n` }), ['account']);
  assert.deepEqual(classes({ 'a.md': `key ${KEY}\n` }), ['key']);
  assert.deepEqual(classes({ 'a.md': `secret ${SECRET}\n` }), ['key']);
  assert.deepEqual(classes({ 'a.md': `see ${USERPATH}\n` }), ['internal']);
  assert.deepEqual(classes({ 'a.md': 'host db01.prod.corp\n' }), ['internal']);
  assert.deepEqual(classes({ 'a.md': 'mail jane@bigco.io\n' }), ['internal']);
  assert.deepEqual(classes({ 'a.md': 'See [x](missing.md)\n' }), ['link']);
  assert.deepEqual(classes({ 'a.md': `Owned by ${NAME}.\n` }, { DOCS_HYGIENE_NAMES: `${NAME},other` }), ['corporate']);
});

test('corporate name matches by hash from the tracked list, without plain text', () => {
  const hash = createHash('sha256').update(NAME.toLowerCase()).digest('hex');
  assert.deepEqual(classes({ 'a.md': 'plain text\n' }), []);
  const f = withDocs(
    { 'a.md': `${NAME} here\n`, 'scripts/docs-hygiene-names.json': JSON.stringify({ sha256: [hash] }) },
    (d) => scan(d, { env: {} }),
  );
  assert.deepEqual(f.map((x) => x.cls), ['corporate']);
});

test('documented placeholders, links and fences pass', () => {
  const ok = [
    'Account 123456789012 and key AKIAIOSFODNN7EXAMPLE.',
    'Path C:\\Users\\<you>\\x, mail a@example.com, [ok](b.md#top), [web](https://example.com), [anchor](#h).',
    '```',
    '[fenced](nope.md)',
    '```',
    'Inline `[code](nope.md)` is not a link.',
  ].join('\n');
  assert.deepEqual(classes({ 'a.md': ok, 'b.md': '# b\n' }), []);
});

test('the repository docs are clean', () => {
  assert.deepEqual(scan(REPO), []);
});
