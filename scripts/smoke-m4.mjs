// Milestone 4 smoke test: production gates, preflight, demo mode, AccessDenied mapping, the policy review,
// the command allowlist, the UI component tests and a headless boot of the demo wiring, all with fakes. No AWS, no credentials, no real plugin, no network.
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
  ['command logic through the same functions the Tauri handlers call (demo runtime)', 'cargo', ['test', '-p', 'app', '--test', 'commands', '--test', 'ipc_allowlist', '--', '--nocapture', '--test-threads=1']],
  ['UI component tests (production banner, data clearing, hostile text, dialogs)', node, ['node_modules/vitest/vitest.mjs', 'run'], 'ui'],
  ['UI build (the shell embeds ui/dist)', node, ['node_modules/vite/bin/vite.js', 'build'], 'ui'],
  ['headless boot of the demo wiring (no window, no network)', 'cargo', ['run', '--quiet', '-p', 'app', '--', '--self-check']],
];
const out = (s) => process.stdout.write(`${s}\n`);
for (const [label, cmd, args, dir] of steps) {
  out(`\n== ${label}\n$ ${[cmd, ...args].join(' ')}`);
  const r = spawnSync(cmd, args, { cwd: dir ? join(root, dir) : root, encoding: 'utf8', shell: false });
  const text = r.status === 0 ? (r.stdout ?? '') : `${r.stdout ?? ''}${r.stderr ?? ''}`;
  out(text.trim().split('\n').slice(-25).join('\n'));
  if (r.status !== 0) {
    out(`FAIL (${label}) exit=${r.status ?? r.error?.message}`);
    process.exit(1);
  }
  out(`PASS (${label})`);
}
out('\nSMOKE M4 passed');