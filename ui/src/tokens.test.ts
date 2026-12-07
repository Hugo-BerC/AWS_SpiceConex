import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';

const read = (name: string): string => readFileSync(new URL(name, import.meta.url), 'utf8');
const stylesCss = read('./styles.css');
const tokensCss = read('./tokens.css');

// Design tokens (docs/design/ui-visual-design.md section 6): both OS themes define every colour,
// and each text and background pair that styles.css uses meets WCAG AA (4.5:1).
const [lightCss = '', darkCss = ''] = tokensCss.split('@media (prefers-color-scheme: dark)');

function parse(block: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const m of block.matchAll(/--([a-z0-9-]+):\s*(#[0-9a-f]{6});/g))
    out[m[1] ?? ''] = m[2] ?? '';
  return out;
}

function channel(v: number): number {
  const c = v / 255;
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}
function luminance(hex: string): number {
  const n = parseInt(hex.slice(1), 16);
  return (
    0.2126 * channel((n >> 16) & 255) + 0.7152 * channel((n >> 8) & 255) + 0.0722 * channel(n & 255)
  );
}
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return ((hi ?? 0) + 0.05) / ((lo ?? 0) + 0.05);
}

const light = parse(lightCss);
const dark = parse(darkCss);

// [foreground token, background token]
const PAIRS: [string, string][] = [
  ['text', 'bg'],
  ['text', 'surface'],
  ['text', 'surface-2'],
  ['muted', 'bg'],
  ['muted', 'surface'],
  ['muted', 'surface-2'],
  ['accent', 'surface'],
  ['accent', 'accent-soft'],
  ['accent-fg', 'accent'],
  ['ok', 'surface'],
  ['ok', 'ok-soft'],
  ['warn', 'surface'],
  ['warn', 'warn-soft'],
  ['bad', 'surface'],
  ['bad', 'bad-soft'],
  ['neutral', 'neutral-soft'],
  ['prod-fg', 'prod'],
  ['demo-fg', 'demo'],
  ['ro-fg', 'ro'],
  ['term-fg', 'term-bg'],
];

describe('colour tokens', () => {
  it('define the same colour tokens in the light and the dark scheme', () => {
    expect(Object.keys(light).length).toBeGreaterThan(20);
    expect(Object.keys(dark).sort()).toEqual(Object.keys(light).sort());
  });

  it.each(PAIRS)('%s on %s meets WCAG AA in both schemes', (fg, bg) => {
    for (const [name, theme] of [
      ['light', light],
      ['dark', dark],
    ] as const) {
      const ratio = contrast(theme[fg] ?? '#000000', theme[bg] ?? '#000000');
      expect(ratio, `${fg} on ${bg} (${name})`).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe('state glyphs', () => {
  it('every chip state has its own glyph, so colour is never the only signal', () => {
    const states = ['ready', 'not-ready', 'unknown', 'starting', 'failed'];
    const glyphs = new Set<string>();
    for (const s of states) {
      const m = new RegExp(
        `\\.chip\\[data-state='${s}'\\]::before\\s*\\{\\s*content:\\s*'([^']+)'`,
      ).exec(stylesCss);
      expect(m, `glyph rule for ${s}`).not.toBeNull();
      glyphs.add(m?.[1] ?? '');
    }
    expect(glyphs.size).toBe(states.length);
    // The default glyph (ended, unmanaged) is the open circle.
    expect(stylesCss).toMatch(/\.chip::before\s*\{\s*content:\s*'\\25CB'/);
  });

  it('generated glyphs carry an empty alt text so screen readers read only the text', () => {
    expect(stylesCss).toMatch(/content:\s*'\\25CF'\s*\/\s*''/);
  });

  it('keeps a forced-colors block and uses no remote resource', () => {
    expect(stylesCss).toContain('@media (forced-colors: active)');
    expect(stylesCss + tokensCss).not.toMatch(/url\(|@import|https?:/);
  });
});
