import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { ConfirmationRequiredDto } from '../generated/ConfirmationRequiredDto';
import type { RunDto } from '../generated/RunDto';
import { ContextBar } from './ContextBar';
import { ConfirmDialog } from './ConfirmDialog';
import { QuitDialog } from './QuitDialog';
import { ctx } from '../test-utils';

// Explicit accessibility assertions (docs/reviews/m6-accessibility.md). No axe dependency.
const confirmation = (production: boolean): ConfirmationRequiredDto => ({
  token: 'c'.repeat(32),
  prompt: {
    account_id: '999988887777',
    region: 'eu-west-1',
    principal_arn: 'arn:aws:sts::999988887777:assumed-role/Ops/bob',
    targets: ['a (i-0000000000000001)'],
    operation: 'shell session',
    ports: [],
    matched_pattern: 'prod-*',
    requirement: production ? { kind: 'production', count: null } : { kind: 'button', count: 4 },
  },
});

function Host({ production }: { production: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        opener
      </button>
      {open && (
        <ConfirmDialog
          confirmation={confirmation(production)}
          onConfirm={vi.fn()}
          onCancel={() => setOpen(false)}
        />
      )}
    </>
  );
}

describe('confirmation dialog accessibility', () => {
  it('is a labelled modal dialog and focus moves inside on open', async () => {
    render(<Host production={false} />);
    await userEvent.click(screen.getByRole('button', { name: 'opener' }));
    const dialog = screen.getByRole('dialog', { name: /Confirm shell session/ });
    expect(dialog).toHaveAttribute('aria-modal', 'true');
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
  });
  it('production: focus starts on Cancel, not on Confirm, and there is no text field', async () => {
    render(<Host production />);
    await userEvent.click(screen.getByRole('button', { name: 'opener' }));
    expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
    expect(screen.queryByRole('textbox')).toBeNull();
  });
  it('production: Escape cancels without confirming', async () => {
    render(<Host production />);
    const opener = screen.getByRole('button', { name: 'opener' });
    await userEvent.click(opener);
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(opener).toHaveFocus();
  });
  it('Tab and Shift+Tab cycle inside the dialog (focus trap)', async () => {
    render(<Host production={false} />);
    await userEvent.click(screen.getByRole('button', { name: 'opener' }));
    const cancel = screen.getByRole('button', { name: 'Cancel' });
    const open = screen.getByRole('button', { name: /^Open/ });
    expect(cancel).toHaveFocus();
    await userEvent.tab();
    expect(open).toHaveFocus();
    await userEvent.tab();
    expect(cancel).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(open).toHaveFocus();
    expect(screen.getByRole('button', { name: 'opener' })).not.toHaveFocus();
  });
  it('Escape cancels and focus returns to the opener', async () => {
    render(<Host production={false} />);
    const opener = screen.getByRole('button', { name: 'opener' });
    await userEvent.click(opener);
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(opener).toHaveFocus();
  });
  it('the production confirmation works from the keyboard alone', async () => {
    const onConfirm = vi.fn();
    render(
      <ConfirmDialog confirmation={confirmation(true)} onConfirm={onConfirm} onCancel={vi.fn()} />,
    );
    // Focus starts on Cancel. Enter there does not confirm.
    await userEvent.keyboard('{Enter}');
    expect(onConfirm).not.toHaveBeenCalled();
    await userEvent.tab();
    expect(screen.getByRole('button', { name: 'Confirm' })).toHaveFocus();
    await userEvent.keyboard('{Enter}');
    expect(onConfirm).toHaveBeenCalledWith('c'.repeat(32));
  });
});

describe('quit dialog accessibility', () => {
  const run = { run_id: 'r1', kind: 'session', node_id: 'i-1', account_id: '1', region: 'x' };
  it('traps focus, cancels on Escape', async () => {
    const onCancel = vi.fn();
    render(
      <QuitDialog runs={[run as unknown as RunDto]} onStopAll={vi.fn()} onCancel={onCancel} />,
    );
    expect(screen.getByRole('dialog', { name: /still running/ })).toHaveAttribute(
      'aria-modal',
      'true',
    );
    expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
    await userEvent.tab();
    await userEvent.tab();
    expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
    await userEvent.keyboard('{Escape}');
    expect(onCancel).toHaveBeenCalled();
  });
});

describe('context bar accessibility', () => {
  const props = {
    profiles: [{ name: 'dev', kind: 'sso' }],
    signInPending: false,
    onSelect: vi.fn(),
    onSignIn: vi.fn(),
    onCancelSignIn: vi.fn(),
  } as unknown as Parameters<typeof ContextBar>[0];
  it('has a named landmark and every form control has an accessible name', () => {
    render(<ContextBar {...props} context={ctx()} />);
    expect(screen.getByRole('banner', { name: 'Context' })).toBeInTheDocument();
    expect(screen.getByRole('combobox', { name: 'Profile' })).toBeInTheDocument();
    expect(screen.getByRole('combobox', { name: 'Region' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Select context' })).toBeInTheDocument();
  });
  it('production: text in an alert, not colour only', () => {
    const { container } = render(
      <ContextBar {...props} context={ctx({ production: true, matched_pattern: 'prod-*' })} />,
    );
    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('PRODUCTION');
    expect(alert.querySelector('[aria-hidden="true"]')).not.toBeNull();
    expect(container.querySelector('.production-frame')).not.toBeNull();
  });
  it('read-only: text in a status region', () => {
    render(<ContextBar {...props} context={ctx({ read_only: true })} />);
    expect(screen.getByRole('status')).toHaveTextContent('READ-ONLY');
  });
  it('can be operated by keyboard: tab reaches profile, region, select', async () => {
    render(<ContextBar {...props} context={null} />);
    await userEvent.tab();
    expect(screen.getByRole('combobox', { name: 'Profile' })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole('combobox', { name: 'Region' })).toHaveFocus();
  });
});
