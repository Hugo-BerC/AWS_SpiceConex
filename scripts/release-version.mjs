// Checks that the app version agrees in crates/app/Cargo.toml, crates/app/tauri.conf.json and ui/package.json
// (docs/16 section 7). With --label prints SpiceConex_<version>_<os>_<arch>[_UNSIGNED].
// Usage: node scripts/release-version.mjs [--label] [--signed] [--root <dir>] [--os <os>] [--arch <arch>]
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const OS = { win32: 'windows', darwin: 'macos', linux: 'linux' };
const ARCH = { x64: 'x64', arm64: 'arm64' };
export function readVersions(root) {
  const cargo = readFileSync(join(root, 'crates/app/Cargo.toml'), 'utf8');
  const pkg = cargo.match(/^\[package\][^[]*?^version\s*=\s*"([^"]+)"/ms);
  return {
    'crates/app/Cargo.toml': pkg ? pkg[1] : null,
    'crates/app/tauri.conf.json': JSON.parse(readFileSync(join(root, 'crates/app/tauri.conf.json'), 'utf8')).version ?? null,
    'ui/package.json': JSON.parse(readFileSync(join(root, 'ui/package.json'), 'utf8')).version ?? null,
  };
}
// Returns { version, errors }.
export function checkVersions(versions) {
  const errors = [];
  const values = Object.values(versions);
  for (const [file, v] of Object.entries(versions)) {
    if (!v || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(v)) errors.push(`${file}: missing or not a semantic version (${v})`);
  }
  if (new Set(values).size > 1) {
    errors.push(`version mismatch: ${Object.entries(versions).map(([f, v]) => `${f}=${v}`).join(', ')}`);
  }
  return { version: values[0], errors };
}
export function label(version, { os, arch, signed }) {
  return `SpiceConex_${version}_${os}_${arch}${signed ? '' : '_UNSIGNED'}`;
}
function main() {
  const args = process.argv.slice(2);
  const opt = (n) => (args.includes(n) ? args[args.indexOf(n) + 1] : undefined);
  const root = opt('--root') ?? join(dirname(fileURLToPath(import.meta.url)), '..');
  const { version, errors } = checkVersions(readVersions(root));
  if (errors.length) {
    for (const e of errors) console.error(e);
    process.exit(1);
  }
  if (args.includes('--label')) {
    const os = opt('--os') ?? OS[process.platform] ?? process.platform;
    const arch = opt('--arch') ?? ARCH[process.arch] ?? process.arch;
    console.log(label(version, { os, arch, signed: args.includes('--signed') }));
  } else {
    console.log(version);
  }
}
if (fileURLToPath(import.meta.url) === process.argv[1]) main();
