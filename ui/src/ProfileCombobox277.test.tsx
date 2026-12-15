import { afterEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import App from './App';
import { Inventory, type InventoryApi } from './components/inventory/Inventory';
import { applyTheme, THEMES } from './theme';
import { mockBackend, profileList } from './test-utils';

// 277 names, as the owner's `aws configure list-profiles` printed: `default` first, 92 with sdlc.
const names = [
  'default',
  ...Array.from({ length: 276 }, (_, i) =>
    i % 3 === 0 ? `acct-sdlc-${String(i).padStart(3, '0')}` : `acct-${String(i).padStart(3, '0')}`,
  ),
];
const SDLC = names.filter((n) => n.includes('sdlc')).length;
const profiles = names.map((name) => ({ name, kind: 'sso' }));

afterEach(() => applyTheme('standard'));

async function renderApp() {
  mockBackend({ list_profiles: profileList(profiles), profile_region: null });
  render(<App />);
  const bar = screen.getByRole('banner', { name: 'Context' });
  const box = within(bar).getByRole('combobox', { name: 'Profile' });
  await waitFor(() => expect(box).toHaveValue('default'));
  return { bar, box };
}
const shown = (label: string) =>
  within(screen.getByRole('listbox', { name: label })).getAllByRole('option');

describe('context bar profile combobox with 277 profiles from list_profiles', () => {
  for (const theme of THEMES) {
    it(`click shows all 277 in a popup outside the context bar (${theme.label} theme)`, async () => {
      applyTheme(theme.id);
      const { bar, box } = await renderApp();
      await userEvent.click(box);
      const list = screen.getByRole('listbox', { name: 'Profile' });
      expect(within(list).getAllByRole('option')).toHaveLength(277);
      // Drawn in document.body, so no context-bar overflow or stacking can hide it.
      expect(list.parentElement).toBe(document.body);
      expect(bar.contains(list)).toBe(false);
      expect(within(list).getByRole('option', { name: 'default' })).toHaveAttribute(
        'aria-selected',
        'true',
      );
    });
  }
  it('the chevron shows all 277', async () => {
    await renderApp();
    await userEvent.click(screen.getByRole('button', { name: 'Show all: Profile' }));
    expect(shown('Profile')).toHaveLength(277);
  });
  it('ArrowDown shows all 277 with the selected one active', async () => {
    const { box } = await renderApp();
    box.focus();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('listbox', { name: 'Profile' })).toBeNull();
    await userEvent.keyboard('{ArrowDown}');
    const options = shown('Profile');
    expect(options).toHaveLength(277);
    expect(box).toHaveAttribute('aria-activedescendant', options[0]?.id);
  });
  it('typing filters, Escape restores default, choosing sets the exact name', async () => {
    const { box } = await renderApp();
    await userEvent.click(box);
    await userEvent.keyboard('sdlc');
    expect(shown('Profile')).toHaveLength(SDLC);
    await userEvent.keyboard('{Escape}');
    expect(box).toHaveValue('default');
    await userEvent.click(box);
    expect(shown('Profile')).toHaveLength(277);
    await userEvent.click(screen.getByRole('option', { name: 'acct-sdlc-150' }));
    expect(box).toHaveValue('acct-sdlc-150');
  });
  it('an emptied box shows all 277', async () => {
    const { box } = await renderApp();
    await userEvent.click(box);
    await userEvent.clear(box);
    expect(shown('Profile')).toHaveLength(277);
  });
  it('asks for the region of the selected profile once, for the bar and Inventory together', async () => {
    await renderApp();
    await waitFor(() =>
      expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === 'profile_region')).toBe(true),
    );
    const calls = vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === 'profile_region');
    expect(calls).toEqual([['profile_region', { profile: 'default' }]]);
  });
});

describe('Inventory profile combobox with 277 profiles', () => {
  const api = {
    inventorySelectContext: vi.fn(async () => {
      throw new Error('not called');
    }),
  } as unknown as InventoryApi;
  const label = 'Aggregator profile';
  const setup = () => {
    render(<Inventory profiles={profiles} api={api} />);
    return screen.getByRole('combobox', { name: label });
  };
  it('click, chevron and ArrowDown each show all 277', async () => {
    const box = setup();
    expect(box).toHaveValue('default');
    await userEvent.click(box);
    expect(shown(label)).toHaveLength(277);
    await userEvent.keyboard('{Escape}');
    await userEvent.keyboard('{ArrowDown}');
    expect(shown(label)).toHaveLength(277);
    await userEvent.keyboard('{Escape}');
    await userEvent.click(screen.getByRole('button', { name: `Show all: ${label}` }));
    expect(shown(label)).toHaveLength(277);
  });
  it('typing filters, Escape restores default, choosing sets the exact name', async () => {
    const box = setup();
    await userEvent.click(box);
    await userEvent.keyboard('sdlc');
    expect(shown(label)).toHaveLength(SDLC);
    await userEvent.keyboard('{Escape}');
    expect(box).toHaveValue('default');
    await userEvent.click(box);
    await userEvent.click(screen.getByRole('option', { name: 'acct-sdlc-150' }));
    expect(box).toHaveValue('acct-sdlc-150');
  });
});
