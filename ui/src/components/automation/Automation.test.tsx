import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { AutomationDocDto } from '../../generated/AutomationDocDto';
import type { AutomationExecutionDto } from '../../generated/AutomationExecutionDto';
import type { AutomationParamSpecDto } from '../../generated/AutomationParamSpecDto';
import type { AutomationPlanDto } from '../../generated/AutomationPlanDto';
import { ctx, fleet, node } from '../../test-utils';
import { Automation, type AutomationApi } from './Automation';
import { addInstance, validateValue } from './automationModel';
import { AutomationReview } from './AutomationReview';
import { ExecutionMonitor } from './ExecutionMonitor';
import { ParamForm } from './ParamForm';

const EXEC = '0bbbbbbb-0000-4000-8000-000000000001';

const param = (over: Partial<AutomationParamSpecDto>): AutomationParamSpecDto => ({
  name: 'P',
  declared_type: 'String',
  kind: 'string',
  description: '',
  default: null,
  allowed_values: [],
  allowed_pattern: null,
  required: true,
  ...over,
});

const DOC: AutomationDocDto = {
  name: 'Demo-Restart',
  owner: '123456789012',
  version: '2',
  status: 'Active',
  description: 'Restart an instance.',
  schema_version: '0.3',
  platform_types: ['Linux'],
  parameters: [
    param({
      name: 'AutomationAssumeRole',
      default: '',
      required: false,
      allowed_pattern: '^$|^arn:aws:iam::[0-9]{12}:role/.+$',
    }),
    param({ name: 'InstanceId', declared_type: 'AWS::EC2::Instance::Id', kind: 'instance_id' }),
    param({
      name: 'Operation',
      allowed_values: ['Scan', 'Install'],
      default: 'Scan',
      required: false,
    }),
    param({
      name: 'Tags',
      declared_type: 'MapList',
      kind: 'map_list',
      required: false,
      default: '[]',
    }),
  ],
  schema_limited: false,
  assume_role_declared: true,
};

const PLAN: AutomationPlanDto = {
  plan_id: '1a2b3c4d-0000-4000-8000-000000000001',
  account_id: '123456789012',
  region: 'us-east-1',
  principal_arn: 'arn:aws:sts::123456789012:assumed-role/Dev/alice',
  production: false,
  matched_pattern: null,
  document_name: 'Demo-Restart',
  document_owner: '123456789012',
  document_version: '2',
  document_hash: 'abc',
  document_hash_type: 'Sha256',
  description: 'Restart an instance.',
  mode: 'Auto',
  parameters: [
    { name: 'InstanceId', values: ['i-0123456789abcdef0'], from_default: false, redacted: false },
    { name: 'Operation', values: ['Scan'], from_default: true, redacted: false },
  ],
  assume_role_declared: true,
  assume_role: null,
  client_token: '9a2b3c4d-0000-4000-8000-000000000001',
  effect_text: 'Runs the runbook in this account and Region.',
  cancel_text: 'Cancel is a request.',
  cloudtrail_note: 'CloudTrail records the call.',
  expires_in_seconds: 300,
};

const execution = (over: Partial<AutomationExecutionDto> = {}): AutomationExecutionDto => ({
  execution_id: EXEC,
  parent_execution_id: null,
  document_name: 'Demo-Restart',
  document_version: '2',
  status: 'InProgress',
  chip: 'running',
  terminal: false,
  failure_message: null,
  start: '2027-01-15T08:00:00Z',
  end: null,
  executed_by: null,
  current_step: 'Stop',
  current_action: null,
  outputs: [],
  steps: [
    {
      name: 'Stop',
      action: 'aws:changeInstanceState',
      status: 'Success',
      chip: 'ok',
      terminal: true,
      start: null,
      end: null,
      failure_message: null,
      outputs: [],
    },
    {
      name: 'Start',
      action: 'aws:changeInstanceState',
      status: 'Failed',
      chip: 'failed',
      terminal: true,
      start: null,
      end: null,
      failure_message: '<b>boom</b>',
      outputs: [{ name: 'Start.State', value: 'stopped' }],
    },
  ],
  steps_error: null,
  cancel_requested: false,
  started_here: true,
  calls: 2,
  next_poll_seconds: 3,
  denied_action: null,
  notice: null,
  cancel_text: 'Cancel is a request. AWS gives no guarantee.',
  ...over,
});

function mockApi(over: Partial<AutomationApi> = {}): AutomationApi {
  return {
    automationListDocuments: vi.fn(async (owner: string) => ({
      items:
        owner === 'self'
          ? [
              {
                name: 'Demo-Restart',
                api_name: 'Demo-Restart',
                owner: '123456789012',
                version: '2',
                platform_types: [],
              },
              {
                name: 'Demo-Patch',
                api_name: 'Demo-Patch',
                owner: '123456789012',
                version: '1',
                platform_types: [],
              },
            ]
          : [],
      next_token: null,
    })),
    automationDescribeDocument: vi.fn(async () => DOC),
    automationPlan: vi.fn(async () => PLAN),
    automationExecute: vi.fn(async () => ({
      execution_id: EXEC,
      outcome_unknown: false,
      retried: false,
      notice: null,
    })),
    automationPoll: vi.fn(async () => execution()),
    automationListExecutions: vi.fn(async () => ({
      items: [
        execution({ status: 'Failed', chip: 'failed', terminal: true }),
        execution({
          execution_id: '0bbbbbbb-0000-4000-8000-000000000002',
          parent_execution_id: EXEC,
          status: 'Success',
          chip: 'ok',
        }),
      ],
      next_token: null,
    })),
    automationStop: vi.fn(async () => execution({ cancel_requested: true })),
    executeModeStatus: vi.fn(async () => ({ on: true, seconds_left: 600 })),
    setExecuteMode: vi.fn(async (on: boolean) => ({ on, seconds_left: on ? 900 : 0 })),
    ...over,
  };
}

describe('automation model', () => {
  it('validates allowed values, patterns, JSON and instance IDs', () => {
    const values = param({ allowed_values: ['A', 'B'] });
    expect(validateValue(values, 'A')).toBeNull();
    expect(validateValue(values, 'C')).toMatch(/one of/);
    expect(validateValue(param({}), '')).toBe('Required');
    expect(validateValue(param({ required: false }), '')).toBeNull();
    expect(validateValue(param({ allowed_pattern: '^x+$' }), 'xy')).toMatch(/pattern/);
    expect(validateValue(param({ kind: 'map_list' }), '{"a":1}')).toMatch(/array of objects/);
    expect(validateValue(param({ kind: 'map_list' }), '[{"a":1}]')).toBeNull();
    expect(validateValue(param({ kind: 'string_map' }), 'nope')).toMatch(/valid JSON/);
    expect(validateValue(param({ kind: 'instance_id' }), 'i-0123456789abcdef0')).toBeNull();
    expect(validateValue(param({ kind: 'instance_id_list' }), 'i-0123456789abcdef0\nbad')).toMatch(
      /bad/,
    );
    expect(validateValue(param({ kind: 'boolean' }), 'yes')).toMatch(/true or false/);
    expect(addInstance('instance_id_list', 'i-00000001', 'i-00000002')).toBe(
      'i-00000001\ni-00000002',
    );
  });
});

describe('Automation document list', () => {
  it('lists runbooks by owner, filters as you type and opens one', async () => {
    const api = mockApi();
    const user = userEvent.setup();
    render(<Automation context={ctx()} fleet={null} api={api} />);
    const list = await screen.findByRole('button', { name: /Demo-Patch/ });
    expect(list).toBeInTheDocument();
    await user.type(screen.getByLabelText('Search runbooks'), 'resta');
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: /Demo-Patch/ })).not.toBeInTheDocument(),
    );
    await user.selectOptions(screen.getByLabelText('Owner'), 'amazon');
    expect(api.automationListDocuments).toHaveBeenLastCalledWith('amazon', '', null);
    await user.selectOptions(screen.getByLabelText('Owner'), 'self');
    await user.click(await screen.findByRole('button', { name: /Demo-Restart/ }));
    expect(api.automationDescribeDocument).toHaveBeenCalledWith('Demo-Restart', '$DEFAULT');
    expect(await screen.findByRole('form', { name: 'Runbook parameters' })).toBeInTheDocument();
  });

  it('shows a denied list in its panel and keeps the rest working', async () => {
    const api = mockApi({
      automationListDocuments: vi.fn(async () => {
        throw {
          kind: 'AccessDenied',
          user_message: 'Access denied',
          detail_redacted: '',
          denied_action: { action: 'ssm:ListDocuments', resource: null },
          recoverable: true,
        };
      }),
    });
    const user = userEvent.setup();
    render(<Automation context={ctx()} fleet={null} api={api} />);
    expect(await screen.findByText('ssm:ListDocuments')).toBeInTheDocument();
    await user.click(screen.getByRole('tab', { name: 'Recent executions' }));
    expect((await screen.findAllByRole('cell', { name: 'Demo-Restart' })).length).toBe(2);
    expect(api.automationListExecutions).toHaveBeenCalled();
  });
});

describe('Automation parameter form', () => {
  const base = {
    doc: DOC,
    version: '$DEFAULT',
    principal: 'arn:aws:sts::123456789012:assumed-role/Dev/alice',
    disabledReason: null,
    busy: false,
    onVersion: () => {},
    onPlan: () => {},
  };

  it('flags an empty AutomationAssumeRole and builds inputs from the schema', () => {
    render(<ParamForm {...base} values={{}} fleet={null} onChange={() => {}} />);
    expect(screen.getByText(/AutomationAssumeRole is empty/)).toBeInTheDocument();
    const op = screen.getByLabelText(/Operation/) as HTMLSelectElement;
    expect([...op.options].map((o) => o.value)).toEqual(['', 'Scan', 'Install']);
    expect(screen.getByLabelText(/Tags/).tagName).toBe('TEXTAREA');
    // InstanceId is required and empty: no plan.
    expect(screen.getByRole('button', { name: 'Plan runbook' })).toBeDisabled();
  });

  it('picks an instance from the fleet and shows the role it assumes', async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    const role = 'arn:aws:iam::123456789012:role/Runbook';
    render(
      <ParamForm
        {...base}
        values={{ AutomationAssumeRole: role }}
        fleet={fleet(1, [node('i-0123456789abcdef0', { name: 'web-1' })])}
        onChange={onChange}
      />,
    );
    expect(screen.getByText(role)).toBeInTheDocument();
    await user.selectOptions(
      screen.getByLabelText(/Pick an instance for InstanceId/),
      'i-0123456789abcdef0',
    );
    await user.click(screen.getByRole('button', { name: 'Use' }));
    expect(onChange).toHaveBeenCalledWith('InstanceId', 'i-0123456789abcdef0');
  });

  it('shows a field error for a value outside the allowed pattern', () => {
    render(
      <ParamForm
        {...base}
        values={{ AutomationAssumeRole: 'not-a-role', InstanceId: 'i-0123456789abcdef0' }}
        fleet={null}
        onChange={() => {}}
      />,
    );
    expect(screen.getByRole('alert')).toHaveTextContent('Does not match the allowed pattern');
    expect(screen.getByRole('button', { name: 'Plan runbook' })).toBeDisabled();
  });
});

describe('Automation review', () => {
  it('shows context, numeric version, every value and one Execute button', async () => {
    const onExecute = vi.fn();
    const user = userEvent.setup();
    render(
      <AutomationReview
        plan={PLAN}
        left={300}
        busy={false}
        readOnly={false}
        onExecute={onExecute}
        onDiscard={() => {}}
      />,
    );
    const review = screen.getByRole('region', { name: /Review runbook plan 1a2b3c4d/ });
    expect(within(review).getByText('123456789012')).toBeInTheDocument();
    expect(within(review).getAllByText(PLAN.principal_arn)).toHaveLength(2);
    expect(within(review).getByText('2')).toBeInTheDocument();
    expect(screen.getByLabelText('Value of InstanceId')).toHaveTextContent('i-0123456789abcdef0');
    expect(screen.getByText(/document default, applied by AWS/)).toBeInTheDocument();
    expect(screen.getByText(/AutomationAssumeRole is EMPTY/)).toBeInTheDocument();
    expect(screen.getByText(PLAN.client_token)).toBeInTheDocument();
    const buttons = screen.getAllByRole('button', { name: /Execute/ });
    expect(buttons).toHaveLength(1);
    await user.click(buttons[0] as HTMLElement);
    expect(onExecute).toHaveBeenCalledTimes(1);
  });

  it('disables Execute when the plan expired or the context is read-only', () => {
    const { rerender } = render(
      <AutomationReview
        plan={PLAN}
        left={0}
        busy={false}
        readOnly={false}
        onExecute={() => {}}
        onDiscard={() => {}}
      />,
    );
    expect(screen.getByRole('button', { name: 'Execute runbook' })).toBeDisabled();
    expect(screen.getByRole('alert')).toHaveTextContent('expired');
    rerender(
      <AutomationReview
        plan={PLAN}
        left={100}
        busy={false}
        readOnly
        onExecute={() => {}}
        onDiscard={() => {}}
      />,
    );
    expect(screen.getByRole('button', { name: 'Execute runbook' })).toBeDisabled();
  });
});

describe('Automation monitor', () => {
  const props = {
    production: false,
    readOnly: false,
    notice: null,
    error: null,
    onOpen: () => {},
    onBack: () => {},
    announce: () => {},
  };

  it('shows the step timeline with statuses verbatim and failure text as text', () => {
    const api = mockApi();
    render(
      <ExecutionMonitor {...props} execution={execution()} api={api} onExecution={() => {}} />,
    );
    expect(screen.getByText('InProgress')).toBeInTheDocument();
    expect(screen.getByText('Failed')).toBeInTheDocument();
    expect(screen.getByLabelText('Failure of Start')).toHaveTextContent('<b>boom</b>');
    expect(document.querySelector('b')).toBeNull();
    expect(screen.getByLabelText('Outputs of Start')).toHaveTextContent('stopped');
  });

  it('polls on schedule, stops monitoring without calling it a timeout, and cancels', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const api = mockApi();
      const onExecution = vi.fn();
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      render(
        <ExecutionMonitor {...props} execution={execution()} api={api} onExecution={onExecution} />,
      );
      expect(api.automationPoll).not.toHaveBeenCalled();
      await act(async () => {
        await vi.advanceTimersByTimeAsync(3100);
      });
      expect(api.automationPoll).toHaveBeenCalledWith(EXEC);
      await user.click(screen.getByRole('button', { name: 'Stop monitoring' }));
      expect(
        screen.getByText(/Monitoring stopped. The execution may still be running on AWS./),
      ).toBeInTheDocument();
      expect(screen.queryByText(/timed out/i)).toBeNull();
      await user.click(screen.getByRole('button', { name: 'Cancel execution' }));
      expect(api.automationStop).toHaveBeenCalledWith(EXEC);
      await waitFor(() =>
        expect(onExecution).toHaveBeenCalledWith(
          expect.objectContaining({ cancel_requested: true }),
        ),
      );
    } finally {
      vi.useRealTimers();
    }
  });

  it('shows a child execution with its parent and no controls once terminal', () => {
    render(
      <ExecutionMonitor
        {...props}
        execution={execution({
          parent_execution_id: '0aaaaaaa-0000-4000-8000-000000000009',
          status: 'CompletedWithFailure',
          chip: 'failed',
          terminal: true,
        })}
        api={mockApi()}
        onExecution={() => {}}
      />,
    );
    expect(
      screen.getByRole('button', { name: '0aaaaaaa-0000-4000-8000-000000000009' }),
    ).toBeTruthy();
    expect(screen.getByText('CompletedWithFailure')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Cancel execution' })).toBeNull();
  });
});

describe('Automation flow', () => {
  it('plans, reviews and executes, then opens the monitor', async () => {
    const api = mockApi();
    const user = userEvent.setup();
    render(<Automation context={ctx()} fleet={null} api={api} />);
    await user.click(await screen.findByRole('button', { name: /Demo-Restart/ }));
    await user.type(await screen.findByLabelText(/^InstanceId/), 'i-0123456789abcdef0');
    await user.click(screen.getByRole('button', { name: 'Plan runbook' }));
    expect(api.automationPlan).toHaveBeenCalledWith(
      expect.objectContaining({
        document: 'Demo-Restart',
        version: '$DEFAULT',
        parameters: expect.arrayContaining([{ name: 'InstanceId', value: 'i-0123456789abcdef0' }]),
      }),
    );
    await user.click(await screen.findByRole('button', { name: 'Execute runbook' }));
    expect(api.automationExecute).toHaveBeenCalledWith(PLAN.plan_id);
    expect(await screen.findByRole('region', { name: /Execution/ })).toBeInTheDocument();
    expect(api.automationPoll).toHaveBeenCalledWith(EXEC);
  });

  it('refuses to plan while execute mode is off', async () => {
    const api = mockApi({ executeModeStatus: vi.fn(async () => ({ on: false, seconds_left: 0 })) });
    const user = userEvent.setup();
    render(<Automation context={ctx()} fleet={null} api={api} />);
    await user.click(await screen.findByRole('button', { name: /Demo-Restart/ }));
    expect(await screen.findByText(/Execute mode is off for this context/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Plan runbook' })).toBeDisabled();
  });
});
