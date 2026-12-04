// Checks .github/workflows/*.yml: every `uses:` is pinned to a 40-char SHA and ci.yml has 3 OSes.
// Dependency-free line scan (no YAML parser). Usage: node scripts/check-workflows.mjs [--dir <dir>]
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export function checkWorkflow(name, text) {
  const errors = [];
  if (text.includes('\t')) errors.push(`${name}: contains a tab character`);
  if (!/^permissions:\s*$/m.test(text)) errors.push(`${name}: no top-level permissions block`);
  if (!/^jobs:\s*$/m.test(text)) errors.push(`${name}: no jobs block`);
  for (const [i, line] of text.split('\n').entries()) {
    const m = /^\s*-?\s*uses:\s*(\S+)/.exec(line);
    if (!m) continue;
    if (!/^[\w.-]+\/[\w./-]+@[0-9a-f]{40}$/.test(m[1])) {
      errors.push(`${name}:${i + 1}: uses is not pinned to a 40-char SHA: ${m[1]}`);
    }
  }
  if (name === 'ci.yml') {
    for (const os of ['windows-latest', 'macos-latest', 'ubuntu-latest']) {
      if (!text.includes(os)) errors.push(`${name}: matrix lacks ${os}`);
    }
  }
  return errors;
}

function main() {
  const args = process.argv.slice(2);
  const i = args.indexOf('--dir');
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const dir = i >= 0 ? args[i + 1] : join(root, '.github', 'workflows');
  const files = readdirSync(dir).filter((f) => f.endsWith('.yml') || f.endsWith('.yaml'));
  const errors = files.flatMap((f) => checkWorkflow(f, readFileSync(join(dir, f), 'utf8')));
  if (files.length === 0) errors.push('no workflow files found');
  if (errors.length > 0) {
    process.stderr.write(`${errors.join('\n')}\n`);
    process.exit(1);
  }
  process.stdout.write(`workflows ok: ${files.join(', ')}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
