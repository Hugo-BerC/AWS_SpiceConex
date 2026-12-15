// The EBS page: every volume of the Region, filters, instance names from the fleet, a Metrics
// tab per volume and the performance dashboard of a selection.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { EbsVolumeDto } from '../generated/EbsVolumeDto';
import { ctx, fleet, node } from '../test-utils';
import { Ebs } from './Ebs';

const I = 'i-0123456789abcdef0';
const vol = (over: Partial<EbsVolumeDto>): EbsVolumeDto => ({
  id: 'vol-0123456789abcdef0',
  name: 'root',
  volume_type: 'gp3',
  size_gib: 30,
  iops: 3000,
  throughput_mibps: 125,
  state: 'in-use',
  availability_zone: 'us-east-1a',
  encrypted: true,
  device: '/dev/xvda',
  instance_ids: [I],
  created: null,
  problems: [],
  ...over,
});
const listing = {
  items: [
    vol({}),
    vol({
      id: 'vol-0fedcba9876543210',
      name: '<b>old</b>',
      volume_type: 'gp2',
      state: 'available',
      instance_ids: [],
      problems: ['Not attached: you still pay for it', 'gp2: consider gp3'],
    }),
  ],
  denied: null,
};

function setup(over: { production?: boolean; read_only?: boolean } = {}) {
  const onList = vi.fn().mockResolvedValue(listing);
  const onCreateDashboard = vi.fn().mockResolvedValue({
    name: 'SpiceConex-EBS-vol-0123456789abcdef0',
    console_url: 'https://us-east-1.console.aws.amazon.com/cloudwatch/home#dashboards:name=x',
  });
  render(
    <Ebs
      context={ctx(over)}
      fleet={fleet(1, [node(I, { name: 'web-01' })])}
      onList={onList}
      onCreateDashboard={onCreateDashboard}
    />,
  );
  return { onList, onCreateDashboard };
}

describe('EBS page', () => {
  it('lists volumes with the instance name and filters unattached and gp2', async () => {
    setup();
    expect(await screen.findByText(`web-01 (${I})`)).toBeInTheDocument();
    expect(screen.getByText('<b>old</b>')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Unattached (1)' }));
    expect(screen.queryByText(`web-01 (${I})`)).not.toBeInTheDocument();
    expect(screen.getByText('Not attached')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'gp2 (1)' }));
    expect(screen.getByText(/can be changed to gp3 in place/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Problems (1)' }));
    expect(screen.getByRole('button', { name: 'vol-0fedcba9876543210' })).toBeInTheDocument();
  });

  it('creates the dashboard of the selected volumes', async () => {
    const { onCreateDashboard } = setup();
    const btn = await screen.findByRole('button', { name: 'Create performance dashboard' });
    expect(btn).toBeDisabled();
    await userEvent.click(screen.getByLabelText('Select vol-0123456789abcdef0'));
    await userEvent.click(screen.getByLabelText('Select vol-0fedcba9876543210'));
    await userEvent.click(btn);
    expect(onCreateDashboard).toHaveBeenCalledWith([
      'vol-0123456789abcdef0',
      'vol-0fedcba9876543210',
    ]);
    expect(await screen.findByRole('status')).toHaveTextContent('SpiceConex-EBS-');
  });

  it('asks once more in production and refuses in a read-only context', async () => {
    const { onCreateDashboard } = setup({ production: true });
    await userEvent.click(await screen.findByLabelText('Select vol-0123456789abcdef0'));
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Confirm dashboard' });
    expect(dialog).toHaveTextContent('PRODUCTION');
    expect(onCreateDashboard).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create dashboard' }));
    expect(onCreateDashboard).toHaveBeenCalledOnce();
  });

  it('a read-only context cannot create the dashboard', async () => {
    setup({ read_only: true });
    await userEvent.click(await screen.findByLabelText('Select vol-0123456789abcdef0'));
    expect(screen.getByRole('button', { name: 'Create performance dashboard' })).toBeDisabled();
    expect(screen.getByText('This context is read-only')).toBeInTheDocument();
  });

  it('opens the detail with a Metrics tab', async () => {
    setup();
    await userEvent.click(await screen.findByRole('button', { name: 'vol-0123456789abcdef0' }));
    expect(screen.getByRole('region', { name: 'Details of vol-0123456789abcdef0' })).toBeVisible();
    expect(screen.getByRole('tab', { name: 'Metrics' })).toBeInTheDocument();
  });
});
