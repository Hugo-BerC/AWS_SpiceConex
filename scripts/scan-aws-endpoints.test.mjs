import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { scan } from './scan-aws-endpoints.mjs';

function fixture(files) {
  const dir = mkdtempSync(join(tmpdir(), 'scan-aws-'));
  for (const [name, text] of Object.entries(files)) {
    const full = join(dir, name);
    mkdirSync(join(full, '..'), { recursive: true });
    writeFileSync(full, text);
  }
  return dir;
}

test('flags a non-allowlisted endpoint and ignores node_modules', () => {
  const dir = fixture({
    'a/test.rs': 'let u = "https://ssm.us-east-1.amazonaws.com/x";',
    'node_modules/p/i.js': 'https://sts.amazonaws.com',
    'clean.ts': 'const x = 1;',
  });
  try {
    const f = scan(dir, { allowedUrls: [] });
    assert.equal(f.length, 1);
    assert.equal(f[0].url, 'https://ssm.us-east-1.amazonaws.com/x');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('allow-listed endpoint passes', () => {
  const dir = fixture({ 'b.rs': 'let u = "https://ssm.eu-west-1.amazonaws.com";' });
  try {
    assert.deepEqual(scan(dir, { allowedUrls: ['https://ssm.eu-west-1.amazonaws.com'] }), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});