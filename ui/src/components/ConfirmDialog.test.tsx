import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { ConfirmationRequiredDto } from '../generated/ConfirmationRequiredDto';
import { ConfirmDialog } from './ConfirmDialog';

const base = (over: Partial<ConfirmationRequiredDto['prompt']>): ConfirmationRequiredDto => ({
  token: 'c'.repeat(32),
  prompt: {
    account_id: '999988887777',
    region: 'eu-west-1',
    principal_arn: 'arn:aws:sts::999988887777:assumed-role/Ops/bob',
    targets: ['a (i-0000000000000001)', 'b (i-0000000000000002)'],
    operation: 'shell session',
    ports: [],
    matched_pattern: null,
    requirement: { kind: 'button', count: 4 },
    ...over,
  },
});

describe('ConfirmDialog', () => {
  it('shows exactly the payload fields (spec production-safety 2.1)', () => {
    render(
      <ConfirmDialog
        confirmation={base({
          operation: 'tunnel to remote host db.internal:5432',
          ports: [5432, 15432],
          matched_pattern: 'prod-*',
          requirement: { kind: 'production', count: null },
        })}
        onConfirm={vi.fn()}
        onCancel={vi.fn()}
      />,
    );
    expect(screen.getByTestId('confirm-account')).toHaveTextContent('999988887777');
    expect(screen.getByTestId('confirm-region')).toHaveTextContent('eu-west-1');
    expect(screen.getByTestId('confirm-principal')).toHaveTextContent(
      'arn:aws:sts::999988887777:assumed-role/Ops/bob',
    );
    expect(screen.getByTestId('confirm-operation')).toHaveTextContent(
      'tunnel to remote host db.internal:5432',
    );
    expect(screen.getByText('5432, 15432')).toBeInTheDocument();
    expect(screen.getByText('prod-*')).toBeInTheDocument();
    expect(screen.getByText('a (i-0000000000000001)')).toBeInTheDocument();
  });

  it('production: no typed field, Confirm needs an explicit press and sends only the token', async () => {
    const onConfirm = vi.fn();
    render(
      <ConfirmDialog
        confirmation={base({
          matched_pattern: 'prod-*',
          requirement: { kind: 'production', count: null },
        })}
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.getByText('PRODUCTION')).toBeInTheDocument();
    expect(screen.getByTestId('confirm-account')).toHaveTextContent('999988887777');
    const button = screen.getByRole('button', { name: 'Confirm' });
    expect(button).toBeEnabled();
    expect(button).not.toHaveFocus();
    expect(onConfirm).not.toHaveBeenCalled();
    await userEvent.click(button);
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onConfirm).toHaveBeenCalledWith('c'.repeat(32));
  });
  it('production: Escape and Cancel never confirm', async () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(
      <ConfirmDialog
        confirmation={base({
          matched_pattern: 'prod-*',
          requirement: { kind: 'production', count: null },
        })}
        onConfirm={onConfirm}
        onCancel={onCancel}
      />,
    );
    await userEvent.keyboard('{Escape}');
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledTimes(2);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it('more than 3 nodes: a button naming the count, no typing', async () => {
    const onConfirm = vi.fn();
    render(<ConfirmDialog confirmation={base({})} onConfirm={onConfirm} onCancel={vi.fn()} />);
    expect(screen.queryByRole('textbox')).toBeNull();
    const button = screen.getByRole('button', { name: 'Open 4 targets' });
    expect(button).toBeEnabled();
    await userEvent.click(button);
    expect(onConfirm).toHaveBeenCalledWith('c'.repeat(32));
  });

  it('cancel calls onCancel only', async () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(<ConfirmDialog confirmation={base({})} onConfirm={onConfirm} onCancel={onCancel} />);
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalled();
    expect(onConfirm).not.toHaveBeenCalled();
  });
});
