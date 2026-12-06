// Fails when the preflight code references anything that could download or install software
// (docs/07-mvp.md criterion 11, spec preflight 1.4). A file that does not exist yet is skipped.
// Usage: node scripts/scan-preflight-no-download.mjs [--root <dir>]
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
export const FILES = [
  'crates/core/src/services/preflight.rs',
  'crates/core/src/domain/preflight.rs',
  'crates/exec/src/tool_probe.rs',
];
const FORBIDDEN = /reqwest|hyper|TcpStream|curl|wget|msiexec|Invoke-WebRequest|installer/i;
export function scan(root, files = FILES) {
  const findings = [];
  for (const rel of files) {
    const full = join(root, rel);
    if (!existsSync(full)) continue;
    readFileSync(full, 'utf8')
      .split(/\r?\n/)
      .forEach((line, i) => {
        const m = line.match(FORBIDDEN);
        if (m) findings.push({ file: rel, line: i + 1, term: m[0] });
      });
  }
  return findings;
}
function main() {
  const i = process.argv.indexOf('--root');
  const root = i >= 0 ? process.argv[i + 1] : join(dirname(fileURLToPath(import.meta.url)), '..');
  const findings = scan(root);
  if (findings.length > 0) {
    process.stderr.write(findings.map((f) => `DOWNLOAD/INSTALL REFERENCE: ${f.term} in ${f.file}:${f.line}\n`).join(''));
    process.exit(1);
  }
  process.stdout.write('scan-preflight-no-download: no download or installer references\n');
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) main();
