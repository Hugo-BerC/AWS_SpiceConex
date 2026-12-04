// Milestone 4 smoke test (layer c): production gates, preflight, demo mode, AccessDenied mapping and the
// policy review, all with fakes. No AWS, no credentials, no real plugin, no network.
// Usage: node scripts/smoke-m4.mjs
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const node = process.execPath;
// Fixed command list: no user input reaches these argument vectors.
const steps = [
  ['production, read-only and preflight gates (services with fakes)', 'cargo', ['test', '-p', 'core', '--features', 'fakes', 'services', '--', '--test-threads=1']],
  ['demo mode: full flow over fakes, audit only under the demo dir', 'cargo', ['test', '-p', 'app', '--test', 'demo_mode', '--', '--nocapture', '--test-threads=1']],
  ['AccessDenied mapping (action and resource, redacted)', 'cargo', ['test', '-p', 'aws', '--', '--test-threads=1']],
  ['preflight tool probe against the stub plugin', 'cargo', ['test', '-p', 'exec', '--test', 'tool_probe', '--', '--test-threads=1']],
  ['policy lint and policy equals code', node, ['scripts/check-policies.mjs']],
  ['policy and script tests', node, ['--test', 'scripts/check-policies.test.mjs', 'scripts/policy-matches-code.test.mjs']],
  ['preflight no-download scan', node, ['scripts/scan-preflight-no-download.mjs']],
  ['dependency rule and core source scan', node, ['scripts/check-deps.mjs']],
  ['aws endpoint scan', node, ['scripts/scan-aws-endpoints.mjs']],
];
const out = (s) => process.stdout.write(`${s}\n`);
for (const [label, cmd, args] of steps) {
  out(`\n== ${label}\n$ ${[cmd, ...args].join(' ')}`);
  const r = spawnSync(cmd, args, { cwd: root, encoding: 'utf8', shell: false });
  const text = r.status === 0 ? (r.stdout ?? '') : `${r.stdout ?? ''}${r.stderr ?? ''}`;
  out(text.trim().split('\n').slice(-25).join('\n'));
  if (r.status !== 0) {
    out(`FAIL (${label}) exit=${r.status ?? r.error?.message}`);
    process.exit(1);
  }
  out(`PASS (${label})`);
}
out('\nSMOKE M4 layer c passed');