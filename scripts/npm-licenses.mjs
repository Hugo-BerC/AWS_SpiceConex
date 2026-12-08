// Lists production npm dependencies of ui/ (transitive closure from package.json "dependencies" using
// package-lock.json) with the licence field and licence text from node_modules. Dependency-free.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
function licenceOf(pkg) {
  if (typeof pkg.license === 'string') return pkg.license;
  if (pkg.license && pkg.license.type) return pkg.license.type;
  if (Array.isArray(pkg.licenses)) return pkg.licenses.map((l) => l.type).join(' OR ');
  return null;
}
function licenceText(dir) {
  if (!existsSync(dir)) return '';
  const f = readdirSync(dir).find((n) => /^(licen[sc]e|copying)([._-]|$)/i.test(n));
  return f ? readFileSync(join(dir, f), 'utf8') : '';
}
// uiDir: the directory holding package.json, package-lock.json and node_modules.
export function npmProdPackages(uiDir) {
  const lock = JSON.parse(readFileSync(join(uiDir, 'package-lock.json'), 'utf8')).packages;
  const root = JSON.parse(readFileSync(join(uiDir, 'package.json'), 'utf8'));
  const seen = new Map();
  const visit = (name, fromKey) => {
    // Resolve like node: nested node_modules of the requirer first, then each parent, then the top level.
    let cur = fromKey;
    for (;;) {
      const key = cur ? `${cur}/node_modules/${name}` : `node_modules/${name}`;
      if (lock[key]) {
        if (seen.has(key)) return;
        seen.set(key, lock[key]);
        const deps = { ...lock[key].dependencies, ...lock[key].optionalDependencies };
        for (const d of Object.keys(deps)) visit(d, key);
        return;
      }
      if (!cur) return; // optional dependency not installed on this platform
      const i = cur.lastIndexOf('/node_modules/');
      cur = i < 0 ? '' : cur.slice(0, i);
    }
  };
  for (const d of Object.keys(root.dependencies ?? {})) visit(d, '');
  const result = [];
  for (const [key, entry] of seen) {
    const dir = join(uiDir, key);
    const manifest = existsSync(join(dir, 'package.json')) ? JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')) : {};
    result.push({
      name: key.replace(/^.*node_modules\//, ''),
      version: entry.version,
      license: entry.license ?? licenceOf(manifest),
      licenseText: licenceText(dir),
    });
  }
  return result.sort((a, b) => a.name.localeCompare(b.name));
}
