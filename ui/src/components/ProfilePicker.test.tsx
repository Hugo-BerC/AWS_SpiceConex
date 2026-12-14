import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ContextBar } from './ContextBar';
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
    await userEvent.type(screen.getByRole('textbox', { name: 'Region' }), 'eu-west-1');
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
