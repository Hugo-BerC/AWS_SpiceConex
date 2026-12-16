// The node pickers of Commands and Automation with the real App store: they load the fleet when
// it is not loaded yet, list every node with name, ID, platform and ping status, explain why a
// node cannot be chosen, and report their source and counts to the Log panel.
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { describe, expect, it, vi } from 'vitest';
import App from '../../App';
import { ctx, emitBackendEvent, fleet, mockBackend, node } from '../../test-utils';

const ON = 'i-0123456789abcdef0';
const OFF = 'i-0123456789abcdef1';
const BARE = 'i-0123456789abcdef2';

function calls(cmd: string): unknown[] {
  return vi
    .mocked(invoke)
    .mock.calls.filter((c) => c[0] === cmd)
    .map((c) => c[1]);
}

const rows = (generation: number) =>
  fleet(generation, [
    node(ON, { name: 'web-01', platform: 'Linux' }),
    node(OFF, {
      name: 'web-02',
      platform: 'Linux',
      readiness: 'NotReady',
      not_ready_cause: 'ConnectionLost',
    }),
    node(BARE, {
      name: 'legacy',
      managed: false,
      readiness: 'NotReady',
      not_ready_cause: 'NotManaged',
    }),
  ]);

async function openScreen(name: 'Commands' | 'Automation', loadFleet: unknown) {
  mockBackend({
    execute_mode_status: { on: true, seconds_left: 900 },
    load_fleet: loadFleet,
    automation_list_documents: { items: [], next_token: null },
  });
  render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('context_changed', ctx());
  await userEvent.click(
    within(screen.getByRole('navigation', { name: 'Screens' })).getByRole('button', { name }),
  );
}

describe('node picker wiring', () => {
  it('Commands loads the fleet itself and lists every node with the reason it is not selectable', async () => {
    await openScreen('Commands', () => rows(ctx().generation));
    await screen.findByLabelText(`Target ${ON}`);
    expect(calls('load_fleet')).toEqual([{ refresh: false }]);
    expect(screen.getByLabelText(`Target ${ON}`)).toBeEnabled();
    expect(screen.getByLabelText(`Target ${OFF}`)).toBeDisabled();
    expect(screen.getByLabelText(`Target ${BARE}`)).toBeDisabled();
    expect(screen.getByText('not managed by SSM')).toBeInTheDocument();
    expect(screen.getByText('not Online (ConnectionLost)')).toBeInTheDocument();
    expect(screen.getByText('3 nodes, 1 selectable')).toBeInTheDocument();
    const list = screen.getByRole('table', { name: 'Nodes' });
    expect(within(list).getByText('web-01')).toBeInTheDocument();
    expect(within(list).getAllByText('Linux')).toHaveLength(2);
    expect(within(list).getByText('Online')).toBeInTheDocument();
    await waitFor(() =>
      expect(calls('log_picker')).toContainEqual({
        screen: 'commands',
        origin: 'loaded-on-open',
        total: 3,
        managed: 2,
        selectable: 1,
      }),
    );
    expect(calls('log_picker')).toContainEqual({
      screen: 'commands',
      origin: 'fleet-store',
      total: 3,
      managed: 2,
      selectable: 1,
    });
  });

  it('uses the fleet the Fleet screen loaded without a second call', async () => {
    mockBackend({ execute_mode_status: { on: true, seconds_left: 900 } });
    render(<App />);
    await screen.findByRole('navigation', { name: 'Screens' });
    await emitBackendEvent('context_changed', ctx());
    await emitBackendEvent('fleet_loaded', rows(ctx().generation));
    await userEvent.click(
      within(screen.getByRole('navigation', { name: 'Screens' })).getByRole('button', {
        name: 'Commands',
      }),
    );
    await screen.findByLabelText(`Target ${ON}`);
    expect(calls('load_fleet')).toEqual([]);
  });

  it('explains a fleet where SSM lists no node instead of an empty list', async () => {
    const denied = fleet(ctx().generation, [
      node(ON, { name: 'web-01', managed: false, readiness: 'Unknown' }),
    ]);
    await openScreen('Commands', () => denied);
    await screen.findByLabelText(`Target ${ON}`);
    expect(
      screen.getByText('SSM status unknown (ssm:DescribeInstanceInformation was refused)'),
    ).toBeInTheDocument();
    expect(screen.getByText(/No node is listed as managed by SSM/)).toBeInTheDocument();
  });

  it('the patch hint in Automation opens Commands with the patch baseline form', async () => {
    await openScreen('Automation', () => rows(ctx().generation));
    await userEvent.type(await screen.findByLabelText('Search by name (AWS)'), 'patch');
    await userEvent.click(
      screen.getByRole('button', { name: 'Open AWS-RunPatchBaseline in Commands' }),
    );
    expect(await screen.findByRole('radio', { name: 'Patch baseline' })).toBeChecked();
  });

  it('Automation also loads the fleet when it opens', async () => {
    await openScreen('Automation', () => rows(ctx().generation));
    await waitFor(() => expect(calls('load_fleet')).toEqual([{ refresh: false }]));
  });
});
