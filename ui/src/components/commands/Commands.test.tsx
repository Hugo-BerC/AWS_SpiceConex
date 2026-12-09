// Run Command UI (spec run-command requirements 3.1, 4.4, 5.2, 10.1 to 10.4, 10.7). The backend is
// the mocked `invoke`: the tests check what the screens send and how they render what comes back.
import { act, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../App';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import { Monitor } from './Monitor';
import {
  cmdRun,
  ctx,
  emitBackendEvent,
  fleet,
  mockBackend,
  node,
  planDto,
  PLAN_ID,
} from '../../test-utils';

const N1 = 'i-0123456789abcdef0';
const N2 = 'i-0123456789abcdef1';
function calls(cmd: string): unknown[][] {
  return vi
    .mocked(invoke)
    .mock.calls.filter((c) => c[0] === cmd)
    .map((c) => [c[1]]);
}

async function open(over: Record<string, unknown> = {}, context = ctx()) {
  mockBackend({
    execute_mode_status: { on: true, seconds_left: 900 },
    ...over,
  });
  const view = render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('context_changed', context);
  await emitBackendEvent(
    'fleet_loaded',
    fleet(context.generation, [
      node(N1, { name: 'web-01', platform: 'Linux' }),
      node(N2, { name: 'web-02', platform: 'Linux' }),
      node('mi-0123456789abcdef0', {
        kind: 'Hybrid',
        name: 'db-01',
        readiness: 'NotReady',
        not_ready_cause: 'ConnectionLost',
      }),
    ]),
  );
  await userEvent.click(
    within(screen.getByRole('navigation', { name: 'Screens' })).getByRole('button', {
      name: 'Commands',
    }),
  );
  await screen.findByText(/Execute mode:/);
  return view;
}

async function createPlan(script = 'systemctl status nginx') {
  await userEvent.click(screen.getByLabelText(`Target ${N1}`));
  await userEvent.click(screen.getByLabelText(`Target ${N2}`));
  await userEvent.type(screen.getByRole('textbox', { name: /^Commands \(/ }), script);
  await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
}

beforeEach(() => {
  vi.restoreAllMocks();
});
afterEach(() => {
  vi.useRealTimers();
});

describe('execute mode (10.1)', () => {
  it('is shown in text, off by default, and the plan form is disabled with the reason', async () => {
    await open({ execute_mode_status: { on: false, seconds_left: 0 } });
    expect(screen.getByText('Execute mode: OFF')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Create plan' })).toBeDisabled();
    expect(screen.getByText(/Execute mode is off for this context/)).toBeInTheDocument();
    expect(screen.getByLabelText(`Target ${N1}`)).toBeDisabled();
  });

  it('turns on with one action and shows the countdown as text', async () => {
    await open({
      execute_mode_status: { on: false, seconds_left: 0 },
      set_execute_mode: { on: true, seconds_left: 900 },
    });
    await userEvent.click(screen.getByRole('button', { name: 'Turn on for this context' }));
    expect(calls('set_execute_mode')).toEqual([[{ on: true }]]);
    expect(await screen.findByText(/Execute mode: ON, 15:00 left/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Turn off' })).toBeEnabled();
  });

  it('read-only context: the button is disabled and the reason is text', async () => {
    await open({ execute_mode_status: { on: false, seconds_left: 0 } }, ctx({ read_only: true }));
    expect(screen.getByRole('button', { name: 'Turn on for this context' })).toBeDisabled();
    expect(screen.getAllByText('This context is read-only').length).toBeGreaterThan(0);
  });

  it('production: shows the PRODUCTION text label and the 5 minute note', async () => {
    await open({}, ctx({ production: true, matched_pattern: 'prod-*' }));
    expect(screen.getAllByText('PRODUCTION').length).toBeGreaterThan(0);
    expect(screen.getByText(/ends after 5 minutes/)).toBeInTheDocument();
  });
});

describe('plan form', () => {
  it('sends the document as a fixed key, targets, script and numeric limits', async () => {
    await open({ plan_command: planDto() });
    await createPlan();
    expect(calls('plan_command')).toEqual([
      [
        {
          request: {
            document: 'shell',
            node_ids: [N1, N2],
            commands: 'systemctl status nginx',
            max_concurrency: 5,
            max_errors: 0,
            timeout_seconds: 600,
          },
        },
      ],
    ]);
  });

  it('has no document name field, no tag targets and no percentage input', async () => {
    await open();
    expect(screen.queryByLabelText(/tag/i)).toBeNull();
    expect(screen.queryByText(/%/)).toBeNull();
    // The two document radios of the plan form. The preset choice sits outside the form.
    const form = screen.getByRole('form', { name: 'Plan form' });
    expect(within(form).getAllByRole('radio')).toHaveLength(2);
  });

  it('a node that is not Online is shown disabled with the reason', async () => {
    await open();
    expect(screen.getByLabelText('Target mi-0123456789abcdef0')).toBeDisabled();
    expect(screen.getByText('not Online (ConnectionLost)')).toBeInTheDocument();
  });

  it('refuses 101 lines and a production concurrency above 10 before any call', async () => {
    await open({ plan_command: planDto() }, ctx({ production: true }));
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await userEvent.click(screen.getByRole('textbox', { name: /^Commands \(/ }));
    await userEvent.paste('echo\n'.repeat(101));
    await userEvent.clear(screen.getByLabelText(/^Concurrency/));
    await userEvent.type(screen.getByLabelText(/^Concurrency/), '11');
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(screen.getByText('At most 100 lines')).toBeInTheDocument();
    expect(screen.getByText('Whole number from 1 to 10')).toBeInTheDocument();
    expect(calls('plan_command')).toHaveLength(0);
  });

  it('shows a denied action and keeps the form editable (10.7)', async () => {
    await open({
      plan_command: () => {
        throw {
          kind: 'AccessDenied',
          user_message: 'Access denied',
          detail_redacted: '',
          denied_action: { action: 'ssm:DescribeDocument', resource: null },
          recoverable: true,
        } satisfies AppErrorDto;
      },
    });
    await createPlan();
    expect(await screen.findByText('ssm:DescribeDocument')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Create plan' })).toBeEnabled();
    expect(screen.getByRole('textbox', { name: /^Commands \(/ })).toBeEnabled();
    expect(calls('describe_document')).toHaveLength(0);
  });
});

describe('review (3.1, 10.2)', () => {
  it('shows every plan field, one Execute button, focus on the heading, no inputs or dialogs', async () => {
    await open(
      {
        plan_command: planDto({ production: true, matched_pattern: 'prod-*' }),
      },
      ctx({ production: true, matched_pattern: 'prod-*' }),
    );
    await createPlan();
    const heading = await screen.findByRole('heading', { name: /Review plan 7f3a91c2/ });
    expect(heading).toHaveFocus();
    for (const text of [
      '123456789012',
      'us-east-1',
      'arn:aws:sts::123456789012:assumed-role/Dev/alice',
      'AWS-RunShellScript',
      'Amazon',
      '0123456789abcdef',
      'ARBITRARY CODE',
      'systemctl status nginx',
      'web-01',
      'mi-0123456789abcdef0',
      'Concurrency 5',
      'Delivery timeout 600 s',
      'Cancel is a request. AWS gives no guarantee that the command or process stops.',
      'may be visible in CloudTrail',
    ]) {
      expect(
        screen.getAllByText(new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))).length,
      ).toBeGreaterThan(0);
    }
    expect(within(heading).getByText('PRODUCTION')).toBeInTheDocument();
    const execute = screen.getAllByRole('button', { name: /^Execute/ });
    expect(execute).toHaveLength(1);
    expect(execute[0]).toHaveTextContent('Execute on 2 nodes');
    expect(execute[0]).toHaveClass('danger');
    expect(screen.queryByRole('dialog')).toBeNull();
    // The review has no field for typed confirmation: only the script box and buttons.
    const review = screen.getByRole('region', { name: /Review plan/ });
    expect(within(review).queryByRole('textbox')).toBeNull();
    expect(review.querySelectorAll('input, textarea, select')).toHaveLength(0);
    // Enter on load does nothing.
    await userEvent.keyboard('{Enter}');
    expect(calls('execute_plan')).toHaveLength(0);
  });

  it('non-production uses the primary style and no PRODUCTION label in the review', async () => {
    await open({ plan_command: planDto() });
    await createPlan();
    const heading = await screen.findByRole('heading', { name: /Review plan/ });
    expect(within(heading).queryByText('PRODUCTION')).toBeNull();
    expect(screen.getByRole('button', { name: /^Execute/ })).toHaveClass('primary');
  });

  it('Execute sends only the plan id, opens no dialog and moves focus to the monitor heading', async () => {
    await open({ plan_command: planDto(), execute_plan: cmdRun() });
    await createPlan();
    await userEvent.click(await screen.findByRole('button', { name: /^Execute/ }));
    expect(calls('execute_plan')).toEqual([[{ plan_id: PLAN_ID }]]);
    expect(screen.queryByRole('dialog')).toBeNull();
    const monitor = await screen.findByRole('heading', { name: /^Run 7f3a91c2/ });
    expect(monitor).toHaveFocus();
  });

  it('a double click runs one execute call', async () => {
    await open({ plan_command: planDto(), execute_plan: cmdRun() });
    await createPlan();
    const button = await screen.findByRole('button', { name: /^Execute/ });
    await userEvent.dblClick(button);
    expect(calls('execute_plan')).toHaveLength(1);
  });

  it('an outdated plan shows the reason and a way back with the form values kept', async () => {
    await open({
      plan_command: planDto(),
      execute_plan: () => {
        throw {
          kind: 'TargetsChanged',
          user_message: 'x',
          detail_redacted: 'now: i-0123456789abcdef0',
          denied_action: null,
          recoverable: true,
        } satisfies AppErrorDto;
      },
    });
    await createPlan('echo kept');
    await userEvent.click(await screen.findByRole('button', { name: /^Execute/ }));
    expect(
      await screen.findByText('The target set changed since the plan. Review the new set.'),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Create a new plan' }));
    expect(screen.getByRole('textbox', { name: /^Commands \(/ })).toHaveValue('echo kept');
    expect(screen.getByLabelText(`Target ${N1}`)).toBeChecked();
    expect(screen.getByRole('button', { name: 'Create plan' })).toHaveFocus();
  });

  it('announces the plan in the polite live region', async () => {
    await open({ plan_command: planDto() });
    await createPlan();
    await screen.findByRole('heading', { name: /Review plan/ });
    const live = document.querySelector('[aria-live="polite"]');
    expect(live).toHaveTextContent('Plan ready');
  });
});

describe('monitor and cancel (4.4, 5.2, 10.3, 10.4)', () => {
  async function monitor(over: Record<string, unknown> = {}, context = ctx()) {
    await open({ plan_command: planDto(), ...over }, context);
    await createPlan();
    await userEvent.click(await screen.findByRole('button', { name: /^Execute/ }));
    await screen.findByRole('heading', { name: /^Run 7f3a91c2/ });
  }

  it('shows AWS strings verbatim next to the chip and the counters', async () => {
    await monitor({ execute_plan: cmdRun() });
    const row = screen.getByRole('row', { name: /i-0123456789abcdef0/ });
    expect(within(row).getByText('running')).toBeInTheDocument();
    expect(within(row).getAllByText('InProgress')).toHaveLength(2);
    expect(
      screen.getByText(/Targets 2, completed 0, errors 0, delivery timed out 0/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Calls made: 2/)).toBeInTheDocument();
  });

  it('cancel is one click, shows the request state and the fixed text', async () => {
    await monitor({
      execute_plan: cmdRun(),
      cancel_command: cmdRun({ state: 'CancelRequested' }),
    });
    await userEvent.click(screen.getByRole('button', { name: 'Cancel command' }));
    expect(calls('cancel_command')).toEqual([[{ run_id: PLAN_ID, node_ids: null }]]);
    expect(await screen.findByText('CANCEL REQUESTED')).toBeInTheDocument();
    expect(
      screen.getByText(/The command is still shown as running until AWS reports otherwise/),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText(/Cancel is a request\. AWS gives no guarantee/).length,
    ).toBeGreaterThan(0);
    expect(screen.getByRole('button', { name: 'Cancel command' })).toBeDisabled();
  });

  it('cancel selected nodes sends only the picked ids', async () => {
    await monitor({ execute_plan: cmdRun(), cancel_command: cmdRun({ state: 'CancelRequested' }) });
    await userEvent.click(screen.getByLabelText(`Cancel ${N1}`));
    await userEvent.click(screen.getByRole('button', { name: 'Cancel selected nodes' }));
    expect(calls('cancel_command')).toEqual([[{ run_id: PLAN_ID, node_ids: [N1] }]]);
  });

  it('a cancel error says "Cancel not confirmed" and keeps the state', async () => {
    await monitor({
      execute_plan: cmdRun(),
      cancel_command: () => {
        throw {
          kind: 'Network',
          user_message: 'x',
          detail_redacted: '',
          denied_action: null,
          recoverable: true,
        };
      },
    });
    await userEvent.click(screen.getByRole('button', { name: 'Cancel command' }));
    expect(await screen.findByText(/Cancel not confirmed/)).toBeInTheDocument();
    expect(screen.queryByText('CANCEL REQUESTED')).toBeNull();
    expect(screen.getByRole('button', { name: 'Cancel command' })).toBeEnabled();
  });

  it('a read-only context disables cancel and says why', () => {
    render(
      <Monitor
        run={cmdRun()}
        production={false}
        readOnly
        monitoring={false}
        presetRows={null}
        onRun={vi.fn()}
        onMonitoring={vi.fn()}
        onBack={vi.fn()}
        onClear={vi.fn()}
        announce={vi.fn()}
      />,
    );
    expect(screen.getByRole('button', { name: 'Cancel command' })).toBeDisabled();
    expect(screen.getByText('This context is read-only')).toBeInTheDocument();
  });

  it('Stop monitoring says the command may still run and never says timed out', async () => {
    await monitor({ execute_plan: cmdRun() });
    await userEvent.click(screen.getByRole('button', { name: 'Stop monitoring' }));
    expect(
      screen.getByText('Monitoring stopped. The command may still be running on AWS.'),
    ).toBeInTheDocument();
    expect(screen.queryByText(/timed out(?!\s*0)/i)).toBeNull();
    expect(document.querySelector('[aria-live="polite"]')).toHaveTextContent('Monitoring stopped');
  });

  it('polls on the schedule the backend returned and announces a finished node', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    await monitor({
      execute_plan: cmdRun(),
      poll_command: cmdRun({
        state: 'Finished',
        command_status: 'Success',
        completed_count: 2,
        nodes: cmdRun().nodes.map((n) => ({ ...n, chip: 'ok', terminal: true, status: 'Success' })),
      }),
    });
    expect(calls('poll_command')).toHaveLength(0);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3100);
    });
    expect(calls('poll_command')).toEqual([[{ run_id: PLAN_ID }]]);
    expect(await screen.findByText('Finished: Success')).toBeInTheDocument();
    expect(
      screen.getByText(/Targets 2, completed 2, errors 0, delivery timed out 0/),
    ).toBeInTheDocument();
    expect(document.querySelector('[aria-live="polite"]')).toHaveTextContent('finished');
    await act(async () => {
      await vi.advanceTimersByTimeAsync(20_000);
    });
    expect(calls('poll_command')).toHaveLength(1);
  });

  it('outcome unknown offers a search and no resend', async () => {
    await monitor({
      execute_plan: cmdRun({
        state: 'OutcomeUnknown',
        command_id: null,
        nodes: [],
        find_available: true,
        command_status: '',
      }),
      find_command: cmdRun({
        state: 'OutcomeUnknown',
        command_id: null,
        nodes: [],
        find_available: true,
        notice: 'Not found, which does not prove it was not sent.',
      }),
    });
    expect(screen.getByRole('note')).toHaveTextContent(/Send outcome unknown/);
    expect(screen.queryByRole('button', { name: /resend/i })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Search for command' }));
    expect(calls('find_command')).toEqual([[{ run_id: PLAN_ID }]]);
    expect(
      await screen.findByText('Not found, which does not prove it was not sent.'),
    ).toBeInTheDocument();
  });

  it('output is text only: markup and a hostile node name create no element', async () => {
    const hostile = '<img src=x onerror=alert(1)><script>1</script>';
    await monitor({
      execute_plan: cmdRun({
        nodes: cmdRun().nodes.map((n, i) => (i === 0 ? { ...n, name: hostile } : n)),
        notice: hostile,
      }),
      get_invocation_output: {
        node_id: N1,
        chip: 'ok',
        status: 'Success',
        status_details: 'Success',
        stdout: hostile,
        stderr: hostile,
        stdout_truncated: true,
        stderr_truncated: false,
        not_visible_yet: false,
      },
    });
    await userEvent.click(screen.getByRole('button', { name: `Open output of ${N1}` }));
    expect(calls('get_invocation_output')).toEqual([[{ run_id: PLAN_ID, node_id: N1 }]]);
    const panel = await screen.findByRole('region', { name: `Output of ${N1}` });
    expect(within(panel).getAllByText(hostile).length).toBeGreaterThan(0);
    expect(document.querySelectorAll('img, script').length).toBe(0);
    expect(panel).toHaveTextContent('Output may be longer. Full output is not kept by SpiceConex.');
  });

  it('a node that is not visible yet cannot open output', async () => {
    await monitor({
      execute_plan: cmdRun({
        nodes: cmdRun().nodes.map((n, i) =>
          i === 0 ? { ...n, not_visible_yet: true, chip: 'running', status: 'Pending' } : n,
        ),
      }),
    });
    expect(screen.getByRole('button', { name: `Open output of ${N1}` })).toBeDisabled();
    expect(screen.getByText('not visible yet')).toBeInTheDocument();
  });

  it('a denied read keeps the other nodes and shows the action', async () => {
    await monitor({
      execute_plan: cmdRun({
        denied_action: { action: 'ssm:ListCommandInvocations', resource: null },
      }),
    });
    expect(screen.getByText('ssm:ListCommandInvocations')).toBeInTheDocument();
    expect(screen.getAllByText('web-02').length).toBeGreaterThan(0);
  });

  it('Back leaves the run reachable and says it is not monitored', async () => {
    await monitor({ execute_plan: cmdRun() });
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(
      screen.getByText(/is not monitored\. The command may still be running on AWS/),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: /^Open run/ }));
    expect(await screen.findByRole('heading', { name: /^Run 7f3a91c2/ })).toBeInTheDocument();
  });
});

describe('leaving the screen', () => {
  it('keeps the typed script and the selection when you come back', async () => {
    await open();
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await userEvent.type(screen.getByRole('textbox', { name: /^Commands \(/ }), 'echo kept');
    const rail = within(screen.getByRole('navigation', { name: 'Screens' }));
    await userEvent.click(rail.getByRole('button', { name: 'Fleet' }));
    await userEvent.click(rail.getByRole('button', { name: 'Commands' }));
    expect(await screen.findByRole('textbox', { name: /^Commands \(/ })).toHaveValue('echo kept');
    expect(screen.getByLabelText(`Target ${N1}`)).toBeChecked();
  });
});

describe('context change', () => {
  it('clears the plan, the run and the form', async () => {
    await open({ plan_command: planDto() });
    await createPlan();
    await screen.findByRole('heading', { name: /Review plan/ });
    await emitBackendEvent('context_changed', ctx({ generation: 2, account_id: '999988887777' }));
    expect(screen.queryByRole('heading', { name: /Review plan/ })).toBeNull();
    expect(screen.getByRole('textbox', { name: /^Commands \(/ })).toHaveValue('');
  });
});
