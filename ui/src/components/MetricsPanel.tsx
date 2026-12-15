import { useEffect, useId, useState, type ReactNode } from 'react';
import { api, toAppError } from '../api';
import type { MetricChartDto } from '../generated/MetricChartDto';
import type { MetricSeriesDto } from '../generated/MetricSeriesDto';
import type { MetricsDto } from '../generated/MetricsDto';
import type { MetricsRequest } from '../generated/MetricsRequest';
import { CopyButton } from './InstanceDetail';

export const RANGES = [
  ['1h', '1 h'],
  ['6h', '6 h'],
  ['24h', '24 h'],
  ['7d', '7 d'],
] as const;
export type Range = (typeof RANGES)[number][0];

/** What to chart. The range comes from the panel's selector. */
export type MetricsTarget = Omit<MetricsRequest, 'range'>;

const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];

/** A value as text for its unit: percent, bytes in binary units, seconds as ms, else a number. */
export function formatValue(v: number | null, unit: string): string {
  if (v === null || !Number.isFinite(v)) return '-';
  switch (unit) {
    case 'percent':
      return `${v.toFixed(1)} %`;
    case 'bytes': {
      let n = Math.abs(v);
      let i = 0;
      while (n >= 1024 && i < UNITS.length - 1) {
        n /= 1024;
        i += 1;
      }
      return `${(Math.sign(v) * n).toFixed(i === 0 ? 0 : 1)} ${UNITS[i]}`;
    }
    case 'seconds':
      return `${(v * 1000).toFixed(1)} ms`;
    case 'milliseconds':
      return `${v.toFixed(1)} ms`;
    default:
      return Math.abs(v) >= 100 || Number.isInteger(v) ? v.toFixed(0) : v.toFixed(2);
  }
}

const W = 320;
const H = 64;

/** SVG points of a series scaled into the chart box. The x axis spans the requested window. */
export function linePoints(s: MetricSeriesDto, start: number, end: number): string {
  if (s.values.length === 0) return '';
  const lo = Math.min(...s.values);
  const hi = Math.max(...s.values);
  const span = hi - lo || 1;
  const width = end - start || 1;
  return s.times
    .map((t, i) => {
      const x = ((t - start) / width) * W;
      const y = H - 2 - (((s.values[i] ?? lo) - lo) / span) * (H - 4);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(' ');
}

function Chart({ chart, start, end }: { chart: MetricChartDto; start: number; end: number }) {
  return (
    <figure className="metric-chart" aria-label={chart.label}>
      <figcaption>{chart.label}</figcaption>
      {chart.series.length === 0 ? (
        <p className="note">No data in this range.</p>
      ) : (
        <>
          <svg viewBox={`0 0 ${W} ${H}`} width="100%" height={H} role="img" aria-hidden="true">
            {chart.series.map((s, i) => (
              <polyline
                key={`${s.label}-${i}`}
                className={`metric-line metric-line-${i}`}
                fill="none"
                points={linePoints(s, start, end)}
              />
            ))}
          </svg>
          <table className="metric-stats">
            <thead>
              <tr>
                <th scope="col">Series</th>
                <th scope="col">Latest</th>
                <th scope="col">Min</th>
                <th scope="col">Max</th>
                <th scope="col">Avg</th>
              </tr>
            </thead>
            <tbody>
              {chart.series.map((s, i) => (
                <tr key={`${s.label}-${i}`}>
                  <th scope="row">{s.label}</th>
                  <td>{formatValue(s.latest, chart.unit)}</td>
                  <td>{formatValue(s.min, chart.unit)}</td>
                  <td>{formatValue(s.max, chart.unit)}</td>
                  <td>{formatValue(s.avg, chart.unit)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </figure>
  );
}

interface Props {
  target: MetricsTarget;
  /** Defaults to the backend call; tests pass their own. */
  load?: (r: MetricsRequest) => Promise<MetricsDto>;
}

/** The Metrics tab of a resource: a time range selector and one small chart per metric, all from
 * one GetMetricData call. A refusal or an empty answer is shown in this tab only. Labels came
 * from AWS and are rendered as text. */
export function MetricsPanel({ target, load = api.getMetrics }: Props) {
  const [range, setRange] = useState<Range>('6h');
  const [data, setData] = useState<MetricsDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const { kind, id, id2, region } = target;
  useEffect(() => {
    let alive = true;
    load({ kind, id, id2, region, range }).then(
      (d) => {
        if (!alive) return;
        setData(d);
        setError(null);
      },
      (e: unknown) => {
        if (!alive) return;
        setData(null);
        setError(toAppError(e).user_message);
      },
    );
    return () => {
      alive = false;
    };
  }, [load, kind, id, id2, region, range, tick]);
  const loading = data === null && error === null;
  return (
    <section className="metrics-panel" aria-label="Metrics">
      <div className="toolbar" role="group" aria-label="Time range">
        {RANGES.map(([r, label]) => (
          <button
            key={r}
            type="button"
            aria-pressed={range === r}
            onClick={() => {
              if (r === range) return;
              setData(null);
              setError(null);
              setRange(r);
            }}
          >
            {label}
          </button>
        ))}
        <button
          type="button"
          onClick={() => {
            setData(null);
            setError(null);
            setTick((n) => n + 1);
          }}
        >
          Refresh
        </button>
      </div>
      {loading && <p>Loading metrics…</p>}
      {error !== null && <p role="alert">{error}</p>}
      {data !== null && (
        <>
          <p className="note">
            CloudWatch, {data.region}, one point per {data.period_seconds / 60} min.{' '}
            <span className="mono">{data.console_url}</span>{' '}
            <CopyButton text={data.console_url} label="Open in CloudWatch URL" />
          </p>
          {data.denied !== null ? (
            <p role="alert">{data.denied}</p>
          ) : data.no_data ? (
            <p className="empty">CloudWatch has no data for this resource in this range.</p>
          ) : (
            <div className="metric-grid">
              {data.charts.map((c) => (
                <Chart key={c.label} chart={c} start={data.start} end={data.end} />
              ))}
            </div>
          )}
        </>
      )}
    </section>
  );
}

/** Details and Metrics tabs around a resource detail. The Metrics tab makes its call when it is
 * first opened, and keeps its data while the Details tab is shown. */
export function WithMetrics({
  name,
  target,
  children,
}: {
  /** Names the tab list, for example the resource ID. */
  name: string;
  target: MetricsTarget;
  children: ReactNode;
}) {
  const [tab, setTab] = useState<'details' | 'metrics'>('details');
  const [seen, setSeen] = useState(false);
  const base = useId();
  const tabs = [
    ['details', 'Details'],
    ['metrics', 'Metrics'],
  ] as const;
  return (
    <div className="with-metrics">
      <div role="tablist" className="tabstrip" aria-label={`Sections of ${name}`}>
        {tabs.map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            id={`${base}-tab-${id}`}
            aria-selected={tab === id}
            aria-controls={`${base}-panel-${id}`}
            onClick={() => {
              setTab(id);
              if (id === 'metrics') setSeen(true);
            }}
          >
            {label}
          </button>
        ))}
      </div>
      <div
        role="tabpanel"
        id={`${base}-panel-details`}
        aria-labelledby={`${base}-tab-details`}
        hidden={tab !== 'details'}
      >
        {children}
      </div>
      {seen && (
        <div
          role="tabpanel"
          id={`${base}-panel-metrics`}
          aria-labelledby={`${base}-tab-metrics`}
          hidden={tab !== 'metrics'}
        >
          <MetricsPanel target={target} />
        </div>
      )}
    </div>
  );
}
