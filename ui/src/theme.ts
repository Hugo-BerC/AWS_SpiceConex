/** Theme choice (docs/design/ui-themes.md section 3, decision B). Display data only, kept in
 * localStorage under one key. The stored value is untrusted: it must be one of the closed ids below,
 * and it is mapped to a CSS class from a constant table, never used as markup, a path or a selector. */
export const THEME_KEY = 'spiceconex.theme';
export const THEMES = [
  {
    id: 'standard',
    label: 'Standard',
    hint: 'Sober console, follows the system light or dark setting',
  },
  { id: 'grid', label: 'Grid', hint: 'Dark HUD look: colour, type and frames, no motion' },
  { id: 'grid-glow', label: 'Grid Glow', hint: 'Grid with neon glow and slow, gentle motion' },
  {
    id: 'matrix',
    label: 'Matrix',
    hint: 'Phosphor green on black with slow digital rain behind the content',
  },
  {
    id: 'cyberpunk',
    label: 'Cyberpunk',
    hint: 'Black with a silver grid, chamfered panels and ice-blue glow',
  },
  {
    id: 'cyberpunk-2077',
    label: 'Cyberpunk 2077',
    hint: 'Black and acid yellow with slashed panels, hazard stripes and scan lines',
  },
  {
    id: 'neotokyo',
    label: 'NeoTokyo',
    hint: 'Night city in electric blue and red, light trails and capsule badges',
  },
] as const;
export type ThemeId = (typeof THEMES)[number]['id'];
const CLASS_OF: Record<ThemeId, string> = {
  standard: 'theme-standard',
  grid: 'theme-grid',
  'grid-glow': 'theme-grid-glow',
  matrix: 'theme-matrix',
  cyberpunk: 'theme-cyberpunk',
  'cyberpunk-2077': 'theme-cyberpunk-2077',
  neotokyo: 'theme-neotokyo',
};
export function isThemeId(v: unknown): v is ThemeId {
  return THEMES.some((t) => t.id === v);
}
export function readTheme(): ThemeId {
  try {
    const v = window.localStorage.getItem(THEME_KEY);
    return isThemeId(v) ? v : 'standard';
  } catch {
    return 'standard';
  }
}
export function applyTheme(theme: ThemeId): void {
  const list = document.documentElement.classList;
  for (const c of Object.values(CLASS_OF)) list.remove(c);
  list.add(CLASS_OF[theme]);
}
/** Applies and stores a choice. Storage may be unavailable: the choice then lasts for this run. */
export function saveTheme(theme: ThemeId): void {
  applyTheme(theme);
  try {
    window.localStorage.setItem(THEME_KEY, theme);
  } catch {
    // Storage unavailable: Standard returns next start.
  }
}

/** "Reduce motion" (Appearance). It stops the Matrix rain and every animation of the Matrix and
 * Cyberpunk skins, on top of the system setting `prefers-reduced-motion`. */
export const REDUCE_MOTION_KEY = 'spiceconex.reduce-motion';
export function readReduceMotion(): boolean {
  try {
    return window.localStorage.getItem(REDUCE_MOTION_KEY) === '1';
  } catch {
    return false;
  }
}
export function applyReduceMotion(on: boolean): void {
  document.documentElement.classList.toggle('reduce-motion', on);
}
export function saveReduceMotion(on: boolean): void {
  applyReduceMotion(on);
  try {
    window.localStorage.setItem(REDUCE_MOTION_KEY, on ? '1' : '0');
  } catch {
    // Storage unavailable: the choice lasts for this run.
  }
}
