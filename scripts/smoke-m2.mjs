// Milestone 2 smoke test: runs each layer's smoke command in order, fakes only, stops on first failure.
// Usage: node scripts/smoke-m2.mjs [layer-a|layer-b|layer-c]   (no argument runs every implemented layer)
import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const node = process.execPath;

// Fixed command list: no user input reaches these argument vectors.
const layers = {
  'layer-a': [
    ['core domain, redact, fakes', 'cargo', ['test', '-p', 'core', '--features', 'fakes', '--', '--test-threads=1']],
    ['dependency rule and core source scan', node, ['scripts/check-deps.mjs']],
    ['aws endpoint scan', node, ['scripts/scan-aws-endpoints.mjs']],
  ],
  'layer-b': [
    ['auth adapter with stub aws', 'cargo', ['test', '-p', 'auth', '--', '--test-threads=1']],
    ['aws adapter with recorded responses (1000 nodes, retry, access denied)', 'cargo', ['test', '-p', 'aws', '--', '--test-threads=1']],
    ['store audit chain, settings, diagnostic rotation', 'cargo', ['test', '-p', 'store', '--', '--test-threads=1']],
    ['policy equals code', node, ['--test', 'scripts/policy-matches-code.test.mjs']],
    ['dependency rule (adapters do not depend on each other)', node, ['scripts/check-deps.mjs']],
    ['aws endpoint scan', node, ['scripts/scan-aws-endpoints.mjs']],
  ],
  'layer-c': [
    ['services with fakes (context, fleet 1000 nodes, audit fail-closed)', 'cargo', ['test', '-p', 'core', '--features', 'fakes', 'services', '--', '--test-threads=1']],
    ['canary suite and redaction mutation check', 'cargo', ['test', '-p', 'app', '--test', 'canary', '--test', 'canary_mutation', '--', '--test-threads=1']],
    ['smoke flows: context, fleet, audit', 'cargo', ['test', '-p', 'app', '--test', 'smoke_m2', '--', '--nocapture', '--test-threads=1']],
    ['dependency rule and core source scan', node, ['scripts/check-deps.mjs']],
    ['aws endpoint scan', node, ['scripts/scan-aws-endpoints.mjs']],
  ],
};
const wanted = process.argv[2];
if (wanted && !layers[wanted]) {
  process.stderr.write(`unknown layer: ${wanted}\n`);
  process.exit(2);
}
const selected = wanted ? [wanted] : Object.keys(layers);
const out = (s) => process.stdout.write(`${s}\n`);

for (const layer of selected) {
  for (const [label, cmd, args] of layers[layer]) {
    out(`\n== ${layer}: ${label}\n$ ${[cmd, ...args].join(' ')}`);
    const r = spawnSync(cmd, args, { cwd: root, encoding: 'utf8', shell: false });
    const text = r.status === 0 ? (r.stdout ?? '') : `${r.stdout ?? ''}${r.stderr ?? ''}`;
    const tail = text.trim().split('\n').slice(-12).join('\n');
    out(tail);
    if (r.status !== 0) {
      out(`FAIL (${layer}: ${label}) exit=${r.status ?? r.error?.message}`);
      process.exit(1);
    }
    out(`PASS (${layer}: ${label})`);
  }
}
out(`\nSMOKE M2: ${selected.join(', ')} passed`);

