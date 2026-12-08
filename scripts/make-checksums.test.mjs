import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, unlinkSync, writeFileSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { verifyChecksums, writeChecksums } from './make-checksums.mjs';
function withDir(fn) {
  const dir = mkdtempSync(join(tmpdir(), 'sums-'));
  try {
    writeFileSync(join(dir, 'b.bin'), 'bbb');
    writeFileSync(join(dir, 'a.bin'), 'aaa');
    writeChecksums(dir);
    fn(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
test('written sums are sorted, two-space format, and verify', () => {
  withDir((dir) => {
    const lines = readFileSync(join(dir, 'SHA256SUMS'), 'utf8').trim().split('\n');
    assert.equal(lines.length, 2);
    assert.match(lines[0], /^[0-9a-f]{64}  a\.bin$/);
    assert.match(lines[1], /^[0-9a-f]{64}  b\.bin$/);
    assert.deepEqual(verifyChecksums(dir), []);
  });
});
test('a tampered byte fails', () => {
  withDir((dir) => {
    writeFileSync(join(dir, 'a.bin'), 'aab');
    assert.ok(verifyChecksums(dir).some((e) => e.includes('checksum mismatch: a.bin')));
  });
});
test('a missing file fails', () => {
  withDir((dir) => {
    unlinkSync(join(dir, 'b.bin'));
    assert.ok(verifyChecksums(dir).some((e) => e.includes('missing file: b.bin')));
  });
});
test('an extra file fails', () => {
  withDir((dir) => {
    writeFileSync(join(dir, 'c.bin'), 'ccc');
    assert.ok(verifyChecksums(dir).some((e) => e.includes('extra file')));
  });
});
test('a missing SHA256SUMS fails', () => {
  withDir((dir) => {
    unlinkSync(join(dir, 'SHA256SUMS'));
    assert.ok(verifyChecksums(dir).length > 0);
  });
});
