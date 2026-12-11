import { useState } from 'react';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DiskAnalysisDto } from '../generated/DiskAnalysisDto';
import type { SeriesDto } from '../generated/SeriesDto';

interface Props {
  context: ContextDto | null;
  onImport: (text: string) => Promise<DiskAnalysisDto>;
}

const MAX_BYTES = 5 * 1024 * 1024;

/** A small synthetic CSV for demo mode: one day at one-minute samples with two bursts. */
export function sampleCsv(): string {
  const lines = ['Time,IOPS,Throughput (bytes/s)'];
  const start = Date.UTC(2026, 0, 1, 0, 0, 0);
  for (let i = 0; i < 1440; i++) {
    const burst = (i >= 300 && i < 305) || (i >= 900 && i < 903);
    const iops = burst ? 4200 + (i % 7) * 50 : 350 + ((i * 37) % 120);
    const bytes = Math.round(iops * 16384);
    lines.push(`${new Date(start + i * 60000).toISOString()},${iops},${bytes}`);
  }
  return lines.join('\n');
}

const n = (v: number) => (Number.isInteger(v) ? String(v) : v.toFixed(2));

function when(t: number, assumed: boolean): string {
  return assumed ? `${n(t)} s` : new Date(t * 1000).toISOString().replace('.000Z', 'Z');
}

function SeriesTable({
  title,
  unit,
  s,
  assumed,
}: {
  title: string;
  unit: string;
  s: SeriesDto;
  assumed: boolean;
}) {
  return (
    <div className="series">
      <h4>
        {title} ({unit})
      </h4>
      <dl className="defs">
        <dt>Samples</dt>
        <dd>{s.samples}</dd>
        <dt>Minimum</dt>
        <dd>{n(s.min)}</dd>
        <dt>Average</dt>
        <dd>{n(s.mean)}</dd>
        <dt>Maximum</dt>
        <dd>{n(s.max)}</dd>
        <dt>P95</dt>
        <dd>{n(s.p95)}</dd>
        <dt>P99</dt>
        <dd>{n(s.p99)}</dd>
        <dt>Ceiling (max +10%)</dt>
        <dd>{n(s.ceiling)}</dd>
        <dt>Microbursts above P99</dt>
        <dd>{s.burst_count}</dd>
      </dl>
      {s.bursts.length > 0 && (
        <ul>
          {s.bursts.map((b, i) => (
            <li key={i}>
              {when(b.start, assumed)} to {when(b.end, assumed)}, {n(b.duration_seconds)} s
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Imports a CSV downloaded from a CloudWatch graph and shows the measured values and the
 * suggested volume settings. The file is read here as text and analysed by the backend. Every
 * value shown is a number or fixed text, so nothing from the file becomes markup. */
export function DiskPerformance({ context, onImport }: Props) {
  const [result, setResult] = useState<DiskAnalysisDto | null>(null);
  const [error, setError] = useState<string | null>(null);

  const analyse = (text: string) => {
    setError(null);
    onImport(text).then(setResult, (e: unknown) => {
      setResult(null);
      setError(toAppError(e).user_message);
    });
  };
  const pick = (file: File | undefined) => {
    if (file === undefined) return;
    if (file.size > MAX_BYTES) {
      setResult(null);
      setError('The CSV is larger than 5 MiB');
      return;
    }
    file.text().then(analyse, () => setError('The file could not be read'));
  };

  return (
    <section aria-label="Disk performance">
      <div className="screen-head">
        <h2>Disk performance</h2>
      </div>
      <p>
        Select an instance in Fleet to see its disks and create a CloudWatch dashboard. Then open
        the graph in the console, choose Download .csv, and import the file here to get suggested
        volume settings.
      </p>
      <div className="toolbar">
        <label>
          Import CSV
          <input type="file" accept=".csv,text/csv" onChange={(e) => pick(e.target.files?.[0])} />
        </label>
        {context?.demo === true && (
          <button type="button" onClick={() => analyse(sampleCsv())}>
            Use sample CSV
          </button>
        )}
      </div>
      {error !== null && <p role="alert">{error}</p>}
      {result !== null && (
        <div>
          <p>{result.rows} rows read.</p>
          {result.notes.map((t) => (
            <p key={t} role="note">
              {t}
            </p>
          ))}
          {result.volumes.map((v) => (
            <section key={v.label} aria-label={v.label} className="volume-result">
              <h3>{v.label}</h3>
              {v.iops !== null && (
                <SeriesTable
                  title="IOPS"
                  unit="ops/s"
                  s={v.iops}
                  assumed={result.timestamps_assumed}
                />
              )}
              {v.throughput !== null && (
                <SeriesTable
                  title="Throughput"
                  unit="MiB/s"
                  s={v.throughput}
                  assumed={result.timestamps_assumed}
                />
              )}
              {v.recommendation !== null ? (
                <p>
                  <strong>Suggested:</strong> {v.recommendation.volume_type},{' '}
                  {v.recommendation.iops} IOPS, {v.recommendation.throughput_mibps} MiB/s
                  {v.recommendation.note !== null && ` (${v.recommendation.note})`}
                </p>
              ) : (
                <p>The measured ceiling is above the limits of the supported volume types.</p>
              )}
            </section>
          ))}
        </div>
      )}
    </section>
  );
}
