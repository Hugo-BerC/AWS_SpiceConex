// Dependency-rule check (ADR-0006). Reads `cargo metadata --no-deps` JSON.
// Usage: node scripts/check-deps.mjs [--metadata <file>]
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ADAPTERS = ['aws', 'auth', 'exec', 'store'];
const CORE_FORBIDDEN = [/^aws-sdk-/, /^tauri($|-)/];

// Source-level bans for crates/core/src (ADR-0006, B25). Line comments are ignored.
const CORE_SOURCE_BANS = [/\btokio::process\b/, /\bstd::fs\b/, /\bstd::process\b/, /\baws_sdk_/, /\btauri\b/];

export function scanSource(text, file) {
  const errors = [];
  text.split('\n').forEach((line, i) => {
    const code = line.replace(/\/\/.*$/, '');
    for (const re of CORE_SOURCE_BANS) {
      if (re.test(code)) errors.push(`core source ban: ${file}:${i + 1} uses ${re.source}`);
    }
  });
  return errors;
}

export function scanCoreSources(dir) {
  const errors = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, entry.name);
    if (entry.isDirectory()) errors.push(...scanCoreSources(p));
    else if (entry.name.endsWith('.rs')) errors.push(...scanSource(readFileSync(p, 'utf8'), p));
  }
  return errors;
}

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
  if (!process.argv.includes('--no-source-scan')) {
    const root = join(dirname(fileURLToPath(import.meta.url)), '..');
    errors.push(...scanCoreSources(join(root, 'crates', 'core', 'src')));
  }
  if (errors.length > 0) {
    process.stderr.write(errors.map((e) => `FORBIDDEN EDGE: ${e}\n`).join(''));
    process.exit(1);
  }
  process.stdout.write('check-deps: dependency rule and core source scan satisfied\n');
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) main();
