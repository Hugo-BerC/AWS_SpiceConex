import { describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { CreateConfigDialog, KEYS_NOTE, formProblems, type ConfigApi } from './CreateConfigDialog';
import type { ConfigPreviewDto } from '../generated/ConfigPreviewDto';
import type { ConfigRowDto } from '../generated/ConfigRowDto';

const row = (name: string, status: string, over: Partial<ConfigRowDto> = {}): ConfigRowDto => ({
  name,
  account_id: '222222222222',
  account_name: name,
  account_status: 'ACTIVE',
  status,
  keys: status === 'New' ? ['sso_start_url'] : [],
  note: null,
  ...over,
});

const preview: ConfigPreviewDto = {
  path: '/Users/test/.aws/config',
  manual: false,
  start_url_warning: null,
  rows: [
    row('demo-management', 'Unchanged'),
    row('demo-dev', 'New'),
    row('demo-stage', 'Update', { keys: ['sso_role_name'] }),
    row('demo-old', 'Skipped', { account_status: 'SUSPENDED', note: 'Account is not active' }),
  ],
};

function fakeApi(over: Partial<ConfigApi> = {}): ConfigApi {
  return {
    configDiscover: vi.fn(async () => ({
      accounts: 4,
      org_profile_written: true,
      backup_path: null,
      start_url_warning: null,
    })),
    configPreview: vi.fn(async () => preview),
    configWrite: vi.fn(async (names: string[]) => ({
      written: names,
      backup_path: '/Users/test/.aws/config.spiceconex-backup-20261210T093000Z',
    })),
    configCancel: vi.fn(async () => true),
    ...over,
  };
}

async function fillForm() {
  await userEvent.type(
    screen.getByRole('textbox', { name: 'Role name (permission set)' }),
    'AWSAdministratorAccess',
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: 'SSO start URL' }),
    'https://demo.awsapps.com/start',
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: /Organizations account ID/ }),
    '111111111111',
  );
  await userEvent.type(
    screen.getByRole('textbox', { name: /Organizations account profile name/ }),
    'demo-management',
  );
}

describe('Create config file dialog', () => {
  it('shows the access-key note, region dropdowns defaulting to eu-west-1 and no key field', () => {
    render(<CreateConfigDialog api={fakeApi()} onClose={() => {}} onWritten={() => {}} />);
    expect(screen.getByTestId('keys-note')).toHaveTextContent(KEYS_NOTE);
    expect(screen.getByRole('combobox', { name: 'Default region' })).toHaveValue('eu-west-1');
    expect(screen.getByRole('combobox', { name: 'SSO region (IAM Identity Center)' })).toHaveValue(
      'eu-west-1',
    );
    expect(screen.queryByRole('textbox', { name: /secret|access key/i })).toBeNull();
  });

  it('validates the form before calling the backend', async () => {
    const api = fakeApi();
    render(<CreateConfigDialog api={api} onClose={() => {}} onWritten={() => {}} />);
    await userEvent.click(screen.getByRole('button', { name: 'Sign in and list accounts' }));
    expect(screen.getByRole('list', { name: 'Form problems' })).toBeInTheDocument();
    expect(api.configDiscover).not.toHaveBeenCalled();
    expect(
      formProblems({
        start_url: 'http://x.awsapps.com/start',
        sso_region: 'eu-west-1',
        region: 'eu-west-1',
        role_name: 'bad role',
        org_account_id: '123',
        org_profile: 'a b',
      }),
    ).toHaveLength(4);
  });

  it('lists accounts, previews with diff marks, writes only the checked rows and reports the backup', async () => {
    const api = fakeApi();
    const onWritten = vi.fn();
    render(<CreateConfigDialog api={api} onClose={() => {}} onWritten={onWritten} />);
    await fillForm();
    await userEvent.click(screen.getByRole('button', { name: 'Sign in and list accounts' }));
    expect(api.configDiscover).toHaveBeenCalledWith(
      {
        start_url: 'https://demo.awsapps.com/start',
        sso_region: 'eu-west-1',
        region: 'eu-west-1',
        role_name: 'AWSAdministratorAccess',
        org_account_id: '111111111111',
        org_profile: 'demo-management',
      },
      null,
    );
    expect(await screen.findByTestId('cfg-path')).toHaveTextContent('/Users/test/.aws/config');
    const table = screen.getByRole('table');
    expect(within(table).getByText('+ new')).toBeInTheDocument();
    expect(within(table).getByText(/~ update: sso_role_name/)).toBeInTheDocument();
    expect(within(table).getByText('= unchanged')).toBeInTheDocument();
    expect(screen.getByRole('checkbox', { name: 'Write demo-management' })).toBeDisabled();
    expect(screen.getByRole('checkbox', { name: 'Write demo-old' })).toBeDisabled();
    await userEvent.click(screen.getByRole('checkbox', { name: 'Write demo-stage' }));
    await userEvent.click(screen.getByRole('button', { name: 'Write 1 profile' }));
    expect(api.configWrite).toHaveBeenCalledWith(['demo-dev']);
    expect(await screen.findByText(/Wrote 1 profile\./)).toBeInTheDocument();
    expect(screen.getByText(/spiceconex-backup-20261210T093000Z/)).toBeInTheDocument();
    expect(onWritten).toHaveBeenCalledTimes(1);
  });

  it('on AccessDenied shows the message and offers the pasted account list', async () => {
    const api = fakeApi({
      configDiscover: vi
        .fn()
        .mockRejectedValueOnce({
          kind: 'AccessDenied',
          user_message:
            'The role in the Organizations account cannot list accounts (organizations:ListAccounts).',
          detail_redacted: '',
          denied_action: { action: 'organizations:ListAccounts', resource: null },
          recoverable: true,
        })
        .mockResolvedValue({
          accounts: 1,
          org_profile_written: false,
          backup_path: null,
          start_url_warning: null,
        }),
    });
    render(<CreateConfigDialog api={api} onClose={() => {}} onWritten={() => {}} />);
    await fillForm();
    await userEvent.click(screen.getByRole('button', { name: 'Sign in and list accounts' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('cannot list accounts');
    const box = screen.getByRole('textbox', { name: /Accounts, one per line/ });
    await userEvent.type(box, '222222222222 shared');
    await userEvent.click(screen.getByRole('button', { name: 'Preview profiles' }));
    await waitFor(() =>
      expect(api.configDiscover).toHaveBeenLastCalledWith(
        expect.objectContaining({ org_account_id: '111111111111' }),
        '222222222222 shared',
      ),
    );
  });

  it('Cancel while signing in cancels the CLI and keeps the dialog', async () => {
    let finish: () => void = () => {};
    const api = fakeApi({
      configDiscover: vi.fn(
        () =>
          new Promise((_, reject) => {
            finish = () => reject({ kind: 'Cancelled', user_message: 'Cancelled' });
          }),
      ) as ConfigApi['configDiscover'],
    });
    const onClose = vi.fn();
    render(<CreateConfigDialog api={api} onClose={onClose} onWritten={() => {}} />);
    await fillForm();
    await userEvent.click(screen.getByRole('button', { name: 'Sign in and list accounts' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Cancel sign-in' }));
    expect(api.configCancel).toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
    finish();
    await userEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(onClose).toHaveBeenCalled();
  });
});
