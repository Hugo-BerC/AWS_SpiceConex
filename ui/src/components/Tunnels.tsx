import { useState } from 'react';
import type { FavouriteDto } from '../generated/FavouriteDto';
import type { FleetDto } from '../generated/FleetDto';
import type { RunDto } from '../generated/RunDto';
import type { TunnelRequest } from '../generated/TunnelRequest';
import { runState, StateChip } from './StateChip';

interface Props {
  fleet: FleetDto | null;
  runs: RunDto[];
  favourites: FavouriteDto[];
  blockedReason: string | null;
  onOpen: (r: TunnelRequest) => void;
  onStop: (runId: string) => void;
  onSaveFavourite: (name: string, r: TunnelRequest) => void;
  onDeleteFavourite: (name: string) => void;
}

function num(text: string): number | null {
  const t = text.trim();
  return /^[0-9]{1,5}$/.test(t) ? Number(t) : null;
}

export function Tunnels(p: Props) {
  const [nodeId, setNodeId] = useState('');
  const [mode, setMode] = useState<'Port' | 'RemoteHost'>('Port');
  const [host, setHost] = useState('');
  const [remotePort, setRemotePort] = useState('');
  const [localPort, setLocalPort] = useState('');
  const [name, setName] = useState('');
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
  const tunnels = p.runs.filter((r) => r.kind === 'tunnel');
  return (
    <section aria-label="Tunnels">
      <div className="screen-head">
        <h2>Tunnels</h2>
      </div>
      <div className="tunnels-layout">
        <form
          className="card"
          onSubmit={(e) => {
            e.preventDefault();
            if (valid && p.blockedReason === null) p.onOpen(request());
          }}
        >
          <label>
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
            <label>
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
          <button
            type="submit"
            className="primary"
            disabled={!valid || p.blockedReason !== null}
            title={p.blockedReason ?? undefined}
          >
            Start tunnel
          </button>
          {p.blockedReason !== null && <p role="note">{p.blockedReason}</p>}
          <hr />
          <label>
            Favourite name
            <input value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <button
            type="button"
            disabled={!valid || name.trim() === ''}
            onClick={() => p.onSaveFavourite(name.trim(), request())}
          >
            Save favourite
          </button>
        </form>
        <div className="tunnels-side">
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
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th scope="col">Node</th>
                  <th scope="col">State</th>
                  <th scope="col">Local port</th>
                  <th scope="col">Account</th>
                  <th scope="col">Detail</th>
                  <th scope="col">Stop</th>
                </tr>
              </thead>
              <tbody>
                {tunnels.map((r) => (
                  <tr key={r.run_id}>
                    <td className="id">{r.node_id}</td>
                    <td>
                      <StateChip state={runState(r.state)}>{r.state}</StateChip>
                    </td>
                    <td className="mono">{r.local_port}</td>
                    <td>
                      {r.account_id} {r.region}
                    </td>
                    <td>{r.detail ?? ''}</td>
                    <td>
                      <button type="button" onClick={() => p.onStop(r.run_id)}>
                        Stop tunnel {r.run_id}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </section>
  );
}
