// Docs hygiene scan (M6 layer d). Fails on, in tracked markdown:
//   internal   local user paths, personal handles, internal-looking hostnames, non-example email addresses
//   account    12-digit AWS account IDs that are not documented placeholders
//   key        access-key-ID shapes (AKIA/ASIA + 16) and 40-char secret shapes, except documented fakes\n//              (names ending EXAMPLE, and the CANARY seeds of the canary tests)
//   corporate  names from the corporate-name list (see below)
//   link       relative markdown links whose target file does not exist
// Corporate names (docs/legacy/00-hygiene-scan.md rule: do not copy those strings) are never stored in
// plain text in tracked files. scripts/docs-hygiene-names.json holds SHA-256 hashes of lower-case names.
// Plain-text names can be supplied locally and are never committed: env DOCS_HYGIENE_NAMES (comma
// separated) or the git-ignored file scripts/.docs-hygiene-names.local (one per line).
// Add a hash: node scripts/scan-docs-hygiene.mjs --hash "<name>"
// Usage: node scripts/scan-docs-hygiene.mjs [--root <dir>]
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const SKIP_DIRS = new Set(['.git', 'node_modules', 'target', 'dist', '.worktrees', '.agents', '.kiro']);
const PLACEHOLDER_ACCOUNTS = new Set([
  '123456789012',
  '111122223333',
  '222233334444',
  '444455556666',
  '210987654321',
  '000000000000',
  '111111111111',
  '999999999999',
]);
const ALLOWED_EMAIL = /(@example\.(com|org|net)|@users\.noreply\.github\.com)$/i;
const sha = (s) => createHash('sha256').update(s.toLowerCase()).digest('hex');

export function listMarkdown(root) {
  const out = [];
  const walk = (dir) => {
    for (const name of readdirSync(dir)) {
      const full = join(dir, name);
      const st = statSync(full);
      if (st.isDirectory()) {
        if (!SKIP_DIRS.has(name)) walk(full);
      } else if (name.toLowerCase().endsWith('.md')) out.push(full);
    }
  };
  walk(root);
  return out;
}

export function loadNames(root, env = process.env) {
  const hashes = new Set();
  const plain = [];
  const hf = join(root, 'scripts', 'docs-hygiene-names.json');
  if (existsSync(hf)) for (const h of JSON.parse(readFileSync(hf, 'utf8')).sha256 ?? []) hashes.add(h);
  for (const f of [join(root, 'scripts', '.docs-hygiene-names.local'), join(HERE, '.docs-hygiene-names.local')]) {
    if (existsSync(f)) plain.push(...readFileSync(f, 'utf8').split(/\r?\n/));
  }
  if (env.DOCS_HYGIENE_NAMES) plain.push(...env.DOCS_HYGIENE_NAMES.split(','));
  for (const n of plain.map((s) => s.trim()).filter(Boolean)) hashes.add(sha(n));
  return hashes;
}

function stripFences(lines) {
  let fenced = false;
  return lines.map((l) => {
    if (/^\s*(```|~~~)/.test(l)) {
      fenced = !fenced;
      return { text: l, fenced: true };
    }
    return { text: l, fenced };
  });
}

export function scan(root, { env = process.env } = {}) {
  const findings = [];
  const names = loadNames(root, env);
  const add = (file, line, cls, detail) => findings.push({ file: relative(root, file).split('\\').join('/'), line, cls, detail });
  for (const file of listMarkdown(root)) {
    const lines = stripFences(readFileSync(file, 'utf8').split(/\r?\n/));
    lines.forEach(({ text, fenced }, i) => {
      const n = i + 1;
      for (const m of text.matchAll(/(?<![0-9A-Za-z])\d{12}(?![0-9A-Za-z])/g)) {
        if (!PLACEHOLDER_ACCOUNTS.has(m[0])) add(file, n, 'account', 'real-looking 12-digit account ID');
      }
      for (const m of text.matchAll(/\b(AKIA|ASIA)[A-Z0-9]{16}\b/g)) {
        if (!m[0].endsWith('EXAMPLE') && !m[0].includes('CANARY')) add(file, n, 'key', `access key ID shape ${m[1]}...`);
      }
      if (/secret|SecretAccessKey/i.test(text)) {
        for (const m of text.matchAll(/(?<![A-Za-z0-9/+=])[A-Za-z0-9/+]{40}(?![A-Za-z0-9/+=])/g)) {
          if (!/EXAMPLE/i.test(m[0]) && /[0-9]/.test(m[0]) && /[a-z]/.test(m[0]) && /[A-Z]/.test(m[0])) {
            add(file, n, 'key', '40-character secret-key shape');
          }
        }
      }
      for (const m of text.matchAll(/(?:[A-Za-z]:\\Users\\|\/Users\/|\/home\/)([A-Za-z0-9._-]+)/g)) {
        if (!/^(<.*>|you|user|username|\$USER|%USERNAME%|name|me|runner|ubuntu)$/i.test(m[1])) {
          add(file, n, 'internal', 'local user path');
        }
      }
      if (/\bhberm\b/i.test(text)) add(file, n, 'internal', 'personal local handle');
      for (const m of text.matchAll(/\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:corp|intranet|internal|lan)\b/gi)) {
        add(file, n, 'internal', `internal-looking hostname ${m[0].split('.').slice(-1)[0]}`);
      }
      for (const m of text.matchAll(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g)) {
        if (!ALLOWED_EMAIL.test(m[0])) add(file, n, 'internal', 'email address outside example domains');
      }
      if (names.size > 0) {
        for (const w of text.toLowerCase().match(/[a-z0-9][a-z0-9_-]*/g) ?? []) {
          if (names.has(createHash('sha256').update(w).digest('hex'))) add(file, n, 'corporate', 'corporate name from the hygiene list');
        }
      }
      if (!fenced) {
        const noCode = text.replace(/`[^`]*`/g, '');
        for (const m of noCode.matchAll(/\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g)) {
          const raw = m[1].replace(/^<|>$/g, '');
          if (/^([a-z][a-z0-9+.-]*:|#|\/\/)/i.test(raw)) continue;
          const target = decodeURIComponent(raw.split('#')[0].split('?')[0]);
          if (!target) continue;
          const dest = target.startsWith('/') ? join(root, target) : resolve(dirname(file), target);
          if (!existsSync(dest)) add(file, n, 'link', `broken relative link ${target}`);
        }
      }
    });
  }
  return findings;
}

function main() {
  const h = process.argv.indexOf('--hash');
  if (h >= 0) {
    process.stdout.write(`${sha(process.argv[h + 1] ?? '')}\n`);
    return;
  }
  const i = process.argv.indexOf('--root');
  const root = i >= 0 ? resolve(process.argv[i + 1]) : join(HERE, '..');
  const findings = scan(root);
  if (findings.length > 0) {
    process.stderr.write(findings.map((f) => `${f.cls.toUpperCase()}: ${f.detail} at ${f.file}:${f.line}\n`).join(''));
    process.exit(1);
  }
  const files = listMarkdown(root).length;
  process.stdout.write(`scan-docs-hygiene: ${files} markdown files, no findings\n`);
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) main();
