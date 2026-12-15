import { useEffect, useMemo, useRef, useState } from 'react';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DashboardDto } from '../generated/DashboardDto';
import type { EbsVolumeDto } from '../generated/EbsVolumeDto';
import type { EbsVolumeListDto } from '../generated/EbsVolumeListDto';
import type { FleetDto } from '../generated/FleetDto';
import { nodeName } from './commands/NodePicker';
import { CopyButton, errorText } from './InstanceDetail';
import { WithMetrics } from './MetricsPanel';

interface Props {
  context: ContextDto | null;
  /** The loaded fleet, for the Name tags of attached instances. */
  fleet: FleetDto | null;
  onList: () => Promise<EbsVolumeListDto>;
  onCreateDashboard: (volumeIds: string[]) => Promise<DashboardDto>;
}

export const MAX_DASHBOARD_VOLUMES = 20;
type Filter = 'all' | 'unattached' | 'gp2' | 'problems';

function Row({ label, value }: { label: string; value: string | number | null | undefined }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="mono">{value ?? ''}</td>
    </tr>
  );
}

function attachedText(v: EbsVolumeDto, fleet: FleetDto | null): string {
  return v.instance_ids
    .map((id) => {
      const n = nodeName(fleet, id);
      return n === null ? id : `${n} (${id})`;
    })
    .join(', ');
}

function Detail({ v, fleet }: { v: EbsVolumeDto; fleet: FleetDto | null }) {
  return (
    <section className="disks-panel" aria-label={`Details of ${v.id}`}>
      <h3>
        {v.name ?? v.id} <span className="id">{v.id}</span>{' '}
        <CopyButton text={v.id} label="volume ID" />
      </h3>
      <table>
        <tbody>
          <Row label="Type" value={v.volume_type} />
          <Row label="Size (GiB)" value={v.size_gib} />
          <Row label="IOPS" value={v.iops} />
          <Row label="Throughput (MiB/s)" value={v.throughput_mibps} />
          <Row label="State" value={v.state} />
          <Row label="Availability Zone" value={v.availability_zone} />
          <Row label="Encrypted" value={v.encrypted ? 'Yes' : 'No'} />
          <Row label="Attached to" value={attachedText(v, fleet)} />
          <Row label="Device" value={v.device} />
          <Row label="Created" value={v.created} />
        </tbody>
      </table>
      {v.problems.length > 0 && (
        <ul className="problems" aria-label="Problems">
          {v.problems.map((p) => (
            <li key={p}>{p}</li>
          ))}
        </ul>
      )}
    </section>
  );
}

/** Every EBS volume of the Region (read-only listing) with filters for unattached, gp2 and
 * problem volumes, a Metrics tab per volume, and the performance dashboard of 1 to 20 selected
 * volumes. The dashboard is the one write (ADR-0016): refused in a read-only context and one more
 * click in production. Every value came from AWS and is rendered as text. */
export function Ebs({ context, fleet, onList, onCreateDashboard }: Props) {
  const [data, setData] = useState<EbsVolumeListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<Filter>('all');
  const [picked, setPicked] = useState<string[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [made, setMade] = useState<DashboardDto | null>(null);
  const [writeError, setWriteError] = useState<string | null>(null);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    if (context === null) return;
    onList().then(
      (d) => {
        if (alive.current) setData(d);
      },
      (e: unknown) => {
        if (alive.current) setError(toAppError(e).user_message);
      },
    );
    return () => {
      alive.current = false;
    };
  }, [context, onList, tick]);
  const items = useMemo(() => data?.items ?? [], [data]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter(
      (v) =>
        (filter === 'all' ||
          (filter === 'unattached' && v.instance_ids.length === 0) ||
          (filter === 'gp2' && v.volume_type === 'gp2') ||
          (filter === 'problems' && v.problems.length > 0)) &&
        (q === '' ||
          [v.id, v.name ?? '', v.volume_type, v.state, attachedText(v, fleet)]
            .join(' ')
            .toLowerCase()
            .includes(q)),
    );
  }, [items, filter, query, fleet]);
  const chosen = items.find((v) => v.id === selected) ?? null;
  const title = 'EBS';
  if (context === null) {
    return (
      <section aria-label={title}>
        <div className="screen-head">
          <h2>{title}</h2>
        </div>
        <p className="empty">Select a profile and region first.</p>
      </section>
    );
  }
  const blocked = context.read_only
    ? 'This context is read-only'
    : picked.length === 0
      ? 'Select at least one volume'
      : picked.length > MAX_DASHBOARD_VOLUMES
        ? `Select at most ${MAX_DASHBOARD_VOLUMES} volumes`
        : null;
  const create = () => {
    setConfirming(false);
    setBusy(true);
    setWriteError(null);
    onCreateDashboard(picked).then(
      (d) => {
        if (!alive.current) return;
        setBusy(false);
        setMade(d);
      },
      (e: unknown) => {
        if (!alive.current) return;
        setBusy(false);
        setWriteError(errorText(e));
      },
    );
  };
  const count = (f: Filter) =>
    f === 'unattached'
      ? items.filter((v) => v.instance_ids.length === 0).length
      : f === 'gp2'
        ? items.filter((v) => v.volume_type === 'gp2').length
        : items.filter((v) => v.problems.length > 0).length;
  return (
    <section aria-label={title}>
      <div className="screen-head">
        <h2>{title}</h2>
      </div>
      <div className="toolbar">
        <label>
          Search volumes
          <input value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <div role="group" aria-label="Volume filter">
          {(['all', 'unattached', 'gp2', 'problems'] as const).map((f) => (
            <button key={f} type="button" aria-pressed={filter === f} onClick={() => setFilter(f)}>
              {f === 'all'
                ? `All (${items.length})`
                : f === 'unattached'
                  ? `Unattached (${count(f)})`
                  : f === 'gp2'
                    ? `gp2 (${count(f)})`
                    : `Problems (${count(f)})`}
            </button>
          ))}
        </div>
        <button
          type="button"
          onClick={() => {
            setError(null);
            setTick((n) => n + 1);
          }}
        >
          Refresh
        </button>
      </div>
      {error !== null && <p role="alert">{error}</p>}
      {data?.denied != null && <p role="alert">{data.denied}</p>}
      {data === null && error === null && <p>Loading volumes…</p>}
      {data !== null && filter === 'gp2' && count('gp2') > 0 && (
        <p className="note">
          gp2 volumes can be changed to gp3 in place (Modify volume in the console): gp3 has a 3,000
          IOPS and 125 MiB/s baseline at a lower price per GiB.
        </p>
      )}
      <div className="toolbar" role="group" aria-label="Performance dashboard">
        <span className="count">{picked.length} selected</span>
        <button
          type="button"
          disabled={blocked !== null || busy}
          onClick={() => (context.production ? setConfirming(true) : create())}
        >
          Create performance dashboard
        </button>
        {blocked !== null && picked.length > 0 && <span className="note">{blocked}</span>}
      </div>
      {confirming && (
        <div role="alertdialog" aria-label="Confirm dashboard" className="warnbox">
          <p>
            PRODUCTION: this writes a CloudWatch dashboard in account {context.account_id},{' '}
            {context.region}.
          </p>
          <button type="button" onClick={() => setConfirming(false)}>
            Cancel
          </button>{' '}
          <button type="button" onClick={create}>
            Create dashboard
          </button>
        </div>
      )}
      {writeError !== null && <p role="alert">{writeError}</p>}
      {made !== null && (
        <p role="status">
          Dashboard {made.name} created or replaced.{' '}
          <span className="mono">{made.console_url}</span>{' '}
          <CopyButton text={made.console_url} label="dashboard URL" />
        </p>
      )}
      {data !== null && rows.length === 0 && <p className="empty">No volumes found.</p>}
      {rows.length > 0 && (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Select</th>
                <th scope="col">Volume</th>
                <th scope="col">Name</th>
                <th scope="col">Type</th>
                <th scope="col">Size (GiB)</th>
                <th scope="col">IOPS</th>
                <th scope="col">MiB/s</th>
                <th scope="col">State</th>
                <th scope="col">AZ</th>
                <th scope="col">Encrypted</th>
                <th scope="col">Attached to</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((v) => (
                <tr
                  key={v.id}
                  aria-selected={selected === v.id}
                  className={v.problems.length > 0 ? 'problem' : undefined}
                >
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Select ${v.id}`}
                      checked={picked.includes(v.id)}
                      onChange={(e) =>
                        setPicked((p) =>
                          e.target.checked ? [...p, v.id] : p.filter((x) => x !== v.id),
                        )
                      }
                    />
                  </td>
                  <td>
                    <button type="button" onClick={() => setSelected(v.id)}>
                      {v.id}
                    </button>
                  </td>
                  <td>{v.name ?? ''}</td>
                  <td>{v.volume_type}</td>
                  <td>{v.size_gib}</td>
                  <td>{v.iops ?? ''}</td>
                  <td>{v.throughput_mibps ?? ''}</td>
                  <td>{v.state}</td>
                  <td>{v.availability_zone}</td>
                  <td>{v.encrypted ? 'Yes' : 'No'}</td>
                  <td>{v.instance_ids.length === 0 ? 'Not attached' : attachedText(v, fleet)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {chosen !== null && (
        <WithMetrics
          key={chosen.id}
          name={chosen.id}
          target={{ kind: 'ebs', id: chosen.id, id2: null, region: context.region }}
        >
          <Detail v={chosen} fleet={fleet} />
        </WithMetrics>
      )}
    </section>
  );
}
