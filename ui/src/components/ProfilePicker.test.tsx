import { describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ContextBar } from './ContextBar';
import { discoverySummary } from './ProfileDiscovery';
import { Inventory, type InventoryApi } from './inventory/Inventory';
import type { ProfileDto } from '../generated/ProfileDto';

const sets = ['AWSAdministratorAccess', 'AWSReadOnlyAccess', 'PowerUserAccess'];
const profiles: ProfileDto[] = [
  { name: 'default', kind: 'static' },
  ...sets.flatMap((s) =>
    [1, 2, 3, 4].map((n) => ({
      name: `spiceconex-12345678${String(n).padStart(4, '0')}-${s}`,
      kind: 'sso',
    })),
  ),
];
const props = {
  context: null,
  profiles,
  signInPending: false,
  onSelect: () => {},
  onSignIn: () => {},
  onCancelSignIn: () => {},
};

describe('profile discovery note', () => {
  it('names the config file the CLI read when it listed only default', () => {
    const text = discoverySummary({
      profiles: [{ name: 'default', kind: 'sso' }],
      source_path: '/Users/test/.aws/config',
      file_state: 'builtin',
      skipped: [],
    });
    expect(text).toContain('only "default"');
    expect(text).toContain('/Users/test/.aws/config');
  });
  it('says nothing when the CLI listed many profiles', () => {
    expect(
      discoverySummary({
        profiles,
        source_path: '/Users/test/.aws/config',
        file_state: 'builtin',
        skipped: [],
      }),
    ).toBeNull();
  });
});
describe('profile picker', () => {
  it('lists exactly the profile names, one option each, with no kind or account text in the label', async () => {
    render(<ContextBar {...props} />);
    await userEvent.click(screen.getByRole('combobox', { name: 'Profile' }));
    const options = screen.getAllByRole('option').map((o) => o.textContent);
    expect(options).toEqual(profiles.map((p) => p.name));
    expect(screen.getAllByRole('option')[1]).toHaveAttribute('title', profiles[1]?.name);
  });
  it('filters by typed substring, case-insensitive, and shows the full name with a copy button', async () => {
    render(<ContextBar {...props} />);
    const box = screen.getByRole('combobox', { name: 'Profile' });
    await userEvent.click(box);
    await userEvent.keyboard('readonly');
    const options = screen.getAllByRole('option').map((o) => o.textContent);
    expect(options).toHaveLength(4);
    expect(options.every((o) => o?.includes('AWSReadOnlyAccess'))).toBe(true);
    await userEvent.keyboard('{Enter}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(box).toHaveValue(profiles[5]?.name);
    expect(screen.getByTestId('profile-detail')).toHaveTextContent('AWSReadOnlyAccess');
    expect(screen.getByRole('button', { name: 'Copy name' })).toBeInTheDocument();
  });
  it('shows every profile when reopened with a profile already chosen, by chevron and by click', async () => {
    render(<ContextBar {...props} />);
    const box = screen.getByRole('combobox', { name: 'Profile' });
    await userEvent.click(box);
    await userEvent.click(screen.getAllByRole('option')[5] as HTMLElement);
    expect(box).toHaveValue(profiles[5]?.name);
    await userEvent.click(screen.getByRole('button', { name: 'Show all: Profile' }));
    expect(screen.getAllByRole('option')).toHaveLength(profiles.length);
    await userEvent.keyboard('{Escape}');
    await userEvent.click(box);
    expect(screen.getAllByRole('option')).toHaveLength(profiles.length);
  });
  it('moves with the arrow keys, chooses with Enter and closes with Escape', async () => {
    const onSelect = vi.fn();
    render(<ContextBar {...props} onSelect={onSelect} />);
    const box = screen.getByRole('combobox', { name: 'Profile' });
    await userEvent.click(box);
    await userEvent.keyboard('{ArrowDown}{ArrowDown}');
    expect(box).toHaveAttribute('aria-activedescendant');
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(box).toHaveValue('default');
    await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}');
    // The first ArrowDown opens the list on the chosen profile, the second moves one down.
    expect(box).toHaveValue(profiles[1]?.name);
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    expect(onSelect).toHaveBeenCalledWith(profiles[1]?.name, 'eu-west-1');
  });
  it('says so when nothing matches', async () => {
    render(<ContextBar {...props} />);
    await userEvent.click(screen.getByRole('combobox', { name: 'Profile' }));
    await userEvent.keyboard('zzzz');
    expect(screen.queryAllByRole('option')).toHaveLength(0);
    expect(screen.getByText('No match')).toBeInTheDocument();
  });
});

describe('profile and region dropdowns', () => {
  const long = profiles[2]?.name ?? '';
  it('the chevron opens the full sorted profile list without typing, and a click sets the exact name', async () => {
    const onSelect = vi.fn();
    const onSignIn = vi.fn();
    render(<ContextBar {...props} onSelect={onSelect} onSignIn={onSignIn} />);
    await userEvent.click(screen.getByRole('button', { name: 'Show all: Profile' }));
    const list = screen.getByRole('listbox', { name: 'Profile' });
    expect(
      within(list)
        .getAllByRole('option')
        .map((o) => o.textContent),
    ).toEqual(profiles.map((p) => p.name));
    await userEvent.click(within(list).getByRole('option', { name: long }));
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(screen.getByRole('combobox', { name: 'Profile' })).toHaveValue(long);
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    expect(onSelect).toHaveBeenCalledWith(long, 'eu-west-1');
    await userEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    expect(onSignIn).toHaveBeenCalledWith(long);
  });
  it('clicking the profile box also opens the full list, even with a name already chosen', async () => {
    render(<ContextBar {...props} />);
    await userEvent.click(screen.getByRole('combobox', { name: 'Profile' }));
    expect(screen.getAllByRole('option')).toHaveLength(profiles.length);
  });
  it('region defaults to eu-west-1, lists AWS Regions with names, and keeps the last choice', async () => {
    const onSelect = vi.fn();
    const { rerender } = render(<ContextBar {...props} onSelect={onSelect} />);
    const region = screen.getByRole('combobox', { name: 'Region' });
    expect(region).toHaveValue('eu-west-1');
    await userEvent.click(screen.getByRole('button', { name: 'Show all: Region' }));
    const options = screen.getAllByRole('option');
    expect(options.length).toBeGreaterThan(30);
    expect(options.every((o) => /^[a-z]{2}(-[a-z]+)+-[0-9]/.test(o.textContent ?? ''))).toBe(true);
    expect(options.map((o) => o.textContent)).toContain('us-east-1 US East (N. Virginia)');
    await userEvent.keyboard('{Escape}');
    // Typing filters by code or name.
    await userEvent.clear(region);
    await userEvent.keyboard('frank');
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual([
      'eu-central-1 Europe (Frankfurt)',
    ]);
    await userEvent.keyboard('{Enter}');
    expect(region).toHaveValue('eu-central-1');
    // A new profile list (or a profile with its own region) does not reset the choice.
    rerender(<ContextBar {...props} profiles={[...profiles]} onSelect={onSelect} />);
    expect(screen.getByRole('combobox', { name: 'Region' })).toHaveValue('eu-central-1');
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    expect(onSelect).toHaveBeenCalledWith('default', 'eu-central-1');
  });
  it('typing an exact region code and leaving the box chooses it', async () => {
    const onSelect = vi.fn();
    render(<ContextBar {...props} onSelect={onSelect} />);
    const region = screen.getByRole('combobox', { name: 'Region' });
    await userEvent.clear(region);
    await userEvent.type(region, 'us-west-2');
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    expect(onSelect).toHaveBeenCalledWith('default', 'us-west-2');
  });
  it('the Inventory profile control is the same dropdown', async () => {
    const api = {
      inventorySelectContext: vi.fn(async () => {
        throw new Error('not called');
      }),
    } as unknown as InventoryApi;
    render(<Inventory profiles={profiles} api={api} />);
    await userEvent.click(screen.getByRole('button', { name: 'Show all: Aggregator profile' }));
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual(
      profiles.map((p) => p.name),
    );
    await userEvent.click(screen.getByRole('option', { name: long }));
    expect(screen.getByRole('combobox', { name: 'Aggregator profile' })).toHaveValue(long);
  });
});
