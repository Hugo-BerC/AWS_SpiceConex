// Name tags next to instance IDs in Run Command, the patch flow and Automation (loaded fleet only).
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { AutomationDocDto } from '../../generated/AutomationDocDto';
import { fleet, node, planDto } from '../../test-utils';
import { ParamForm } from '../automation/ParamForm';
import { InstanceNames, instanceIds, nodeLabel } from './NodePicker';
import { PlanReview } from './PlanReview';

const A = 'i-0123456789abcdef0';
const B = 'i-0123456789abcdef1';
const loaded = fleet(1, [
  node(A, { name: 'web-01' }),
  node(B, { name: '<b>db</b>' }),
  node('i-0123456789abcdef2', { name: null }),
  node('i-0123456789abcdef3', { name: 'old-box' }),
]);

describe('instance names', () => {
  it('finds instance IDs in a text and labels a node with its name', () => {
    expect(instanceIds(`${A}, ${B}\n${A} mi-0123456789abcdef0 nope-i-1`)).toEqual([
      A,
      B,
      'mi-0123456789abcdef0',
    ]);
    expect(nodeLabel({ id: A, name: 'web-01' })).toBe('web-01 (i-0123456789abcdef0)');
    expect(nodeLabel({ id: A, name: null })).toBe(A);
  });

  it('shows names as text for IDs the fleet knows and nothing without a fleet', () => {
    const { rerender } = render(
      <InstanceNames fleet={loaded} text={`${A} ${B} i-ffffffffffffffff0`} />,
    );
    expect(screen.getByText(`web-01 (${A})`)).toBeInTheDocument();
    expect(screen.getByText(`<b>db</b> (${B})`)).toBeInTheDocument();
    expect(screen.getAllByRole('listitem')).toHaveLength(2);
    rerender(<InstanceNames fleet={null} text={A} />);
    expect(screen.queryByRole('list')).not.toBeInTheDocument();
  });

  it('the plan review shows the Name tag of an excluded node', () => {
    render(
      <PlanReview
        plan={planDto({ excluded: [{ id: 'i-0123456789abcdef3', reason: 'not_online' }] })}
        fleet={loaded}
        left={200}
        busy={false}
        readOnly={false}
        onExecute={vi.fn()}
        onDiscard={vi.fn()}
      />,
    );
    expect(screen.getByText('old-box')).toBeInTheDocument();
    expect(screen.getByText('i-0123456789abcdef3')).toBeInTheDocument();
  });
});

describe('Automation instance picker', () => {
  const doc: AutomationDocDto = {
    name: 'Runbook',
    owner: 'Self',
    version: '1',
    status: 'Active',
    description: '',
    schema_version: '0.3',
    platform_types: [],
    parameters: [
      {
        name: 'InstanceId',
        declared_type: 'AWS::EC2::Instance::Id',
        kind: 'instance_id',
        description: '',
        default: null,
        allowed_values: [],
        allowed_pattern: null,
        required: true,
      },
    ],
    schema_limited: false,
    assume_role_declared: false,
  };
  const setup = (value: string) =>
    render(
      <ParamForm
        doc={doc}
        version="$DEFAULT"
        values={{ InstanceId: value }}
        fleet={loaded}
        principal="arn:aws:sts::123456789012:assumed-role/Dev/alice"
        disabledReason={null}
        busy={false}
        onVersion={vi.fn()}
        onChange={vi.fn()}
        onPlan={vi.fn()}
      />,
    );

  it('searches by name or ID and shows the name of the chosen instance', async () => {
    setup(A);
    expect(screen.getByText(`web-01 (${A})`, { selector: 'li' })).toBeInTheDocument();
    const search = screen.getByLabelText('Search instances for InstanceId');
    await userEvent.type(search, 'web-0');
    // An option shows the name, the ID and the SSM state.
    expect(
      screen.getByRole('option', { name: /^web-01 \(i-0123456789abcdef0\), .*Online$/ }),
    ).toBeInTheDocument();
    expect(screen.queryByRole('option', { name: /^<b>db<\/b>/ })).not.toBeInTheDocument();
    await userEvent.clear(search);
    await userEvent.type(search, 'abcdef1');
    expect(
      screen.getByRole('option', { name: /^<b>db<\/b> \(i-0123456789abcdef1\)/ }),
    ).toBeInTheDocument();
  });
  it('lists instances SSM does not manage too, with the reason', () => {
    render(
      <ParamForm
        doc={doc}
        version="$DEFAULT"
        values={{ InstanceId: '' }}
        fleet={fleet(1, [node(A, { name: 'web-01', managed: false, readiness: 'NotReady' })])}
        principal="arn:aws:sts::123456789012:assumed-role/Dev/alice"
        disabledReason={null}
        busy={false}
        onVersion={vi.fn()}
        onChange={vi.fn()}
        onPlan={vi.fn()}
      />,
    );
    expect(screen.getByRole('option', { name: /web-01 .*not managed by SSM/ })).toBeInTheDocument();
    expect(
      screen.getByRole('option', { name: 'Pick from the fleet (1 instances)' }),
    ).toBeInTheDocument();
  });
});
