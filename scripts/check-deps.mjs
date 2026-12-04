// Dependency-rule check (ADR-0006). Reads `cargo metadata --no-deps` JSON.
// Usage: node scripts/check-deps.mjs [--metadata <file>]
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const ADAPTERS = ['aws', 'auth', 'exec', 'store'];
const CORE_FORBIDDEN = [/^aws-sdk-/, /^tauri($|-)/];

export function checkMetadata(metadata) {
  const members = new Set(metadata.packages.map((p) => p.name));
  const errors = [];
  for (const pkg of metadata.packages) {
    const deps = pkg.dependencies.map((d) => d.name);
    if (pkg.name === 'core') {
      for (const d of deps) {
        if (members.has(d)) errors.push(`core must not depend on workspace crate '${d}'`);
        if (CORE_FORBIDDEN.some((re) => re.test(d))) errors.push(`core must not depend on '${d}'`);
      }
    } else if (ADAPTERS.includes(pkg.name)) {
      for (const d of deps) {
        if (members.has(d) && d !== 'core') {
          errors.push(`adapter '${pkg.name}' must not depend on workspace crate '${d}'`);
        }
      }
    }
  }
  return errors;
}

function main() {
  const i = process.argv.indexOf('--metadata');
  const raw =
    i >= 0
      ? readFileSync(process.argv[i + 1], 'utf8')
      : execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], {
          encoding: 'utf8',
          maxBuffer: 64 * 1024 * 1024,
        });
  const errors = checkMetadata(JSON.parse(raw));
  if (errors.length > 0) {
    process.stderr.write(errors.map((e) => `FORBIDDEN EDGE: ${e}\n`).join(''));
    process.exit(1);
  }
  process.stdout.write('check-deps: dependency rule satisfied\n');
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) main();