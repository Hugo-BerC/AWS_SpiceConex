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
] as const;
export type ThemeId = (typeof THEMES)[number]['id'];
const CLASS_OF: Record<ThemeId, string> = {
  standard: 'theme-standard',
  grid: 'theme-grid',
  'grid-glow': 'theme-grid-glow',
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
