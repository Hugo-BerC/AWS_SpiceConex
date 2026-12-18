import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import App from './App';
import { ConfirmDialog } from './components/ConfirmDialog';
import { Fleet } from './components/Fleet';
import { readinessState, runState } from './components/StateChip';
import type { ConfirmationRequiredDto } from './generated/ConfirmationRequiredDto';
import { ctx, emitBackendEvent, fleet, mockBackend, node, run, settings } from './test-utils';

// New visual states (docs/design/ui-visual-design.md section 7). Colour is never the only signal:
// each state is text in a chip with a data-state, and the glyph comes from CSS (tokens.test.ts).

const noop = vi.fn();

function renderFleet(rows: ReturnType<typeof node>[]) {
  return render(
    <Fleet
      fleet={fleet(1, rows)}
      selection={[]}
      blockedReason={null}
      onSelect={noop}
      onDiagnose={noop}
      onLoad={noop}
      onOpenSessions={noop}
      context={null}
      detailApi={{
        detail: noop,
        recommendations: noop,
        previewDashboard: noop,
        listVolumes: noop,
        volumeSizing: noop,
        createDashboard: noop,
        deleteDashboard: noop,
      }}
    />,
  );
}

describe('readiness chips', () => {
  it('shows each readiness as text with its own data-state', () => {
    const { container } = renderFleet([
      node('i-0000000000000001'),
      node('i-0000000000000002', { readiness: 'NotReady', not_ready_cause: 'ConnectionLost' }),
      node('i-0000000000000003', { readiness: 'Unknown' }),
      node('i-0000000000000004', { readiness: 'Unknown', managed: false }),
    ]);
    const chips = [...container.querySelectorAll('.chip')];
    expect(chips.map((c) => c.getAttribute('data-state'))).toEqual([
      'ready',
      'not-ready',
      'unknown',
      'unmanaged',
    ]);
    expect(chips.map((c) => c.textContent)).toEqual([
      'Ready',
      'NotReady: ConnectionLost',
      'Unknown',
      'Unknown (not managed)',
    ]);
  });

  it('renders a hostile cause as text inside the chip, never as markup', () => {
    const hostile = '<img src=x onerror=alert(1)>';
    const { container } = renderFleet([
      node('i-0000000000000001', { readiness: 'NotReady', not_ready_cause: hostile }),
    ]);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('.chip')?.textContent).toContain(hostile);
  });

  it('maps run states to chip states', () => {
    expect(runState('Starting')).toBe('starting');
    expect(runState('Active')).toBe('ready');
    expect(runState('Ready')).toBe('ready');
    expect(runState('Failed(EarlyExit)')).toBe('failed');
    expect(runState('Ending')).toBe('ended');
    expect(runState('Ended')).toBe('ended');
    expect(readinessState({ readiness: 'Ready', managed: false })).toBe('unmanaged');
  });
});

describe('rail', () => {
  async function start(over: Record<string, unknown> = {}) {
    mockBackend(over);
    render(<App />);
    await screen.findByRole('navigation', { name: 'Screens' });
    await emitBackendEvent('warning', 'ready');
  }

  it('keeps Fleet, Sessions, Tunnels first and Preflight, Settings, Help last', async () => {
    await start();
    const nav = screen.getByRole('navigation', { name: 'Screens' });
    expect(
      within(nav)
        .getAllByRole('button')
        .filter((b) => !b.classList.contains('rail-area-toggle'))
        .map((b) => b.textContent),
    ).toEqual([
      'Fleet',
      'Sessions',
      'Tunnels',
      'Commands',
      'Automation',
      'RDS',
      'Aurora',
      'DynamoDB',
      'EFS',
      'FSx',
      'EBS',
      'S3',
      'Route 53',
      'CloudFront',
      'ACM',
      'ECS',
      'EKS',
      'Inventory',
      'Disk performance',
      'Preflight',
      'Settings',
      'Help',
    ]);
  });

  it('shows a count badge as text, without changing the button name', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('run_state_changed', [
      run(),
      run({ run_id: 's-run-2' }),
      run({ run_id: 't-run-1', kind: 'tunnel' }),
    ]);
    const sessions = screen.getByRole('button', { name: 'Sessions' });
    expect(sessions).toHaveTextContent('Sessions2');
    expect(sessions).toHaveAccessibleDescription('2 running');
    expect(screen.getByRole('button', { name: 'Tunnels' })).toHaveAccessibleDescription(
      '1 running',
    );
    expect(screen.getByRole('button', { name: 'Fleet' })).not.toHaveAccessibleDescription();
  });
});

describe('compact marker notice', () => {
  it('sits in the context bar, has a Settings link and keeps the status role', async () => {
    mockBackend({ get_settings: settings({ patterns_empty: true }) });
    render(<App />);
    const text = await screen.findByText(/no context is marked PRODUCTION/);
    const bar = screen.getByRole('banner', { name: 'Context' });
    expect(bar).toContainElement(text);
    const notice = text.closest('div') as HTMLElement;
    expect(notice).toHaveAttribute('role', 'status');
    expect(notice).toHaveTextContent('No production or read-only pattern set');
    await userEvent.click(within(notice).getByRole('button', { name: 'Open Settings' }));
    expect(screen.getByRole('button', { name: 'Settings', current: 'page' })).toBeInTheDocument();
  });
});

describe('production dialog variant', () => {
  const confirmation = (production: boolean): ConfirmationRequiredDto => ({
    token: 'c'.repeat(32),
    prompt: {
      account_id: '999988887777',
      region: 'eu-west-1',
      principal_arn: 'arn:aws:sts::999988887777:assumed-role/Ops/bob',
      targets: ['a (i-0000000000000001)'],
      operation: 'shell session',
      ports: [],
      matched_pattern: production ? 'prod-*' : null,
      requirement: production ? { kind: 'production', count: null } : { kind: 'button', count: 1 },
    },
  });

  it('marks the production dialog with a PRODUCTION tag, text and a danger button', () => {
    render(<ConfirmDialog confirmation={confirmation(true)} onConfirm={noop} onCancel={noop} />);
    const dialog = screen.getByRole('dialog', { name: /Confirm shell session/ });
    expect(dialog).toHaveClass('production');
    expect(within(dialog).getByText('PRODUCTION')).toBeInTheDocument();
    expect(within(dialog).getByRole('button', { name: 'Confirm' })).toHaveClass('danger');
    // The tag is outside the heading, so the dialog name stays "Confirm shell session".
    expect(dialog).toHaveAccessibleName('Confirm shell session');
  });

  it('uses the plain frame for a non-production confirmation', () => {
    render(<ConfirmDialog confirmation={confirmation(false)} onConfirm={noop} onCancel={noop} />);
    const dialog = screen.getByRole('dialog');
    expect(dialog).not.toHaveClass('production');
    expect(within(dialog).queryByText('PRODUCTION')).toBeNull();
    expect(within(dialog).getByRole('button', { name: /^Open/ })).toHaveClass('primary');
  });
});

describe('context bar edge and banner order', () => {
  it('puts READ-ONLY before PRODUCTION so PRODUCTION sits directly above the facts', async () => {
    mockBackend();
    render(<App />);
    await screen.findByRole('navigation', { name: 'Screens' });
    await emitBackendEvent(
      'context_changed',
      ctx({ production: true, read_only: true, matched_pattern: 'prod-*' }),
    );
    const bar = screen.getByRole('banner', { name: 'Context' });
    const banners = [...bar.querySelectorAll('.banner')].map((b) => b.textContent ?? '');
    expect(banners[0]).toContain('READ-ONLY');
    expect(banners[1]).toContain('PRODUCTION');
    expect(bar).toHaveClass('production-frame');
    expect(bar.querySelector('.banner.production')?.nextElementSibling).toBe(
      bar.querySelector('.context-facts'),
    );
  });
});
