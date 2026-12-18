import { useEffect, useState } from 'react';
import type { FavouriteDto } from '../generated/FavouriteDto';
import type { FleetDto } from '../generated/FleetDto';
import type { RunDto } from '../generated/RunDto';
import type { TunnelRequest } from '../generated/TunnelRequest';
import { runState, StateChip } from './StateChip';
import { api } from '../api';
import type { TunnelTestDto } from '../generated/TunnelTestDto';
import {
  curlCommand,
  mstscCommand,
  ncCommand,
  rdpAddress,
  RDP_PORT,
  sshCommand,
  SSH_PORT,
} from './tunnelCommands';

interface Props {
  /** Remote host and port from the Databases screen. The user still picks the node. */
  prefill?: { host: string; port: number } | null;
  onPrefillUsed?: () => void;
  fleet: FleetDto | null;
  runs: RunDto[];
  /** Name tags by instance ID kept from earlier fleet loads. */
  names?: Record<string, string>;
  favourites: FavouriteDto[];
  blockedReason: string | null;
  onOpen: (r: TunnelRequest) => void;
  onStop: (runId: string) => void;
  onSaveFavourite: (name: string, r: TunnelRequest) => void;
  onDeleteFavourite: (name: string) => void;
  /** Test hook. The default calls the backend. */
  testTunnel?: (runId: string, http: boolean) => Promise<TunnelTestDto>;
  /** Test hook. The default asks the backend to open http://localhost:<port>/. */
  openInBrowser?: (runId: string) => Promise<unknown>;
}

function CopyText({ label, text }: { label: string; text: string }) {
  return (
    <div className="client-cmd">
      <span>{label}</span> <code className="mono">{text}</code>{' '}
      <button type="button" onClick={() => void navigator.clipboard?.writeText(text)}>
        Copy {label}
      </button>
    </div>
  );
}

/** Ready-made client text for a Ready node-port tunnel on 22 or 3389. Display and copy only. */
function TestBox({
  run,
  test,
}: {
  run: RunDto;
  test: (runId: string, http: boolean) => Promise<TunnelTestDto>;
}) {
  const [result, setResult] = useState<TunnelTestDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const go = (http: boolean) => {
    setBusy(true);
    setError(null);
    test(run.run_id, http)
      .then(setResult, () => setError('The test could not run'))
      .finally(() => setBusy(false));
  };
  return (
    <div className="tunnel-test">
      <button type="button" disabled={busy} onClick={() => go(false)}>
        Test connection
      </button>{' '}
      <button type="button" disabled={busy} onClick={() => go(true)}>
        Test HTTP
      </button>
      {error !== null && <p role="alert">{error}</p>}
      {result !== null && (
        <p role="status">
          {result.ok ? 'OK' : 'Failed'} {result.address} in {result.millis} ms.{' '}
          {result.http_status !== null && <code className="mono">{result.http_status} </code>}
          {result.message}
        </p>
      )}
    </div>
  );
}
function ClientHelp({
  run,
  user,
  setUser,
  test,
}: {
  run: RunDto;
  user: string;
  setUser: (u: string) => void;
  test: (runId: string, http: boolean) => Promise<TunnelTestDto>;
}) {
  if (run.state !== 'Ready' || run.local_port === null) return null;
  const generic = (
    <>
      <TestBox run={run} test={test} />
      <CopyText label="nc test" text={ncCommand(run.local_port)} />
      <CopyText label="curl test" text={curlCommand(run.local_port)} />
      <p className="hint">
        Use host localhost and port as separate arguments for nc (nc localhost {run.local_port}).
        Connection refused means nothing listens on the remote port of the node.
      </p>
    </>
  );
  if (run.remote_host !== null) return generic;
  if (run.remote_port === SSH_PORT) {
    const cmd = sshCommand(run.local_port, user);
    return (
      <div>
        <label>
          SSH user
          <input value={user} placeholder="user" onChange={(e) => setUser(e.target.value)} />
        </label>
        {cmd !== null ? (
          <CopyText label="ssh command" text={cmd} />
        ) : (
          <p role="note">Type a user name (letters, digits, dot, dash, underscore, 1 to 32).</p>
        )}
        {generic}
      </div>
    );
  }
  if (run.remote_port === RDP_PORT) {
    return (
      <div>
        <CopyText label="rdp address" text={rdpAddress(run.local_port)} />
        <CopyText label="mstsc command" text={mstscCommand(run.local_port)} />
        {generic}
      </div>
    );
  }
  return generic;
}

function num(text: string): number | null {
  const t = text.trim();
  return /^[0-9]{1,5}$/.test(t) ? Number(t) : null;
}

export function Tunnels(p: Props) {
  const [nodeId, setNodeId] = useState('');
  const [mode, setMode] = useState<'Port' | 'RemoteHost'>(p.prefill ? 'RemoteHost' : 'Port');
  const [host, setHost] = useState(p.prefill?.host ?? '');
  const [remotePort, setRemotePort] = useState(p.prefill ? String(p.prefill.port) : '');
  const [localPort, setLocalPort] = useState('');
  const [name, setName] = useState('');
  const [user, setUser] = useState('');
  const used = p.onPrefillUsed;
  useEffect(() => {
    if (p.prefill) used?.();
  }, [p.prefill, used]);
  const preset = (port: number) => {
    setMode('Port');
    setHost('');
    setRemotePort(String(port));
    setLocalPort('');
  };
  const node = nodeId !== '' ? nodeId : (p.fleet?.rows[0]?.id ?? '');
  const rPort = num(remotePort);
  const lPort = localPort.trim() === '' ? null : num(localPort);
  const valid =
    node !== '' &&
    rPort !== null &&
    (localPort.trim() === '' || lPort !== null) &&
    (mode === 'Port' || host.trim() !== '');
  const request = (): TunnelRequest => ({
    node_id: node,
    mode,
    remote_host: mode === 'RemoteHost' ? host.trim() : null,
    remote_port: rPort ?? 0,
    local_port: lPort,
  });
  const [removed, setRemoved] = useState<ReadonlySet<string>>(new Set());
  const nodeLabel = (id: string) =>
    p.names?.[id] ?? p.fleet?.rows.find((n) => n.id === id)?.name ?? '';
  const test = p.testTunnel ?? api.testTunnel;
  const openInBrowser = p.openInBrowser ?? api.openTunnelInBrowser;
  const [browserError, setBrowserError] = useState<string | null>(null);
  // A stopped tunnel (Ended) leaves the table. A failed one stays until the user removes it.
  const tunnels = p.runs.filter(
    (r) => r.kind === 'tunnel' && r.state !== 'Ended' && !removed.has(r.run_id),
  );
  return (
    <section aria-label="Tunnels">
      <div className="screen-head">
        <h2>Tunnels</h2>
      </div>
      <div className="tunnels-page">
        <form
          className="card tunnels-form"
          onSubmit={(e) => {
            e.preventDefault();
            if (valid && p.blockedReason === null) p.onOpen(request());
          }}
        >
          <label className="tf-node">
            Node
            <select value={node} onChange={(e) => setNodeId(e.target.value)}>
              {(p.fleet?.rows ?? []).map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name ?? r.id} ({r.id})
                </option>
              ))}
            </select>
          </label>
          <label>
            Mode
            <select value={mode} onChange={(e) => setMode(e.target.value as 'Port' | 'RemoteHost')}>
              <option value="Port">Port on the node</option>
              <option value="RemoteHost">Remote host behind the node</option>
            </select>
          </label>
          {mode === 'RemoteHost' && (
            <label className="tf-host">
              Remote host
              <input value={host} onChange={(e) => setHost(e.target.value)} />
            </label>
          )}
          <label>
            Remote port
            <input value={remotePort} onChange={(e) => setRemotePort(e.target.value)} />
          </label>
          <label>
            Local port (empty picks a free one)
            <input value={localPort} onChange={(e) => setLocalPort(e.target.value)} />
          </label>
          <div className="tf-row">
            <span className="tf-label" id="tunnel-presets-label">
              Presets
            </span>
            <div className="presets segmented" role="group" aria-labelledby="tunnel-presets-label">
              <button type="button" onClick={() => preset(SSH_PORT)}>
                SSH preset (22)
              </button>
              <button type="button" onClick={() => preset(RDP_PORT)}>
                RDP preset (3389)
              </button>
            </div>
          </div>
          <div className="tf-row">
            <button
              type="submit"
              className="primary"
              disabled={!valid || p.blockedReason !== null}
              title={p.blockedReason ?? undefined}
            >
              Start tunnel
            </button>
          </div>
          {p.blockedReason !== null && <p role="note">{p.blockedReason}</p>}
          <hr />
          <label className="tf-fav">
            Favourite name
            <input value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <button
            type="button"
            className="tf-save"
            disabled={!valid || name.trim() === ''}
            onClick={() => p.onSaveFavourite(name.trim(), request())}
          >
            Save favourite
          </button>
        </form>
        <div className="tunnels-list">
          <h3>Favourites</h3>
          {p.favourites.length === 0 && <p className="empty">No favourites saved.</p>}
          <ul className="fav-list">
            {p.favourites.map((f) => (
              <li key={f.name}>
                <span className="fav-text">
                  {f.name}: {f.request.node_id} {f.request.mode} {f.request.remote_host ?? ''}:
                  {f.request.remote_port}
                </span>
                <button
                  type="button"
                  disabled={p.blockedReason !== null}
                  onClick={() => p.onOpen({ ...f.request })}
                >
                  Start {f.name}
                </button>
                <button type="button" onClick={() => p.onDeleteFavourite(f.name)}>
                  Delete {f.name}
                </button>
              </li>
            ))}
          </ul>
          <h3>Running tunnels</h3>
          {tunnels.length === 0 && <p className="empty">No tunnels running.</p>}
          {browserError !== null && <p role="alert">{browserError}</p>}
          {tunnels.length > 0 && (
            <div className="table-wrap">
              <table className="tunnel-table">
                <thead>
                  <tr>
                    <th scope="col">Node</th>
                    <th scope="col">State</th>
                    <th scope="col">Local</th>
                    <th scope="col">Remote</th>
                    <th scope="col">Account / region</th>
                    <th scope="col">Detail</th>
                    <th scope="col">Actions</th>
                  </tr>
                </thead>
                <tbody>
                  {tunnels.map((r) => (
                    <tr key={r.run_id}>
                      <td className="wrap">
                        <span>{nodeLabel(r.node_id)}</span>
                        <span className="id"> {r.node_id}</span>
                      </td>
                      <td>
                        <StateChip state={runState(r.state)}>{r.state}</StateChip>
                      </td>
                      <td className="mono">{r.local_port}</td>
                      <td className="mono">
                        {r.remote_host !== null ? `${r.remote_host}:` : 'node:'}
                        {r.remote_port}
                      </td>
                      <td className="wrap">
                        {r.account_id} {r.region}
                      </td>
                      <td className="wrap">
                        {r.detail ?? ''}
                        <ClientHelp run={r} user={user} setUser={setUser} test={test} />
                      </td>
                      <td className="wrap">
                        {r.state.startsWith('Failed') ? (
                          <button
                            type="button"
                            aria-label={`Remove tunnel ${r.run_id}`}
                            onClick={() => setRemoved((s) => new Set([...s, r.run_id]))}
                          >
                            ✕
                          </button>
                        ) : (
                          <>
                            <button
                              type="button"
                              disabled={r.state !== 'Ready' || r.local_port === null}
                              title={
                                r.local_port !== null
                                  ? `http://localhost:${r.local_port}/`
                                  : undefined
                              }
                              onClick={() => {
                                setBrowserError(null);
                                openInBrowser(r.run_id).catch(() =>
                                  setBrowserError('The browser could not be opened'),
                                );
                              }}
                            >
                              Open in browser
                            </button>{' '}
                            <button type="button" onClick={() => p.onStop(r.run_id)}>
                              Stop tunnel {r.run_id}
                            </button>
                          </>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
