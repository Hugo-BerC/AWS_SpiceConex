import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toAppError, type api as realApi } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { ContextDto } from '../../generated/ContextDto';
import type { FleetDto } from '../../generated/FleetDto';
import type { HistoryDetailDto } from '../../generated/HistoryDetailDto';
import type { HistoryOutputDto } from '../../generated/HistoryOutputDto';
import type { HistoryRowDto } from '../../generated/HistoryRowDto';
import { DeniedNotice } from '../DeniedNotice';
import { DrillView, useDrillPath, useDrillRefresh, type Crumb } from '../DrillView';
import { StateChip } from '../StateChip';
import { chipKind, shortId } from './format';

export type HistoryApi = Pick<
  typeof realApi,
  'listCommandHistory' | 'getCommandHistory' | 'getCommandHistoryOutput'
>;

interface Props {
  context: ContextDto | null;
  fleet: FleetDto | null;
  api: HistoryApi;
  /** Opens this command straight away (the run of this session that was just sent). */
  openCommandId: string | null;
  onOpened: () => void;
  /** Hand the command to the Run tab as a new plan form. Nothing is sent from here. */
  onRunAgain: (d: HistoryDetailDto) => Promise<void>;
}

const STATUSES = [
  'Pending',
  'InProgress',
  'Success',
  'Cancelled',
  'Failed',
  'TimedOut',
  'Cancelling',
];
const DAY = 86_400;
interface Filters {
  document: string;
  status: string;
  from: string;
  to: string;
  origin: 'all' | 'spiceconex';
}

function errorView(e: AppErrorDto | null) {
  if (e === null) return null;
  return (
    <div className="error" role="alert">
      {e.denied_action !== null ? <DeniedNotice error={e} /> : <strong>{e.user_message}</strong>}
      {e.kind === 'Throttled' && <p>AWS is limiting the calls. Wait a moment and press Refresh.</p>}
    </div>
  );
}

const when = (iso: string | null) => (iso === null ? '' : new Date(iso).toLocaleString());
const okCount = (r: HistoryRowDto) =>
  Math.max(0, r.completed_count - r.error_count - r.delivery_timed_out_count);

const pendingCount = (r: HistoryRowDto) => Math.max(0, r.target_count - r.completed_count);
interface Part {
  kind: 'ok' | 'fail' | 'time' | 'run';
  label: string;
  count: number;
  pct: number;
}
/** Segments of the progress bar: succeeded, failed, timed out, in progress or pending. */
function progressParts(r: HistoryRowDto): Part[] {
  const total = Math.max(1, r.target_count);
  const raw: [Part['kind'], string, number][] = [
    ['ok', 'Succeeded', okCount(r)],
    ['fail', 'Failed', r.error_count],
    ['time', 'Timed out', r.delivery_timed_out_count],
    ['run', 'In progress or pending', pendingCount(r)],
  ];
  return raw
    .filter(([, , n]) => n > 0)
    .map(([kind, label, count]) => ({ kind, label, count, pct: (count / total) * 100 }));
}
function progressLabel(r: HistoryRowDto): string {
  return ` succeeded, ${r.error_count} failed, ${r.delivery_timed_out_count} timed out, ${pendingCount(r)} in progress of ${r.target_count}`;
}
function useNodeName(fleet: FleetDto | null) {
  return useMemo(() => {
    const names = new Map((fleet?.rows ?? []).map((n) => [n.id, n.name]));
    return (id: string) => {
      const n = names.get(id);
      return n === undefined || n === null || n === '' ? id : `${n} (${id})`;
    };
  }, [fleet]);
}

function HistoryList({
  api,
  context,
  onOpen,
}: {
  api: HistoryApi;
  context: ContextDto | null;
  onOpen: (r: HistoryRowDto) => void;
}) {
  const [document, setDocument] = useState('');
  const [status, setStatus] = useState('');
  const [from, setFrom] = useState('');
  const [to, setTo] = useState('');
  const [origin, setOrigin] = useState<'all' | 'spiceconex'>('all');
  const [rows, setRows] = useState<HistoryRowDto[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [hidden, setHidden] = useState(0);
  const [loading, setLoading] = useState(context !== null);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [calls, setCalls] = useState(0);
  const seq = useRef(0);
  const applied = useRef<Filters>({ document: '', status: '', from: '', to: '', origin: 'all' });

  const fetchPage = useCallback(
    (token: string | null) => {
      const mine = ++seq.current;
      const filters = applied.current;
      api
        .listCommandHistory({
          document: filters.document.trim() === '' ? null : filters.document.trim(),
          status: filters.status === '' ? null : filters.status,
          from_secs:
            filters.from === '' ? null : Math.floor(Date.parse(`${filters.from}T00:00:00Z`) / 1000),
          to_secs:
            filters.to === ''
              ? null
              : Math.floor(Date.parse(`${filters.to}T00:00:00Z`) / 1000) + DAY - 1,
          spiceconex_only: filters.origin === 'spiceconex',
          next_token: token,
        })
        .then(
          (page) => {
            if (mine !== seq.current) return;
            setLoading(false);
            setError(null);
            setRows((old) => (token === null ? page.items : [...old, ...page.items]));
            setHidden((h) => (token === null ? page.hidden : h + page.hidden));
            setNext(page.next_token);
            setCalls((n) => (token === null ? 1 : n + 1));
          },
          (e: unknown) => {
            if (mine !== seq.current) return;
            setLoading(false);
            setError(toAppError(e));
          },
        );
    },
    [api],
  );
  const run = useCallback(
    (token: string | null) => {
      setLoading(true);
      setError(null);
      fetchPage(token);
    },
    [fetchPage],
  );
  const apply = () => {
    applied.current = { document, status, from, to, origin };
    run(null);
  };
  useDrillRefresh(() => run(null));
  useEffect(() => {
    if (context !== null) fetchPage(null);
  }, [context, fetchPage]);

  return (
    <div className="history-list">
      <form
        className="toolbar history-filters"
        aria-label="History filters"
        onSubmit={(e) => {
          e.preventDefault();
          apply();
        }}
      >
        <label>
          Document name
          <input
            value={document}
            maxLength={256}
            placeholder="AWS-RunPatchBaseline"
            onChange={(e) => setDocument(e.target.value)}
          />
        </label>
        <label>
          Status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">Any</option>
            {STATUSES.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </label>
        <label>
          From
          <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
        </label>
        <label>
          To
          <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
        </label>
        <label>
          Origin
          <select
            value={origin}
            onChange={(e) => setOrigin(e.target.value === 'spiceconex' ? 'spiceconex' : 'all')}
          >
            <option value="all">All commands</option>
            <option value="spiceconex">Started from SpiceConex</option>
          </select>
        </label>
        <button type="submit" disabled={context === null || loading}>
          Apply filters
        </button>
      </form>
      {errorView(error)}
      {context === null ? (
        <p className="empty">Select a context first.</p>
      ) : (
        <>
          <p className="note" role="status">
            {loading
              ? 'Loading the command history…'
              : `${rows.length} commands shown, ${calls} ListCommands ${calls === 1 ? 'call' : 'calls'}${
                  hidden > 0 ? `, ${hidden} from other tools hidden by the origin filter` : ''
                }${next !== null ? ', more available' : ''}`}
          </p>
          {rows.length === 0 && !loading && error === null && (
            <p className="empty">No commands match.</p>
          )}
          {rows.length > 0 && (
            <div className="table-wrap">
              <table aria-label="Command history">
                <thead>
                  <tr>
                    <th scope="col">Time</th>
                    <th scope="col">Document</th>
                    <th scope="col">Status</th>
                    <th scope="col">Targets</th>
                    <th scope="col">Success</th>
                    <th scope="col">Failed</th>
                    <th scope="col">Timed out</th>
                    <th scope="col" title="ListCommands does not say who sent a command">
                      Requester
                    </th>
                    <th scope="col">Comment</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((r) => (
                    <tr key={r.command_id} className={r.chip === 'failed' ? 'problem' : undefined}>
                      <td>{when(r.requested_at)}</td>
                      <td>
                        <button type="button" onClick={() => onOpen(r)}>
                          {r.document_name}
                        </button>
                        {r.preset !== 'none' && (
                          <span className="badge">
                            {r.preset === 'patch' ? 'Patch baseline' : 'Connectivity'}
                          </span>
                        )}
                        {r.run_id !== null && <span className="badge">this session</span>}
                      </td>
                      <td>
                        <StateChip state={chipKind(r.chip)}>{r.status}</StateChip>
                      </td>
                      <td>{r.target_count}</td>
                      <td>{okCount(r)}</td>
                      <td>{r.error_count}</td>
                      <td>{r.delivery_timed_out_count}</td>
                      <td>{r.origin === 'spiceconex' ? 'SpiceConex' : 'Other'}</td>
                      <td className="mono">{r.comment}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {next !== null && (
            <button type="button" disabled={loading} onClick={() => run(next)}>
              Load more
            </button>
          )}
        </>
      )}
    </div>
  );
}

function CommandDetail({
  api,
  row,
  nodeName,
  onNode,
  onRunAgain,
}: {
  api: HistoryApi;
  row: HistoryRowDto;
  nodeName: (id: string) => string;
  onNode: (id: string) => void;
  onRunAgain: (d: HistoryDetailDto) => Promise<void>;
}) {
  const [detail, setDetail] = useState<HistoryDetailDto | null>(null);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [again, setAgain] = useState(0);
  const [rerunError, setRerunError] = useState<AppErrorDto | null>(null);
  useDrillRefresh(() => {
    setDetail(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    api.getCommandHistory(row.command_id).then(
      (d) => {
        if (alive) setDetail(d);
      },
      (e: unknown) => {
        if (alive) setError(toAppError(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [api, row.command_id, again]);
  const r = detail?.row ?? row;
  const nodeLabel = (id: string) => {
    const full = nodeName(id);
    return full === id ? '' : full.slice(0, full.length - id.length - 3);
  };
  return (
    <section className="disks-panel history-detail" aria-label={`Command ${shortId(r.command_id)}`}>
      <header className="cmd-card">
        <h3>{r.document_name}</h3>
        <StateChip state={chipKind(r.chip)}>{r.status}</StateChip>
        <dl className="kv-grid">
          <dt>Command ID</dt>
          <dd className="mono">
            {r.command_id}{' '}
            <button
              type="button"
              className="icon-btn"
              aria-label="Copy command ID"
              title="Copy command ID"
              onClick={() => void navigator.clipboard?.writeText(r.command_id)}
            >
              ⧉
            </button>
          </dd>
          <dt>Requested</dt>
          <dd>{when(r.requested_at)}</dd>
          <dt>Origin</dt>
          <dd>
            {r.origin === 'spiceconex' ? 'Started from SpiceConex' : 'Another tool or person'}
          </dd>
          {r.comment !== '' && (
            <>
              <dt>Comment</dt>
              <dd className="mono">{r.comment}</dd>
            </>
          )}
          {r.status_details !== '' && r.status_details !== r.status && (
            <>
              <dt>Detail</dt>
              <dd>{r.status_details}</dd>
            </>
          )}
        </dl>
        <div className="cmd-progress" role="img" aria-label={progressLabel(r)}>
          {progressParts(r).map((p) => (
            <span
              key={p.kind}
              className={`seg seg-${p.kind}`}
              style={{ width: `${p.pct}%` }}
              title={`${p.label}: ${p.count}`}
            />
          ))}
        </div>
        <p className="cmd-counts">
          {r.target_count} targets: <span className="c-ok">{okCount(r)} succeeded</span>,{' '}
          <span className="c-fail">{r.error_count} failed</span>,{' '}
          <span className="c-time">{r.delivery_timed_out_count} timed out</span>,{' '}
          <span className="c-run">{pendingCount(r)} in progress or pending</span>
        </p>
      </header>{' '}
      {errorView(error)}
      {errorView(rerunError)}
      {detail === null && error === null && <p>Loading the nodes…</p>}
      {detail !== null && (
        <>
          <p>
            <button
              type="button"
              onClick={() => {
                setRerunError(null);
                onRunAgain(detail).catch((e: unknown) => setRerunError(toAppError(e)));
              }}
            >
              Run again
            </button>{' '}
            <span className="note">
              Opens the Run tab with the same document, parameters and nodes. You review the plan
              and press Execute there: nothing is sent from here.
            </span>
          </p>
          <h4>Parameters</h4>
          {detail.parameters.length === 0 ? (
            <p className="empty">No parameters.</p>
          ) : (
            <dl className="kv-grid" aria-label="Parameters">
              {detail.parameters.map((p) => (
                <Fragment key={p.name}>
                  <dt>{p.name}</dt>
                  <dd>
                    <pre className="mono">{p.value}</pre>
                  </dd>
                </Fragment>
              ))}
            </dl>
          )}
          <h4>Nodes</h4>
          <div className="table-wrap">
            <table aria-label="Nodes of the command">
              <thead>
                <tr>
                  <th scope="col">Node</th>
                  <th scope="col">Status</th>
                  <th scope="col">Details</th>
                  <th scope="col">Output</th>
                </tr>
              </thead>
              <tbody>
                {detail.nodes.map((n) => (
                  <tr key={n.node_id} className={n.chip === 'failed' ? 'problem' : undefined}>
                    <td>
                      <div>{nodeLabel(n.node_id)}</div>
                      <div className="mono sub">{n.node_id}</div>
                    </td>
                    <td>
                      <StateChip state={chipKind(n.chip)}>{n.status}</StateChip>
                    </td>
                    <td>{n.status_details !== n.status ? n.status_details : ''}</td>
                    <td>
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label="Show output"
                        title="Show output"
                        onClick={() => onNode(n.node_id)}
                      >
                        ▤
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {detail.nodes_truncated && (
            <p className="note">More nodes exist than the first pages show.</p>
          )}
        </>
      )}
    </section>
  );
}

function NodeOutput({
  api,
  commandId,
  nodeId,
  label,
}: {
  api: HistoryApi;
  commandId: string;
  nodeId: string;
  label: string;
}) {
  const [out, setOut] = useState<HistoryOutputDto | null>(null);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [again, setAgain] = useState(0);
  useDrillRefresh(() => {
    setOut(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    api.getCommandHistoryOutput(commandId, nodeId).then(
      (o) => {
        if (alive) setOut(o);
      },
      (e: unknown) => {
        if (alive) setError(toAppError(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [api, commandId, nodeId, again]);
  return (
    <section className="disks-panel history-output" aria-label={`Output of ${nodeId}`}>
      <h3>{label}</h3>
      {errorView(error)}
      {out === null && error === null && <p>Loading the output…</p>}
      {out !== null && (
        <>
          <p>
            Status {out.status}
            {out.status_details !== '' && out.status_details !== out.status
              ? ` (${out.status_details})`
              : ''}
            , response code {out.response_code ?? 'none'}
          </p>
          {out.patch !== null && (
            <dl className="patch-summary" aria-label="Patch summary">
              <dt>Installed</dt>
              <dd>{out.patch.installed ?? 'not reported'}</dd>
              <dt>Missing</dt>
              <dd>{out.patch.missing ?? 'not reported'}</dd>
              <dt>Failed</dt>
              <dd>{out.patch.failed ?? 'not reported'}</dd>
              <dt>Reboot</dt>
              <dd>
                {out.patch.reboot === null ? 'not reported' : out.patch.reboot ? 'yes' : 'no'}
              </dd>
            </dl>
          )}
          <h4>Standard output</h4>
          {out.stdout === '' ? (
            <p className="empty">Empty.</p>
          ) : (
            <pre className="mono">{out.stdout}</pre>
          )}
          {out.stdout_truncated && (
            <p className="note">
              Cut: the API returns the first 24,000 characters. Configure S3 or CloudWatch output to
              keep the rest.
            </p>
          )}
          <h4>Standard error</h4>
          {out.stderr === '' ? (
            <p className="empty">Empty.</p>
          ) : (
            <pre className="mono">{out.stderr}</pre>
          )}
          {out.stderr_truncated && (
            <p className="note">Cut: the API returns the first 8,000 characters.</p>
          )}
        </>
      )}
    </section>
  );
}

/** History tab of Commands: `ListCommands` pages, then one command, then one node's output. Every
 * call is a read. Output and free text are redacted by the backend and shown as text. */
export function History({ context, fleet, api, openCommandId, onOpened, onRunAgain }: Props) {
  const drill = useDrillPath();
  const nodeName = useNodeName(fleet);
  const row = (drill.path[0] as Crumb<HistoryRowDto> | undefined) ?? null;
  const node = drill.path[1] ?? null;
  const { enter } = drill;
  useEffect(() => {
    if (openCommandId === null) return;
    enter({
      key: openCommandId,
      label: shortId(openCommandId),
      data: {
        command_id: openCommandId,
        document_name: 'Command',
        preset: 'none',
        status: '',
        status_details: '',
        chip: 'unknown',
        requested_at: null,
        target_count: 0,
        completed_count: 0,
        error_count: 0,
        delivery_timed_out_count: 0,
        comment: '',
        origin: 'spiceconex',
        run_id: null,
      },
    });
    onOpened();
  }, [openCommandId, enter, onOpened]);
  return (
    <DrillView
      rootLabel="History"
      drill={drill}
      levels={[
        <HistoryList
          key="list"
          api={api}
          context={context}
          onOpen={(r) =>
            drill.enter({
              key: r.command_id,
              label: `${r.document_name} ${shortId(r.command_id)}`,
              data: r,
            })
          }
        />,
        ...(row?.data === undefined
          ? []
          : [
              <CommandDetail
                key={row.key}
                api={api}
                row={row.data}
                nodeName={nodeName}
                onNode={(id) => drill.enter({ key: id, label: nodeName(id) })}
                onRunAgain={onRunAgain}
              />,
            ]),
        ...(row === null || node === null
          ? []
          : [
              <NodeOutput
                key={`${row.key}/${node.key}`}
                api={api}
                commandId={row.key}
                nodeId={node.key}
                label={node.label}
              />,
            ]),
      ]}
    />
  );
}
