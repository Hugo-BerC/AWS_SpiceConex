// SHA256SUMS writer and verifier. Usage:
//   node scripts/make-checksums.mjs <dir>            writes <dir>/SHA256SUMS (every other file, sorted)
//   node scripts/make-checksums.mjs --verify <dir>   recomputes; fails on a changed, missing or extra file
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
const SUMS = 'SHA256SUMS';
const sha256 = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');
const listFiles = (dir) =>
  readdirSync(dir)
    .filter((n) => n !== SUMS && statSync(join(dir, n)).isFile())
    .sort();
export function writeChecksums(dir) {
  const lines = listFiles(dir).map((n) => `${sha256(join(dir, n))}  ${n}`);
  writeFileSync(join(dir, SUMS), lines.join('\n') + '\n');
  return lines.length;
}
// Returns an array of error strings (empty when the directory matches SHA256SUMS exactly).
export function verifyChecksums(dir) {
  let text;
  try {
    text = readFileSync(join(dir, SUMS), 'utf8');
  } catch {
    return [`${SUMS} not found in directory`];
  }
  const errors = [];
  const listed = new Map();
  for (const line of text.split('\n').filter(Boolean)) {
    const m = line.match(/^([0-9a-f]{64})  (.+)$/);
    if (!m) errors.push(`malformed line: ${line}`);
    else listed.set(m[2], m[1]);
  }
  const present = listFiles(dir);
  for (const [name, hash] of listed) {
    if (!present.includes(name)) errors.push(`missing file: ${name}`);
    else if (sha256(join(dir, name)) !== hash) errors.push(`checksum mismatch: ${name}`);
  }
  for (const name of present) if (!listed.has(name)) errors.push(`extra file not in ${SUMS}: ${name}`);
  return errors;
}
function main() {
  const args = process.argv.slice(2);
  const verify = args[0] === '--verify';
  const dir = verify ? args[1] : args[0];
  if (!dir) {
    console.error('usage: make-checksums.mjs [--verify] <dir>');
    process.exit(2);
  }
  if (verify) {
    const errors = verifyChecksums(dir);
    for (const e of errors) console.error(e);
    if (errors.length) process.exit(1);
    console.log(`${SUMS} verified`);
  } else {
    console.log(`${SUMS}: ${writeChecksums(dir)} files`);
  }
}
if (fileURLToPath(import.meta.url) === process.argv[1]) main();
