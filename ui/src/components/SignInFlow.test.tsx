import { describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ContextBar } from './ContextBar';
import { LogPanel } from './LogPanel';
import type { DiagnosticsDto } from '../generated/DiagnosticsDto';

const profiles = [
  { name: 'acct-a', kind: 'unknown' },
  { name: 'acct-b', kind: 'unknown' },
];
const base = {
  context: null,
  profiles,
  signInPending: false,
  onSelect: () => {},
  onSignIn: () => {},
  onCancelSignIn: () => {},
};

describe('sign-in then select', () => {
  it('selects the context by itself after the CLI exited 0', async () => {
    const onSelect = vi.fn();
    const onSignIn = vi.fn().mockResolvedValue(true);
    render(<ContextBar {...base} onSelect={onSelect} onSignIn={onSignIn} />);
    await userEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    await waitFor(() => expect(onSelect).toHaveBeenCalledWith('acct-a', 'eu-west-1'));
    expect(onSignIn).toHaveBeenCalledWith('acct-a');
  });

  it('does not select when the sign-in failed', async () => {
    const onSelect = vi.fn();
    const onSignIn = vi.fn().mockResolvedValue(false);
    render(<ContextBar {...base} onSelect={onSelect} onSignIn={onSignIn} />);
    await userEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    await waitFor(() => expect(onSignIn).toHaveBeenCalled());
    expect(onSelect).not.toHaveBeenCalled();
  });

  it('shows clear progress while waiting and while selecting', () => {
    const { rerender } = render(<ContextBar {...base} signInPending signInState="started" />);
    expect(screen.getByTestId('signin-status').textContent).toContain('approve in the browser');
    expect(screen.getByRole('button', { name: 'Cancel sign-in' })).toBeTruthy();
    rerender(<ContextBar {...base} signInPending signInState="selecting" />);
    expect(screen.getByTestId('signin-status').textContent).toContain('Selecting the context');
  });
});

describe('diagnostics', () => {
  it('shows the CLI path, version, masked list and last runs as text', async () => {
    const d: DiagnosticsDto = {
      aws_path: '/opt/homebrew/bin/aws',
      aws_version: 'aws-cli/2.99.0',
      config_path: '/Users/t/.aws/config',
      configure_list: ['region: us-west-2 [config-file, ~/.aws/config]', 'access_key: (set) [sso]'],
      last_list_profiles: { exit_code: 0, detail: '' },
      last_sso_login: { exit_code: 7, detail: 'browser approval failed' },
    };
    const loadDiagnostics = vi.fn().mockResolvedValue(d);
    render(<ContextBar {...base} loadDiagnostics={loadDiagnostics} />);
    await userEvent.click(screen.getByRole('button', { name: 'Diagnostics' }));
    await waitFor(() =>
      expect(screen.getByTestId('diag-path').textContent).toContain('/opt/homebrew/bin/aws'),
    );
    expect(loadDiagnostics).toHaveBeenCalledWith('acct-a');
    expect(screen.getByTestId('diag-list').textContent).toContain('access_key: (set)');
    expect(screen.getByText(/exit code 7/)).toBeTruthy();
    expect(screen.getByText('browser approval failed')).toBeTruthy();
  });
});

describe('log panel', () => {
  const entries = [
    { seq: 1, time: '10:00:00', level: 'debug', source: 'cli', text: 'noise' },
    {
      seq: 2,
      time: '10:00:01',
      level: 'info',
      source: 'cli',
      text: 'exit 0 after 120 ms: aws configure list-profiles',
    },
    { seq: 3, time: '10:00:02', level: 'warn', source: 'sign-in', text: 'aws sso login failed' },
  ];
  it('filters by level and search, and clears the view', async () => {
    const read = vi.fn().mockResolvedValue({ entries });
    render(<LogPanel read={read} onClose={() => {}} />);
    await waitFor(() => expect(screen.getByText(/list-profiles/)).toBeTruthy());
    expect(screen.queryByText(/noise/)).toBeNull();
    await userEvent.type(screen.getByRole('searchbox'), 'sso');
    expect(screen.queryByText(/list-profiles/)).toBeNull();
    expect(screen.getByText(/sso login failed/)).toBeTruthy();
    await userEvent.click(screen.getByRole('button', { name: 'Clear view' }));
    expect(screen.queryByText(/sso login failed/)).toBeNull();
  });
});
