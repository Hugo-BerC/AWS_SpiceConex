import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { checkMetadata, scanCoreSources, scanSource } from './check-deps.mjs';

const WS = ['core', 'aws', 'auth', 'exec', 'store', 'app'];
const SCRIPT = fileURLToPath(new URL('./check-deps.mjs', import.meta.url));

function meta(edges) {
  return {
    packages: WS.map((name) => ({
      name,
      dependencies: (edges[name] ?? []).map((d) => ({ name: d })),
    })),
  };
}

test('clean graph passes', () => {
  const m = meta({
    aws: ['core', 'aws-sdk-ssm'],
    auth: ['core'],
    exec: ['core'],
    store: ['core'],
    app: ['core', 'aws', 'auth', 'exec', 'store', 'tauri'],
  });
  assert.deepEqual(checkMetadata(m), []);
});

for (const bad of ['aws-sdk-ssm', 'aws-sdk-ec2', 'tauri', 'tauri-build', 'aws', 'auth', 'exec', 'store', 'app']) {
  test(`core -> ${bad} is forbidden`, () => {
    assert.equal(checkMetadata(meta({ core: [bad] })).length, 1);
  });
}

for (const from of ['aws', 'auth', 'exec', 'store']) {
  for (const to of ['aws', 'auth', 'exec', 'store', 'app']) {
    if (from === to) continue;
    test(`adapter ${from} -> ${to} is forbidden`, () => {
      assert.equal(checkMetadata(meta({ [from]: ['core', to] })).length, 1);
    });
  }
}

test('CLI exits 1 on a forbidden edge and 0 on a clean graph', () => {
  const dir = mkdtempSync(join(tmpdir(), 'check-deps-'));
  try {
    const bad = join(dir, 'bad.json');
    const good = join(dir, 'good.json');
    writeFileSync(bad, JSON.stringify(meta({ core: ['tauri'] })));
    writeFileSync(good, JSON.stringify(meta({ aws: ['core'] })));
    const r = spawnSync(process.execPath, [SCRIPT, '--metadata', bad], { encoding: 'utf8' });
    assert.equal(r.status, 1);
    assert.match(r.stderr, /FORBIDDEN EDGE/);
    execFileSync(process.execPath, [SCRIPT, '--metadata', good]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
for (const bad of ['tokio::process::Command', 'std::fs::read', 'std::process::Command', 'aws_sdk_ssm::Client', 'tauri::Builder']) {
  test(`core source using ${bad} is rejected`, () => {
    assert.equal(scanSource(`let x = ${bad};`, 'x.rs').length, 1);
  });
}

test('core source scan ignores line comments', () => {
  assert.deepEqual(scanSource('// std::fs is banned here', 'x.rs'), []);
});

test('scanCoreSources fails on an injected violation and passes on clean sources', () => {
  const dir = mkdtempSync(join(tmpdir(), 'core-src-'));
  try {
    writeFileSync(join(dir, 'ok.rs'), 'pub fn a() {}\n');
    assert.deepEqual(scanCoreSources(dir), []);
    writeFileSync(join(dir, 'bad.rs'), 'use std::fs;\n');
    const errs = scanCoreSources(dir);
    assert.equal(errs.length, 1);
    assert.match(errs[0], /bad\.rs:1/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the real crates/core/src is clean', () => {
  const root = fileURLToPath(new URL('../crates/core/src', import.meta.url));
  assert.deepEqual(scanCoreSources(root), []);
});
