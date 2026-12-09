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

// Themes (docs/design/ui-themes.md section 2.1). Grid and Grid Glow define their own full colour set.
const themesCss = read('./themes.css');
function themeBlock(selector: string): Record<string, string> {
  const m = new RegExp(`${selector.replace(/\./g, '\\.')} \\{([^}]*)\\}`).exec(themesCss);
  expect(m, `token block ${selector}`).not.toBeNull();
  return parse(m?.[1] ?? '');
}
const THEME_PAIRS: [string, string][] = [
  ...PAIRS,
  ['mag', 'surface'],
  ['mag', 'bg'],
  ['mag-fg', 'mag'], // primary button text on the magenta fill
  ['text', 'surface'], // outlined button text on its dark surface
];
const NON_TEXT: [string, string][] = [
  ['border-strong', 'surface'],
  ['border-strong', 'surface-2'],
  ['border-strong', 'bg'],
  ['accent', 'surface'], // focus ring
];
describe.each(['html.theme-grid', 'html.theme-grid-glow'])('%s tokens', (selector) => {
  const t = themeBlock(selector);
  it('defines every colour token of the base scheme', () => {
    for (const k of Object.keys(light)) expect(t[k], `${k} defined`).toBeDefined();
  });
  it.each(THEME_PAIRS)('%s on %s meets WCAG AA', (fg, bg) => {
    expect(
      contrast(t[fg] ?? '#000000', t[bg] ?? '#000000'),
      `${fg} on ${bg}`,
    ).toBeGreaterThanOrEqual(4.5);
  });
  it.each(NON_TEXT)('%s on %s meets 3:1 for controls and focus', (fg, bg) => {
    expect(
      contrast(t[fg] ?? '#000000', t[bg] ?? '#000000'),
      `${fg} on ${bg}`,
    ).toBeGreaterThanOrEqual(3);
  });
  it('keeps the safety banner colours identical to Standard (white text on solid fills)', () => {
    expect(t['prod']).toBe('#b3202e');
    expect(t['demo']).toBe('#1f5a8c');
    expect(t['ro']).toBe('#3d4b5c');
  });
});
describe('Standard control borders', () => {
  it.each(['border-strong'])('%s meets 3:1 on surface and surface-2 in both schemes', (fg) => {
    for (const theme of [light, dark])
      for (const bg of ['surface', 'surface-2'])
        expect(contrast(theme[fg] ?? '#000', theme[bg] ?? '#000')).toBeGreaterThanOrEqual(3);
  });
});
describe('theme CSS safety rules', () => {
  const noPref = /@media \(prefers-reduced-motion: no-preference\) \{/.exec(themesCss);
  const start = noPref?.index ?? -1;
  // The no-preference block ends at the forced-colors block that follows it.
  const end = themesCss.indexOf('@media (forced-colors: active)');
  const outside = themesCss.slice(0, start);
  it('puts every animation and transition inside the no-preference block', () => {
    expect(start).toBeGreaterThan(0);
    expect(end).toBeGreaterThan(start);
    expect(outside).not.toMatch(/\banimation\s*:/);
    expect(outside).not.toMatch(/\btransition\s*:/);
    expect(outside).not.toMatch(/@keyframes/);
  });
  it('loops no faster than once per 2.4 s (no flashing) and the dialog entry runs once', () => {
    const loops = [...themesCss.matchAll(/animation:\s*[a-z-]+\s+([0-9.]+)(m?s)[^;]*infinite/g)];
    expect(loops.length).toBeGreaterThan(0);
    for (const m of loops) {
      const sec = Number(m[1]) / (m[2] === 'ms' ? 1000 : 1);
      expect(sec).toBeGreaterThanOrEqual(2.4);
    }
    expect(themesCss).toMatch(/dialog-in 120ms ease-out 1;/);
  });
  it('never animates or transitions the red production cues', () => {
    expect(themesCss).toMatch(
      /\.banner\.production,\s*html\.theme-grid-glow \.context-bar\.production-frame[^{]*\{\s*animation: none;\s*transition: none;/,
    );
  });
  it('red glow is true red and outside the box', () => {
    expect(themesCss).toContain('rgb(255 40 40 / 0.55)');
    expect(themesCss).toMatch(
      /\.banner\.production \{\s*box-shadow: 0 6px 12px -4px rgb\(255 40 40/,
    );
  });
  it('does not hide, fade or texture the banners or the context bar', () => {
    const rules = [...themesCss.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
    for (const [, sel = '', body = ''] of rules) {
      if (!/\.banner|\.context-bar(?!::after)|\.context-facts(?!::before)/.test(sel)) continue;
      expect(body, sel).not.toMatch(
        /display:\s*none|visibility|opacity|clip-path|background-image/,
      );
    }
  });
  it('turns the blue and magenta neon off in a production context', () => {
    expect(themesCss).toMatch(/\.app\.is-production \{[^}]*--edge: none;[^}]*--btn-glow: none;/);
  });
  it('removes glow and texture under forced colours and uses no remote resource', () => {
    expect(themesCss).toMatch(/forced-colors: active[\s\S]*box-shadow: none !important/);
    expect(themesCss).not.toMatch(/url\(|@import|https?:/);
  });
});
describe('disabled buttons', () => {
  // Readable and clearly disabled: muted label on surface-2 at 3:1 or more, a dashed border at 3:1
  // or more, no glow, no opacity fade (docs/design/ui-themes.md, "clearly distinct, not hidden").
  const schemes: [string, Record<string, string>][] = [
    ['standard light', light],
    ['standard dark', dark],
    ['grid', themeBlock('html.theme-grid')],
    ['grid-glow', themeBlock('html.theme-grid-glow')],
  ];
  it.each(schemes)('%s: label and dashed border meet 3:1 on the disabled fill', (_name, t) => {
    const fill = t['surface-2'] ?? '#000000';
    expect(contrast(t['muted'] ?? '#000000', fill), 'label').toBeGreaterThanOrEqual(3);
    expect(contrast(t['border-strong'] ?? '#000000', fill), 'border').toBeGreaterThanOrEqual(3);
  });
  it('uses those tokens, a dashed border and no glow, in Standard and in the Grid themes', () => {
    const rule = (css: string, sel: RegExp): string => {
      const m = new RegExp(`${sel.source}[^{]*\\{([^}]*)\\}`).exec(css);
      expect(m, sel.source).not.toBeNull();
      return m?.[1] ?? '';
    };
    for (const body of [
      rule(stylesCss, /\nbutton:not\(\.link\):disabled/),
      rule(themesCss, /html\.theme-grid button:not\(\.link\):disabled/),
    ]) {
      expect(body).toMatch(/border: 1px dashed var\(--border-strong\);/);
      expect(body).toMatch(/background: var\(--surface-2\);/);
      expect(body).toMatch(/color: var\(--muted\);/);
      expect(body).toMatch(/box-shadow: none;/);
      expect(body).not.toMatch(/opacity/);
    }
  });
});

// Run Command classes (spec run-command 10.5): each new text and background pair is one the
// contrast test above already checks in every scheme, so a theme change cannot lose contrast.
describe('Commands classes', () => {
  const rule = (selector: string): string => {
    const text = stylesCss.replace(/\r\n/g, '\n');
    const start = text.indexOf(`${selector} {`);
    expect(start, `rule ${selector}`).toBeGreaterThanOrEqual(0);
    return text.slice(start, text.indexOf('}', start));
  };
  it.each([
    ['.warnbox', 'warn', 'warn-soft'],
    ['.commands .error', 'bad', 'bad-soft'],
    ['.script-box,\n.output-box', 'term-fg', 'term-bg'],
    ['.exec-mode-note', 'muted', null],
  ] as const)('%s uses a covered pair', (selector, fg, bg) => {
    const css = rule(selector);
    expect(css).toContain(`color: var(--${fg})`);
    if (bg !== null) {
      expect(css).toContain(`background: var(--${bg})`);
      expect(PAIRS.some(([f, b]) => f === fg && b === bg)).toBe(true);
    } else {
      expect(PAIRS.some(([f]) => f === fg)).toBe(true);
    }
  });
  it('the production edge of the review and the monitor uses the production token', () => {
    expect(rule('.review.production,\n.monitor.production')).toContain('var(--prod)');
    expect(PAIRS.some(([f, b]) => f === 'prod-fg' && b === 'prod')).toBe(true);
  });
});
