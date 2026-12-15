import { describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ContextBar } from './ContextBar';
import { Inventory, type InventoryApi } from './inventory/Inventory';
import type { ProfileDto } from '../generated/ProfileDto';

const profiles: ProfileDto[] = [
  { name: 'alpha', kind: 'sso' },
  { name: 'beta', kind: 'sso' },
  { name: 'gamma', kind: 'sso' },
];
const regions: Record<string, string | null> = {
  alpha: 'us-east-2',
  beta: null,
  gamma: 'ap-southeast-2',
};
const loadRegion = vi.fn(async (p: string) => regions[p] ?? null);

const bar = {
  context: null,
  profiles,
  signInPending: false,
  onSignIn: () => {},
  onCancelSignIn: () => {},
  loadRegion,
};

async function pick(label: string, name: string) {
  await userEvent.click(screen.getByRole('button', { name: `Show all: ${label}` }));
  await userEvent.click(screen.getByRole('option', { name }));
}

describe('region preselection from the profile', () => {
  it('uses the configured region of the chosen profile, eu-west-1 when it has none, and stays editable', async () => {
    const onSelect = vi.fn();
    render(<ContextBar {...bar} onSelect={onSelect} />);
    const region = screen.getByRole('combobox', { name: 'Region' });
    await waitFor(() => expect(region).toHaveValue('us-east-2'));
    expect(loadRegion).toHaveBeenCalledWith('alpha');
    await pick('Profile', 'beta');
    await waitFor(() => expect(region).toHaveValue('eu-west-1'));
    await pick('Profile', 'gamma');
    await waitFor(() => expect(region).toHaveValue('ap-southeast-2'));
    // The user can still change it.
    await userEvent.clear(region);
    await userEvent.type(region, 'eu-central-1');
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    expect(onSelect).toHaveBeenCalledWith('gamma', 'eu-central-1');
  });

  it('a failing lookup falls back to eu-west-1', async () => {
    render(
      <ContextBar
        {...bar}
        onSelect={() => {}}
        loadRegion={vi.fn(async () => {
          throw new Error('no cli');
        })}
      />,
    );
    await waitFor(() =>
      expect(screen.getByRole('combobox', { name: 'Region' })).toHaveValue('eu-west-1'),
    );
  });

  it('fills the Inventory aggregator region the same way', async () => {
    const api = { inventorySelectContext: vi.fn() } as unknown as InventoryApi;
    render(<Inventory profiles={profiles} api={api} loadRegion={loadRegion} />);
    const box = screen.getByRole('textbox', { name: 'Aggregator region' });
    await waitFor(() => expect(box).toHaveValue('us-east-2'));
    await pick('Aggregator profile', 'beta');
    await waitFor(() => expect(box).toHaveValue('eu-west-1'));
  });

  it('switching profiles never starts a sign-in by itself', async () => {
    const onSignIn = vi.fn();
    const onSelect = vi.fn();
    render(<ContextBar {...bar} onSelect={onSelect} onSignIn={onSignIn} />);
    await pick('Profile', 'beta');
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    await pick('Profile', 'gamma');
    await userEvent.click(screen.getByRole('button', { name: 'Select context' }));
    expect(onSelect).toHaveBeenCalledTimes(2);
    expect(onSignIn).not.toHaveBeenCalled();
  });
});
