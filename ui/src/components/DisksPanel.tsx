import { useEffect, useRef, useState } from 'react';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DashboardDto } from '../generated/DashboardDto';
import type { DashboardPreviewDto } from '../generated/DashboardPreviewDto';
import type { VolumeDto } from '../generated/VolumeDto';

interface Props {
  instanceId: string;
  context: ContextDto;
  onList: (instanceId: string) => Promise<VolumeDto[]>;
  onCreate: (instanceId: string) => Promise<DashboardDto>;
  onDelete: (instanceId: string) => Promise<null>;
  /** What the dashboard will contain, before it is created. */
  onPreview?: (instanceId: string) => Promise<DashboardPreviewDto>;
}

type Pending = 'create' | 'delete' | null;

/** Volumes of one EC2 instance and its performance dashboard. Every value came from AWS and is
 * rendered as text. Creating or deleting the dashboard is a write (ADR-0016): it is refused in a
 * read-only context and asks for one extra click in a production context. */
export function DisksPanel({ instanceId, context, onList, onCreate, onDelete, onPreview }: Props) {
  const [volumes, setVolumes] = useState<VolumeDto[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dashboard, setDashboard] = useState<DashboardDto | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<Pending>(null);
  const [preview, setPreview] = useState<DashboardPreviewDto | null>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  // The panel is keyed by instance and context generation, so a late answer only ever lands in
  // the panel that asked.
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    onList(instanceId).then(
      (v) => {
        if (alive.current) setVolumes(v);
      },
      (e: unknown) => {
        if (alive.current) setError(toAppError(e).user_message);
      },
    );
    return () => {
      alive.current = false;
    };
  }, [instanceId, onList]);
  useEffect(() => {
    if (onPreview === undefined) return;
    onPreview(instanceId).then(
      (p) => {
        if (alive.current) setPreview(p);
      },
      () => undefined,
    );
  }, [instanceId, onPreview]);
  useEffect(() => {
    if (pending !== null) cancelRef.current?.focus();
  }, [pending]);

  const name = volumes?.[0]?.dashboard_name ?? `SpiceConex-${instanceId}`;
  const writeBlocked = context.read_only
    ? 'This context is read-only'
    : volumes === null || volumes.length === 0
      ? 'No volumes to chart'
      : null;

  const run = (what: 'create' | 'delete') => {
    setPending(null);
    setBusy(true);
    setStatus(null);
    const p = what === 'create' ? onCreate(instanceId) : onDelete(instanceId);
    p.then(
      (r) => {
        if (!alive.current) return;
        if (what === 'create') {
          setDashboard(r as DashboardDto);
          setStatus(`Dashboard ${name} created or replaced`);
        } else {
          setDashboard(null);
          setStatus(`Dashboard ${name} deleted`);
        }
      },
      (e: unknown) => {
        if (alive.current) setError(toAppError(e).user_message);
      },
    ).finally(() => {
      if (alive.current) setBusy(false);
    });
  };
  const ask = (what: 'create' | 'delete') => {
    if (context.production) setPending(what);
    else run(what);
  };
  const copy = () => {
    const url = dashboard?.console_url ?? preview?.console_url;
    if (url === undefined) return;
    navigator.clipboard?.writeText(url).then(
      () => setStatus('Link copied'),
      () => setStatus('Copy failed. Select the link text.'),
    );
  };

  return (
    <section className="disks-panel" aria-label={`Disks of ${instanceId}`}>
      <h3>Disks of {instanceId}</h3>
      {error !== null && <p role="alert">{error}</p>}
      {volumes === null && error === null && <p>Loading volumes...</p>}
      {volumes !== null && volumes.length === 0 && <p className="empty">No EBS volumes found.</p>}
      {volumes !== null && volumes.length > 0 && (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Volume</th>
                <th scope="col">Device</th>
                <th scope="col">Type</th>
                <th scope="col">Size (GiB)</th>
                <th scope="col">IOPS</th>
                <th scope="col">Throughput (MiB/s)</th>
                <th scope="col">State</th>
              </tr>
            </thead>
            <tbody>
              {volumes.map((v) => (
                <tr key={v.id}>
                  <td className="id">{v.id}</td>
                  <td>{v.device ?? ''}</td>
                  <td>{v.volume_type}</td>
                  <td>{v.size_gib}</td>
                  <td>{v.iops ?? ''}</td>
                  <td>{v.throughput_mibps ?? ''}</td>
                  <td>{v.state}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div className="toolbar">
        <button
          type="button"
          className="primary"
          disabled={busy || writeBlocked !== null}
          title={writeBlocked ?? undefined}
          onClick={() => ask('create')}
        >
          Create performance dashboard
        </button>
        <button
          type="button"
          disabled={busy || context.read_only}
          title={context.read_only ? 'This context is read-only' : undefined}
          onClick={() => ask('delete')}
        >
          Delete dashboard
        </button>
        <span className="mono">{name}</span>
      </div>
      {pending !== null && (
        <div role="group" aria-label="Confirm dashboard change" className="inline-confirm">
          <p>
            <strong>PRODUCTION</strong>: {pending === 'create' ? 'Create or replace' : 'Delete'}{' '}
            dashboard {name} in account {context.account_id}, region {context.region}?
          </p>
          <button type="button" ref={cancelRef} onClick={() => setPending(null)}>
            Cancel
          </button>
          <button type="button" className="primary" onClick={() => run(pending)}>
            {pending === 'create' ? 'Create' : 'Delete'}
          </button>
        </div>
      )}
      {preview !== null && preview.widgets.length > 0 && (
        <div className="dashboard-preview">
          <h4>Dashboard preview: {preview.name}</h4>
          <ul>
            {preview.widgets.map((w) => (
              <li key={w}>{w}</li>
            ))}
          </ul>
          {dashboard === null && (
            <button type="button" onClick={copy}>
              Copy console link
            </button>
          )}
        </div>
      )}
      {status !== null && <p role="status">{status}</p>}
      {dashboard !== null && (
        <p>
          Console link: <span className="mono">{dashboard.console_url}</span>{' '}
          <button type="button" onClick={copy}>
            Copy link
          </button>
        </p>
      )}
    </section>
  );
}
