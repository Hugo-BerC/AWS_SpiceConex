import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { DiskPerformance } from './DiskPerformance';
import { DisksPanel } from './DisksPanel';
import type { DiskAnalysisDto } from '../generated/DiskAnalysisDto';
import type { VolumeDto } from '../generated/VolumeDto';
import { ctx } from '../test-utils';

const ID = 'i-0123456789abcdef0';
const vol = (over: Partial<VolumeDto> = {}): VolumeDto => ({
  id: 'vol-0123456789abcdef0',
  device: '/dev/xvda',
  size_gib: 30,
  volume_type: 'gp3',
  iops: 3000,
  throughput_mibps: 125,
  state: 'in-use',
  dashboard_name: `SpiceConex-${ID}`,
  ...over,
});
const dash = {
  name: `SpiceConex-${ID}`,
  console_url: 'https://eu-west-1.console.aws.amazon.com/cloudwatch/home#dashboards:name=x',
};

function setup(context = ctx(), volumes = [vol()]) {
  const onList = vi.fn().mockResolvedValue(volumes);
  const onCreate = vi.fn().mockResolvedValue(dash);
  const onDelete = vi.fn().mockResolvedValue(null);
  render(
    <DisksPanel
      instanceId={ID}
      context={context}
      onList={onList}
      onCreate={onCreate}
      onDelete={onDelete}
    />,
  );
  return { onList, onCreate, onDelete };
}

describe('DisksPanel', () => {
  it('lists the volumes as text and creates the dashboard', async () => {
    const { onCreate } = setup(ctx(), [vol({ device: '<img src=x onerror=alert(1)>' })]);
    expect(await screen.findByText('vol-0123456789abcdef0')).toBeInTheDocument();
    expect(screen.getByText('<img src=x onerror=alert(1)>')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    expect(onCreate).toHaveBeenCalledWith(ID);
    expect(await screen.findByText(dash.console_url)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copy link' })).toBeInTheDocument();
  });

  it('deletes the dashboard of this instance', async () => {
    const { onDelete } = setup();
    await screen.findByText('vol-0123456789abcdef0');
    await userEvent.click(screen.getByRole('button', { name: 'Delete dashboard' }));
    expect(onDelete).toHaveBeenCalledWith(ID);
  });

  it('asks once more in a production context and Cancel does nothing', async () => {
    const { onCreate } = setup(ctx({ production: true }));
    await screen.findByText('vol-0123456789abcdef0');
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    expect(onCreate).not.toHaveBeenCalled();
    expect(screen.getByRole('group', { name: 'Confirm dashboard change' })).toHaveTextContent(
      '123456789012',
    );
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCreate).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: 'Create performance dashboard' }));
    await userEvent.click(screen.getByRole('button', { name: 'Create' }));
    await waitFor(() => expect(onCreate).toHaveBeenCalledTimes(1));
  });

  it('disables the writes in a read-only context', async () => {
    setup(ctx({ read_only: true }));
    await screen.findByText('vol-0123456789abcdef0');
    expect(screen.getByRole('button', { name: 'Create performance dashboard' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Delete dashboard' })).toBeDisabled();
  });
});

describe('DiskPerformance', () => {
  const analysis: DiskAnalysisDto = {
    rows: 3,
    timestamps_assumed: false,
    notes: [],
    volumes: [
      {
        label: 'vol-0123456789abcdef0',
        iops: {
          samples: 3,
          min: 1,
          max: 9,
          mean: 4,
          p95: 8,
          p99: 8.8,
          ceiling: 9.9,
          burst_count: 0,
          bursts: [],
        },
        throughput: null,
        recommendation: { volume_type: 'gp3', iops: 3000, throughput_mibps: 125, note: null },
      },
    ],
  };

  it('shows measured values and the suggestion for an imported file', async () => {
    const onImport = vi.fn().mockResolvedValue(analysis);
    render(<DiskPerformance context={ctx()} onImport={onImport} />);
    const file = new File(['Time,IOPS\n'], 'd.csv', { type: 'text/csv' });
    await userEvent.upload(screen.getByLabelText('Import CSV'), file);
    expect(await screen.findByText(/gp3, 3000/)).toBeInTheDocument();
    expect(screen.getByText('9.90')).toBeInTheDocument();
    expect(onImport).toHaveBeenCalledOnce();
  });

  it('offers the sample CSV only in demo mode', async () => {
    const onImport = vi.fn().mockResolvedValue(analysis);
    const { rerender } = render(<DiskPerformance context={ctx()} onImport={onImport} />);
    expect(screen.queryByRole('button', { name: 'Use sample CSV' })).toBeNull();
    rerender(<DiskPerformance context={ctx({ demo: true })} onImport={onImport} />);
    await userEvent.click(screen.getByRole('button', { name: 'Use sample CSV' }));
    expect(onImport.mock.calls[0]?.[0]).toContain('Throughput (bytes/s)');
  });
});
