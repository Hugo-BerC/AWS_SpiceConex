// The Metrics tab: one call per range, small SVG charts with latest, min, max and average, the
// console URL, and the denied and no-data messages in the tab only.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { MetricsDto } from '../generated/MetricsDto';
import { formatValue, linePoints, MetricsPanel, WithMetrics } from './MetricsPanel';

const dto = (over: Partial<MetricsDto> = {}): MetricsDto => ({
  range: '6h',
  region: 'eu-west-1',
  period_seconds: 300,
  start: 0,
  end: 600,
  console_url: 'https://eu-west-1.console.aws.amazon.com/cloudwatch/home?region=eu-west-1#x',
  charts: [
    {
      label: 'CPU utilization',
      unit: 'percent',
      series: [
        {
          label: '<b>CPU</b>',
          times: [0, 300, 600],
          values: [10, 30, 20],
          latest: 20,
          min: 10,
          max: 30,
          avg: 20,
        },
      ],
    },
    { label: 'Network in', unit: 'bytes', series: [] },
  ],
  denied: null,
  no_data: false,
  ...over,
});

const target = { kind: 'ec2', id: 'i-0123456789abcdef0', id2: null, region: 'eu-west-1' };

describe('metrics panel', () => {
  it('loads 6 h first, then one call per chosen range', async () => {
    const load = vi.fn().mockResolvedValue(dto());
    render(<MetricsPanel target={target} load={load} />);
    const chart = await screen.findByRole('figure', { name: 'CPU utilization' });
    expect(load).toHaveBeenCalledWith({ ...target, range: '6h' });
    expect(within(chart).getByText('<b>CPU</b>')).toBeInTheDocument();
    expect(within(chart).getByText('30.0 %')).toBeInTheDocument();
    expect(within(chart).getAllByText('20.0 %')).toHaveLength(2);
    expect(screen.getByText('No data in this range.')).toBeInTheDocument();
    expect(screen.getByText(/console\.aws\.amazon\.com\/cloudwatch/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Copy Open in CloudWatch URL' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: '7 d' }));
    expect(load).toHaveBeenLastCalledWith({ ...target, range: '7d' });
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('shows a refusal and an empty answer in the tab only', async () => {
    const load = vi
      .fn()
      .mockResolvedValueOnce(
        dto({
          charts: [],
          denied: 'Access denied: this identity cannot call cloudwatch:GetMetricData',
        }),
      )
      .mockResolvedValueOnce(dto({ charts: [], no_data: true }));
    render(<MetricsPanel target={target} load={load} />);
    expect(await screen.findByRole('alert')).toHaveTextContent('cloudwatch:GetMetricData');
    await userEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(await screen.findByText(/has no data for this resource/)).toBeInTheDocument();
  });

  it('shows a failed call as a message', async () => {
    const load = vi.fn().mockRejectedValue({
      kind: 'Network',
      user_message: 'Network error',
      detail_redacted: '',
      denied_action: null,
      recoverable: true,
    });
    render(<MetricsPanel target={target} load={load} />);
    expect(await screen.findByRole('alert')).toHaveTextContent('Network error');
  });

  it('formats values and scales points into the chart box', () => {
    expect(formatValue(1536, 'bytes')).toBe('1.5 KiB');
    expect(formatValue(0.0042, 'seconds')).toBe('4.2 ms');
    expect(formatValue(null, 'count')).toBe('-');
    expect(formatValue(12, 'count')).toBe('12');
    const series = dto().charts[0]?.series[0];
    if (series === undefined) throw new Error('fixture');
    const pts = linePoints(series, 0, 600).split(' ');
    expect(pts).toHaveLength(3);
    expect(pts[0]).toBe('0.0,62.0');
    expect(pts[1]).toBe('160.0,2.0');
  });
});

describe('details and metrics tabs', () => {
  it('makes no metrics call until the Metrics tab opens', async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValue(dto());
    render(
      <WithMetrics name="db-1" target={{ kind: 'rds', id: 'db-1', id2: null, region: null }}>
        <p>detail body</p>
      </WithMetrics>,
    );
    expect(screen.getByText('detail body')).toBeVisible();
    expect(vi.mocked(invoke)).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('tab', { name: 'Metrics' }));
    expect(await screen.findByRole('figure', { name: 'CPU utilization' })).toBeInTheDocument();
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('get_metrics', {
      request: { kind: 'rds', id: 'db-1', id2: null, region: null, range: '6h' },
    });
    expect(screen.getByText('detail body')).not.toBeVisible();
  });
});
