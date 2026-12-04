// Fails when test sources reference AWS endpoints that are not allow-listed (docs/07-mvp.md criterion 14).
// Usage: node scripts/scan-aws-endpoints.mjs [--root <dir>] [--allowlist <file>]
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const SKIP_DIRS = new Set(['node_modules', 'target', 'dist', '.git', '.worktrees', '.agents']);
const EXTENSIONS = new Set(['.rs', '.ts', '.tsx', '.mjs', '.js', '.json', '.toml']);
const ENDPOINT_RE = /https?:\/\/[a-z0-9.-]*\.amazonaws\.com[^\s"'`)]*/gi;
const SELF = new Set(['scan-aws-endpoints.mjs', 'scan-aws-endpoints.test.mjs', 'aws-endpoint-allowlist.json']);

function* walk(dir) {
  for (const name of readdirSync(dir)) {
    if (SKIP_DIRS.has(name)) continue;
    const full = join(dir, name);
    const st = statSync(full);
    if (st.isDirectory()) yield* walk(full);
    else if (EXTENSIONS.has(name.slice(name.lastIndexOf('.')))) yield full;
  }
}

export function scan(root, allowlist) {
  const allowed = new Set(allowlist.allowedUrls ?? []);
  const findings = [];
  for (const file of walk(root)) {
    if (SELF.has(file.split(/[\\/]/).pop())) continue;
    const text = readFileSync(file, 'utf8');
    for (const m of text.matchAll(ENDPOINT_RE)) {
      if (!allowed.has(m[0])) findings.push({ file: relative(root, file), url: m[0] });
    }
  }
  return findings;
}

function main() {
  const arg = (flag, dflt) => {
    const i = process.argv.indexOf(flag);
    return i >= 0 ? process.argv[i + 1] : dflt;
  };
  const here = dirname(fileURLToPath(import.meta.url));
  const root = arg('--root', join(here, '..'));
  const allowlist = JSON.parse(readFileSync(arg('--allowlist', join(here, 'aws-endpoint-allowlist.json')), 'utf8'));
  const findings = scan(root, allowlist);
  if (findings.length > 0) {
    process.stderr.write(findings.map((f) => `NON-ALLOWLISTED AWS ENDPOINT: ${f.url} in ${f.file}\n`).join(''));
    process.exit(1);
  }
  process.stdout.write('scan-aws-endpoints: no non-allowlisted AWS endpoints\n');
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) main();