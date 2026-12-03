// PostFileSave hook. Formats one file with a tool that is already installed. Never installs anything.
// Idempotent: checks first and writes only when the formatter reports a difference, so it cannot loop.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { readStdin, trace, ROOT, norm } from './lib.mjs';

const ev = readStdin();
const file = ev.file_path ? path.resolve(ev.cwd || ROOT, ev.file_path) : '';
const rel = norm(path.relative(ROOT, file));
const skip = (why) => { trace('format-file', { file: rel, skipped: why }); process.exit(0); };

if (!file || !fs.existsSync(file)) skip('no file');
if (rel.startsWith('..') || /(^|\/)(node_modules|target|dist|\.kiro|\.git)\//.test(rel)) skip('excluded path');

const run = (cmd, args) => spawnSync(cmd, args, { cwd: ROOT, encoding: 'utf8', timeout: 20000, windowsHide: true });

if (rel.endsWith('.rs')) {
  const probe = run('rustfmt', ['--version']);
  if (probe.error || probe.status !== 0) skip('rustfmt not installed');
  const check = run('rustfmt', ['--edition', '2021', '--check', file]);
  if (check.status === 0) skip('already formatted');
  const w = run('rustfmt', ['--edition', '2021', file]);
  trace('format-file', { file: rel, tool: 'rustfmt', status: w.status });
  process.exit(0);
}

if (/^ui\/.*\.(ts|tsx|js|jsx|json|css)$/.test(rel)) {
  const prettier = path.join(ROOT, 'ui', 'node_modules', 'prettier', 'bin', 'prettier.cjs');
  if (!fs.existsSync(prettier)) skip('prettier not installed in ui/');
  const check = run(process.execPath, [prettier, '--check', file]);
  if (check.status === 0) skip('already formatted');
  const w = run(process.execPath, [prettier, '--write', file]);
  trace('format-file', { file: rel, tool: 'prettier', status: w.status });
  process.exit(0);
}
skip('no formatter for this file type');