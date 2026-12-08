// Secret scan (M7, requirement 2.3): signing keys and tokens are referenced only as CI secret names
// (`${{ secrets.NAME }}`), never as values. Fails on, in text files:
//   pem     a PEM private-key header
//   key     an access-key-ID shape (AKIA/ASIA + 16), except names ending EXAMPLE, containing CANARY, or the synthetic test seeds
//   blob    a base64 run of 100 or more characters (a key, certificate or token pasted in)
// Skips .git, node_modules, target, dist, dist-release, .worktrees, .agents, lockfiles and binary files.
// Usage: node scripts/scan-secrets.mjs [--root <dir>]
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const SKIP_DIRS = new Set(['.git', 'node_modules', 'target', 'dist', 'dist-release', '.worktrees', '.agents']);
const SKIP_FILES = new Set(['package-lock.json', 'Cargo.lock']);
// Synthetic seeds used by the canary and redaction tests (assembled from the same constant everywhere).
const SYNTHETIC = new Set(['AKIAABCDEFGHIJKLMNOP', 'ASIAABCDEFGHIJKLMNOP', 'ASIASTUBSTUBSTUB0000', 'AKIAHOUSEKEEPING1234']);
const BINARY = /\.(png|jpe?g|gif|ico|icns|webp|woff2?|ttf|zip|gz|exe|msi|dll|pdf)$/i;

export function scanText(text) {
  const out = [];
  text.split(/\r?\n/).forEach((line, i) => {
    const n = i + 1;
    if (/-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(line)) out.push({ line: n, cls: 'pem', detail: 'PEM private key header' });
    for (const m of line.matchAll(/\b(AKIA|ASIA)[A-Z0-9]{16}\b/g)) {
      if (!m[0].endsWith('EXAMPLE') && !m[0].includes('CANARY') && !SYNTHETIC.has(m[0])) out.push({ line: n, cls: 'key', detail: `access key ID shape ${m[1]}...` });
    }
    for (const m of line.matchAll(/[A-Za-z0-9+/]{100,}={0,2}/g)) {
      if (!/EXAMPLE|CANARY/.test(m[0])) out.push({ line: n, cls: 'blob', detail: 'base64-like run of 100 or more characters' });
    }
  });
  return out;
}

export function scan(root) {
  const findings = [];
  const walk = (dir) => {
    for (const name of readdirSync(dir)) {
      const full = join(dir, name);
      const st = statSync(full);
      if (st.isDirectory()) {
        if (!SKIP_DIRS.has(name)) walk(full);
      } else if (!SKIP_FILES.has(name) && !BINARY.test(name) && st.size < 2_000_000) {
        const text = readFileSync(full, 'utf8');
        if (text.includes('\0')) continue;
        for (const f of scanText(text)) findings.push({ file: relative(root, full).split('\\').join('/'), ...f });
      }
    }
  };
  walk(root);
  return findings;
}

function main() {
  const i = process.argv.indexOf('--root');
  const root = i >= 0 ? resolve(process.argv[i + 1]) : join(HERE, '..');
  const findings = scan(root);
  if (findings.length > 0) {
    process.stderr.write(findings.map((f) => `${f.cls.toUpperCase()}: ${f.detail} at ${f.file}:${f.line}\n`).join(''));
    process.exit(1);
  }
  process.stdout.write('scan-secrets: no findings\n');
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
