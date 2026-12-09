import { Fragment, useEffect, useMemo, useState } from 'react';
import type { FleetDto } from '../generated/FleetDto';
import type { NodeDto } from '../generated/NodeDto';
import { readinessState, StateChip } from './StateChip';

interface Props {
  fleet: FleetDto | null;
  selection: string[];
  blockedReason: string | null;
  onSelect: (ids: string[]) => void;
  onLoad: (refresh: boolean) => void;
  onOpenSessions: () => void;
}

/** The inspector is rendered only from 1500 px wide (docs/design/ui-themes.md section 1.2). */
const WIDE = '(min-width: 1500px)';
function useWide(): boolean {
  const [wide, setWide] = useState(() => window.matchMedia?.(WIDE).matches === true);
  useEffect(() => {
    const mq = window.matchMedia?.(WIDE);
    if (mq === undefined) return;
    const on = () => setWide(mq.matches);
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  }, []);
  return wide;
}
const METER_SEGMENTS = 20;
/** Decorative HUD meter (shown by the Grid themes only): ready nodes out of all nodes, as numbers
 * and empty spans. It is aria-hidden and built from counts, never from AWS strings. */
function Meter({ ready, total }: { ready: number; total: number }) {
  const on = total === 0 ? 0 : Math.round((ready / total) * METER_SEGMENTS);
  return (
    <span className="meter" aria-hidden="true">
      <span className="meter-label">
        Ready {ready}/{total}
      </span>
      <span className="meter-bar">
        {Array.from({ length: METER_SEGMENTS }, (_, i) => (
          <span key={i} className={i < on ? 'seg on' : 'seg'} />
        ))}
      </span>
    </span>
  );
}
/** Details of the focused node, in reading order. Empty fields are left out. Every value is a text
 * child, so AWS-supplied strings never become markup. The panel repeats table data, so it is hidden
 * from assistive technology. */
function Inspector({ node }: { node: NodeDto | null }) {
  if (node === null) {
    return (
      <aside className="inspector" aria-hidden="true">
        <p className="empty">Select a node to see its details.</p>
      </aside>
    );
  }
  const fields: [string, string | null][] = [
    [
      'Readiness',
      node.not_ready_cause !== null ? `${node.readiness}: ${node.not_ready_cause}` : node.readiness,
    ],
    ['ID', node.id],
    ['Name', node.name],
    ['IP address', node.ip_address],
    ['Platform', node.platform],
    ['EC2 state', node.ec2_state],
    ['Agent version', node.agent_version],
    ['Managed', node.managed ? 'Yes' : 'No'],
  ];
  const tags = Object.entries(node.tags);
  return (
    <aside className="inspector" aria-hidden="true">
      <h3>Details</h3>
      <dl className="defs">
        {fields
          .filter(([, v]) => v !== null && v !== '')
          .map(([k, v]) => (
            <Fragment key={k}>
              <dt>{k}</dt>
              <dd>{v}</dd>
            </Fragment>
          ))}
        {tags.length > 0 && (
          <>
            <dt>Tags</dt>
            <dd>
              <ul className="inspector-tags">
                {tags.map(([k, v]) => (
                  <li key={k}>
                    {k}={v}
                  </li>
                ))}
              </ul>
            </dd>
          </>
        )}
      </dl>
    </aside>
  );
}
/** Every string here came from AWS. React renders it as text, never as markup. */
export function Fleet({
  fleet,
  selection,
  blockedReason,
  onSelect,
  onLoad,
  onOpenSessions,
}: Props) {
  const [query, setQuery] = useState('');
  const [focusId, setFocusId] = useState<string | null>(null);
  const wide = useWide();
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    const all = fleet?.rows ?? [];
    if (q === '') return all;
    return all.filter(
      (r) =>
        r.id.toLowerCase().includes(q) ||
        (r.name ?? '').toLowerCase().includes(q) ||
        Object.entries(r.tags).some(([k, v]) => `${k}=${v}`.toLowerCase().includes(q)),
    );
  }, [fleet, query]);
  const readyCount = useMemo(
    () => (fleet?.rows ?? []).filter((r) => r.readiness === 'Ready' && r.managed).length,
    [fleet],
  );
  const focused =
    fleet?.rows.find(
      (r) =>
        r.id ===
        (focusId !== null && selection.includes(focusId) ? focusId : (selection[0] ?? focusId)),
    ) ?? null;
  const toggle = (id: string) =>
    onSelect(selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id]);
  return (
    <section aria-label="Fleet">
      <div className="screen-head">
        <h2>Fleet</h2>
      </div>
      <div className="toolbar">
        <button type="button" onClick={() => onLoad(true)}>
          Load fleet
        </button>
        <label>
          Search
          <input value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <button
          type="button"
          className="primary"
          disabled={selection.length === 0 || blockedReason !== null}
          title={blockedReason ?? undefined}
          onClick={onOpenSessions}
        >
          Open {selection.length} session{selection.length === 1 ? '' : 's'}
        </button>
        {blockedReason !== null && <span role="note">{blockedReason}</span>}
        {fleet !== null && (
          <p className="count">
            {fleet.rows.length} nodes, {fleet.ssm_calls} SSM calls
          </p>
        )}
        {fleet !== null && <Meter ready={readyCount} total={fleet.rows.length} />}
      </div>
      {fleet?.warnings.map((w) => (
        <p key={w.action} role="alert" className="fleet-warning">
          Could not read {w.action}: {w.message}
        </p>
      ))}
      <div className={wide ? 'fleet-body with-inspector' : 'fleet-body'}>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Select</th>
                <th scope="col">Name</th>
                <th scope="col">ID</th>
                <th scope="col">Readiness</th>
                <th scope="col">Platform</th>
                <th scope="col">IP</th>
                <th scope="col">Tags</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr
                  key={r.id}
                  className={selection.includes(r.id) ? 'selected' : undefined}
                  onClick={() => setFocusId(r.id)}
                >
                  <td className="select-cell">
                    <label className="cell-check">
                      <input
                        type="checkbox"
                        aria-label={`Select ${r.id}`}
                        checked={selection.includes(r.id)}
                        onChange={() => toggle(r.id)}
                      />
                    </label>
                  </td>
                  <td>{r.name ?? ''}</td>
                  <td className="id">{r.id}</td>
                  <td>
                    <StateChip state={readinessState(r)}>
                      {r.readiness}
                      {r.not_ready_cause !== null && `: ${r.not_ready_cause}`}
                      {!r.managed && ' (not managed)'}
                    </StateChip>
                  </td>
                  <td>{r.platform ?? ''}</td>
                  <td className="mono">{r.ip_address ?? ''}</td>
                  <td>
                    {Object.entries(r.tags)
                      .filter(([k, v]) => !(k === 'Name' && v === r.name))
                      .map(([k, v]) => (
                        <span key={k} className="tag">
                          {k}={v}{' '}
                        </span>
                      ))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {wide && <Inspector node={focused} />}
      </div>
    </section>
  );
}
