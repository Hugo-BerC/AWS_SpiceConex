import { useEffect, useState } from 'react';
import { toAppError } from '../api';
import type { VolumeSizingDto } from '../generated/VolumeSizingDto';
import type { VolumeSizingListDto } from '../generated/VolumeSizingListDto';

const n0 = (v: number | null) => (v === null ? '-' : v.toLocaleString('en-US'));
const n1 = (v: number) => v.toLocaleString('en-US', { maximumFractionDigits: 1 });

/** The advice as one sentence: keep, reduce or increase to N IOPS and M MiB/s, or migrate. */
export function adviceText(v: VolumeSizingDto): string {
  const target =
    v.target_iops === null
      ? `${n0(v.target_mibps)} MiB/s`
      : `${n0(v.target_iops)} IOPS and ${n0(v.target_mibps)} MiB/s`;
  switch (v.action) {
    case 'keep':
      return 'Keep as is';
    case 'reduce':
      return `Reduce to ${target}`;
    case 'increase':
      return `Increase to ${target}`;
    case 'migrate':
      return `Migrate ${v.volume_type} to ${v.target_type} with ${target}`;
    default:
      return 'No advice';
  }
}

interface Props {
  instanceId: string;
  load: (instanceId: string) => Promise<VolumeSizingListDto>;
}

/** IOPS and throughput advice per volume from CloudWatch (read-only, an estimate). Every value
 * is rendered as text. */
export function VolumeSizingPanel({ instanceId, load }: Props) {
  const [data, setData] = useState<VolumeSizingListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    load(instanceId).then(
      (d) => {
        if (alive) setData(d);
      },
      (e: unknown) => {
        if (alive) setError(toAppError(e).user_message);
      },
    );
    return () => {
      alive = false;
    };
  }, [load, instanceId]);
  return (
    <section className="reco-panel sizing-panel" aria-label="EBS sizing advice">
      <h4>
        EBS sizing advice <span className="chip-note">Estimate</span>
      </h4>
      {error !== null && <p role="alert">{error}</p>}
      {data === null && error === null && <p>Reading CloudWatch...</p>}
      {data?.denied != null && <p role="status">{data.denied}</p>}
      {data !== null && data.denied == null && data.items.length === 0 && (
        <p role="status">No volumes to size.</p>
      )}
      {data !== null && data.items.length > 0 && (
        <>
          <p className="hint">
            From {data.lookback_days} days of CloudWatch data (5-minute averages) with about 20%
            headroom over p99. Read-only: the app never changes a volume.
          </p>
          <div className="table-wrap">
            <table>
              <caption className="sr-only">EBS sizing advice per volume</caption>
              <thead>
                <tr>
                  <th scope="col">Volume</th>
                  <th scope="col">Type</th>
                  <th scope="col">Current IOPS</th>
                  <th scope="col">Current MiB/s</th>
                  <th scope="col">p99 IOPS</th>
                  <th scope="col">Max IOPS</th>
                  <th scope="col">p99 MiB/s</th>
                  <th scope="col">Max MiB/s</th>
                  <th scope="col">Advice</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((v) => (
                  <tr key={v.volume_id}>
                    <td className="id">{v.volume_id}</td>
                    <td>
                      {v.volume_type} {n0(v.size_gib)} GiB
                    </td>
                    <td>{n0(v.current_iops)}</td>
                    <td>{n0(v.current_mibps)}</td>
                    <td>{n1(v.iops_p99)}</td>
                    <td>{n1(v.iops_max)}</td>
                    <td>{n1(v.mibps_p99)}</td>
                    <td>{n1(v.mibps_max)}</td>
                    <td>
                      <strong>{adviceText(v)}</strong>
                      <span className="sub">{v.note}</span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </section>
  );
}
