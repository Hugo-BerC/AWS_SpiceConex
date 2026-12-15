// Patch baseline form (AWS-RunPatchBaseline): what the screen sends and how the review reads.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../App';
import { ctx, emitBackendEvent, fleet, mockBackend, node, planDto } from '../../test-utils';

const N1 = 'i-0123456789abcdef0';
const N2 = 'i-0123456789abcdef1';

const scanPlan = () =>
  planDto({
    document_name: 'AWS-RunPatchBaseline',
    effect_class: 'ReadOnly',
    parameters: [{ name: 'Operation', values: ['Scan'], redacted: false }],
  });

async function open(plan = scanPlan()) {
  mockBackend({
    execute_mode_status: { on: true, seconds_left: 900 },
    plan_patch_baseline: plan,
  });
  render(<App />);
  await screen.findByRole('navigation', { name: 'Screens' });
  await emitBackendEvent('context_changed', ctx());
  await emitBackendEvent(
    'fleet_loaded',
    fleet(1, [
      node(N1, { name: 'web-01', platform: 'Linux' }),
      node(N2, { name: 'win-01', platform: 'Windows' }),
    ]),
  );
  await userEvent.click(
    within(screen.getByRole('navigation', { name: 'Screens' })).getByRole('button', {
      name: 'Commands',
    }),
  );
  await screen.findByText(/Execute mode:/);
  await userEvent.click(screen.getByRole('radio', { name: 'Patch baseline' }));
}
const sent = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter((c) => c[0] === 'plan_patch_baseline')
    .map((c) => c[1]);

beforeEach(() => {
  vi.restoreAllMocks();
});

describe('patch baseline', () => {
  it('sends Scan with NoReboot by default and only the four parameters', async () => {
    await open();
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await userEvent.click(screen.getByLabelText(`Target ${N2}`));
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(sent()).toEqual([
      {
        request: {
          node_ids: [N1, N2],
          operation: 'Scan',
          reboot_option: 'NoReboot',
          install_override_list: null,
          baseline_override: null,
          max_concurrency: 5,
          max_errors: 0,
          timeout_seconds: 600,
        },
      },
    ]);
    expect(await screen.findByText(/Read only\. Scan reports missing patches/)).toBeInTheDocument();
    // The review has no script block for this document.
    expect(screen.queryByLabelText('Script')).not.toBeInTheDocument();
  });

  it('Install with a reboot option and an override list, shown as installing patches', async () => {
    await open(
      planDto({
        document_name: 'AWS-RunPatchBaseline',
        effect_class: 'Mutating',
        parameters: [{ name: 'Operation', values: ['Install'], redacted: false }],
      }),
    );
    await userEvent.click(screen.getByLabelText(`Target ${N1}`));
    await userEvent.click(screen.getByRole('radio', { name: /Install \(installs patches/ }));
    await userEvent.selectOptions(screen.getByLabelText('Reboot option'), 'RebootIfNeeded');
    await userEvent.type(screen.getByLabelText(/Install override list/), 's3://bucket/patches.txt');
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(sent()).toEqual([
      {
        request: expect.objectContaining({
          operation: 'Install',
          reboot_option: 'RebootIfNeeded',
          install_override_list: 's3://bucket/patches.txt',
        }),
      },
    ]);
    expect(await screen.findByText(/INSTALLS PATCHES and may reboot/)).toBeInTheDocument();
  });

  it('asks for a target before it calls the backend and finds nodes by name', async () => {
    await open();
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(await screen.findByText('Select at least one node')).toBeInTheDocument();
    expect(sent()).toEqual([]);
    await userEvent.type(screen.getByLabelText('Filter nodes'), 'win-');
    expect(screen.queryByLabelText(`Target ${N1}`)).not.toBeInTheDocument();
    expect(screen.getByLabelText(`Target ${N2}`)).toBeInTheDocument();
  });
});
