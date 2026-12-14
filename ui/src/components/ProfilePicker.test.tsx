import { describe, expect, it } from 'vitest';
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
  it('lists exactly the profile names, one option each, with no kind or account text in the label', () => {
    render(<ContextBar {...props} />);
    const options = screen.getAllByRole('option').map((o) => o.textContent);
    expect(options).toEqual(profiles.map((p) => p.name));
    expect(screen.getAllByRole('option')[1]).toHaveAttribute('title', profiles[1]?.name);
  });

  it('filters by substring and shows the full name with a copy button', async () => {
    render(<ContextBar {...props} />);
    await userEvent.type(screen.getByRole('searchbox', { name: 'Filter' }), 'readonly');
    const options = screen.getAllByRole('option').map((o) => o.textContent);
    expect(options).toHaveLength(4);
    expect(options.every((o) => o?.includes('AWSReadOnlyAccess'))).toBe(true);
    expect(screen.getByTestId('profile-detail')).toHaveTextContent('AWSReadOnlyAccess');
    expect(screen.getByRole('button', { name: 'Copy name' })).toBeInTheDocument();
  });
});
