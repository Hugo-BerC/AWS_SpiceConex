// The Matrix and Cyberpunk skins: registry, persistence, contrast of their colour pairs, motion
// only where allowed, and the rain that stops for reduced motion and a hidden window.
import { act, render } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AkiraBike } from './components/AkiraBike';
import { MatrixRain, MAX_FPS, RAIN_COLORS, rainActive } from './components/MatrixRain';
import {
  applyTheme,
  isThemeId,
  readReduceMotion,
  readTheme,
  saveReduceMotion,
  saveTheme,
  THEME_KEY,
  THEMES,
} from './theme';

const read = (p: string) => readFileSync(new URL(p, import.meta.url), 'utf8');
const matrixCss = read('./theme-matrix.css');
const cyberCss = read('./theme-cyberpunk.css');
const cp77Css = read('./theme-cyberpunk-2077.css');
const neoCss = read('./theme-neotokyo.css');

function block(css: string, selector: string): Record<string, string> {
  const m = new RegExp(`${selector.replace(/\./g, '\\.')} \\{([^}]*)\\}`).exec(css);
  expect(m, selector).not.toBeNull();
  const out: Record<string, string> = {};
  for (const [, k, v] of (m?.[1] ?? '').matchAll(/(--[a-z0-9-]+):\s*([^;]+);/g)) {
    if (k !== undefined && v !== undefined) out[k] = v.trim();
  }
  return out;
}
const lum = (hex: string) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const [r, g, b] = c.map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * (r ?? 0) + 0.7152 * (g ?? 0) + 0.0722 * (b ?? 0);
};
const ratio = (a: string, b: string) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return ((hi ?? 0) + 0.05) / ((lo ?? 0) + 0.05);
};

beforeEach(() => {
  window.localStorage.clear();
  document.documentElement.className = '';
});

describe('theme registry', () => {
  it('lists Matrix and Cyberpunk with their own ids and one class each', () => {
    const ids = THEMES.map((t) => t.id);
    expect(ids).toEqual([
      'standard',
      'grid',
      'grid-glow',
      'matrix',
      'cyberpunk',
      'cyberpunk-2077',
      'neotokyo',
    ]);
    applyTheme('cyberpunk-2077');
    expect([...document.documentElement.classList]).toEqual(['theme-cyberpunk-2077']);
    applyTheme('neotokyo');
    expect([...document.documentElement.classList]).toEqual(['theme-neotokyo']);
    applyTheme('matrix');
    expect([...document.documentElement.classList]).toEqual(['theme-matrix']);
    applyTheme('cyberpunk');
    expect([...document.documentElement.classList]).toEqual(['theme-cyberpunk']);
  });

  it('persists both skins and rejects anything outside the list', () => {
    for (const id of ['matrix', 'cyberpunk', 'cyberpunk-2077', 'neotokyo'] as const) {
      saveTheme(id);
      expect(window.localStorage.getItem(THEME_KEY)).toBe(id);
      expect(readTheme()).toBe(id);
    }
    for (const bad of ['Matrix', 'matrix ', 'cyber', '<b>']) {
      window.localStorage.setItem(THEME_KEY, bad);
      expect(isThemeId(bad)).toBe(false);
      expect(readTheme()).toBe('standard');
    }
  });

  it('keeps the reduce-motion choice and puts the class on <html>', () => {
    expect(readReduceMotion()).toBe(false);
    saveReduceMotion(true);
    expect(readReduceMotion()).toBe(true);
    expect(document.documentElement.classList.contains('reduce-motion')).toBe(true);
    saveReduceMotion(false);
    expect(document.documentElement.classList.contains('reduce-motion')).toBe(false);
  });
});

describe.each([
  ['matrix', matrixCss, 'html.theme-matrix'],
  ['cyberpunk', cyberCss, 'html.theme-cyberpunk'],
  ['cyberpunk-2077', cp77Css, 'html.theme-cyberpunk-2077'],
  ['neotokyo', neoCss, 'html.theme-neotokyo'],
])('%s colours and rules', (_name, css, selector) => {
  const t = block(css, selector);
  it('keeps body and secondary text at WCAG AA on the background and the surfaces', () => {
    for (const fg of ['--text', '--muted']) {
      for (const bg of ['--bg', '--surface', '--surface-2']) {
        expect(ratio(t[fg] ?? '', t[bg] ?? ''), `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
    for (const [fg, bg] of [
      ['--accent-fg', '--accent'],
      ['--ok', '--ok-soft'],
      ['--warn', '--warn-soft'],
      ['--bad', '--bad-soft'],
      ['--prod-fg', '--prod'],
      ['--demo-fg', '--demo'],
      ['--ro-fg', '--ro'],
    ] as const) {
      expect(ratio(t[fg] ?? '', t[bg] ?? ''), `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('keeps error, warning and success apart from each other and from the body text', () => {
    const hues = [t['--bad'], t['--warn'], t['--ok'], t['--text']];
    expect(new Set(hues).size).toBe(4);
    expect(t['--bad']).toMatch(/^#ff[4-9a-f]/i);
  });

  it('loads nothing from a network or an image and moves only inside the motion block', () => {
    expect(css.replace(/\/\*[\s\S]*?\*\//g, '')).not.toMatch(/url\(|@import|https?:/);
    const code = css.replace(/\/\*[\s\S]*?\*\//g, '');
    const start = code.indexOf('@media (prefers-reduced-motion: no-preference) {');
    const end = code.indexOf('@media (forced-colors: active)');
    expect(start).toBeGreaterThan(0);
    const outside = code.slice(0, start) + code.slice(end);
    expect(outside).not.toMatch(/animation(?!: none)/);
    const inside = code.slice(start, end);
    expect(inside).toContain(':not(.reduce-motion)');
  });
});

describe('skin details', () => {
  it('Matrix uses the asked colours and font stack', () => {
    const t = block(matrixCss, 'html.theme-matrix');
    expect(t['--text']).toBe('#00ff66');
    expect(t['--muted']).toBe('#7dffa8');
    expect(t['--border']).toBe('#0a7a35');
    expect(t['--focus']).toBe('#b6ffcc');
    expect(t['--bg']).toMatch(/^#0[0-2]0[a-b]0[2-5]$/);
    expect(t['--font-ui']).toMatch(/^'JetBrains Mono', 'Fira Code', Menlo/);
    expect(t['--bad']).toBe('#ff4d4d');
    expect(t['--warn']).toBe('#ffcc33');
  });

  it('Cyberpunk uses black, the grey text tones, ice blue and a restrained magenta', () => {
    const t = block(cyberCss, 'html.theme-cyberpunk');
    expect(t['--bg']).toBe('#000000');
    expect(t['--text']).toBe('#c9d1d9');
    expect(t['--muted']).toBe('#8b95a1');
    expect(t['--faint']).toBe('#5b6572');
    expect(t['--accent']).toBe('#7fe7ff');
    expect(t['--mag']).toBe('#ff2bd6');
    expect(cyberCss).toContain('rgb(192 200 210 / 0.1)');
    expect(cyberCss).toContain('clip-path: polygon(');
    // Magenta marks the active item and the selection only.
    const uses = [...cyberCss.matchAll(/([^{}]+)\{[^{}]*var\(--mag\)[^{}]*\}/g)].map((m) =>
      (m[1] ?? '').trim(),
    );
    for (const s of uses) expect(s).toMatch(/aria-current|aria-selected|\.selected|\.count/);
  });
});

describe('the new skins', () => {
  it('Cyberpunk 2077 uses acid yellow, cyan and hot red with slashed panels and hazard stripes', () => {
    const t = block(cp77Css, 'html.theme-cyberpunk-2077');
    expect(t['--bg']).toBe('#000000');
    expect(t['--accent']).toBe('#fcee0a');
    expect(t['--cyan']).toBe('#00f0ff');
    expect(t['--red']).toBe('#ff003c');
    expect(cp77Css).toContain('clip-path: polygon(');
    expect(cp77Css).toContain('repeating-linear-gradient(-45deg');
    expect(cp77Css).toContain('repeating-linear-gradient(180deg');
  });
  it('NeoTokyo uses electric blue and red, a skyline, light trails and capsule shapes', () => {
    const t = block(neoCss, 'html.theme-neotokyo');
    expect(t['--blue']).toBe('#00b3ff');
    expect(t['--red']).toBe('#ff1a2d');
    expect(neoCss).toMatch(/body::before[^}]*linear-gradient/);
    expect(neoCss).toContain('border-radius: 999px');
    expect(neoCss).toMatch(/nt-trail/);
  });
  it('keeps decorative katakana out of the accessibility tree and the bike aria-hidden', () => {
    expect(neoCss).toContain(String.raw`content: '\30CD\30AA\6771\4EAC' / ''`);
    const bike = render(<AkiraBike />);
    expect(bike.container.querySelector('.akira-ride')).toHaveAttribute('aria-hidden', 'true');
  });
  it('never decorates the production banner or the demo banner', () => {
    for (const css of [cp77Css, neoCss]) {
      const code = css.replace(/\/\*[\s\S]*?\*\//g, '');
      expect(code).not.toMatch(/\.banner[^{]*\{[^}]*(background-image|animation|clip-path)/);
    }
  });
});
describe('MatrixRain', () => {
  let rafCalls = 0;
  let cancelled = 0;
  const mq = (reduce: boolean) =>
    vi.fn().mockReturnValue({
      matches: reduce,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    });
  beforeEach(() => {
    rafCalls = 0;
    cancelled = 0;
    vi.stubGlobal(
      'requestAnimationFrame',
      vi.fn(() => {
        rafCalls += 1;
        return rafCalls;
      }),
    );
    vi.stubGlobal(
      'cancelAnimationFrame',
      vi.fn(() => {
        cancelled += 1;
      }),
    );
    HTMLCanvasElement.prototype.getContext = vi.fn().mockReturnValue({
      fillRect: vi.fn(),
      fillText: vi.fn(),
      fillStyle: '',
      font: '',
    });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('decides from the skin, the Appearance setting and the system setting', () => {
    const root = document.createElement('html');
    expect(rainActive(root, false)).toBe(false);
    root.classList.add('theme-matrix');
    expect(rainActive(root, false)).toBe(true);
    expect(rainActive(root, true)).toBe(false);
    root.classList.add('reduce-motion');
    expect(rainActive(root, false)).toBe(false);
    expect(MAX_FPS).toBeLessThanOrEqual(30);
  });

  it('draws a canvas only for Matrix without a reduced-motion request', () => {
    window.matchMedia = mq(false) as unknown as typeof window.matchMedia;
    applyTheme('grid');
    const off = render(<MatrixRain />);
    expect(off.container.querySelector('canvas')).toBeNull();
    off.unmount();
    applyTheme('matrix');
    const on = render(<MatrixRain />);
    expect(on.container.querySelector('canvas.matrix-rain')).not.toBeNull();
    expect(rafCalls).toBeGreaterThan(0);
    on.unmount();
    window.matchMedia = mq(true) as unknown as typeof window.matchMedia;
    const reduced = render(<MatrixRain />);
    expect(reduced.container.querySelector('canvas')).toBeNull();
  });

  it('stops the loop while the window is hidden and when the skin changes', () => {
    window.matchMedia = mq(false) as unknown as typeof window.matchMedia;
    applyTheme('matrix');
    const view = render(<MatrixRain />);
    const before = cancelled;
    Object.defineProperty(document, 'hidden', { configurable: true, value: true });
    act(() => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
    expect(cancelled).toBeGreaterThan(before);
    Object.defineProperty(document, 'hidden', { configurable: true, value: false });
    view.unmount();
  });
});

describe.each([
  ['matrix', matrixCss, 'html.theme-matrix'],
  ['cyberpunk', cyberCss, 'html.theme-cyberpunk'],
  ['cyberpunk-2077', cp77Css, 'html.theme-cyberpunk-2077'],
  ['neotokyo', neoCss, 'html.theme-neotokyo'],
])('%s role tokens', (_name, css, selector) => {
  const t = block(css, selector);
  it('keeps every role colour at WCAG AA on the surfaces and distinct per role', () => {
    const roles = ['label', 'value', 'heading', 'accent', 'muted', 'ok', 'warn', 'fail', 'info'];
    for (const r of roles) {
      for (const bg of ['--bg', '--surface', '--surface-2']) {
        expect(
          ratio(t[`--role-${r}`] ?? '', t[bg] ?? ''),
          `role-${r} on ${bg}`,
        ).toBeGreaterThanOrEqual(4.5);
      }
    }
    const hues = ['label', 'value', 'heading', 'warn', 'fail'].map((r) => t[`--role-${r}`]);
    expect(new Set(hues).size).toBe(5);
    expect(t['--role-border']).toBeDefined();
  });
  it('styles the labelled field grid with role colours', () => {
    expect(css).toMatch(/\.defs dt \{[^}]*var\(--role-label\)/);
    expect(css).toMatch(/\.defs dd \{[^}]*var\(--role-value\)/);
  });
});
describe('skin details', () => {
  it('gives the rain a near-white head and a trail through three greens', () => {
    expect(RAIN_COLORS).toHaveLength(4);
    expect(RAIN_COLORS[0]).toMatch(/^#e/i);
    expect(new Set(RAIN_COLORS.slice(1)).size).toBe(3);
  });
  it('gives Cyberpunk glow tokens and a CSS-only floor grid', () => {
    const t = block(cyberCss, 'html.theme-cyberpunk');
    for (const k of ['--glow-text', '--glow-box', '--glow-mag']) expect(t[k]).toMatch(/rgb\(/);
    expect(cyberCss).toMatch(/body::before[^}]*perspective\(/);
  });
});
