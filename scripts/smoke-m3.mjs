// Milestone 3 smoke test (layer C): sessions and tunnels with fakes, the real audit file and the stub plugin.
// No AWS, no credentials, no real plugin. Usage: node scripts/smoke-m3.mjs
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const node = process.execPath;
// Fixed command list: no user input reaches these argument vectors.
const steps = [
  ['services with fakes (sessions, tunnels, gates, fail-closed audit)', 'cargo', ['test', '-p', 'core', '--features', 'fakes', 'services', '--', '--test-threads=1']],
  ['canary suite incl. StartSession token', 'cargo', ['test', '-p', 'app', '--test', 'canary', '--test', 'canary_mutation', '--', '--test-threads=1']],
  ['smoke flows: session, tunnel, early exit, busy port, quit', 'cargo', ['test', '-p', 'app', '--test', 'smoke_m3', '--', '--nocapture', '--test-threads=1']],
  ['dependency rule and core source scan', node, ['scripts/check-deps.mjs']],
  ['aws endpoint scan', node, ['scripts/scan-aws-endpoints.mjs']],
];
const out = (s) => process.stdout.write(`${s}\n`);
for (const [label, cmd, args] of steps) {
  out(`\n== ${label}\n$ ${[cmd, ...args].join(' ')}`);
  const r = spawnSync(cmd, args, { cwd: root, encoding: 'utf8', shell: false });
  const text = r.status === 0 ? (r.stdout ?? '') : `${r.stdout ?? ''}${r.stderr ?? ''}`;
  out(text.trim().split('\n').slice(-20).join('\n'));
  if (r.status !== 0) {
    out(`FAIL (${label}) exit=${r.status ?? r.error?.message}`);
    process.exit(1);
  }
  out(`PASS (${label})`);
}
out('\nSMOKE M3 layer C passed');
