import { useEffect, useMemo, useRef, useState } from 'react';
import { DrillView, useDrillPath } from './DrillView';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DashboardDto } from '../generated/DashboardDto';
import type { DashboardPreviewDto } from '../generated/DashboardPreviewDto';
import type { EbsVolumeDto } from '../generated/EbsVolumeDto';
import type { EbsVolumeListDto } from '../generated/EbsVolumeListDto';
import type { FleetDto } from '../generated/FleetDto';
import { nodeName } from './commands/NodePicker';
import { DashboardDialog } from './EbsDashboardDialog';
import { FILTER_WORDS, MAX_DASHBOARD_VOLUMES, type Filter } from './ebsModel';
import { CopyButton } from './InstanceDetail';
import { WithMetrics } from './MetricsPanel';

interface Props {
  context: ContextDto | null;
  /** The loaded fleet, for the Name tags of attached instances. */
  fleet: FleetDto | null;
  onList: () => Promise<EbsVolumeListDto>;
  onPreviewDashboard: (ids: string[], label: string, part: number) => Promise<DashboardPreviewDto>;
  onCreateDashboard: (ids: string[], label: string, part: number) => Promise<DashboardDto>;
}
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
const FILTER_LABEL: Record<Filter, string> = {
  all: 'All',
  attached: 'Attached',
  unattached: 'Unattached',
  gp2: 'gp2',
  problems: 'Problems',
};
const matches = (v: EbsVolumeDto, f: Filter) =>
  f === 'all' ||
  (f === 'attached' && v.instance_ids.length > 0) ||
  (f === 'unattached' && v.instance_ids.length === 0) ||
  (f === 'gp2' && v.volume_type === 'gp2') ||
  (f === 'problems' && v.problems.length > 0);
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
/** Every EBS volume of the Region (read-only listing) with filters for attached, unattached, gp2
 * and problem volumes, a filter by instance, a Metrics tab per volume, and the performance
 * dashboards of the selected volumes: all the volumes that match the filters can be selected at
 * once, the preview names every dashboard before anything is written, and more than 20 volumes
 * are split into several dashboards or one per instance. The dashboard is the one write
 * (ADR-0016): refused in a read-only context. Every value came from AWS and is rendered as
 * text. */
export function Ebs({ context, fleet, onList, onPreviewDashboard, onCreateDashboard }: Props) {
  const [data, setData] = useState<EbsVolumeListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<Filter>('all');
  const [instance, setInstance] = useState('');
  const [picked, setPicked] = useState<string[]>([]);
  const drill = useDrillPath();
  const [reviewing, setReviewing] = useState(false);
  const [made, setMade] = useState<DashboardDto[]>([]);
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
  // The instances that have a volume, for the instance filter and the shortcut.
  const instances = useMemo(() => {
    const m = new Map<string, number>();
    for (const v of items) for (const id of v.instance_ids) m.set(id, (m.get(id) ?? 0) + 1);
    return [...m.entries()]
      .map(([id, n]) => ({
        id,
        n,
        label: `${nodeName(fleet, id) ?? id}${nodeName(fleet, id) === null ? '' : ` (${id})`}`,
      }))
      .sort((a, b) => a.label.localeCompare(b.label));
  }, [items, fleet]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter(
      (v) =>
        matches(v, filter) &&
        (instance === '' ||
          (instance === 'none'
            ? v.instance_ids.length === 0
            : v.instance_ids.includes(instance))) &&
        (q === '' ||
          [v.id, v.name ?? '', v.volume_type, v.state, attachedText(v, fleet)]
            .join(' ')
            .toLowerCase()
            .includes(q)),
    );
  }, [items, filter, instance, query, fleet]);
  const chosen = items.find((v) => v.id === drill.path[0]?.key) ?? null;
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
  const pickedVolumes = items.filter((v) => picked.includes(v.id));
  const allMatching = rows.length > 0 && rows.every((v) => picked.includes(v.id));
  const someMatching = rows.some((v) => picked.includes(v.id));
  const blocked = context.read_only
    ? 'This context is read-only'
    : picked.length === 0
      ? 'Select at least one volume'
      : null;
  // The words of the dashboard names: the filter when the selection is every volume it shows.
  const labelHint =
    allMatching && picked.length === rows.length && filter !== 'all' ? filter : 'selection';
  const parts = Math.ceil(picked.length / MAX_DASHBOARD_VOLUMES);
  const count = (f: Filter) => items.filter((v) => matches(v, f)).length;
  return (
    <section aria-label={title}>
      <div className="screen-head">
        <h2>{title}</h2>
      </div>
      <DrillView
        rootLabel="Volumes"
        drill={drill}
        onRefresh={() => {
          setError(null);
          setTick((n) => n + 1);
        }}
        levels={[
          <>
            <div className="toolbar ebs-toolbar">
              <label>
                Search volumes
                <input
                  value={query}
                  placeholder="Volume, name, type or instance name"
                  onChange={(e) => setQuery(e.target.value)}
                />
              </label>
              <label>
                Instance
                <select value={instance} onChange={(e) => setInstance(e.target.value)}>
                  <option value="">All instances</option>
                  <option value="none">No instance</option>
                  {instances.map((i) => (
                    <option key={i.id} value={i.id}>
                      {`${i.label}, ${i.n} volumes`}
                    </option>
                  ))}
                </select>
              </label>
              <div role="group" aria-label="Volume filter">
                {FILTER_WORDS.map((f) => (
                  <button
                    key={f}
                    type="button"
                    aria-pressed={filter === f}
                    onClick={() => setFilter(f)}
                  >
                    {`${FILTER_LABEL[f]} (${count(f)})`}
                  </button>
                ))}
              </div>
            </div>
            {error !== null && <p role="alert">{error}</p>}
            {data?.denied != null && <p role="alert">{data.denied}</p>}
            {data === null && error === null && <p>Loading volumes…</p>}
            {data !== null && filter === 'gp2' && count('gp2') > 0 && (
              <p className="note">
                gp2 volumes can be changed to gp3 in place (Modify volume in the console): gp3 has a
                3,000 IOPS and 125 MiB/s baseline at a lower price per GiB.
              </p>
            )}
            <div className="toolbar" role="group" aria-label="Performance dashboard">
              <span className="count">
                {rows.length} match, {picked.length} selected
              </span>
              <label>
                Select attached to instance
                <select
                  value=""
                  onChange={(e) => {
                    const id = e.target.value;
                    if (id !== '')
                      setPicked(items.filter((v) => v.instance_ids.includes(id)).map((v) => v.id));
                  }}
                >
                  <option value="">Choose an instance</option>
                  {instances.map((i) => (
                    <option key={i.id} value={i.id}>
                      {`${i.label}, ${i.n} volumes`}
                    </option>
                  ))}
                </select>
              </label>
              <button type="button" disabled={picked.length === 0} onClick={() => setPicked([])}>
                Clear selection
              </button>
              <button
                type="button"
                disabled={blocked !== null || reviewing}
                onClick={() => {
                  setMade([]);
                  setWriteError(null);
                  setReviewing(true);
                }}
              >
                Create performance dashboard
              </button>
              {blocked !== null && picked.length > 0 && <span className="note">{blocked}</span>}
            </div>
            {picked.length > MAX_DASHBOARD_VOLUMES && (
              <p className="note" role="note">
                {`A dashboard holds ${MAX_DASHBOARD_VOLUMES} volumes. ${picked.length} volumes make ${parts} dashboards: the preview shows the names, or you can make one dashboard per instance.`}
              </p>
            )}
            {reviewing && pickedVolumes.length > 0 && (
              <DashboardDialog
                chosen={pickedVolumes}
                labelHint={labelHint}
                production={context.production}
                account={context.account_id}
                region={context.region}
                onPreview={onPreviewDashboard}
                onCreate={onCreateDashboard}
                instanceName={(id) => nodeName(fleet, id) ?? id}
                onCancel={() => setReviewing(false)}
                onDone={(done, err) => {
                  if (!alive.current) return;
                  setReviewing(false);
                  setMade(done);
                  setWriteError(err);
                }}
              />
            )}
            {writeError !== null && <p role="alert">{writeError}</p>}
            {made.length > 0 && (
              <div role="status">
                {made.map((d) => (
                  <p key={d.name}>
                    Dashboard {d.name} created or replaced.{' '}
                    <span className="mono">{d.console_url}</span>{' '}
                    <CopyButton text={d.console_url} label="dashboard URL" />
                  </p>
                ))}
              </div>
            )}
            {data !== null && rows.length === 0 && <p className="empty">No volumes found.</p>}
            {rows.length > 0 && (
              <div className="table-wrap ebs-table-wrap">
                <table className="ebs-table">
                  <thead>
                    <tr>
                      <th scope="col" className="select-cell">
                        <label className="cell-check">
                          <input
                            type="checkbox"
                            aria-label={`Select all ${rows.length} matching volumes`}
                            checked={allMatching}
                            ref={(el) => {
                              if (el !== null) el.indeterminate = someMatching && !allMatching;
                            }}
                            onChange={() =>
                              setPicked((old) =>
                                allMatching
                                  ? old.filter((id) => !rows.some((v) => v.id === id))
                                  : [
                                      ...old,
                                      ...rows.map((v) => v.id).filter((id) => !old.includes(id)),
                                    ],
                              )
                            }
                          />
                        </label>
                      </th>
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
                      <tr key={v.id} className={v.problems.length > 0 ? 'problem' : undefined}>
                        <td className="select-cell">
                          <label className="cell-check">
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
                          </label>
                        </td>
                        <td>
                          <button
                            type="button"
                            onClick={() => drill.enter({ key: v.id, label: v.id })}
                          >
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
                        <td>
                          {v.instance_ids.length === 0 ? 'Not attached' : attachedText(v, fleet)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>,
          ...(chosen === null
            ? []
            : [
                <WithMetrics
                  key={chosen.id}
                  name={chosen.id}
                  target={{ kind: 'ebs', id: chosen.id, id2: null, region: context.region }}
                >
                  <Detail v={chosen} fleet={fleet} />
                </WithMetrics>,
              ]),
        ]}
      />
    </section>
  );
}
