// Stages installers from the Tauri bundle directory into a release directory with the label
// SpiceConex_<version>_<os>_<arch>[_UNSIGNED].<ext>, and writes RELEASE_NOTES_UNSIGNED.txt (or the SIGNED
// marker with --signed). Usage: node scripts/stage-release.mjs --bundle <dir> --out <dir> [--signed]
import { copyFileSync, mkdirSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkVersions, label, readVersions } from './release-version.mjs';
import { INSTALLER_EXT, SIGNED_MARKER, UNSIGNED_NOTES } from './check-release-assets.mjs';
export const UNSIGNED_TEXT =
  'These installers are UNSIGNED development builds. They are not a release candidate and must not be\n' +
  'distributed as a release. Operating systems may warn or refuse to run them. Verify them with SHA256SUMS.\n';
function walk(dir) {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}
export function stage({ bundleDir, outDir, os, arch, version, signed }) {
  const exts = INSTALLER_EXT[os];
  const found = walk(bundleDir).filter((p) => exts.includes(extname(p).toLowerCase()));
  mkdirSync(outDir, { recursive: true });
  const base = label(version, { os, arch, signed });
  const out = [];
  for (const p of found) {
    const ext = extname(p);
    // Keep distinguishing suffixes such as the msi/exe difference through the extension only.
    const name = `${base}${ext}`;
    copyFileSync(p, join(outDir, name));
    out.push(name);
  }
  writeFileSync(join(outDir, signed ? SIGNED_MARKER : UNSIGNED_NOTES), signed ? 'signed by the release environment\n' : UNSIGNED_TEXT);
  return out;
}
function main() {
  const args = process.argv.slice(2);
  const opt = (n) => (args.includes(n) ? args[args.indexOf(n) + 1] : undefined);
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const { version, errors } = checkVersions(readVersions(root));
  if (errors.length || !opt('--bundle') || !opt('--out')) {
    for (const e of errors) console.error(e);
    console.error('usage: stage-release.mjs --bundle <dir> --out <dir> [--signed]');
    process.exit(2);
  }
  const os = { win32: 'windows', darwin: 'macos', linux: 'linux' }[process.platform];
  const arch = { x64: 'x64', arm64: 'arm64' }[process.arch] ?? process.arch;
  const names = stage({ bundleDir: opt('--bundle'), outDir: opt('--out'), os, arch, version, signed: args.includes('--signed') });
  if (names.length === 0) {
    console.error('no installer found in the bundle directory');
    process.exit(1);
  }
  console.log(`staged: ${names.join(', ')}`);
}
if (fileURLToPath(import.meta.url) === process.argv[1]) main();
