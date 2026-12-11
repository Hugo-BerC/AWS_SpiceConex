import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { DiagnosisDto } from '../generated/DiagnosisDto';
import type { FleetDto } from '../generated/FleetDto';
import type { NodeDto } from '../generated/NodeDto';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DashboardDto } from '../generated/DashboardDto';
import type { VolumeDto } from '../generated/VolumeDto';
import { Diagnosis, type DiagState } from './Diagnosis';
import { DisksPanel } from './DisksPanel';
import { readinessState, StateChip } from './StateChip';

interface Props {
  fleet: FleetDto | null;
  selection: string[];
  blockedReason: string | null;
  onSelect: (ids: string[]) => void;
  onDiagnose: (nodeId: string) => Promise<DiagnosisDto>;
  onLoad: (refresh: boolean) => void;
  onOpenSessions: () => void;
  context: ContextDto | null;
  onListVolumes: (instanceId: string) => Promise<VolumeDto[]>;
  onCreateDashboard: (instanceId: string) => Promise<DashboardDto>;
  onDeleteDashboard: (instanceId: string) => Promise<null>;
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
function Inspector({ node, diagnosis }: { node: NodeDto | null; diagnosis: DiagState | null }) {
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
      {node.readiness !== 'Ready' && (
        <Diagnosis nodeId={node.id} state={diagnosis} interactive={false} />
      )}
    </aside>
  );
}
/** Every string here came from AWS. React renders it as text, never as markup. */
export function Fleet({
  fleet,
  selection,
  blockedReason,
  onSelect,
  onDiagnose,
  onLoad,
  onOpenSessions,
  context,
  onListVolumes,
  onCreateDashboard,
  onDeleteDashboard,
}: Props) {
  const [query, setQuery] = useState('');
  const [focusId, setFocusId] = useState<string | null>(null);
  const wide = useWide();
  // One diagnosis at a time, fetched only when the user opens it. A fleet reload closes it and a
  // late answer for an older load is ignored (requirements 6.5 and 6.6).
  const [opened, setOpened] = useState<{
    id: string;
    state: DiagState;
    loadedFleet: FleetDto | null;
  } | null>(null);
  const currentFleet = useRef(fleet);
  useEffect(() => {
    currentFleet.current = fleet;
  }, [fleet]);
  // Closed by derivation: an answer that belongs to an earlier fleet load is not shown.
  const open = opened !== null && opened.loadedFleet === fleet ? opened : null;
  const fetchDiagnosis = useCallback(
    (id: string) => {
      const loadedFleet = currentFleet.current;
      const stale = () => currentFleet.current !== loadedFleet;
      setOpened({ id, state: { status: 'loading' }, loadedFleet });
      onDiagnose(id).then(
        (data) => {
          if (!stale()) setOpened({ id, state: { status: 'ready', data }, loadedFleet });
        },
        (e: unknown) => {
          if (!stale())
            setOpened({
              id,
              state: { status: 'error', message: toAppError(e).user_message },
              loadedFleet,
            });
        },
      );
    },
    [onDiagnose],
  );
  const toggleDiagnosis = (id: string) => {
    if (open?.id === id) setOpened(null);
    else fetchDiagnosis(id);
  };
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
  // The Disks panel follows the one selected EC2 instance.
  const diskNode =
    selection.length === 1
      ? (fleet?.rows.find((r) => r.id === selection[0] && r.kind === 'Ec2') ?? null)
      : null;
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
                <Fragment key={r.id}>
                  <tr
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
                      {r.readiness !== 'Ready' && (
                        <button
                          type="button"
                          className="diagnose-btn"
                          aria-expanded={open?.id === r.id}
                          aria-controls={open?.id === r.id ? `diagnosis-${r.id}` : undefined}
                          onClick={() => toggleDiagnosis(r.id)}
                        >
                          Why not reachable?
                        </button>
                      )}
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
                  {open?.id === r.id && (
                    <tr className="diagnosis-row">
                      <td colSpan={7}>
                        <Diagnosis
                          nodeId={r.id}
                          panelId={`diagnosis-${r.id}`}
                          state={open.state}
                          interactive
                          onRetry={() => fetchDiagnosis(r.id)}
                          onRefreshFleet={() => onLoad(true)}
                        />
                      </td>
                    </tr>
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
        </div>
        {wide && (
          <Inspector
            node={focused}
            diagnosis={open !== null && open.id === focused?.id ? open.state : null}
          />
        )}
      </div>
      {context !== null && diskNode !== null && (
        <DisksPanel
          key={`${context.generation}-${diskNode.id}`}
          instanceId={diskNode.id}
          context={context}
          onList={onListVolumes}
          onCreate={onCreateDashboard}
          onDelete={onDeleteDashboard}
        />
      )}
    </section>
  );
}
