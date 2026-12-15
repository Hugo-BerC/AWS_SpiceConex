// Connectivity check preset UI (spec connectivity-preset 2.4, 4.8, 5.4, 6.1, 6.2, 6.3, 6.5). The
// backend is the mocked `invoke`: the tests check what the screens send and how they render.
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../App';
import type { ConnectivityResultDto } from '../../generated/ConnectivityResultDto';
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
import { summary } from './ConnectivityResults';

const N1 = 'i-0123456789abcdef0';
const N2 = 'i-0123456789abcdef1';
const WIN = 'i-0123456789abcdef2';
const SHA = 'a'.repeat(64);

function calls(cmd: string): unknown[][] {
  return vi
    .mocked(invoke)
    .mock.calls.filter((c) => c[0] === cmd)
    .map((c) => [c[1]]);
}

const presetPlan = () =>
  planDto({
    parameters: [
      {
        name: 'commands',
        values: ["DATA='ZGIuZXhhbXBsZSA1NDMyCg=='", '# connectivity-linux-v1: fixed script'],
        redacted: false,
      },
    ],
    preset: {
      id: 'connectivity-linux-v1',
      script_sha256: SHA,
      rows: [
        { host: 'db.internal.example', port: 5432 },
        { host: '10.0.0.5', port: 443 },
      ],
      fixed_script_text: 'Fixed script. It cannot be edited.',
      effect_text:
        'Opens outbound TCP connections from the node to the listed hosts and ports. Writes nothing.',
    },
  });

const cell = (index: number, kind: string, detail: string | null = null) => ({
  index,
  kind,
  detail,
  meaning: `meaning of ${kind}`,
});

const result = (
  id: string,
  kinds: string[],
  over: Partial<ConnectivityResultDto> = {},
): ConnectivityResultDto => ({
  node_id: id,
  chip: 'ok',
  status: 'Success',
  status_details: 'Success',
  not_visible_yet: false,
  tool: 'nc',
  tool_missing: false,
  tool_missing_text:
    'Tool missing: none of nc, ncat or /dev/tcp (with timeout and base64) is usable on this node',
  reported_by_node_text: 'Reported by the node',
  truncated: false,
  results: kinds.map((k, i) => cell(i, k)),
  raw_stdout: 'SCX1|TOOL|nc\n',
  raw_stderr: '',
  ...over,
});

async function open(over: Record<string, unknown> = {}) {
  mockBackend({ execute_mode_status: { on: true, seconds_left: 900 }, ...over });
  const view = render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  const context = ctx();
  await emitBackendEvent('context_changed', context);
  await emitBackendEvent(
    'fleet_loaded',
    fleet(context.generation, [
      node(N1, { name: 'web-01', platform: 'Linux' }),
      node(N2, { name: 'web-02', platform: 'Linux' }),
      node(WIN, { name: 'win-01', platform: 'Windows' }),
    ]),
  );
  await userEvent.click(
    within(screen.getByRole('navigation', { name: 'Screens' })).getByRole('button', {
      name: 'Commands',
    }),
  );
  await screen.findByText(/Execute mode:/);
  await userEvent.click(screen.getByRole('radio', { name: 'Connectivity check' }));
  return view;
}

async function fillRow(i: number, host: string, port: string) {
  const h = screen.getByLabelText(`Host, row ${i}`);
  const p = screen.getByLabelText(`Port, row ${i}`);
  await userEvent.clear(h);
  await userEvent.type(h, host);
  await userEvent.clear(p);
  await userEvent.type(p, port);
}

beforeEach(() => {
  vi.restoreAllMocks();
});

describe('form (6.1)', () => {
  it('offers the two choices, labelled fields, Linux nodes only and no script field', async () => {
    await open();
    expect(screen.getByRole('radio', { name: 'Custom command' })).not.toBeChecked();
    expect(screen.getByRole('radio', { name: 'Connectivity check' })).toBeChecked();
    expect(screen.getByLabelText('Host, row 1')).toBeInTheDocument();
    expect(screen.getByLabelText('Port, row 1')).toBeInTheDocument();
    expect(screen.getByLabelText(/^Concurrency/)).toBeInTheDocument();
    // A node of another platform is shown, disabled, with the reason.
    expect(screen.getByLabelText(`Target ${WIN}`)).toBeDisabled();
    expect(screen.getByText('not selectable: preset is Linux only')).toBeInTheDocument();
    expect(screen.getByLabelText(`Target ${N1}`)).toBeEnabled();
    // No field edits the script, and the custom form is gone.
    expect(screen.queryByRole('textbox', { name: /^Commands \(/ })).toBeNull();
    expect(screen.queryByRole('textbox', { name: /script/i })).toBeNull();
  });

  it('adds rows up to 20, removes down to 1 and sends rows as host and numeric port', async () => {
    await open({ plan_connectivity_check: presetPlan() });
    expect(screen.getByRole('button', { name: 'Remove row 1' })).toBeDisabled();
    for (let i = 2; i <= 20; i += 1) {
      await userEvent.click(screen.getByRole('button', { name: 'Add row' }));
    }
    expect(screen.getByRole('button', { name: 'Add row' })).toBeDisabled();
    expect(screen.getByText('20 of 20 rows')).toBeInTheDocument();
    for (let i = 20; i >= 2; i -= 1) {
      await userEvent.click(screen.getByRole('button', { name: `Remove row ${i}` }));
    }
    expect(screen.getByText('1 of 20 rows')).toBeInTheDocument();
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await userEvent.click(screen.getByLabelText(`Target ${N2}`));
    await fillRow(1, 'db.internal.example', '5432');
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(calls('plan_connectivity_check')).toEqual([
      [
        {
          request: {
            node_ids: [N1, N2],
            rows: [{ host: 'db.internal.example', port: 5432 }],
            max_concurrency: 5,
            max_errors: 0,
            timeout_seconds: 600,
          },
        },
      ],
    ]);
    expect(calls('plan_command')).toHaveLength(0);
    // Many keystrokes: slow under a loaded parallel run, not a behaviour limit.
  }, 15_000);

  it('shows errors next to the fields and sends nothing for hostile or bad values', async () => {
    await open({ plan_connectivity_check: presetPlan() });
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await fillRow(1, '; id', '70000');
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    const alerts = screen.getAllByRole('alert').map((a) => a.textContent ?? '');
    expect(alerts.some((a) => a.startsWith('Row 1:') && a.includes('Letters, digits'))).toBe(true);
    expect(alerts.some((a) => a.includes('Whole number from 1 to 65535'))).toBe(true);
    expect(screen.getByLabelText('Host, row 1')).toHaveAttribute('aria-invalid', 'true');
    expect(calls('plan_connectivity_check')).toHaveLength(0);
    for (const bad of ['a b', '$(id)', '`id`', 'é.example', '-e', 'a;b']) {
      await fillRow(1, bad, '80');
      await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
      expect(calls('plan_connectivity_check')).toHaveLength(0);
    }
    for (const ok of ['db.example', '10.0.0.5', '2001:db8::1', 'host_1']) {
      await fillRow(1, ok, '80');
      expect(screen.queryByText(/Letters, digits/)).toBeNull();
    }
    // Many keystrokes: slow under a loaded parallel run, not a behaviour limit.
  }, 15_000);
});

describe('review (2.4, 5.4, 6.2)', () => {
  async function review() {
    await open({
      plan_connectivity_check: presetPlan(),
      execute_plan: cmdRun({ preset: 'connectivity-linux-v1' }),
      get_connectivity_result: result(N1, ['OK']),
    });
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await fillRow(1, 'db.internal.example', '5432');
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    return screen.findByRole('region', { name: /Review plan/ });
  }

  it('shows the fixed script, version, hash and decoded rows, with no field to edit', async () => {
    const r = await review();
    expect(within(r).getByText('connectivity-linux-v1')).toBeInTheDocument();
    expect(within(r).getByText(/Fixed script\. It cannot be edited\./)).toBeInTheDocument();
    expect(within(r).getByText(SHA)).toBeInTheDocument();
    expect(within(r).getByText('db.internal.example')).toBeInTheDocument();
    expect(within(r).getByText('5432')).toBeInTheDocument();
    expect(within(r).getByLabelText('Script')).toHaveTextContent("DATA='ZGIuZXhhbXBsZSA1NDMyCg=='");
    expect(within(r).getByText(/Writes nothing/)).toBeInTheDocument();
    expect(r.querySelectorAll('input, textarea, select')).toHaveLength(0);
    expect(within(r).queryByRole('textbox')).toBeNull();
  });

  it('has one Execute button, opens no dialog and sends only the plan id', async () => {
    await review();
    expect(screen.queryByRole('dialog')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: /^Execute on/ }));
    expect(calls('execute_plan')).toEqual([[{ plan_id: PLAN_ID }]]);
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('results (4.8, 6.3, 6.5)', () => {
  const nodes = [
    {
      id: N1,
      name: 'web-01',
      chip: 'ok',
      terminal: true,
      not_visible_yet: false,
      status: 'Success',
      status_details: 'Success',
    },
    {
      id: N2,
      name: 'web-02',
      chip: 'ok',
      terminal: true,
      not_visible_yet: false,
      status: 'Success',
      status_details: 'Success',
    },
    {
      id: 'i-0123456789abcdef9',
      name: 'web-03',
      chip: 'failed',
      terminal: true,
      not_visible_yet: false,
      status: 'Failed',
      status_details: 'Failed',
    },
  ];

  async function finished(over: Record<string, unknown> = {}) {
    await open({
      plan_connectivity_check: presetPlan(),
      execute_plan: cmdRun({
        preset: 'connectivity-linux-v1',
        state: 'Finished',
        command_status: 'Success',
        nodes,
        target_count: 3,
      }),
      get_connectivity_result: (a: unknown) => {
        const id = (a as { node_id: string }).node_id;
        if (id === N1) {
          return result(id, ['OK', 'REFUSED'], {
            raw_stdout: '<img src=x onerror=alert(1)>\nSCX1|0|OK\n',
          });
        }
        if (id === N2) return result(id, ['TIMEOUT', 'UNREACHABLE']);
        return result(id, ['NO_RESULT', 'UNKNOWN'], {
          tool_missing: true,
          tool: null,
          status: 'Failed',
        });
      },
      ...over,
    });
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await fillRow(1, 'db.internal.example', '5432');
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    await userEvent.click(await screen.findByRole('button', { name: /^Execute on/ }));
    return screen.findByRole('region', { name: 'Connectivity results' });
  }

  it('is a table with a caption, scoped headers, one row per check and one column per node', async () => {
    const region = await finished();
    const table = await within(region).findByRole('table', {
      name: 'Connectivity results, reported by the node',
    });
    await waitFor(() => expect(within(table).getAllByText('OK').length).toBeGreaterThan(0));
    const colHeads = within(table).getAllByRole('columnheader');
    expect(colHeads).toHaveLength(4);
    for (const h of colHeads) expect(h).toHaveAttribute('scope', 'col');
    const rowHeads = within(table).getAllByRole('rowheader');
    expect(rowHeads.map((h) => h.textContent)).toEqual([
      'db.internal.example:5432',
      '10.0.0.5:443',
    ]);
    for (const h of rowHeads) expect(h).toHaveAttribute('scope', 'row');
    // All six kinds are words in cells, not only colours.
    for (const k of ['OK', 'REFUSED', 'TIMEOUT', 'UNREACHABLE', 'NO_RESULT', 'UNKNOWN']) {
      expect(within(table).getByText(k)).toBeInTheDocument();
    }
    expect(calls('get_connectivity_result')).toHaveLength(3);
  });

  it('shows the node status verbatim, a tool missing banner and the raw output collapsed', async () => {
    const region = await finished();
    await within(region).findByText(/Tool missing: none of nc, ncat or \/dev\/tcp/);
    const table = within(region).getByRole('table');
    expect(within(table).getByText(/, tool missing/)).toBeInTheDocument();
    expect(within(table).getAllByText('Success').length).toBe(2);
    expect(within(table).getByText('Failed, tool missing')).toBeInTheDocument();
    const details = region.querySelectorAll('details');
    expect(details).toHaveLength(3);
    for (const d of details) expect(d.open).toBe(false);
  });

  it('renders raw output as text and creates no element from it (4.8)', async () => {
    const region = await finished();
    await within(region).findByRole('table');
    await waitFor(() => expect(region.querySelectorAll('details')).toHaveLength(3));
    expect(region.querySelector('img')).toBeNull();
    expect(document.querySelector('img')).toBeNull();
    const box = within(region).getByLabelText(`stdout of ${N1}`);
    expect(box.textContent).toContain('<img src=x onerror=alert(1)>');
    expect(box.children).toHaveLength(0);
  });

  it('announces the counts once in the polite live region', async () => {
    await finished();
    const live = await screen.findByText(/^Results ready:/);
    expect(live.textContent).toBe(
      'Results ready: 1 OK, 1 refused, 1 timeout, 1 unreachable, 1 unknown, 1 no result',
    );
    expect(live.closest('[aria-live="polite"]')).not.toBeNull();
    expect(screen.getAllByText(/^Results ready:/)).toHaveLength(1);
  });

  it('says what a result proves without strong claims, and says it is reported by the node', async () => {
    const region = await finished();
    await within(region).findByRole('table');
    const text = (region.textContent ?? '').toLowerCase();
    for (const w of ['secure', 'healthy', 'allowed', 'reachable from elsewhere']) {
      expect(text).not.toContain(w);
    }
    expect(text).toContain('reported by the node');
  });
});

describe('summary text (6.5)', () => {
  it('lists only the kinds that occur', () => {
    const r = [result(N1, ['OK', 'OK', 'REFUSED']), result(N2, ['OK', 'TIMEOUT'])];
    expect(summary(r)).toBe('Results ready: 3 OK, 1 refused, 1 timeout');
  });
});
