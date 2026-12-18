import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Settings } from './components/Settings';
import { applyTheme, readTheme, saveTheme, THEME_KEY, THEMES } from './theme';
import { settings as makeSettings } from './test-utils';
beforeEach(() => {
  window.localStorage.clear();
  document.documentElement.className = '';
});
describe('theme storage', () => {
  it('reads only the closed list and falls back to standard', () => {
    for (const bad of ['', 'GRID', 'grid ', '<img>', '../x', 'constructor', 'null']) {
      window.localStorage.setItem(THEME_KEY, bad);
      expect(readTheme(), bad).toBe('standard');
    }
    for (const t of THEMES) {
      window.localStorage.setItem(THEME_KEY, t.id);
      expect(readTheme()).toBe(t.id);
    }
    window.localStorage.removeItem(THEME_KEY);
    expect(readTheme()).toBe('standard');
  });
  it('falls back to standard when storage throws', () => {
    const spy = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('denied');
    });
    expect(readTheme()).toBe('standard');
    spy.mockRestore();
  });
  it('sets exactly one theme class on <html>', () => {
    applyTheme('grid');
    applyTheme('grid-glow');
    expect([...document.documentElement.classList]).toEqual(['theme-grid-glow']);
  });
  it('still applies the theme when storage cannot be written', () => {
    const spy = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('full');
    });
    saveTheme('grid');
    expect(document.documentElement.classList.contains('theme-grid')).toBe(true);
    spy.mockRestore();
  });
});
describe('Settings theme selector', () => {
  it('offers every theme and writes only a known id', async () => {
    render(<Settings settings={makeSettings()} onSave={() => {}} />);
    const radios = screen.getAllByRole('radio');
    expect(radios.map((r) => (r as HTMLInputElement).value)).toEqual([
      'standard',
      'grid',
      'grid-glow',
      'matrix',
      'cyberpunk',
      'cyberpunk-2077',
      'neotokyo',
    ]);
    await userEvent.click(screen.getByRole('radio', { name: /Matrix/ }));
    expect(window.localStorage.getItem(THEME_KEY)).toBe('matrix');
    await userEvent.click(screen.getByRole('radio', { name: /^Cyberpunk(?! 2077)/ }));
    expect(document.documentElement.classList.contains('theme-cyberpunk')).toBe(true);
    await userEvent.click(screen.getByRole('radio', { name: /^Cyberpunk 2077/ }));
    expect(document.documentElement.classList.contains('theme-cyberpunk-2077')).toBe(true);
    await userEvent.click(screen.getByRole('radio', { name: /^NeoTokyo/ }));
    expect(document.documentElement.classList.contains('theme-neotokyo')).toBe(true);
    await userEvent.click(screen.getByRole('radio', { name: /Grid Glow/ }));
    expect(window.localStorage.getItem(THEME_KEY)).toBe('grid-glow');
    expect(document.documentElement.classList.contains('theme-grid-glow')).toBe(true);
    await userEvent.click(screen.getByRole('radio', { name: /^Standard/ }));
    expect(window.localStorage.getItem(THEME_KEY)).toBe('standard');
  });
});
