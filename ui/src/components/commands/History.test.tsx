// The Commands history: one ListCommands page per call, filters sent as given, a command opens
// to its nodes, a node opens to its output (patch summary when present), and Run again only
// fills the plan form.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { HistoryDetailDto } from '../../generated/HistoryDetailDto';
import type { HistoryOutputDto } from '../../generated/HistoryOutputDto';
import type { HistoryRowDto } from '../../generated/HistoryRowDto';
import { ctx } from '../../test-utils';
import { History, type HistoryApi } from './History';

const CMD = '5a0c0de0-0000-4000-8000-000000000001';
const row = (over: Partial<HistoryRowDto> = {}): HistoryRowDto => ({
  command_id: CMD,
  document_name: 'AWS-RunPatchBaseline',
  preset: 'patch',
  status: 'InProgress',
  status_details: 'InProgress',
  chip: 'running',
  requested_at: '2026-12-16T10:00:00Z',
  target_count: 3,
  completed_count: 2,
  error_count: 1,
  delivery_timed_out_count: 0,
  comment: 'spiceconex:9f3a1c2b',
  origin: 'spiceconex',
  run_id: null,
  ...over,
});
const detail: HistoryDetailDto = {
  row: row(),
  parameters: [
    { name: 'Operation', value: 'Install' },
    { name: 'RebootOption', value: 'RebootIfNeeded' },
  ],
  nodes: [
    { node_id: 'i-0aaaaaaaaaaaaaaaa', chip: 'ok', status: 'Success', status_details: 'Success' },
    { node_id: 'i-0bbbbbbbbbbbbbbbb', chip: 'failed', status: 'Failed', status_details: 'Failed' },
    {
      node_id: 'i-0cccccccccccccccc',
      chip: 'running',
      status: 'InProgress',
      status_details: 'InProgress',
    },
  ],
  nodes_truncated: false,
};
const output: HistoryOutputDto = {
  node_id: 'i-0bbbbbbbbbbbbbbbb',
  status: 'Failed',
  status_details: 'Failed',
  response_code: 1,
  stdout: 'InstalledCount: 4\nFailedCount: 3\n',
  stderr: 'Patch KB5031356 failed\n',
  stdout_truncated: false,
  stderr_truncated: false,
  patch: { installed: 4, missing: 2, failed: 3, reboot: true },
};

function setup(over: Partial<HistoryApi> = {}, onRunAgain = vi.fn().mockResolvedValue(undefined)) {
  const api: HistoryApi = {
    listCommandHistory: vi.fn().mockResolvedValue({
      items: [
        row(),
        row({
          command_id: CMD.replace('1', '2'),
          document_name: 'AWS-UpdateSSMAgent',
          preset: 'none',
          origin: 'other',
          comment: 'nightly',
        }),
      ],
      next_token: null,
      hidden: 0,
    }),
    getCommandHistory: vi.fn().mockResolvedValue(detail),
    getCommandHistoryOutput: vi.fn().mockResolvedValue(output),
    ...over,
  };
  render(
    <History
      context={ctx()}
      fleet={null}
      api={api}
      openCommandId={null}
      onOpened={vi.fn()}
      onRunAgain={onRunAgain}
    />,
  );
  return { api, onRunAgain };
}

describe('Commands history', () => {
  it('lists commands with counts and the origin, and loads one page per call', async () => {
    const { api } = setup();
    const table = await screen.findByRole('table', { name: 'Command history' });
    expect(within(table).getByRole('button', { name: 'AWS-RunPatchBaseline' })).toBeInTheDocument();
    expect(within(table).getByText('Patch baseline')).toBeInTheDocument();
    expect(within(table).getByText('SpiceConex')).toBeInTheDocument();
    expect(within(table).getByText('Other')).toBeInTheDocument();
    expect(api.listCommandHistory).toHaveBeenCalledTimes(1);
    expect(api.listCommandHistory).toHaveBeenCalledWith(
      expect.objectContaining({ document: null, status: null, next_token: null }),
    );
  });

  it('sends the filters when applied, not on every keystroke', async () => {
    const { api } = setup();
    await screen.findByRole('table', { name: 'Command history' });
    await userEvent.type(screen.getByLabelText('Document name'), 'AWS-RunPatchBaseline');
    await userEvent.selectOptions(screen.getByLabelText('Status'), 'Failed');
    await userEvent.selectOptions(screen.getByLabelText('Origin'), 'spiceconex');
    expect(api.listCommandHistory).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole('button', { name: 'Apply filters' }));
    expect(api.listCommandHistory).toHaveBeenLastCalledWith(
      expect.objectContaining({
        document: 'AWS-RunPatchBaseline',
        status: 'Failed',
        spiceconex_only: true,
        next_token: null,
      }),
    );
  });

  it('opens a command, then a node output with the patch summary, and goes back', async () => {
    const { api } = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'AWS-RunPatchBaseline' }));
    expect(api.getCommandHistory).toHaveBeenCalledWith(CMD);
    expect(await screen.findByText('Operation')).toBeInTheDocument();
    // One status badge per node, and a progress bar with a text alternative.
    expect(screen.getByRole('img', { name: /succeeded.*failed.*timed out/ })).toBeInTheDocument();
    expect(screen.getAllByText('Failed').length).toBeGreaterThan(0);
    expect(screen.queryByRole('table', { name: 'Command history' })).not.toBeInTheDocument();
    const nodes = screen.getByRole('table', { name: 'Nodes of the command' });
    await userEvent.click(
      within(nodes).getAllByRole('button', { name: 'Show output' })[1] as HTMLElement,
    );
    expect(api.getCommandHistoryOutput).toHaveBeenCalledWith(CMD, 'i-0bbbbbbbbbbbbbbbb');
    expect(await screen.findByLabelText('Patch summary')).toBeInTheDocument();
    expect(screen.getByText(/InstalledCount: 4/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('table', { name: 'Nodes of the command' })).toBeVisible();
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('table', { name: 'Command history' })).toBeVisible();
  });

  it('shows a truncation notice for output cut by the API', async () => {
    setup({
      getCommandHistoryOutput: vi.fn().mockResolvedValue({ ...output, stdout_truncated: true }),
    });
    await userEvent.click(await screen.findByRole('button', { name: 'AWS-RunPatchBaseline' }));
    await userEvent.click(
      (await screen.findAllByRole('button', { name: 'Show output' }))[0] as HTMLElement,
    );
    expect(await screen.findByText(/first 24,000 characters/)).toBeInTheDocument();
  });

  it('Run again hands the command to the Run tab and sends nothing itself', async () => {
    const { api, onRunAgain } = setup();
    await userEvent.click(await screen.findByRole('button', { name: 'AWS-RunPatchBaseline' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Run again' }));
    expect(onRunAgain).toHaveBeenCalledWith(detail);
    expect(Object.keys(api)).not.toContain('executePlan');
  });

  it('shows a throttled list as a message', async () => {
    setup({
      listCommandHistory: vi.fn().mockRejectedValue({
        kind: 'Throttled',
        user_message: 'Request throttled',
        detail_redacted: '',
        denied_action: null,
        recoverable: true,
      }),
    });
    expect(await screen.findByRole('alert')).toHaveTextContent('Request throttled');
  });
});
