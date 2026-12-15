// The runbook list: every owner choice is sent as is, the count names what was loaded, and a
// search for "patch" points at AWS-RunPatchBaseline in Commands.
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { AutomationDocListDto } from '../../generated/AutomationDocListDto';
import { ctx } from '../../test-utils';
import { DocumentList } from './DocumentList';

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

describe('runbook list', () => {
  it('offers every owner and sends the choice', async () => {
    const list = vi.fn().mockResolvedValue(page(['AWS-PatchInstanceWithRollback']));
    render(
      <DocumentList
        context={ctx()}
        api={{ automationListDocuments: list }}
        selected={null}
        onSelect={vi.fn()}
      />,
    );
    await screen.findByText('1 runbooks loaded, 1 shown');
    const owner = screen.getByLabelText('Owner');
    for (const o of ['shared', 'amazon', 'public', 'thirdparty', 'all']) {
      await userEvent.selectOptions(owner, o);
      expect(list).toHaveBeenLastCalledWith(o, '', null);
    }
  });

  it('says when more runbooks are available', async () => {
    const list = vi.fn().mockResolvedValue(page(['A', 'B'], 'tok'));
    render(
      <DocumentList
        context={ctx()}
        api={{ automationListDocuments: list }}
        selected={null}
        onSelect={vi.fn()}
      />,
    );
    expect(
      await screen.findByText('2 runbooks loaded (more available), 2 shown'),
    ).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Load more' })).toBeInTheDocument();
  });

  it('points a patch search at AWS-RunPatchBaseline in Commands', async () => {
    const list = vi.fn().mockResolvedValue(page([]));
    const open = vi.fn();
    render(
      <DocumentList
        context={ctx()}
        api={{ automationListDocuments: list }}
        selected={null}
        onSelect={vi.fn()}
        onOpenPatchInCommands={open}
      />,
    );
    expect(screen.queryByText(/is a Run Command document/)).not.toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Search by name (AWS)'), 'Patch');
    expect(screen.getByText(/AWS-RunPatchBaseline is a Run Command document/)).toBeInTheDocument();
    await userEvent.click(
      screen.getByRole('button', { name: 'Open AWS-RunPatchBaseline in Commands' }),
    );
    expect(open).toHaveBeenCalledOnce();
  });
});
