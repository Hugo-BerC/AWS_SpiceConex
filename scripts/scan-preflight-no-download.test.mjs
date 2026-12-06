import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { scan } from './scan-preflight-no-download.mjs';
function fixture(files) {
  const dir = mkdtempSync(join(tmpdir(), 'scan-nodl-'));
  for (const [name, text] of Object.entries(files)) {
    const full = join(dir, name);
    mkdirSync(join(full, '..'), { recursive: true });
    writeFileSync(full, text);
  }
  return dir;
}
test('flags a seeded download reference', () => {
  const dir = fixture({
    'crates/exec/src/tool_probe.rs': 'fn x() {\n    let c = Command::new("curl");\n}\n',
    'crates/core/src/domain/preflight.rs': 'pub const URL: &str = "https://docs.aws.amazon.com/x";\n',
  });
  try {
    const f = scan(dir);
    assert.equal(f.length, 1);
    assert.equal(f[0].term, 'curl');
    assert.equal(f[0].line, 2);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
test('clean and missing files pass', () => {
  const dir = fixture({ 'crates/core/src/domain/preflight.rs': 'fn ok() {}\n' });
  try {
    assert.deepEqual(scan(dir), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
