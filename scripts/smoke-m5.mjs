// Milestone 5 smoke test, one layer at a time. No AWS, no credentials, no network.
// Usage: node scripts/smoke-m5.mjs --layer a|b|c|d|e|f|all
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const node = process.execPath;
// Fixed command lists: no user input reaches these argument vectors. Later layers append their steps.
const layers = {
  a: [
    ['criteria map matches the repository (open gaps are listed)', node, ['scripts/check-criteria-map.mjs']],
    ['criteria map checker tests', node, ['--test', 'scripts/check-criteria-map.test.mjs']],
    ['CI gate list and SAR link tests', node, ['--test', 'scripts/ci-gates.test.mjs', 'scripts/policy-docs.test.mjs']],
    ['UI tests added for the map', node, ['node_modules/vitest/vitest.mjs', 'run', 'src/m5-criteria.test.tsx'], 'ui'],
  ],
  b: [
    ['property tests: validators, redaction, state machines, audit chain (core)', 'cargo', ['test', '-p', 'core', '--features', 'fakes', '--test', 'prop_validate', '--test', 'prop_redact', '--test', 'prop_state', '--test', 'prop_audit_chain', '--', '--test-threads=1']],
    ['property tests: audit file sink, tamper and truncation (store)', 'cargo', ['test', '-p', 'store', '--test', 'prop_audit_chain', '--', '--test-threads=1']],
    ['property tests: plugin output and B44 regression (exec)', 'cargo', ['test', '-p', 'exec', '--test', 'prop_plugin_output', '--', '--test-threads=1']],
    ['Secret compile-fail doc-tests', 'cargo', ['test', '-p', 'core', '--doc']],
    ['dependency rule and core source scan (ADR-0006)', node, ['scripts/check-deps.mjs']],
    ['cargo deny', 'cargo', ['deny', 'check']],
    ['clippy -D warnings', 'cargo', ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings']],
    ['rustfmt', 'cargo', ['fmt', '--all', '--', '--check']],
  ],
  c: [
    ['canary: SDK error text (aws)', 'cargo', ['test', '-p', 'aws', '--test', 'canary_sdk', '--', '--test-threads=1']],
    ['canary: app paths, original suite and mutation guard', 'cargo', ['test', '-p', 'app', '--test', 'canary', '--test', 'canary_m5', '--test', 'canary_mutation', '--', '--test-threads=1']],
    ['canary: UI (hostile text is inert, no storage or console copy)', node, ['node_modules/vitest/vitest.mjs', 'run', 'src/canary.test.tsx'], 'ui'],
    ['whole UI suite', node, ['node_modules/vitest/vitest.mjs', 'run'], 'ui'],
    ['clippy -D warnings', 'cargo', ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings']],
    ['rustfmt', 'cargo', ['fmt', '--all', '--', '--check']],
  ],
  d: [
    ['UI build (the e2e serves ui/dist)', node, ['node_modules/vite/bin/vite.js', 'build'], 'ui'],
    ['e2e host builds', 'cargo', ['build', '-p', 'app', '--example', 'e2e_host']],
    ['e2e host protocol: closed command list, demo only, events', 'cargo', ['test', '-p', 'app', '--test', 'e2e_host_protocol', '--', '--test-threads=1']],
    ['demo e2e: 13 scenarios in a real browser against the demo backend (CSP from tauri.conf.json, no foreign request)', node, ['tests/e2e/run.mjs']],
    ['B49 probe: same flow under style-src self only', node, ['tests/e2e/run.mjs', '--strict-style']],
    ['clippy -D warnings', 'cargo', ['clippy', '--workspace', '--all-targets', '--', '-D', 'warnings']],
    ['rustfmt', 'cargo', ['fmt', '--all', '--', '--check']],
  ],
  e: [
    ['network harness script tests (argv vector, exit 3 off Linux, empty argv)', node, ['--test', 'scripts/run-no-network.test.mjs']],
    ['network harness on this OS (Linux runs the probe in a namespace, others must exit 3)', node, ['scripts/smoke-netdeny.mjs']],
    ['plugin contract against the stub plugin', 'cargo', ['test', '-p', 'exec', '--test', 'plugin_contract', '--', '--test-threads=1']],
    ['plugin adapter unit tests (argv, env allow list)', 'cargo', ['test', '-p', 'exec', '--lib', '--', '--test-threads=1']],
    ['headless boot of the demo wiring', 'cargo', ['run', '--quiet', '-p', 'app', '--', '--self-check']],
    ['criteria map (final)', node, ['scripts/check-criteria-map.mjs', '--final']],
    ['AWS endpoint scan', node, ['scripts/scan-aws-endpoints.mjs']],
    ['dependency rule', node, ['scripts/check-deps.mjs']],
  ],  f: [],
};
const arg = process.argv.indexOf('--layer');
const layer = arg >= 0 ? process.argv[arg + 1] : undefined;
const out = (s) => process.stdout.write(`${s}\n`);
if (layer !== 'all' && !(layer in layers)) {
  out('usage: node scripts/smoke-m5.mjs --layer a|b|c|d|e|f|all');
  process.exit(2);
}
const names = layer === 'all' ? Object.keys(layers) : [layer];
for (const name of names) {
  for (const [label, cmd, args, dir] of layers[name]) {
    out(`\n== [${name}] ${label}\n$ ${[cmd === node ? 'node' : cmd, ...args].join(' ')}`);
    const r = spawnSync(cmd, args, { cwd: dir ? join(root, dir) : root, encoding: 'utf8', shell: false });
    const text = r.status === 0 ? (r.stdout ?? '') : `${r.stdout ?? ''}${r.stderr ?? ''}`;
    out(text.trim().split('\n').slice(-25).join('\n'));
    if (r.status !== 0) {
      out(`FAIL (${label}) exit=${r.status ?? r.error?.message}`);
      process.exit(1);
    }
    out(`PASS (${label})`);
  }
}
out(`\nSMOKE M5 layer ${layer} passed`);
