import type { MetricSeriesDto } from '../generated/MetricSeriesDto';
/** Chart box in SVG units. The SVG scales to the width of its card with a viewBox. */
export const BOX = { w: 360, h: 168, left: 54, right: 10, top: 10, bottom: 26 };
const PLOT_W = BOX.w - BOX.left - BOX.right;
const PLOT_H = BOX.h - BOX.top - BOX.bottom;
export interface Scale {
  lo: number;
  hi: number;
}
/** The value range of a chart. Counts and sizes start at zero so a flat line is not magnified.
 * A chart with no value gets 0 to 1. */
export function valueScale(series: MetricSeriesDto[], unit: string): Scale {
  const vals = series.flatMap((s) => s.values).filter((v) => Number.isFinite(v));
  if (vals.length === 0) return { lo: 0, hi: 1 };
  const min = Math.min(...vals);
  const max = Math.max(...vals);
  const lo = min >= 0 ? 0 : min;
  let hi = max > lo ? lo + (max - lo) * 1.08 : lo + 1;
  if (unit === 'percent' && max <= 100) hi = Math.min(hi, 100);
  return { lo, hi: hi > lo ? hi : lo + 1 };
}
export const xOf = (t: number, start: number, end: number) =>
  BOX.left + Math.min(1, Math.max(0, (t - start) / (end - start || 1))) * PLOT_W;
export const yOf = (v: number, s: Scale) =>
  BOX.top + PLOT_H - Math.min(1, Math.max(0, (v - s.lo) / (s.hi - s.lo || 1))) * PLOT_H;
export const baseline = BOX.top + PLOT_H;
export interface Shapes {
  /** One path per run of points. A gap longer than 1.5 periods starts a new run. */
  lines: string[];
  /** The same runs closed down to the baseline, for the area fill. */
  areas: string[];
  /** Runs of a single point: drawn as dots, since a line needs two points. */
  dots: [number, number][];
}
const n1 = (n: number) => n.toFixed(1);
/** Paths of one series. Times and values are paired by index and may have gaps. */
export function seriesShapes(
  s: MetricSeriesDto,
  start: number,
  end: number,
  period: number,
  scale: Scale,
): Shapes {
  const points: [number, number][] = [];
  s.times.forEach((t, i) => {
    const v = s.values[i];
    if (v !== undefined && Number.isFinite(v) && Number.isFinite(t)) points.push([t, v]);
  });
  points.sort((a, b) => a[0] - b[0]);
  const runs: [number, number][][] = [];
  for (const p of points) {
    const run = runs[runs.length - 1];
    const prev = run?.[run.length - 1];
    if (
      run !== undefined &&
      prev !== undefined &&
      (period <= 0 || p[0] - prev[0] <= period * 1.5)
    ) {
      run.push(p);
    } else {
      runs.push([p]);
    }
  }
  const out: Shapes = { lines: [], areas: [], dots: [] };
  for (const run of runs) {
    const xy = run.map(([t, v]) => [xOf(t, start, end), yOf(v, scale)] as const);
    const first = xy[0];
    const last = xy[xy.length - 1];
    if (first === undefined || last === undefined) continue;
    if (xy.length === 1) {
      out.dots.push([first[0], first[1]]);
      continue;
    }
    const line = xy.map(([x, y], i) => `${i === 0 ? 'M' : 'L'}${n1(x)},${n1(y)}`).join(' ');
    out.lines.push(line);
    out.areas.push(`${line} L${n1(last[0])},${n1(baseline)} L${n1(first[0])},${n1(baseline)} Z`);
  }
  return out;
}
/** UTC text of a time on the x axis: `HH:MM` within a day, `MM-DD HH:MM` over longer spans. */
export function timeLabel(t: number, spanSeconds: number): string {
  const iso = new Date(t * 1000).toISOString();
  return spanSeconds > 86_400 ? `${iso.slice(5, 10)} ${iso.slice(11, 16)}` : iso.slice(11, 16);
}
export interface HoverPoint {
  label: string;
  value: number;
  time: number;
}
/** The point of each series nearest to a time, when it lies within 1.5 periods of it. */
export function nearest(series: MetricSeriesDto[], time: number, period: number): HoverPoint[] {
  const out: HoverPoint[] = [];
  for (const s of series) {
    let best: HoverPoint | null = null;
    s.times.forEach((t, i) => {
      const v = s.values[i];
      if (v === undefined || !Number.isFinite(v)) return;
      if (best === null || Math.abs(t - time) < Math.abs(best.time - time)) {
        best = { label: s.label, value: v, time: t };
      }
    });
    const hit = best as HoverPoint | null;
    if (hit !== null && (period <= 0 || Math.abs(hit.time - time) <= period * 1.5)) out.push(hit);
  }
  return out;
}
