// Writes THIRD_PARTY_NOTICES: the repo LICENSE, then the Rust notices (cargo-about output file) and the
// npm production dependency licences read from ui/package-lock.json and ui/node_modules.
// Fails when a dependency has a licence outside the allow list (same list as deny.toml).
// Usage: node scripts/make-notices.mjs --rust <cargo-about-output.txt> --out <file> [--root <dir>]
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { npmProdPackages } from './npm-licenses.mjs';
export const ALLOWED = [
  'MIT', 'Apache-2.0', 'Apache-2.0 WITH LLVM-exception', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC',
  'Unicode-3.0', 'Unicode-DFS-2016', 'Zlib', 'CC0-1.0', 'MPL-2.0', '0BSD', 'BlueOak-1.0.0',
];
// A licence expression is allowed when every OR alternative group has at least one allowed id
// (AND terms must all be allowed). Parentheses are stripped; this is a conservative flat parse.
export function licenceAllowed(expr) {
  if (!expr || typeof expr !== 'string') return false;
  const alternatives = expr.replace(/[()]/g, ' ').split(/\s+OR\s+/);
  return alternatives.some((alt) =>
    alt.split(/\s+AND\s+/).every((id) => ALLOWED.includes(id.trim())),
  );
}
export function buildNotices({ license, rust, npm }) {
  const out = ['SpiceConex third-party notices', '', '== SpiceConex licence ==', license.trim(), '', '== Rust dependencies ==', rust.trim(), '', '== npm dependencies (production) =='];
  for (const p of npm) out.push('', `${p.name} ${p.version} (${p.license})`, p.licenseText ? p.licenseText.trim() : '(licence text not shipped in the package)');
  return out.join('\n') + '\n';
}
function main() {
  const args = process.argv.slice(2);
  const opt = (n) => (args.includes(n) ? args[args.indexOf(n) + 1] : undefined);
  const root = opt('--root') ?? join(dirname(fileURLToPath(import.meta.url)), '..');
  const rustFile = opt('--rust');
  const out = opt('--out');
  if (!rustFile || !out) {
    console.error('usage: make-notices.mjs --rust <file> --out <file> [--root <dir>]');
    process.exit(2);
  }
  const npm = npmProdPackages(join(root, 'ui'));
  const bad = npm.filter((p) => !licenceAllowed(p.license));
  if (bad.length) {
    for (const p of bad) console.error(`disallowed licence: ${p.name}@${p.version} (${p.license})`);
    process.exit(1);
  }
  const notices = buildNotices({ license: readFileSync(join(root, 'LICENSE'), 'utf8'), rust: readFileSync(rustFile, 'utf8'), npm });
  if (!existsSync(dirname(out))) console.error(`output directory missing: ${dirname(out)}`);
  writeFileSync(out, notices);
  console.log(`notices written: ${npm.length} npm packages`);
}
if (fileURLToPath(import.meta.url) === process.argv[1]) main();
