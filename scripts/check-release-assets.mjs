// Verifies a release asset directory (M7): an installer for the OS, a verifying SHA256SUMS, CycloneDX SBOM
// JSON listing `tauri` and `aws-sdk-ssm`, a non-empty THIRD_PARTY_NOTICES, UNSIGNED labelling unless a
// SIGNED marker file exists, and RELEASE_NOTES_UNSIGNED.txt when unsigned.
// Usage: node scripts/check-release-assets.mjs <dir> [--os windows|macos|linux]
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { verifyChecksums } from './make-checksums.mjs';
export const INSTALLER_EXT = {
  windows: ['.exe', '.msi'],
  macos: ['.dmg'],
  linux: ['.deb', '.rpm', '.appimage'],
};
export const REQUIRED_COMPONENTS = ['tauri', 'aws-sdk-ssm'];
export const SIGNED_MARKER = 'SIGNED';
export const UNSIGNED_NOTES = 'RELEASE_NOTES_UNSIGNED.txt';
const currentOs = () => ({ win32: 'windows', darwin: 'macos', linux: 'linux' })[process.platform] ?? process.platform;
// Returns an array of error strings (empty when the directory passes).
export function checkAssets(dir, os = currentOs()) {
  const errors = [];
  const names = readdirSync(dir).filter((n) => statSync(join(dir, n)).isFile());
  const exts = INSTALLER_EXT[os];
  if (!exts) return [`unknown os: ${os}`];
  const installers = names.filter((n) => exts.includes(n.slice(n.lastIndexOf('.')).toLowerCase()));
  if (installers.length === 0) errors.push(`no installer (${exts.join(', ')}) for ${os}`);
  errors.push(...verifyChecksums(dir));
  const signed = names.includes(SIGNED_MARKER);
  if (!signed) {
    for (const n of installers) if (!n.includes('UNSIGNED')) errors.push(`unsigned installer name lacks UNSIGNED: ${n}`);
    if (!names.includes(UNSIGNED_NOTES)) errors.push(`${UNSIGNED_NOTES} missing for an unsigned build`);
  }
  const boms = names.filter((n) => /\.(cdx|bom)?\.?json$/i.test(n) && /(sbom|bom)/i.test(n));
  const components = new Set();
  let validBom = false;
  for (const n of boms) {
    try {
      const j = JSON.parse(readFileSync(join(dir, n), 'utf8'));
      if (j.bomFormat !== 'CycloneDX') continue;
      validBom = true;
      for (const c of j.components ?? []) components.add(c.name);
    } catch {
      errors.push(`SBOM is not valid JSON: ${n}`);
    }
  }
  if (!validBom) errors.push('no CycloneDX SBOM (bomFormat CycloneDX) found');
  else for (const c of REQUIRED_COMPONENTS) if (!components.has(c)) errors.push(`SBOM does not list component ${c}`);
  const notices = names.includes('THIRD_PARTY_NOTICES') ? readFileSync(join(dir, 'THIRD_PARTY_NOTICES'), 'utf8').trim() : '';
  if (!notices) errors.push('THIRD_PARTY_NOTICES missing or empty');
  return errors;
}
function main() {
  const args = process.argv.slice(2);
  const dir = args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--os');
  if (!dir) {
    console.error('usage: check-release-assets.mjs <dir> [--os <os>]');
    process.exit(2);
  }
  const os = args.includes('--os') ? args[args.indexOf('--os') + 1] : undefined;
  const errors = checkAssets(dir, os);
  for (const e of errors) console.error(e);
  if (errors.length) process.exit(1);
  console.log('release assets verified');
}
if (fileURLToPath(import.meta.url) === process.argv[1]) main();
