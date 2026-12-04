// Milestone 1 smoke test: runs each feature's smoke command in order, fakes only, stops on first failure.
// Usage: node scripts/smoke-m1.mjs
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const ui = join(root, 'ui');
// Run npm through node and npm-cli.js so no step needs a shell (npm.cmd on Windows would).
const nodeDir = dirname(process.execPath);
const npmCli = [
  process.env.npm_execpath,
  join(nodeDir, 'node_modules', 'npm', 'bin', 'npm-cli.js'),
  join(nodeDir, '..', 'lib', 'node_modules', 'npm', 'bin', 'npm-cli.js'),
].find((p) => p && p.endsWith('.js') && existsSync(p));
const npmRun = (script) =>
  npmCli ? [process.execPath, [npmCli, 'run', script]] : ['npm', ['run', script]];

// Fixed command list: no user input reaches these argument vectors.
const steps = [
  ['S1/S3/S4 spikes (stub plugin, temp AWS config)', 'cargo', ['test', '-p', 'exec', '--test', 'spike_s1_pty', '--test', 'spike_s3_export_credentials', '--test', 'spike_s4_port_forward', '--', '--test-threads=1'], root],
  ['S2 spike (xterm.js stream)', ...npmRun('spike:s2'), ui],
  ['workspace tests', 'cargo', ['test', '--workspace', '--', '--test-threads=1'], root],
  ['dependency rule', process.execPath, ['scripts/check-deps.mjs'], root],
  ['aws endpoint scan', process.execPath, ['scripts/scan-aws-endpoints.mjs'], root],
  ['workflow pin check', process.execPath, ['scripts/check-workflows.mjs'], root],
  ['script tests', process.execPath, ['--test', 'scripts/check-deps.test.mjs', 'scripts/scan-aws-endpoints.test.mjs', 'scripts/check-workflows.test.mjs'], root],
  ['ui build', ...npmRun('build'), ui],
];

const out = (s) => process.stdout.write(`${s}\n`);
for (const [label, cmd, args, cwd] of steps) {
  out(`\n== ${label}\n$ ${[cmd, ...args].join(' ')}`);
  const r = spawnSync(cmd, args, { cwd, encoding: 'utf8', shell: false });
  const tail = `${r.stdout ?? ''}${r.stderr ?? ''}`.trim().split('\n').slice(-6).join('\n');
  out(tail);
  if (r.status !== 0) {
    out(`FAIL (${label}) exit=${r.status ?? r.error?.message}`);
    process.exit(1);
  }
  out(`PASS (${label})`);
}
out('\nSMOKE M1: all steps passed');
