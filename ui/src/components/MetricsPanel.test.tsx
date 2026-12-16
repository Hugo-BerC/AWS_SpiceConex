// The Metrics tab: one call per range, small SVG charts with latest, min, max and average, the
// console URL, and the denied and no-data messages in the tab only.
import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import type { MetricsDto } from '../generated/MetricsDto';
import { formatValue, MetricsPanel, WithMetrics } from './MetricsPanel';
import { nearest, seriesShapes, timeLabel, valueScale } from './metricsChart';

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

  it('formats values by unit', () => {
    expect(formatValue(1536, 'bytes')).toBe('1.5 KiB');
    expect(formatValue(0.0042, 'seconds')).toBe('4.2 ms');
    expect(formatValue(12.34, 'milliseconds')).toBe('12.3 ms');
    expect(formatValue(null, 'count')).toBe('-');
    expect(formatValue(Number.NaN, 'percent')).toBe('-');
    expect(formatValue(12, 'count')).toBe('12');
    expect(formatValue(87.456, 'percent')).toBe('87.5 %');
    expect(formatValue(1200, 'iops')).toBe('1200 IOPS');
    expect(formatValue(0.5, 'iops')).toBe('0.5 IOPS');
  });
  it('draws a card with axis labels, gridlines, a legend row and the stats under the chart', async () => {
    const load = vi.fn().mockResolvedValue(
      dto({
        charts: [
          {
            label: 'Requests',
            unit: 'count',
            series: [
              {
                label: 'a',
                times: [0, 300, 600],
                values: [1, 5, 3],
                latest: 3,
                min: 1,
                max: 5,
                avg: 3,
              },
              {
                label: 'b',
                times: [0, 300, 600],
                values: [2, 2, 2],
                latest: 2,
                min: 2,
                max: 2,
                avg: 2,
              },
            ],
          },
        ],
      }),
    );
    const { container } = render(<MetricsPanel target={target} load={load} />);
    const chart = await screen.findByRole('figure', { name: 'Requests' });
    expect(container.querySelectorAll('.metric-grid-line')).toHaveLength(3);
    expect(container.querySelectorAll('path.metric-line')).toHaveLength(2);
    expect(container.querySelectorAll('path.metric-area')).toHaveLength(2);
    expect(chart.querySelector('svg')?.getAttribute('viewBox')).toBe('0 0 360 168');
    // x axis: the first and the last time, in UTC. y axis: the lowest and the highest value.
    expect(within(chart).getByText('00:00')).toBeInTheDocument();
    expect(within(chart).getByText('00:10')).toBeInTheDocument();
    const stats = within(chart).getByRole('list', { name: 'Statistics of Requests' });
    expect(within(stats).getAllByRole('listitem')).toHaveLength(2);
    for (const name of ['Latest', 'Min', 'Max', 'Avg']) {
      expect(within(stats).getAllByText(name)).toHaveLength(2);
    }
    // The URL has its own line, and the range buttons and Refresh sit in the toolbar.
    expect(container.querySelector('.metrics-url .mono')).not.toBeNull();
    expect(container.querySelector('.metrics-toolbar .metrics-url')).toBeNull();
  });
  it('shows a skeleton while loading and says so when a chart has no series', async () => {
    let done: (d: MetricsDto) => void = () => undefined;
    const load = vi.fn().mockReturnValue(new Promise<MetricsDto>((r) => (done = r)));
    render(<MetricsPanel target={target} load={load} />);
    expect(screen.getByLabelText('Loading metrics')).toHaveAttribute('aria-busy', 'true');
    done(dto({ charts: [{ label: 'Empty', unit: 'count', series: [] }] }));
    expect(await screen.findByText('No data in this range.')).toBeInTheDocument();
    expect(screen.queryByLabelText('Loading metrics')).not.toBeInTheDocument();
  });
});
describe('chart geometry', () => {
  const s = (times: number[], values: number[]) => ({
    label: 'x',
    times,
    values,
    latest: null,
    min: null,
    max: null,
    avg: null,
  });
  it('starts counts and sizes at zero, caps percent at 100 and handles an empty chart', () => {
    expect(valueScale([s([0, 1], [10, 20])], 'count').lo).toBe(0);
    expect(valueScale([s([0, 1], [10, 20])], 'percent').hi).toBeLessThanOrEqual(100);
    expect(valueScale([s([0], [-5, 5])], 'count').lo).toBe(-5);
    expect(valueScale([], 'count')).toEqual({ lo: 0, hi: 1 });
    // A flat line at zero still has a range.
    const flat = valueScale([s([0, 1], [0, 0])], 'count');
    expect(flat.hi).toBeGreaterThan(flat.lo);
  });
  it('breaks the line at a gap, draws a lone point as a dot and keeps a single run in one path', () => {
    const scale = { lo: 0, hi: 10 };
    const gap = seriesShapes(s([0, 300, 1500, 1800], [1, 2, 3, 4]), 0, 1800, 300, scale);
    expect(gap.lines).toHaveLength(2);
    expect(gap.areas).toHaveLength(2);
    expect(gap.dots).toHaveLength(0);
    const single = seriesShapes(s([300], [5]), 0, 600, 300, scale);
    expect(single.lines).toHaveLength(0);
    expect(single.dots).toHaveLength(1);
    const lone = seriesShapes(s([0, 300, 1500], [1, 2, 3]), 0, 1800, 300, scale);
    expect(lone.lines).toHaveLength(1);
    expect(lone.dots).toHaveLength(1);
    expect(seriesShapes(s([], []), 0, 600, 300, scale)).toEqual({ lines: [], areas: [], dots: [] });
    // Missing and non-finite values are skipped, not drawn as zero.
    const holes = seriesShapes(s([0, 300, 600], [1, Number.NaN, 3]), 0, 600, 300, scale);
    expect(holes.lines).toHaveLength(0);
    expect(holes.dots).toHaveLength(2);
    expect(
      seriesShapes(s([0, 300, 600], [1, Number.NaN, 3]), 0, 600, 600, scale).lines,
    ).toHaveLength(1);
  });
  it('labels the x axis in UTC and finds the point under the pointer', () => {
    expect(timeLabel(3600 * 14 + 300, 3600)).toBe('14:05');
    expect(timeLabel(86_400 * 3 + 3600, 7 * 86_400)).toBe('01-04 01:00');
    const series = [s([0, 300, 600], [1, 2, 3])];
    expect(nearest(series, 290, 300)).toEqual([{ label: 'x', value: 2, time: 300 }]);
    // Far from every point (a gap): no hover value.
    expect(nearest([s([0], [1])], 5000, 300)).toEqual([]);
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
