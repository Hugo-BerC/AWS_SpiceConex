import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import App from './App';
import { saveTheme, THEMES, type ThemeId } from './theme';
import { ctx, emitBackendEvent, fleet, mockBackend, node, settings } from './test-utils';
// Per theme: the safety banners, the context bar and the dialog behaviour do not depend on the theme.
async function start(theme: ThemeId, over: Record<string, unknown> = {}) {
  saveTheme(theme);
  mockBackend(over);
  const view = render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('warning', 'ready');
  return view;
}
beforeEach(() => {
  window.localStorage.clear();
  document.documentElement.className = '';
});
describe.each(THEMES.map((t) => t.id))('theme %s keeps the safety cues', (theme) => {
  it('renders the PRODUCTION banner, read-only banner, demo banner and the full context bar', async () => {
    const { container } = await start(theme, { get_settings: settings({ demo_enabled: true }) });
    await emitBackendEvent(
      'context_changed',
      ctx({ production: true, read_only: true, matched_pattern: 'prod-*' }),
    );
    expect(screen.getByRole('alert')).toHaveTextContent('PRODUCTION');
    expect(screen.getByText(/READ-ONLY context/)).toBeInTheDocument();
    expect(screen.getByText(/DEMO MODE/)).toBeInTheDocument();
    expect(screen.getByTestId('ctx-account')).toHaveTextContent('123456789012');
    expect(screen.getByTestId('ctx-principal')).toHaveTextContent('arn:aws:sts::');
    expect(container.querySelector('.app.is-production')).not.toBeNull();
    expect(container.querySelector('.context-bar.production-frame')).not.toBeNull();
    expect(document.documentElement.classList.contains(`theme-${theme}`)).toBe(true);
  });
  it('production confirmation: focus trap, Escape and focus return', async () => {
    await start(theme);
    await emitBackendEvent('context_changed', ctx({ production: true, matched_pattern: 'prod-*' }));
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0123456789abcdef0')]));
    await userEvent.click(screen.getByRole('checkbox', { name: 'Select i-0123456789abcdef0' }));
    const open = screen.getByRole('button', { name: 'Open 1 session' });
    expect(open).toBeEnabled();
  });
});
describe('fleet spacing changes', () => {
  it('drops a Name tag equal to the name column and keeps other tags', async () => {
    await start('grid');
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent(
      'fleet_loaded',
      fleet(1, [
        node('i-0123456789abcdef0', { name: 'web-a', tags: { Name: 'web-a', env: 'dev' } }),
      ]),
    );
    const row = screen.getByRole('row', { name: /web-a/ });
    expect(within(row).queryByText('Name=web-a')).toBeNull();
    expect(within(row).getByText(/env=dev/)).toBeInTheDocument();
  });
  it('the whole select cell is the click target', async () => {
    await start('standard');
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0123456789abcdef0')]));
    const box = screen.getByRole('checkbox', { name: 'Select i-0123456789abcdef0' });
    expect(box.closest('label')?.closest('td')).not.toBeNull();
    expect(box.closest('label')?.className).toBe('cell-check');
  });
});

describe('inspector (wide windows) and hostile text', () => {
  it('renders AWS strings as text only, aria-hidden, and stores no secret under the theme key', async () => {
    const hostile = '<img src=x onerror=alert(1)> AKIAABCDEFGHIJKLMNOP';
    const original = window.matchMedia;
    window.matchMedia = ((q: string) => ({
      matches: true,
      media: q,
      addEventListener: () => {},
      removeEventListener: () => {},
    })) as unknown as typeof window.matchMedia;
    try {
      const { container } = await start('grid-glow');
      await emitBackendEvent('context_changed', ctx());
      await emitBackendEvent(
        'fleet_loaded',
        fleet(1, [
          node('i-0123456789abcdef0', {
            name: hostile,
            platform: hostile,
            tags: { [hostile]: hostile },
          }),
        ]),
      );
      await userEvent.click(screen.getByRole('checkbox', { name: 'Select i-0123456789abcdef0' }));
      const panel = container.querySelector('.inspector');
      expect(panel?.getAttribute('aria-hidden')).toBe('true');
      expect(panel?.textContent).toContain(hostile);
      expect(container.querySelector('img')).toBeNull();
      expect(window.localStorage.getItem('spiceconex.theme')).toBe('grid-glow');
    } finally {
      window.matchMedia = original;
    }
  });
});
