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

function setup(
  over: { production?: boolean; read_only?: boolean } = {},
  data: typeof listing = listing,
  names: Record<string, string> = {},
) {
  const onList = vi.fn().mockResolvedValue(data);
  const onPreviewDashboard = vi.fn(async (_ids: string[], label: string, part: number) => ({
    name: `SpiceConex-EBS-${label}-${part}`,
    console_url: 'https://example.invalid/',
    widgets: ['vol IOPS', 'vol throughput (MiB/s)'],
  }));
  const onCreateDashboard = vi.fn().mockResolvedValue({
    name: 'SpiceConex-EBS-vol-0123456789abcdef0',
    console_url: 'https://us-east-1.console.aws.amazon.com/cloudwatch/home#dashboards:name=x',
  });
  render(
    <Ebs
      context={ctx(over)}
      fleet={fleet(1, [
        node(I, { name: 'web-01' }),
        ...Object.entries(names).map(([id, name]) => node(id, { name })),
      ])}
      onList={onList}
      onPreviewDashboard={onPreviewDashboard}
      onCreateDashboard={onCreateDashboard}
    />,
  );
  return { onList, onCreateDashboard, onPreviewDashboard };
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
    // The preview names the dashboard and lists the widgets before anything is written.
    const dialog = screen.getByRole('alertdialog', { name: 'Confirm dashboard' });
    expect(await within(dialog).findByText('SpiceConex-EBS-selection-1')).toBeInTheDocument();
    expect(onCreateDashboard).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create dashboard' }));
    expect(onCreateDashboard).toHaveBeenCalledWith(
      ['vol-0123456789abcdef0', 'vol-0fedcba9876543210'],
      'selection',
      1,
    );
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
const I2 = 'i-0aaaaaaaaaaaaaaa2';
const many = (n: number, instances: string[]): typeof listing => ({
  denied: null,
  items: Array.from({ length: n }, (_, k) =>
    vol({
      id: `vol-${(k + 1).toString(16).padStart(17, '0')}`,
      name: `data-${k}`,
      instance_ids: instances.length === 0 ? [] : [instances[k % instances.length] ?? I],
    }),
  ),
});
describe('EBS attached filter and bulk dashboards', () => {
  it('filters attached volumes, by instance and by instance name', async () => {
    setup();
    await screen.findByText(`web-01 (${I})`);
    await userEvent.click(screen.getByRole('button', { name: 'Attached (1)' }));
    expect(screen.queryByText('<b>old</b>')).not.toBeInTheDocument();
    expect(screen.getByText(`web-01 (${I})`)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'All (2)' }));
    await userEvent.selectOptions(screen.getByLabelText('Instance'), 'none');
    expect(screen.getByText('<b>old</b>')).toBeInTheDocument();
    expect(screen.queryByText(`web-01 (${I})`)).not.toBeInTheDocument();
    await userEvent.selectOptions(screen.getByLabelText('Instance'), '');
    await userEvent.type(screen.getByLabelText('Search volumes'), 'web-01');
    expect(screen.getByLabelText('Select vol-0123456789abcdef0')).toBeInTheDocument();
    expect(screen.queryByLabelText('Select vol-0fedcba9876543210')).not.toBeInTheDocument();
  });
  it('selects every volume that matches the filters with one checkbox and says how many', async () => {
    const { onCreateDashboard } = setup({}, many(45, [I]));
    await screen.findByText('45 match, 0 selected');
    await userEvent.click(screen.getByRole('button', { name: 'Attached (45)' }));
    await userEvent.click(screen.getByLabelText('Select all 45 matching volumes'));
    expect(screen.getByText('45 match, 45 selected')).toBeInTheDocument();
    expect(
      screen.getByText(/A dashboard holds 20 volumes\. 45 volumes make 3 dashboards/),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    // 45 volumes of one instance: three parts of up to 20, named after the instance.
    const dialog = screen.getByRole('alertdialog', { name: 'Confirm dashboard' });
    const list = within(dialog).getByRole('list', { name: 'Dashboards' });
    expect(within(list).getByText(`SpiceConex-EBS-${I}-1`)).toBeInTheDocument();
    expect(within(list).getByText(`SpiceConex-EBS-${I}-3`)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create 3 dashboards' }));
    expect(await screen.findByRole('status')).toBeInTheDocument();
    expect(onCreateDashboard).toHaveBeenCalledTimes(3);
    expect(
      onCreateDashboard.mock.calls.map((c) => [c[1], c[2], (c[0] as string[]).length]),
    ).toEqual([
      [I, 1, 20],
      [I, 2, 20],
      [I, 3, 5],
    ]);
  });
  it('uses the filter word in the name when the selection is the whole filter, and one dashboard per instance on request', async () => {
    const { onCreateDashboard } = setup({}, many(6, [I, I2]), { [I2]: 'db-01' });
    await screen.findByText('6 match, 0 selected');
    await userEvent.click(screen.getByRole('button', { name: 'Attached (6)' }));
    await userEvent.click(screen.getByLabelText('Select all 6 matching volumes'));
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Confirm dashboard' });
    expect(await within(dialog).findByText('SpiceConex-EBS-attached-1')).toBeInTheDocument();
    await userEvent.click(within(dialog).getByLabelText('One dashboard per instance'));
    expect(within(dialog).getByText(`SpiceConex-EBS-${I}-1`)).toBeInTheDocument();
    expect(within(dialog).getByText(`SpiceConex-EBS-${I2}-1`)).toBeInTheDocument();
    expect(within(dialog).getByText(/instance db-01/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Create 2 dashboards' }));
    await screen.findByRole('status');
    expect(onCreateDashboard).toHaveBeenCalledTimes(2);
  });
  it('selects the volumes attached to one instance with the shortcut, and cancel writes nothing', async () => {
    const { onCreateDashboard } = setup({}, many(4, [I, I2]), { [I2]: 'db-01' });
    await screen.findByText('4 match, 0 selected');
    await userEvent.selectOptions(screen.getByLabelText('Select attached to instance'), I2);
    expect(screen.getByText('4 match, 2 selected')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Confirm dashboard' });
    expect(await within(dialog).findByText(`SpiceConex-EBS-${I2}-1`)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    expect(onCreateDashboard).not.toHaveBeenCalled();
  });
});
