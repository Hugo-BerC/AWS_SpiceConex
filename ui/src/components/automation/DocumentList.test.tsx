// The document list: ListDocuments pages one after the other with a progress count, one load per
// context and owner (cached), search in memory, and a throttled page stops with a Retry.
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { AutomationDocListDto } from '../../generated/AutomationDocListDto';
import { ctx } from '../../test-utils';
import { clearDocumentCache } from './documentCache';
import { DocumentList, RENDER_CAP } from './DocumentList';

const page = (names: string[], next: string | null = null): AutomationDocListDto => ({
  items: names.map((n) => ({
    name: n,
    api_name: n,
    owner: 'Amazon',
    version: '1',
    platform_types: [],
  })),
  next_token: next,
});
const THROTTLED: AppErrorDto = {
  kind: 'Throttled',
  user_message: 'Request throttled',
  detail_redacted: '',
  denied_action: null,
  recoverable: true,
};
const props = { selected: null, onSelect: vi.fn(), pageDelayMs: 0 };

beforeEach(() => clearDocumentCache());

describe('document list', () => {
  it('offers every owner and loads the chosen one once', async () => {
    const list = vi.fn().mockResolvedValue(page(['AWS-PatchInstanceWithRollback']));
    render(<DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />);
    await screen.findByText('1 runbooks loaded, 1 match');
    const owner = screen.getByLabelText('Owner');
    for (const o of ['shared', 'amazon', 'public', 'thirdparty', 'all']) {
      await userEvent.selectOptions(owner, o);
      await waitFor(() => expect(list).toHaveBeenLastCalledWith(o, '', null));
    }
  });

  it('reads every page in turn, shows progress and never sends a search to AWS', async () => {
    const list = vi
      .fn()
      .mockResolvedValueOnce(page(['A', 'B'], 't1'))
      .mockResolvedValueOnce(page(['C'], 't2'))
      .mockResolvedValueOnce(page(['D']));
    render(<DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />);
    expect(await screen.findByText('4 runbooks loaded, 4 match')).toBeInTheDocument();
    expect(list.mock.calls).toEqual([
      ['self', '', null],
      ['self', '', 't1'],
      ['self', '', 't2'],
    ]);
    await userEvent.type(screen.getByLabelText('Search runbooks'), 'C');
    expect(await screen.findByText('4 runbooks loaded, 1 match')).toBeInTheDocument();
    expect(list).toHaveBeenCalledTimes(3);
  });

  it('does not load again when the parent re-renders with a new api object', async () => {
    const list = vi.fn().mockResolvedValue(page(['A']));
    const { rerender } = render(
      <DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />,
    );
    await screen.findByText('1 runbooks loaded, 1 match');
    for (let i = 0; i < 5; i += 1) {
      rerender(<DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />);
    }
    expect(list).toHaveBeenCalledTimes(1);
  });

  it('serves a second visit from the cache', async () => {
    const list = vi.fn().mockResolvedValue(page(['A', 'B']));
    const first = render(
      <DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />,
    );
    await screen.findByText('2 runbooks loaded, 2 match');
    first.unmount();
    render(<DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />);
    await screen.findByText('2 runbooks loaded, 2 match');
    expect(list).toHaveBeenCalledTimes(1);
  });

  it('stops on a throttled page with a message and continues from that page on Retry', async () => {
    const list = vi
      .fn()
      .mockResolvedValueOnce(page(['A'], 't1'))
      .mockRejectedValueOnce(THROTTLED)
      .mockResolvedValueOnce(page(['B']));
    render(<DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />);
    expect(await screen.findByText(/request throttled/i)).toBeInTheDocument();
    expect(screen.getByText('1 runbooks loaded (more available), 1 match')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('2 runbooks loaded, 2 match')).toBeInTheDocument();
    expect(list.mock.calls.map((c: unknown[]) => c[2])).toEqual([null, 't1', 't1']);
  });

  it('loads 5,000 documents through a fake that throttles every 7th call', async () => {
    let calls = 0;
    const list = vi.fn(async (_o: string, _s: string, token: string | null) => {
      calls += 1;
      if (calls % 7 === 0) throw THROTTLED;
      const start = token === null ? 0 : Number(token);
      const end = Math.min(start + 50, 5000);
      return page(
        Array.from(
          { length: end - start },
          (_, i) => `AWS-Doc${String(start + i).padStart(5, '0')}`,
        ),
        end < 5000 ? String(end) : null,
      );
    });
    render(<DocumentList {...props} context={ctx()} api={{ automationListDocuments: list }} />);
    for (let guard = 0; guard < 400; guard += 1) {
      if (screen.queryByText(/5000 runbooks loaded, 5000 match/) !== null) break;
      const retry = screen.queryByRole('button', { name: 'Retry' });
      if (retry !== null) await userEvent.click(retry);
      else await new Promise((r) => setTimeout(r, 10));
    }
    expect(await screen.findByText(/5000 runbooks loaded, 5000 match/)).toBeInTheDocument();
    expect(screen.getByText(new RegExp(`first ${RENDER_CAP} shown`))).toBeInTheDocument();
    expect(document.querySelectorAll('.auto-doc-list li')).toHaveLength(RENDER_CAP);
    expect(calls).toBeLessThan(130);
  }, 30000);

  it('points a patch search at AWS-RunPatchBaseline in Commands', async () => {
    const list = vi.fn().mockResolvedValue(page([]));
    const open = vi.fn();
    render(
      <DocumentList
        {...props}
        context={ctx()}
        api={{ automationListDocuments: list }}
        onOpenPatchInCommands={open}
      />,
    );
    expect(screen.queryByText(/is a Run Command document/)).not.toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Search runbooks'), 'Patch');
    expect(screen.getByText(/AWS-RunPatchBaseline is a Run Command document/)).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole('button', { name: 'Open AWS-RunPatchBaseline in Commands' }),
    );
    expect(open).toHaveBeenCalledOnce();
  });
});
