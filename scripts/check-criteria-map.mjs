// Checks docs/reviews/m5-criteria-map.md against the repository. Pure Node, no dependency.
// Usage: node scripts/check-criteria-map.mjs [--final] [--root <dir>]
// Rows (first cell is the key `mvp/N` or `<spec>/<id>`):
//   | key | criterion | test file | test names separated by ; | level | status |
// Status: `covered` | `new test (layer X)` | `blocked by manual checklist (<file>.md: <heading text>)` | `out of M5, M7`.
// `covered` and `new test` rows with a named test must point at an existing file that contains every name.
// Without --final a `new test` row may still have `-` as file. With --final it must be resolved.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const MAP = join('docs', 'reviews', 'm5-criteria-map.md');
const BLOCKED = /^blocked by manual checklist \((\S+\.md): ([^)]+)\)$/;
const NEW_TEST = /^new test \(layer [A-F]\)$/;

function cells(line) {
  return line.trim().replace(/^\||\|$/g, '').split('|').map((c) => c.trim().replace(/^`|`$/g, '').trim());
}

export function parseRows(text) {
  const rows = [];
  for (const [i, line] of text.replace(/\r\n/g, '\n').split('\n').entries()) {
    if (!line.trimStart().startsWith('|')) continue;
    const c = cells(line);
    if (!/^[a-z0-9-]+\/[0-9.]+$/.test(c[0] ?? '')) continue;
    rows.push({ line: i + 1, key: c[0], file: c[2] ?? '', names: c[3] ?? '', status: (c[5] ?? '').replace(/`/g, '') , cellCount: c.length });
  }
  return rows;
}

export function expectedKeys(root) {
  const keys = new Set();
  for (let n = 1; n <= 16; n++) keys.add(`mvp/${n}`);
  const specs = join(root, '.kiro', 'specs');
  if (!existsSync(specs)) return keys;
  for (const d of readdirSync(specs, { withFileTypes: true })) {
    const f = join(specs, d.name, 'requirements.md');
    if (!d.isDirectory() || !existsSync(f)) continue;
    for (const line of readFileSync(f, 'utf8').split('\n')) {
      const m = /^\*\*(\d+\.\d+)\*\*/.exec(line);
      if (m) keys.add(`${d.name}/${m[1]}`);
    }
  }
  return keys;
}

export function checkMap(root, mapText, { final = false } = {}) {
  const errors = [];
  const rows = parseRows(mapText);
  const seen = new Set();
  for (const r of rows) {
    const at = `${MAP}:${r.line} ${r.key}`;
    seen.add(r.key);
    if (r.cellCount !== 6) errors.push(`${at}: expected 6 cells, found ${r.cellCount}`);
    const unresolved = r.file === '-' || r.names === '-' || r.file === '' || r.names === '';
    if (r.status === '') {
      errors.push(`${at}: no status`);
    } else if (r.status === 'out of M5, M7') {
      continue;
    } else if (BLOCKED.test(r.status)) {
      const [, file, heading] = BLOCKED.exec(r.status);
      const p = join(root, 'docs', 'release', file);
      if (!existsSync(p)) errors.push(`${at}: checklist ${file} does not exist`);
      else {
        const found = readFileSync(p, 'utf8').split('\n').some((l) => l.startsWith('#') && l.includes(heading));
        if (!found) errors.push(`${at}: checklist ${file} has no heading containing "${heading}"`);
      }
    } else if (r.status === 'covered' || NEW_TEST.test(r.status)) {
      if (r.status === 'covered' && unresolved) errors.push(`${at}: covered row names no test`);
      if (r.status !== 'covered' && unresolved && final) errors.push(`${at}: new test still unresolved (--final)`);
    } else {
      errors.push(`${at}: unknown status "${r.status}"`);
    }
    if (!unresolved) {
      const p = join(root, r.file);
      if (!existsSync(p)) errors.push(`${at}: test file ${r.file} does not exist`);
      else {
        const body = readFileSync(p, 'utf8');
        for (const name of r.names.split(';').map((n) => n.trim()).filter(Boolean)) {
          if (!body.includes(name)) errors.push(`${at}: ${r.file} does not contain "${name}"`);
        }
      }
    }
  }
  const expected = expectedKeys(root);
  for (const k of expected) if (!seen.has(k)) errors.push(`${MAP}: criterion ${k} is missing`);
  for (const k of seen) if (!expected.has(k)) errors.push(`${MAP}: row ${k} matches no criterion`);
  return errors;
}

function main() {
  const args = process.argv.slice(2);
  const ri = args.indexOf('--root');
  const root = ri >= 0 ? args[ri + 1] : join(dirname(fileURLToPath(import.meta.url)), '..');
  const final = args.includes('--final');
  const p = join(root, MAP);
  if (!existsSync(p)) {
    process.stderr.write(`${MAP} not found\n`);
    process.exit(1);
  }
  const text = readFileSync(p, 'utf8');
  const errors = checkMap(root, text, { final });
  if (errors.length > 0) {
    process.stderr.write(`${errors.join('\n')}\n`);
    process.exit(1);
  }
  const rows = parseRows(text);
  const open = rows.filter((r) => /^new test/.test(r.status) && (r.file === '-' || r.names === '-'));
  process.stdout.write(`criteria map ok: ${rows.length} rows, ${new Set(rows.map((r) => r.key)).size} criteria${final ? ' (final)' : ''}\n`);
  for (const r of open) process.stdout.write(`open gap: ${r.key} ${r.status}\n`);
}
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
