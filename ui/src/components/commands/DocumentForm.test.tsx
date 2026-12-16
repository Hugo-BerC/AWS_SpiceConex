// "Any SSM document" form and the node table (ADR-0014 amendment 2): owners, schema-built fields,
// platform rule, select all, and the request that goes to plan_document.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { AutomationDocDto } from '../../generated/AutomationDocDto';
import type { AutomationDocListDto } from '../../generated/AutomationDocListDto';
import { ctx, fleet, node } from '../../test-utils';
import { DocumentForm, type DocumentApi } from './DocumentForm';
import { checkDocForm, initialDocForm, type DocForm } from './docModel';
const list: AutomationDocListDto = {
  items: [
    {
      name: 'AWS-ConfigureAWSPackage',
      api_name: 'AWS-ConfigureAWSPackage',
      owner: 'Amazon',
      version: '3',
      platform_types: ['Linux'],
    },
  ],
  next_token: null,
};
const described: AutomationDocDto = {
  name: 'AWS-ConfigureAWSPackage',
  owner: 'Amazon',
  version: '3',
  status: 'Active',
  description: 'Install or uninstall a package.',
  schema_version: '',
  platform_types: ['Linux'],
  assume_role_declared: false,
  schema_limited: false,
  parameters: [
    {
      name: 'action',
      declared_type: 'String',
      kind: 'string',
      description: 'Install or Uninstall.',
      default: null,
      allowed_values: ['Install', 'Uninstall'],
      allowed_pattern: null,
      required: true,
    },
    {
      name: 'name',
      declared_type: 'String',
      kind: 'string',
      description: 'Package name.',
      default: null,
      allowed_values: [],
      allowed_pattern: '^[a-z]+$',
      required: true,
    },
    {
      name: 'verbose',
      declared_type: 'Boolean',
      kind: 'boolean',
      description: 'Verbose.',
      default: 'false',
      allowed_values: [],
      allowed_pattern: null,
      required: false,
    },
  ],
};
const rows = [
  node('i-0aaaaaaaaaaaaaaa1', { name: 'web-linux', platform: 'Linux', tags: { env: 'prod' } }),
  node('i-0aaaaaaaaaaaaaaa2', { name: 'web-two', platform: 'Linux' }),
  node('i-0aaaaaaaaaaaaaaa3', { name: 'win-box', platform: 'Windows' }),
  node('i-0aaaaaaaaaaaaaaa4', {
    name: 'off',
    platform: 'Linux',
    readiness: 'NotReady',
    not_ready_cause: 'ConnectionLost',
  }),
];
function Harness({ onPlan, api }: { onPlan: (r: unknown) => void; api: DocumentApi }) {
  const [values, setValues] = useState<DocForm>(initialDocForm);
  return (
    <DocumentForm
      context={ctx()}
      api={api}
      values={values}
      onChange={setValues}
      fleet={fleet(1, rows)}
      production={false}
      disabledReason={null}
      busy={false}
      error={null}
      onPlan={onPlan}
    />
  );
}
function mount() {
  const api: DocumentApi = {
    commandListDocuments: vi.fn(async () => list),
    commandDescribeDocument: vi.fn(async () => described),
  };
  const onPlan = vi.fn();
  render(<Harness onPlan={onPlan} api={api} />);
  return { api, onPlan };
}
describe('Any SSM document', () => {
  it('lists Amazon documents first, builds the form from the schema and sends the request', async () => {
    const { api, onPlan } = mount();
    await userEvent.click(await screen.findByRole('button', { name: /AWS-ConfigureAWSPackage/ }));
    expect(api.commandListDocuments).toHaveBeenCalledWith('amazon', '', null);
    expect(api.commandDescribeDocument).toHaveBeenCalledWith('AWS-ConfigureAWSPackage', '$DEFAULT');
    // Allowed values become a select, a Boolean a true/false select, and a pattern is checked.
    const action = await screen.findByLabelText(/action/);
    expect(
      within(action)
        .getAllByRole('option')
        .map((o) => o.textContent),
    ).toEqual(['Choose a value', 'Install', 'Uninstall']);
    await userEvent.selectOptions(action, 'Install');
    await userEvent.type(screen.getByLabelText(/^name/), 'Bad Name');
    expect(await screen.findByText('Does not match the allowed pattern')).toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText(/^name/));
    await userEvent.type(screen.getByLabelText(/^name/), 'nginx');
    // The Windows node and the node that is not Online cannot be picked, with the reason shown.
    expect(screen.getByLabelText('Target i-0aaaaaaaaaaaaaaa3')).toBeDisabled();
    expect(
      screen.getByText(/platform Windows is not supported by this document/),
    ).toBeInTheDocument();
    expect(screen.getByLabelText('Target i-0aaaaaaaaaaaaaaa4')).toBeDisabled();
    // The header checkbox selects every node that can be picked.
    await userEvent.click(screen.getByLabelText('Select all 2 shown nodes'));
    expect(screen.getByText('2 selected')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(onPlan).toHaveBeenCalledWith({
      document: 'AWS-ConfigureAWSPackage',
      version: '$DEFAULT',
      node_ids: ['i-0aaaaaaaaaaaaaaa1', 'i-0aaaaaaaaaaaaaaa2'],
      parameters: [
        { name: 'action', value: 'Install' },
        { name: 'name', value: 'nginx' },
        { name: 'verbose', value: '' },
      ],
      max_concurrency: 5,
      max_errors: 0,
      timeout_seconds: 600,
    });
  });
  it('does not send a plan with a missing required value or no node', async () => {
    const { onPlan } = mount();
    await userEvent.click(await screen.findByRole('button', { name: /AWS-ConfigureAWSPackage/ }));
    await screen.findByLabelText(/action/);
    await userEvent.click(screen.getByRole('button', { name: 'Create plan' }));
    expect(onPlan).not.toHaveBeenCalled();
    expect(screen.getByText('Select at least one node')).toBeInTheDocument();
    expect(screen.getByText('action: Required')).toBeInTheDocument();
  });
  it('filters the node table by name, tag and platform and the select-all follows the filter', async () => {
    mount();
    await userEvent.type(screen.getByLabelText('Filter nodes'), 'env=prod');
    const table = screen.getByRole('table', { name: 'Nodes' });
    expect(within(table).getByText('web-linux')).toBeInTheDocument();
    expect(within(table).queryByText('web-two')).not.toBeInTheDocument();
    expect(screen.getByLabelText('Select all 1 shown nodes')).toBeEnabled();
  });
});
describe('checkDocForm', () => {
  it('asks for a document first', () => {
    const r = checkDocForm(initialDocForm, false);
    expect(r.request).toBeNull();
    expect(r.problems.document).toBe('Choose a document');
  });
});
