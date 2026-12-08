// Checks .github/workflows/*.yml: every `uses:` is pinned to a 40-char SHA, ci.yml has 3 OSes, top-level
// permissions are `contents: read` only, job-level write permissions carry a `# justification:` comment,
// no publish pattern or `pull_request_target` appears, release.yml has no tag trigger, and the four
// required workflow files exist (M7).
// Dependency-free line scan (no YAML parser). Usage: node scripts/check-workflows.mjs [--dir <dir>]
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const REQUIRED_WORKFLOWS = ['ci.yml', 'audit.yml', 'contract-nightly.yml', 'release.yml'];
const PUBLISH = [
  [/\bgh\s+release\b/, 'gh release'],
  [/action-gh-release/, 'action-gh-release'],
  [/\bnpm\s+publish\b/, 'npm publish'],
  [/\bcargo\s+publish\b/, 'cargo publish'],
  [/\bdocker\s+push\b/, 'docker push'],
];

// Required workflow files that are absent from `present`.
export function checkRequired(present) {
  return REQUIRED_WORKFLOWS.filter((f) => !present.includes(f)).map((f) => `required workflow missing: ${f}`);
}

function checkPermissions(name, lines, errors) {
  const start = lines.findIndex((l) => /^permissions:\s*$/.test(l));
  if (start >= 0) {
    const block = [];
    for (const l of lines.slice(start + 1)) {
      if (/^\S/.test(l)) break;
      const body = l.replace(/#.*$/, '').trim();
      if (body) block.push(body);
    }
    if (block.length !== 1 || !/^contents:\s*read$/.test(block[0])) {
      errors.push(`${name}: top-level permissions must be exactly contents: read`);
    }
  }
  let top = true;
  lines.forEach((l, i) => {
    if (/^jobs:\s*$/.test(l)) top = false;
    if (top) return;
    const code = l.replace(/#.*$/, '');
    if (/^\s+[\w-]+:\s*write\s*$/.test(code) || /^\s+permissions:\s*write-all/.test(code)) {
      const note = /# justification:/.test(l) || /# justification:/.test(lines[i - 1] ?? '');
      if (!note) errors.push(`${name}:${i + 1}: write permission without a "# justification:" comment`);
    }
  });
}

export function checkWorkflow(name, text) {
  const errors = [];
  if (text.includes('\t')) errors.push(`${name}: contains a tab character`);
  if (!/^permissions:\s*$/m.test(text)) errors.push(`${name}: no top-level permissions block`);
  if (!/^jobs:\s*$/m.test(text)) errors.push(`${name}: no jobs block`);
  const lines = text.split(/\r?\n/);
  checkPermissions(name, lines, errors);
  lines.forEach((raw, i) => {
    const l = raw.replace(/(^|\s)#.*$/, '');
    for (const [re, label] of PUBLISH) {
      if (re.test(l)) errors.push(`${name}:${i + 1}: publish pattern "${label}"`);
    }
    if (/\bpull_request_target\b/.test(l)) errors.push(`${name}:${i + 1}: pull_request_target is not allowed`);
    if (name === 'release.yml' && (/^\s*tags(-ignore)?:/.test(l) || /^\s{2}push:/.test(l))) {
      errors.push(`${name}:${i + 1}: release.yml must not have a push or tag trigger`);
    }
  });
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
  if (i < 0) errors.push(...checkRequired(files));
  if (errors.length > 0) {
    process.stderr.write(`${errors.join('\n')}\n`);
    process.exit(1);
  }
  process.stdout.write(`workflows ok: ${files.join(', ')}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
