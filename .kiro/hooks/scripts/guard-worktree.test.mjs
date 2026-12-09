// Run: node --test .kiro/hooks/scripts/guard-worktree.test.mjs
// Feeds hook JSON on stdin to guard-worktree.mjs against a temporary fake main checkout.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), 'guard-worktree.mjs');
const main = fs.mkdtempSync(path.join(os.tmpdir(), 'guardmain-'));
const wt = path.join(main, '.worktrees', 'b2');
const taskDir = path.join(main, '.agents', 'tasks', 'b2');
fs.mkdirSync(wt, { recursive: true });
fs.mkdirSync(path.join(main, 'docs', 'reviews'), { recursive: true });
fs.mkdirSync(taskDir, { recursive: true });
const marker = path.join(taskDir, 'active-worktree');

function run(ev, { active = true } = {}) {
  if (active) fs.writeFileSync(marker, wt + '\n');
  else fs.rmSync(marker, { force: true });
  const r = spawnSync(process.execPath, [SCRIPT], {
    input: JSON.stringify(ev),
    env: { ...process.env, SPICECONEX_GUARD_ROOT: main },
    encoding: 'utf8',
  });
  return r;
}
const write = (p, cwd = wt) => ({ hook_event_name: 'PreToolUse', cwd, tool_name: 'fs_write', tool_input: { path: p, text: 'x' } });
const sh = (command, cwd = wt) => ({ hook_event_name: 'PreToolUse', cwd, tool_name: 'execute_pwsh', tool_input: { command } });
const blocked = (ev, msg) => { const r = run(ev); assert.equal(r.status, 2, `${msg}: ${r.stderr}`); assert.match(r.stderr, /guard-worktree/); };
const allowed = (ev, msg, opts) => { const r = run(ev, opts); assert.equal(r.status, 0, `${msg}: ${r.stderr}`); };

test('blocks a relative write when cwd is the main checkout', () => {
  blocked(write('docs/x.md', main), 'relative write');
});
test('blocks an absolute write to the main checkout', () => {
  blocked(write(path.join(main, 'crates', 'core', 'lib.rs')), 'absolute write');
});
test('blocks str_replace style tools too', () => {
  blocked({ cwd: wt, tool_name: 'str_replace', tool_input: { path: path.join(main, 'README.md'), oldStr: 'a', newStr: 'b' } }, 'str_replace');
});
test('blocks a PowerShell Set-Content to the main checkout', () => {
  blocked(sh(`Set-Content -Path "${path.join(main, 'docs', 'a.md')}" -Value hi`), 'Set-Content absolute');
  blocked(sh('Set-Content docs/a.md hi', main), 'Set-Content relative from main');
  blocked(sh('Set-Content a.md hi', main), 'Set-Content bare name from main');
});
test('blocks redirects, .NET writes, cd then write, and git -C commit in main', () => {
  blocked(sh(`echo hi > ${path.join(main, 'x.txt')}`), 'redirect absolute');
  blocked(sh('echo hi >> notes.txt', main), 'redirect relative');
  blocked(sh(`[System.IO.File]::WriteAllText('${path.join(main, 'x.txt')}','x')`), '.NET write');
  blocked(sh(`cd "${main}"; New-Item -ItemType File x.txt`), 'cd then New-Item');
  blocked(sh(`git -C "${main}" commit -m x`), 'git -C main commit');
  blocked(sh('git add -A', main), 'git add in main');
});
test('blocks a write to docs/reviews/ at the root of the main checkout', () => {
  blocked(write(path.join(main, 'docs', 'reviews', 'b2-phase0-security.md')), 'docs/reviews absolute');
  blocked(write('docs/reviews/b2-phase0-security.md', main), 'docs/reviews relative');
  blocked(write(path.join(wt, '..', '..', 'docs', 'reviews', 'x.md')), 'dot-dot escape');
});
test('allows a write inside the worktree', () => {
  allowed(write(path.join(wt, 'docs', 'reviews', 'x.md')), 'abs in worktree');
  allowed(write('docs/reviews/x.md', wt), 'relative in worktree');
  allowed(sh(`Set-Content -Path "${path.join(wt, 'a.md')}" -Value hi`), 'Set-Content in worktree');
  allowed(sh('Set-Content a.md hi', wt), 'Set-Content relative in worktree');
  allowed(sh(`git -C "${wt}" commit -m "note about ${main}/docs"`), 'git -C worktree commit');
});
test('allows a write to .agents/tasks/', () => {
  allowed(write(path.join(taskDir, 'phase0', 'gate.json')), 'tasks abs');
  allowed(write('.agents/tasks/b2/x.md', main), 'tasks relative');
  allowed(sh(`Set-Content -Path "${path.join(taskDir, 'a.md')}" -Value hi`), 'Set-Content tasks');
});
test('allows reads and read-only git in the main checkout', () => {
  allowed({ cwd: main, tool_name: 'read_file', tool_input: { path: path.join(main, 'README.md') } }, 'read');
  allowed(sh(`Get-Content "${path.join(main, 'README.md')}"`, main), 'Get-Content');
  allowed(sh('git status', main), 'git status');
});
test('allows writes outside the main checkout', () => {
  allowed(write(path.join(os.tmpdir(), 'elsewhere.txt')), 'outside main');
});
test('allows everything when no marker exists (owner work)', () => {
  allowed(write(path.join(main, 'docs', 'x.md'), main), 'no marker, write', { active: false });
  allowed(sh('Set-Content a.md hi', main), 'no marker, shell', { active: false });
});
test('ignores a stale marker', () => {
  fs.writeFileSync(marker, wt);
  const old = new Date(Date.now() - 72 * 3600 * 1000);
  fs.utimesSync(marker, old, old);
  const r = spawnSync(process.execPath, [SCRIPT], {
    input: JSON.stringify(write('docs/x.md', main)),
    env: { ...process.env, SPICECONEX_GUARD_ROOT: main },
    encoding: 'utf8',
  });
  assert.equal(r.status, 0);
});
test('is idempotent and fast', () => {
  const ev = write('docs/x.md', main);
  const t = Date.now();
  const a = run(ev);
  const b = run(ev);
  assert.equal(a.status, b.status);
  assert.equal(a.stderr, b.stderr);
  assert.ok(Date.now() - t < 5000);
});

const call = (id, args, cwd = wt) => ({ hook_event_name: 'PreToolUse', cwd, tool_name: 'tool_call', tool_input: { tool_id: id, arguments: args } });
test('inspects deferred tools called through tool_call', () => {
  blocked(call('tool::fs_append', { path: path.join(main, 'README.md'), text: 'x' }), 'fs_append abs');
  blocked(call('tool::delete_file', { path: 'docs/a.md' }, main), 'delete_file relative');
  blocked(call('tool::execute_pwsh', { command: 'Set-Content a.md hi' }, main), 'nested shell');
  allowed(call('tool::fs_append', { path: path.join(wt, 'a.md'), text: 'x' }), 'fs_append worktree');
  allowed(call('tool::delete_file', { path: path.join(taskDir, 'a.md') }), 'delete_file tasks');
});
test('blocks bare names, pipelines, .NET and wrapper shells from the main cwd', () => {
  blocked(sh('"x" | Set-Content README', main), 'pipeline Set-Content');
  blocked(sh('Get-Date | Out-File notes', main), 'pipeline Out-File');
  blocked(sh('[IO.File]::WriteAllText("a","x")', main), 'IO.File bare');
  blocked(sh('pwsh -c "ni foo"', main), 'pwsh -c');
  blocked(sh('cmd /c "echo hi > foo"', main), 'cmd /c');
  blocked(sh('Set-Content -Path $env:GUARDX\\a.md -Value hi', main), 'env var path');
});
test('fails closed on unreadable or empty input while a marker is active', () => {
  fs.writeFileSync(marker, wt + '\n');
  for (const input of ['', 'not json', '{}']) {
    const r = spawnSync(process.execPath, [SCRIPT], { input, env: { ...process.env, SPICECONEX_GUARD_ROOT: main }, encoding: 'utf8' });
    assert.equal(r.status, 2, `input ${JSON.stringify(input)}: ${r.stderr}`);
  }
  const r = spawnSync(process.execPath, [SCRIPT], { input: '', env: { ...process.env, SPICECONEX_GUARD_ROOT: main }, encoding: 'utf8' });
  fs.rmSync(marker, { force: true });
  const r2 = spawnSync(process.execPath, [SCRIPT], { input: 'not json', env: { ...process.env, SPICECONEX_GUARD_ROOT: main }, encoding: 'utf8' });
  assert.equal(r2.status, 0, 'no marker: allow');
  assert.equal(r.status, 2);
});
test('resolves junctions and the extended-length prefix', () => {
  const jn = path.join(wt, 'jn');
  fs.rmSync(jn, { recursive: true, force: true });
  fs.symlinkSync(path.join(main, 'docs'), jn, 'junction');
  try {
    blocked(write(path.join(jn, 'a.md')), 'junction write');
    blocked(write(path.join(jn, 'new', 'a.md')), 'junction nonexistent child');
    blocked(sh(`Set-Content -Path "${path.join(jn, 'a.md')}" -Value hi`), 'junction shell');
  } finally {
    fs.rmSync(jn, { recursive: true, force: true });
  }
  if (process.platform === 'win32') {
    blocked(write('\\\\?\\' + path.join(main, 'docs', 'a.md')), 'extended prefix tool');
    blocked(sh(`Set-Content -Path "\\\\?\\${path.join(main, 'docs', 'a.md')}" -Value hi`), 'extended prefix shell');
    allowed(write('\\\\?\\' + path.join(wt, 'a.md')), 'extended prefix worktree');
  }
});
