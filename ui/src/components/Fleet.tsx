import {
  Fragment,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
} from 'react';
import type { DiagnosisDto } from '../generated/DiagnosisDto';
import type { FleetDto } from '../generated/FleetDto';
import type { NodeDto } from '../generated/NodeDto';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import { Diagnosis, type DiagState } from './Diagnosis';
import { InstanceDetail, TagTable, type InstanceDetailApi } from './InstanceDetail';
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
  detailApi: InstanceDetailApi;
}

const DRAWER_KEY = 'spiceconex.fleet.drawer';
const DRAWER_MIN = 360;
const DRAWER_DEFAULT = 640;
const clampWidth = (w: number) =>
  Math.min(Math.max(w, DRAWER_MIN), Math.max(DRAWER_MIN, Math.floor(window.innerWidth * 0.8)));
/** The drawer width the user chose, kept in this window's storage only (a display preference). */
function useDrawerWidth(): [number, (w: number) => void] {
  const [width, setWidth] = useState(() => {
    try {
      const saved = Number(window.localStorage.getItem(DRAWER_KEY));
      return Number.isFinite(saved) && saved >= DRAWER_MIN ? clampWidth(saved) : DRAWER_DEFAULT;
    } catch {
      return DRAWER_DEFAULT;
    }
  });
  const set = (w: number) => {
    const next = clampWidth(w);
    setWidth(next);
    try {
      window.localStorage.setItem(DRAWER_KEY, String(next));
    } catch {
      // Storage may be unavailable. The width then lasts for this session only.
    }
  };
  return [width, set];
}
const METER_SEGMENTS = 20;
/** The tags of a row as `key=value` text, without the Name tag that the Name column shows. */
const tagLine = (r: NodeDto) =>
  Object.entries(r.tags)
    .filter(([k, v]) => !(k === 'Name' && v === r.name))
    .map(([k, v]) => `${k}=${v}`)
    .join(', ');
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
/** Basic facts of a node that has no EC2 record (a hybrid node), in reading order. Empty fields
 * are left out. Every value is a text child, so AWS-supplied strings never become markup. */
function NodeBasics({ node }: { node: NodeDto }) {
  const fields: [string, string | null][] = [
    [
      'Readiness',
      node.not_ready_cause !== null ? `${node.readiness}: ${node.not_ready_cause}` : node.readiness,
    ],
    ['ID', node.id],
    ['Name', node.name],
    ['IP address', node.ip_address],
    ['Platform', node.platform],
    ['Agent version', node.agent_version],
    ['Managed', node.managed ? 'Yes' : 'No'],
  ];
  const tags = Object.entries(node.tags);
  return (
    <div className="node-basics">
      <h3>{node.name ?? node.id}</h3>
      <dl className="defs">
        {fields
          .filter(([, v]) => v !== null && v !== '')
          .map(([k, v]) => (
            <Fragment key={k}>
              <dt>{k}</dt>
              <dd>{v}</dd>
            </Fragment>
          ))}
      </dl>
      {tags.length > 0 && (
        <>
          <h4>Tags</h4>
          <TagTable tags={tags.map(([key, value]) => ({ key, value }))} />
        </>
      )}
    </div>
  );
} /** Every string here came from AWS. React renders it as text, never as markup. */
export function Fleet({
  fleet,
  selection,
  blockedReason,
  onSelect,
  onDiagnose,
  onLoad,
  onOpenSessions,
  context,
  detailApi,
}: Props) {
  const [query, setQuery] = useState('');
  const [focusId, setFocusId] = useState<string | null>(null);
  const [drawerWidth, setDrawerWidth] = useDrawerWidth();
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
  // The drawer follows the row the user clicked, whatever the checkboxes say. It closes with its
  // button, or when a reload no longer has the row.
  const focused = fleet?.rows.find((r) => r.id === focusId) ?? null;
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
      <div className={focused !== null ? 'fleet-body with-drawer' : 'fleet-body'}>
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
                    <td className="clip" title={tagLine(r)}>
                      {tagLine(r)}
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
        {focused !== null && (
          <aside
            className="fleet-drawer"
            aria-label="Node details"
            style={{ '--drawer-w': `${drawerWidth}px` } as CSSProperties}
          >
            <div
              className="drawer-resize"
              role="separator"
              aria-orientation="vertical"
              aria-label="Resize the details panel"
              aria-valuemin={DRAWER_MIN}
              aria-valuenow={drawerWidth}
              tabIndex={0}
              onPointerDown={(e) => {
                const startX = e.clientX;
                const startW = drawerWidth;
                const el = e.currentTarget;
                el.setPointerCapture?.(e.pointerId);
                const move = (m: PointerEvent) => setDrawerWidth(startW + (startX - m.clientX));
                const up = () => {
                  el.removeEventListener('pointermove', move);
                  el.removeEventListener('pointerup', up);
                };
                el.addEventListener('pointermove', move);
                el.addEventListener('pointerup', up);
              }}
              onKeyDown={(e) => {
                if (e.key === 'ArrowLeft') setDrawerWidth(drawerWidth + 32);
                else if (e.key === 'ArrowRight') setDrawerWidth(drawerWidth - 32);
                else return;
                e.preventDefault();
              }}
            />
            <div className="drawer-body">
              <div className="drawer-head">
                <button type="button" onClick={() => setFocusId(null)}>
                  Close details
                </button>
              </div>

              {context !== null && focused.kind === 'Ec2' ? (
                <InstanceDetail
                  key={`${context.generation}-${focused.id}`}
                  node={focused}
                  context={context}
                  api={detailApi}
                />
              ) : (
                <NodeBasics node={focused} />
              )}
            </div>
          </aside>
        )}
      </div>
    </section>
  );
}
