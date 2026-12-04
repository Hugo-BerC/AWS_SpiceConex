// Milestone 2 smoke test: runs each layer's smoke command in order, fakes only, stops on first failure.
// Usage: node scripts/smoke-m2.mjs [layer-a]   (no argument runs every implemented layer)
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

