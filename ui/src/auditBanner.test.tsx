import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { describe, expect, it, vi } from 'vitest';
import App from './App';
import { AuditBanner } from './components/AuditBanner';
import { initialState, connectBlockedReason, reducer } from './state';
import { ctx, mockBackend, okPreflight } from './test-utils';

const broken = { ok: false, reason: 'audit chain broken at record 3', folder: '/data/audit' };

describe('degraded audit log', () => {
  it('shows a persistent banner with the redacted reason and no dismiss button', async () => {
    mockBackend({ get_audit_status: broken });
    render(<App />);
    const banner = await screen.findByText(/Audit log unavailable: audit chain broken at record 3/);
    expect(banner).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /dismiss/i })).toBeNull();
    expect(screen.getByText(/sessions, tunnels, commands, automation and writes are disabled/i));
  });

  it('shows nothing when the audit log works', async () => {
    mockBackend({ get_audit_status: { ok: true, reason: null, folder: '/data/audit' } });
    render(<App />);
    await screen.findByRole('navigation', { name: 'Screens' });
    expect(screen.queryByText(/Audit log unavailable/)).toBeNull();
  });

  it('closes Access in the UI while degraded and opens it again after the archive', () => {
    let s = reducer(initialState, { type: 'context_changed', context: ctx() });
    s = reducer(s, { type: 'preflight', report: okPreflight });
    expect(connectBlockedReason(s)).toBeNull();
    s = reducer(s, { type: 'audit', status: broken });
    expect(connectBlockedReason(s)).toMatch(/Audit log unavailable/);
    s = reducer(s, { type: 'audit', status: { ...broken, ok: true, reason: null } });
    expect(connectBlockedReason(s)).toBeNull();
  });

  it('archives only after the dialog names the folder and the user confirms', async () => {
    const onArchive = vi.fn().mockResolvedValue(undefined);
    render(<AuditBanner status={broken} onArchive={onArchive} />);
    await userEvent.click(
      screen.getByRole('button', { name: 'Archive audit log and start a new one' }),
    );
    const dialog = screen.getByRole('dialog');
    expect(dialog).toHaveTextContent('/data/audit');
    expect(dialog).toHaveTextContent('Nothing is deleted');
    expect(onArchive).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: 'Archive and start a new log' }));
    expect(onArchive).toHaveBeenCalledTimes(1);
  });

  it('asks the backend for the status once at start', async () => {
    mockBackend({ get_audit_status: { ok: true, reason: null, folder: '' } });
    render(<App />);
    await screen.findByRole('navigation', { name: 'Screens' });
    expect(vi.mocked(invoke).mock.calls.filter(([c]) => c === 'get_audit_status')).toHaveLength(1);
  });
});
