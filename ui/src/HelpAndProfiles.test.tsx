import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import App from './App';
import { ContextBar } from './components/ContextBar';
import { HelpPanel } from './components/HelpPanel';
import type { ProfileDto } from './generated/ProfileDto';
import { SHORTCUTS, matchesShortcut, shortcutLabel } from './shortcuts';
import { emitBackendEvent, mockBackend } from './test-utils';

const names = Array.from(
  { length: 60 },
  (_, i) => `corp-account-${String(i).padStart(3, '0')}-AdministratorAccess-123456789012`,
);
const sixty: ProfileDto[] = names.map((name) => ({ name, kind: 'unknown' }));
const base = {
  context: null,
  signInPending: false,
  onSelect: () => {},
  onSignIn: () => {},
  onCancelSignIn: () => {},
};

describe('profile dropdown', () => {
  it('lists all 60 names of 40+ characters when it opens, with nothing typed', async () => {
    render(<ContextBar {...base} profiles={sixty} />);
    await userEvent.click(screen.getByLabelText('Show all: Profile'));
    const list = screen.getByRole('listbox', { name: 'Profile' });
    const options = Array.from(list.querySelectorAll('[role="option"]'));
    expect(options).toHaveLength(60);
    expect(options[59]?.textContent).toBe(names[59]);
  });

  it('lists them on focus of the box as well', async () => {
    render(<ContextBar {...base} profiles={sixty} />);
    await userEvent.click(screen.getByRole('combobox', { name: 'Profile' }));
    expect(screen.getAllByRole('option').length).toBeGreaterThanOrEqual(60);
  });

  it('asks for the list again when it opens empty, and shows why a listing failed', async () => {
    const reload = vi.fn();
    render(
      <ContextBar
        {...base}
        profiles={[]}
        onReloadProfiles={reload}
        profilesError={{
          kind: 'credential_error',
          user_message: 'The AWS CLI could not list profiles',
          detail_redacted: 'exit 255',
          denied_action: null,
          recoverable: true,
        }}
      />,
    );
    await userEvent.click(screen.getByRole('combobox', { name: 'Profile' }));
    expect(reload).toHaveBeenCalled();
    const box = screen.getByRole('alert', { name: 'Profile list error' });
    expect(box).toHaveTextContent('The AWS CLI could not list profiles');
    expect(box).toHaveTextContent('exit 255');
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(reload.mock.calls.length).toBeGreaterThanOrEqual(2);
  });
});

describe('shortcut registry and help panel', () => {
  it('labels Mod as Cmd on macOS and Ctrl elsewhere', () => {
    const log = SHORTCUTS.find((s) => s.id === 'log');
    expect(log).toBeDefined();
    if (log === undefined) return;
    expect(shortcutLabel(log, true)).toBe('Cmd+K');
    expect(shortcutLabel(log, false)).toBe('Ctrl+K (Ctrl+Shift+K in the terminal)');
  });

  it('lists every registered shortcut with platform-aware labels', () => {
    render(<HelpPanel mac onClose={() => {}} onOpenDiagnostics={() => {}} />);
    const dialog = screen.getByRole('dialog', { name: 'Help' });
    for (const s of SHORTCUTS) {
      expect(dialog).toHaveTextContent(s.description);
    }
    expect(dialog).toHaveTextContent('Cmd+K');
    expect(dialog).not.toHaveTextContent('Ctrl+K');
    expect(dialog).toHaveTextContent('19-user-guide.md');
  });

  it('matches the global shortcuts by registry', () => {
    expect(
      matchesShortcut(new KeyboardEvent('keydown', { key: 'k', metaKey: true }), 'log', true),
    ).toBe(true);
    expect(matchesShortcut(new KeyboardEvent('keydown', { key: 'k' }), 'log')).toBe(false);
    expect(matchesShortcut(new KeyboardEvent('keydown', { key: '/', ctrlKey: true }), 'help')).toBe(
      true,
    );
  });

  it('opens Diagnostics from the Help panel and closes the panel', async () => {
    const onClose = vi.fn();
    const open = vi.fn();
    render(<HelpPanel onClose={onClose} onOpenDiagnostics={open} />);
    await userEvent.click(screen.getByRole('button', { name: 'Diagnostics' }));
    expect(onClose).toHaveBeenCalled();
    expect(open).toHaveBeenCalled();
  });
});

describe('app shell', () => {
  it('has a Help button in the sidebar, no Log button, and keeps Ctrl+K', async () => {
    mockBackend({ read_log: { entries: [] } });
    render(<App />);
    await screen.findByRole('navigation', { name: 'Screens' });
    await emitBackendEvent('warning', 'ready');
    expect(screen.queryByRole('button', { name: /^Log/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Diagnostics' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Help' }));
    expect(screen.getByRole('dialog', { name: 'Help' })).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog', { name: 'Help' })).toBeNull();
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    expect(await screen.findByText(/Log/)).toBeInTheDocument();
  });
});

describe('dismissable notices', () => {
  it('Help offers to show dismissed notices again', async () => {
    const restore = vi.fn();
    render(<HelpPanel onClose={vi.fn()} onOpenDiagnostics={vi.fn()} onRestoreNotices={restore} />);
    await userEvent.click(screen.getByRole('button', { name: 'Show dismissed notices' }));
    expect(restore).toHaveBeenCalled();
  });
});
