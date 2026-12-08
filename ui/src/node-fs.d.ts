// Test-only: the two stylesheet tests read the CSS files with node:fs. The app never imports it.
declare module 'node:fs' {
  export function readFileSync(path: URL, encoding: 'utf8'): string;
}
