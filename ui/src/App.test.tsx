import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { describe, expect, it } from 'vitest';
import App from './App';
import type { PreflightDto } from './generated/PreflightDto';
import {
  ctx,
  emitBackendEvent,
  fleet,
  mockBackend,
  node,
  profileList,
  Reject,
  run,
  settings,
} from './test-utils';

async function start(over: Record<string, unknown> = {}) {
  mockBackend(over);
  const view = render(<App />);
  // Let the start-up commands and subscriptions settle.
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('warning', 'ready');
  return view;
}

const tab = (name: string) => userEvent.click(screen.getByRole('button', { name }));

describe('production banner (spec production-safety 1.3)', () => {
  it('shows PRODUCTION as text with a non-colour frame and the full account ID', async () => {
    const { container } = await start();
    await emitBackendEvent(
      'context_changed',
      ctx({ production: true, matched_pattern: 'prod-*', profile: 'prod-eu' }),
    );
    const banner = screen.getByRole('alert');
    expect(banner).toHaveTextContent('PRODUCTION');
    expect(banner).toHaveTextContent('prod-*');
    expect(container.querySelector('.production-frame')).not.toBeNull();
    expect(screen.getByTestId('ctx-account')).toHaveTextContent('123456789012');
  });

  it('shows no banner for a plain context', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx());
    expect(screen.queryByText(/PRODUCTION/)).toBeNull();
  });

  it('shows the one-time notice when no pattern is set, and keeps it dismissed', async () => {
    await start({ get_settings: settings({ patterns_empty: true }) });
    const notice = await screen.findByText(/no context is marked PRODUCTION/);
    expect(notice).toBeInTheDocument();
    await userEvent.click(within(notice.closest('div') as HTMLElement).getByText('Dismiss'));
    expect(screen.queryByText(/no context is marked PRODUCTION/)).toBeNull();
    expect(window.localStorage.getItem('spiceconex.markerNoticeDismissed')).toBe('1');
  });
});

describe('profile discovery explanation', () => {
  it('says which file was read, how many profiles were found and what was skipped', async () => {
    await start({
      list_profiles: {
        ...profileList([{ name: 'dev', kind: 'sso' }]),
        skipped: [
          { header: '[sso-session corp]', reason: 'an sso-session section, not a profile' },
        ],
      },
    });
    const box = screen.getByRole('status', { name: 'Profile discovery' });
    expect(box).toHaveTextContent('1 profile found in /Users/test/.aws/config.');
    expect(box).toHaveTextContent('[sso-session corp]: an sso-session section, not a profile');
  });
  it('explains an empty list with the path that was tried', async () => {
    await start({
      list_profiles: { ...profileList([]), file_state: 'not_found' },
    });
    expect(screen.getByTestId('profile-discovery-text')).toHaveTextContent(
      'No AWS config file was found at /Users/test/.aws/config',
    );
  });
  it('shows nothing extra when profiles were found and none skipped', async () => {
    await start();
    expect(screen.queryByRole('status', { name: 'Profile discovery' })).toBeNull();
  });
});
describe('context change clears data', () => {
  it('drops fleet, selection, runs and errors, and ignores a late fleet of the old generation', async () => {
    await start({ open_session: { runs: [], confirmation: null, warning: null } });
    await emitBackendEvent('context_changed', ctx({ generation: 1 }));
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await emitBackendEvent('run_state_changed', [run()]);
    expect(screen.getByText('i-0000000000000001')).toBeInTheDocument();
    await userEvent.click(screen.getByLabelText('Select i-0000000000000001'));
    expect(screen.getByRole('button', { name: 'Open 1 session' })).toBeEnabled();
    // An error from the old context.
    mockBackend({ list_profiles: profileList([]), load_fleet: new Error('x') });
    await userEvent.click(screen.getByRole('button', { name: 'Load fleet' }));
    await screen.findByText('Unexpected error');

    await emitBackendEvent('context_changed', ctx({ generation: 2, account_id: '210987654321' }));
    expect(screen.queryByText('i-0000000000000001')).toBeNull();
    expect(screen.queryByText('Unexpected error')).toBeNull();
    expect(screen.getByRole('button', { name: 'Open 0 sessions' })).toBeDisabled();
    await tab('Sessions');
    expect(screen.queryByText(/i-0123456789abcdef0/)).toBeNull();
    expect(screen.getByText(/No sessions/)).toBeInTheDocument();

    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000002')]));
    await tab('Fleet');
    expect(screen.queryByText('i-0000000000000002')).toBeNull();
    await emitBackendEvent('fleet_loaded', fleet(2, [node('i-0000000000000003')]));
    expect(screen.getByText('i-0000000000000003')).toBeInTheDocument();
  });

  it('clears the context bar to none when the backend context is gone', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('context_changed', null);
    expect(screen.getByTestId('ctx-account')).toHaveTextContent('none');
  });
});

describe('hostile text is rendered as text', () => {
  const hostile = [
    '<img src=x onerror=alert(1)>',
    '<script>alert(2)</script>',
    '\u001b[2J\u001b[H',
    '\u001b]52;c;ZXZpbA==\u0007',
  ];

  it('fleet names, tags and platform', async () => {
    const { container } = await start();
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent(
      'fleet_loaded',
      fleet(
        1,
        hostile.map((h, i) =>
          node(`i-000000000000000${i}`, {
            name: h,
            platform: h,
            tags: { [`k${i}`]: h },
            not_ready_cause: h,
          }),
        ),
      ),
    );
    expect(container.querySelector('img,script,iframe')).toBeNull();
    const table = screen.getByRole('table');
    for (const h of hostile) expect(table.textContent).toContain(h);
  });

  it('error messages and details', async () => {
    const { container } = await start();
    await emitBackendEvent('context_changed', ctx());
    mockBackend({
      load_fleet: new Reject({
        kind: 'Internal',
        user_message: hostile[0],
        detail_redacted: `${hostile[1]} ${hostile[2]} ${hostile[3]}`,
        denied_action: null,
        recoverable: true,
      }),
    });
    await userEvent.click(screen.getByRole('button', { name: 'Load fleet' }));
    const list = await screen.findByRole('alert');
    expect(container.querySelector('img,script')).toBeNull();
    expect(list.textContent).toContain(hostile[0]);
    expect(list.textContent).toContain(hostile[3]);
  });

  it('the confirmation dialog', async () => {
    const { container } = await start();
    await emitBackendEvent('context_changed', ctx({ production: true }));
    mockBackend({
      open_session: {
        runs: [],
        warning: null,
        confirmation: {
          token: 'a'.repeat(32),
          prompt: {
            account_id: '123456789012',
            region: 'us-east-1',
            principal_arn: hostile[0] ?? '',
            targets: [hostile[1] ?? ''],
            operation: 'shell session',
            ports: [],
            matched_pattern: null,
            requirement: { kind: 'production', count: null },
          },
        },
      },
    });
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await userEvent.click(screen.getByLabelText('Select i-0000000000000001'));
    await userEvent.click(screen.getByRole('button', { name: 'Open 1 session' }));
    const dialog = await screen.findByRole('dialog');
    expect(container.querySelector('img,script')).toBeNull();
    expect(dialog.textContent).toContain(hostile[1]);
  });
});

describe('denied action notice', () => {
  it('shows the action and the resource as given (already redacted by the backend)', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx());
    mockBackend({
      load_fleet: new Reject({
        kind: 'AccessDenied',
        user_message: 'Access denied',
        detail_redacted:
          'action=ssm:StartSession; resource=arn:aws:ec2:us-east-1:123456789012:instance/i-1',
        denied_action: {
          action: 'ssm:StartSession',
          resource: 'arn:aws:ec2:us-east-1:123456789012:instance/i-1',
        },
        recoverable: true,
      }),
    });
    await userEvent.click(screen.getByRole('button', { name: 'Load fleet' }));
    const notice = await screen.findByText('Access denied by AWS');
    const box = notice.closest('.denied') as HTMLElement;
    expect(box).toHaveTextContent('ssm:StartSession');
    expect(box).toHaveTextContent('arn:aws:ec2:us-east-1:123456789012:instance/i-1');
    expect(box.textContent).not.toMatch(/AKIA/);
  });
});

describe('preflight', () => {
  const missing: PreflightDto = {
    findings: [
      {
        tool: 'plugin',
        kind: 'missing',
        message: 'Session Manager plugin was not found',
        install_url: 'https://docs.aws.amazon.com/example/plugin',
      },
      {
        tool: 'aws_cli',
        kind: 'too_old',
        message: 'AWS CLI 2.8.9 is older than 2.9.0',
        install_url: 'https://docs.aws.amazon.com/example/cli',
      },
    ],
    cli_version: '2.8.9',
    plugin_version: null,
    connect_allowed: false,
  };

  it('disables connect actions and shows findings with links as text', async () => {
    await start({ preflight: missing });
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await userEvent.click(screen.getByLabelText('Select i-0000000000000001'));
    expect(screen.getByRole('button', { name: 'Open 1 session' })).toBeDisabled();
    await tab('Tunnels');
    expect(screen.getByRole('button', { name: 'Start tunnel' })).toBeDisabled();
    await tab('Preflight');
    expect(screen.getByText(/plugin was not found/)).toBeInTheDocument();
    expect(screen.getByText(/older than 2.9.0/)).toBeInTheDocument();
    expect(screen.getByText('https://docs.aws.amazon.com/example/cli')).toBeInTheDocument();
    expect(screen.queryByRole('link')).toBeNull();
  });

  it('re-enables connect actions after a clean re-check', async () => {
    await start({ preflight: missing });
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await userEvent.click(screen.getByLabelText('Select i-0000000000000001'));
    await tab('Preflight');
    mockBackend();
    await userEvent.click(screen.getByRole('button', { name: 'Check again' }));
    await screen.findByText(/Preflight OK/);
    await tab('Fleet');
    expect(screen.getByRole('button', { name: 'Open 1 session' })).toBeEnabled();
  });
});

describe('read-only context', () => {
  it('shows the marker and blocks connect actions', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx({ read_only: true }));
    expect(screen.getByText(/READ-ONLY context/)).toBeInTheDocument();
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await userEvent.click(screen.getByLabelText('Select i-0000000000000001'));
    expect(screen.getByRole('button', { name: 'Open 1 session' })).toBeDisabled();
  });
});

describe('demo banner', () => {
  it('is visible on every screen', async () => {
    await start({ get_settings: settings({ demo_enabled: true }) });
    for (const name of ['Fleet', 'Sessions', 'Tunnels', 'Preflight', 'Settings']) {
      await tab(name);
      expect(screen.getByText(/DEMO MODE/)).toBeInTheDocument();
    }
  });

  it('is absent outside demo mode', async () => {
    await start();
    expect(screen.queryByText(/DEMO MODE/)).toBeNull();
  });
});

describe('confirmation round trip', () => {
  it('sends only the token after an explicit Confirm press', async () => {
    await start();
    await emitBackendEvent('context_changed', ctx({ production: true }));
    const token = 'b'.repeat(32);
    mockBackend({
      open_session: {
        runs: [],
        warning: null,
        confirmation: {
          token,
          prompt: {
            account_id: '123456789012',
            region: 'us-east-1',
            principal_arn: 'arn:aws:sts::123456789012:assumed-role/Dev/alice',
            targets: ['web (i-0000000000000001)'],
            operation: 'shell session',
            ports: [],
            matched_pattern: 'prod-*',
            requirement: { kind: 'production', count: null },
          },
        },
      },
      confirm: { runs: [run()], confirmation: null, warning: null },
    });
    await emitBackendEvent('fleet_loaded', fleet(1, [node('i-0000000000000001')]));
    await userEvent.click(screen.getByLabelText('Select i-0000000000000001'));
    await userEvent.click(screen.getByRole('button', { name: 'Open 1 session' }));
    const dialog = await screen.findByRole('dialog');
    const confirmButton = within(dialog).getByRole('button', { name: 'Confirm' });
    expect(within(dialog).queryByRole('textbox')).toBeNull();
    expect(vi_calls('confirm')).toEqual([]);
    await userEvent.click(confirmButton);
    await screen.findByRole('tablist');
    expect(vi_calls('confirm')).toEqual([{ confirmation_token: token }]);
  });
});

describe('quit dialog', () => {
  it('lists the running runs and stops all with quit', async () => {
    await start();
    await emitBackendEvent('quit_requested', [run({ node_id: 'i-0aaaaaaaaaaaaaaaa' })]);
    const dialog = await screen.findByRole('dialog');
    expect(dialog).toHaveTextContent('i-0aaaaaaaaaaaaaaaa');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Stop all and quit' }));
    expect(vi_calls('stop_all')).toEqual([{ quit: true }]);
  });
});

function vi_calls(cmd: string): unknown[] {
  return vi_invoke_calls()
    .filter(([c]) => c === cmd)
    .map(([, a]) => a);
}

function vi_invoke_calls(): [string, unknown][] {
  return (invoke as unknown as { mock: { calls: [string, unknown][] } }).mock.calls;
}

describe('area navigation', () => {
  const entries = [
    ['Connect', ['Fleet', 'Sessions', 'Tunnels']],
    ['Remote execution', ['Commands', 'Automation']],
    ['Databases', ['RDS', 'Aurora', 'DynamoDB']],
    ['Storage', ['EFS', 'FSx', 'EBS', 'S3']],
    ['Network', ['Route 53', 'CloudFront', 'ACM']],
    ['Containers', ['ECS', 'EKS']],
    ['Inventory', ['Inventory']],
    ['Performance', ['Disk performance']],
  ] as const;
  for (const demo of [false, true]) {
    it(`renders every area entry, Inventory, Run Command and Automation included (${demo ? 'demo' : 'real'} mode)`, async () => {
      await start({ get_settings: settings({ demo_enabled: demo }) });
      const nav = screen.getByRole('navigation', { name: 'Screens' });
      for (const [area, tabs] of entries) {
        const group = within(nav).getByRole('group', { name: area });
        for (const t of tabs) expect(within(group).getByRole('button', { name: t })).toBeEnabled();
      }
      expect(within(nav).getByRole('button', { name: 'Preflight' })).toBeInTheDocument();
      expect(within(nav).getByRole('button', { name: 'Settings' })).toBeInTheDocument();
      await tab('Inventory');
      expect(within(nav).getByRole('button', { name: 'Inventory' })).toHaveAttribute(
        'aria-current',
        'page',
      );
    });
  }
});
