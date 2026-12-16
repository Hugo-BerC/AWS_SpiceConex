import { useEffect, useId, useState, type ReactNode } from 'react';
import { api, toAppError } from '../api';
import type { MetricChartDto } from '../generated/MetricChartDto';
import type { MetricsDto } from '../generated/MetricsDto';
import type { MetricsRequest } from '../generated/MetricsRequest';
import { CopyButton } from './InstanceDetail';
import {
  baseline,
  BOX,
  nearest,
  seriesShapes,
  timeLabel,
  valueScale,
  xOf,
  yOf,
  type HoverPoint,
} from './metricsChart';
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
/** A value as text for its unit: percent, bytes in binary units, seconds as ms, IOPS, else a
 * number. Never wider than about 10 characters, so it fits a stats row. */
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
    case 'iops':
      return `${Math.abs(v) >= 100 || Number.isInteger(v) ? v.toFixed(0) : v.toFixed(1)} IOPS`;
    default:
      return Math.abs(v) >= 100 || Number.isInteger(v) ? v.toFixed(0) : v.toFixed(2);
  }
}
/** The unit as a short word for the card header. */
const UNIT_NAME: Record<string, string> = {
  percent: '%',
  bytes: 'bytes',
  seconds: 'ms',
  milliseconds: 'ms',
  iops: 'IOPS',
  count: 'count',
};
const SERIES_COLOURS = ['var(--accent)', 'var(--warn)', 'var(--ok)', 'var(--bad)'];
const colour = (i: number) => SERIES_COLOURS[i % SERIES_COLOURS.length] ?? 'var(--accent)';
const STATS = [
  ['Latest', 'latest'],
  ['Min', 'min'],
  ['Max', 'max'],
  ['Avg', 'avg'],
] as const;
function Chart({
  chart,
  start,
  end,
  period,
}: {
  chart: MetricChartDto;
  start: number;
  end: number;
  period: number;
}) {
  const [hover, setHover] = useState<number | null>(null);
  const scale = valueScale(chart.series, chart.unit);
  const span = end - start;
  const grid = [scale.hi, (scale.hi + scale.lo) / 2, scale.lo];
  const ticks = [start, start + span / 2, end];
  const points: HoverPoint[] =
    hover === null
      ? []
      : nearest(
          chart.series,
          start + ((hover - BOX.left) / (BOX.w - BOX.left - BOX.right)) * span,
          period,
        );
  const at = points[0];
  const hx = at === undefined ? null : xOf(at.time, start, end);
  const unitName = UNIT_NAME[chart.unit] ?? chart.unit;
  return (
    <figure className="metric-chart" aria-label={chart.label}>
      <figcaption className="metric-head">
        <span className="metric-title" title={chart.label}>
          {chart.label}
        </span>
        <span className="metric-unit">{unitName}</span>
      </figcaption>
      {chart.series.length === 0 ? (
        <p className="note">No data in this range.</p>
      ) : (
        <>
          <div className="metric-plot">
            <svg
              viewBox={`0 0 ${BOX.w} ${BOX.h}`}
              role="img"
              aria-hidden="true"
              className="metric-svg"
              onPointerMove={(e) => {
                const r = e.currentTarget.getBoundingClientRect();
                setHover(((e.clientX - r.left) / (r.width || 1)) * BOX.w);
              }}
              onPointerLeave={() => setHover(null)}
            >
              {grid.map((v, i) => (
                <g key={i}>
                  <line
                    className="metric-grid-line"
                    x1={BOX.left}
                    x2={BOX.w - BOX.right}
                    y1={yOf(v, scale)}
                    y2={yOf(v, scale)}
                  />
                  {i !== 1 && (
                    <text
                      className="metric-axis"
                      x={BOX.left - 6}
                      y={yOf(v, scale) + 3}
                      textAnchor="end"
                    >
                      {formatValue(v, chart.unit)}
                    </text>
                  )}
                </g>
              ))}
              {ticks.map((t, i) => (
                <text
                  key={i}
                  className="metric-axis"
                  x={xOf(t, start, end)}
                  y={baseline + 15}
                  textAnchor={i === 0 ? 'start' : i === 2 ? 'end' : 'middle'}
                >
                  {timeLabel(t, span)}
                </text>
              ))}
              {chart.series.map((s, i) => {
                const shapes = seriesShapes(s, start, end, period, scale);
                return (
                  <g key={`${s.label}-${i}`} style={{ color: colour(i) }}>
                    {shapes.areas.map((d, k) => (
                      <path key={`a${k}`} className="metric-area" d={d} />
                    ))}
                    {shapes.lines.map((d, k) => (
                      <path key={`l${k}`} className={`metric-line metric-line-${i}`} d={d} />
                    ))}
                    {shapes.dots.map(([x, y], k) => (
                      <circle key={`d${k}`} className="metric-dot" cx={x} cy={y} r={3} />
                    ))}
                  </g>
                );
              })}
              {hx !== null && (
                <line className="metric-cursor" x1={hx} x2={hx} y1={BOX.top} y2={baseline} />
              )}
            </svg>
            {at !== undefined && hx !== null && (
              <div
                className={hx > BOX.w * 0.6 ? 'metric-tip flip' : 'metric-tip'}
                style={{ left: `${(hx / BOX.w) * 100}%` }}
                aria-hidden="true"
              >
                <div>{timeLabel(at.time, span)} UTC</div>
                {points.map((q, i) => (
                  <div key={`${q.label}-${i}`} className="metric-tip-row">
                    <span className="metric-swatch" style={{ background: colour(i) }} />
                    <span className="metric-tip-label">{q.label}</span>
                    <strong>{formatValue(q.value, chart.unit)}</strong>
                  </div>
                ))}
              </div>
            )}
          </div>
          <ul className="metric-stats" aria-label={`Statistics of ${chart.label}`}>
            {chart.series.map((s, i) => (
              <li key={`${s.label}-${i}`}>
                <span className="metric-series" title={s.label}>
                  <span className="metric-swatch" style={{ background: colour(i) }} />
                  <span className="metric-series-name">{s.label}</span>
                </span>
                {STATS.map(([name, key]) => (
                  <span key={key} className="metric-stat">
                    <span className="metric-stat-name">{name}</span>
                    <span className="metric-stat-value">{formatValue(s[key], chart.unit)}</span>
                  </span>
                ))}
              </li>
            ))}
          </ul>
        </>
      )}
    </figure>
  );
}
/** Grey cards while the answer is on its way, so the grid does not jump. */
function Skeleton() {
  return (
    <div className="metric-grid" aria-busy="true" aria-label="Loading metrics">
      {[0, 1, 2, 3].map((i) => (
        <div key={i} className="metric-chart metric-skeleton" aria-hidden="true" />
      ))}
    </div>
  );
}
interface Props {
  target: MetricsTarget;
  /** Defaults to the backend call; tests pass their own. */
  load?: (r: MetricsRequest) => Promise<MetricsDto>;
}
/** The Metrics tab of a resource: a toolbar with the time range and Refresh, the CloudWatch URL
 * on its own line, and a responsive grid of line and area charts, one per metric, all from one
 * GetMetricData call. A refusal or an empty answer is shown in this tab only. Labels came from
 * AWS and are rendered as text. */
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
      <div className="toolbar metrics-toolbar" role="group" aria-label="Time range">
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
        {data !== null && (
          <span className="note metrics-meta">
            CloudWatch, {data.region}, one point per {data.period_seconds / 60} min, times in UTC
          </span>
        )}
      </div>
      {loading && <Skeleton />}
      {error !== null && <p role="alert">{error}</p>}
      {data !== null && (
        <>
          <div className="metrics-url">
            <span className="mono" title={data.console_url}>
              {data.console_url}
            </span>
            <CopyButton text={data.console_url} label="Open in CloudWatch URL" />
          </div>
          {data.denied !== null ? (
            <p role="alert">{data.denied}</p>
          ) : data.no_data ? (
            <p className="empty">CloudWatch has no data for this resource in this range.</p>
          ) : (
            <div className="metric-grid">
              {data.charts.map((c) => (
                <Chart
                  key={c.label}
                  chart={c}
                  start={data.start}
                  end={data.end}
                  period={data.period_seconds}
                />
              ))}
            </div>
          )}
        </>
      )}
    </section>
  );
} /** Details and Metrics tabs around a resource detail. The Metrics tab makes its call when it is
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
