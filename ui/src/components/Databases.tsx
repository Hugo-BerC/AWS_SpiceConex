import { useEffect, useMemo, useState } from 'react';
import { DrillView, useDrillPath } from './DrillView';
import { toAppError } from '../api';
import type { DatabaseDto } from '../generated/DatabaseDto';
import type { DatabasesDto } from '../generated/DatabasesDto';
import { WithMetrics } from './MetricsPanel';
import type { ContextDto } from '../generated/ContextDto';
export interface TunnelPrefill {
  host: string;
  port: number;
}
interface Props {
  /** Which engines this page lists. */
  family: 'Rds' | 'Aurora';
  context: ContextDto | null;
  onList: () => Promise<DatabasesDto>;
  onTunnel: (p: TunnelPrefill) => void;
}
const yn = (b: boolean) => (b ? 'Yes' : 'No');
const dash = (v: string | number | null | undefined) => (v === null || v === undefined ? '' : v);
function Row({ label, value }: { label: string; value: string | number | null | undefined }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="mono">{dash(value)}</td>
    </tr>
  );
}
function Detail({ db, onTunnel }: { db: DatabaseDto; onTunnel: (p: TunnelPrefill) => void }) {
  const copy = (text: string) => void navigator.clipboard?.writeText(text);
  const tunnelBtn = (label: string, host: string | null) =>
    host !== null && db.port !== null ? (
      <button type="button" onClick={() => onTunnel({ host, port: db.port ?? 0 })}>
        {label}
      </button>
    ) : null;
  return (
    <section className="disks-panel" aria-label={`Details of ${db.identifier}`}>
      <h3>
        {db.kind} {db.identifier}
      </h3>
      <div className="toolbar">
        {db.endpoint !== null && (
          <button type="button" onClick={() => copy(db.endpoint ?? '')}>
            Copy endpoint
          </button>
        )}
        {tunnelBtn(
          db.kind === 'Cluster' ? 'Tunnel to writer endpoint' : 'Tunnel to this endpoint',
          db.endpoint,
        )}
        {tunnelBtn('Tunnel to reader endpoint', db.reader_endpoint)}
      </div>
      <table>
        <tbody>
          <Row label="Engine" value={`${db.engine} ${db.engine_version}`.trim()} />
          <Row label="Engine mode" value={db.engine_mode} />
          <Row label="Status" value={db.status} />
          <Row label="Class" value={db.class} />
          <Row label="Multi-AZ" value={yn(db.multi_az)} />
          <Row label="Storage type" value={db.storage_type} />
          <Row label="Allocated storage (GiB)" value={db.allocated_gib} />
          <Row label="Provisioned IOPS" value={db.iops} />
          <Row label="Throughput (MiB/s)" value={db.throughput_mibps} />
          <Row label="Endpoint" value={db.endpoint} />
          <Row label="Reader endpoint" value={db.reader_endpoint} />
          <Row label="Port" value={db.port} />
          <Row label="Availability zone" value={db.availability_zone} />
          <Row label="VPC" value={db.vpc_id} />
          <Row label="Subnet group" value={db.subnet_group} />
          <Row label="Security groups" value={db.security_groups.join(', ')} />
          <Row label="Parameter group" value={db.parameter_group} />
          <Row label="Backup retention (days)" value={db.backup_retention_days} />
          <Row label="Maintenance window" value={db.maintenance_window} />
          <Row label="Deletion protection" value={yn(db.deletion_protection)} />
          <Row label="Encrypted" value={yn(db.encrypted)} />
          <Row
            label="Publicly accessible"
            value={db.publicly_accessible === null ? '' : yn(db.publicly_accessible)}
          />
          <Row label="Tags" value={db.tags.join(', ')} />
        </tbody>
      </table>
      {db.members.length > 0 && (
        <>
          <h4>Cluster members</h4>
          <table>
            <thead>
              <tr>
                <th scope="col">Instance</th>
                <th scope="col">Role</th>
                <th scope="col">Class</th>
                <th scope="col">Status</th>
              </tr>
            </thead>
            <tbody>
              {db.members.map((m) => (
                <tr key={m.identifier}>
                  <td className="id">{m.identifier}</td>
                  <td>{m.role}</td>
                  <td>{m.class}</td>
                  <td>{m.status}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}
/** RDS instances and Aurora clusters of the context (M10). Read-only. Every value came from AWS
 * and is rendered as text. The screen is keyed by context generation, so a switch clears it. */
export function Databases({ family, context, onList, onTunnel }: Props) {
  const title = family === 'Aurora' ? 'Aurora' : 'RDS';
  const [data, setData] = useState<DatabasesDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [engine, setEngine] = useState('');
  const drill = useDrillPath();
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (context === null) return;
    let alive = true;
    onList().then(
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
  }, [context, onList, tick]);
  const load = () => {
    setError(null);
    setTick((n) => n + 1);
  };
  const engines = useMemo(
    () =>
      [
        ...new Set((data?.items ?? []).filter((d) => d.family === family).map((d) => d.engine)),
      ].sort(),
    [data, family],
  );
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.items ?? []).filter(
      (d) =>
        d.family === family &&
        (engine === '' || d.engine === engine) &&
        (q === '' ||
          [
            d.identifier,
            d.engine,
            d.status,
            d.endpoint ?? '',
            ...d.tags,
            ...d.members.map((m) => m.identifier),
          ]
            .join(' ')
            .toLowerCase()
            .includes(q)),
    );
  }, [data, query, engine, family]);
  const chosen = data?.items.find((d) => d.identifier === drill.path[0]?.key) ?? null;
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
  return (
    <section aria-label={title}>
      <div className="screen-head">
        <h2>{title}</h2>
      </div>
      <DrillView
        rootLabel={title}
        drill={drill}
        onRefresh={load}
        levels={[
          <>
            <div className="toolbar">
              <label>
                Search
                <input value={query} onChange={(e) => setQuery(e.target.value)} />
              </label>
              <label>
                Engine
                <select value={engine} onChange={(e) => setEngine(e.target.value)}>
                  <option value="">All engines</option>
                  {engines.map((en) => (
                    <option key={en} value={en}>
                      {en}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            {error !== null && <p role="alert">{error}</p>}
            {data?.instances_denied != null && <p role="alert">{data.instances_denied}</p>}
            {data?.clusters_denied != null && <p role="alert">{data.clusters_denied}</p>}
            {data === null && error === null && <p>Loading databases...</p>}
            {data !== null && rows.length === 0 && <p className="empty">No databases found.</p>}
            {rows.length > 0 && (
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th scope="col">Identifier</th>
                      <th scope="col">Type</th>
                      <th scope="col">Engine</th>
                      <th scope="col">Status</th>
                      <th scope="col">Class</th>
                      <th scope="col">Multi-AZ</th>
                      <th scope="col">Endpoint</th>
                      <th scope="col">Port</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((d) => (
                      <tr key={`${d.kind}-${d.identifier}`}>
                        <td className="id">
                          <button
                            type="button"
                            onClick={() => drill.enter({ key: d.identifier, label: d.identifier })}
                          >
                            {d.identifier}
                          </button>
                        </td>
                        <td>{d.kind}</td>
                        <td>
                          {d.engine} {d.engine_version}
                        </td>
                        <td>{d.status}</td>
                        <td>{d.class ?? `${d.members.length} members`}</td>
                        <td>{yn(d.multi_az)}</td>
                        <td className="mono">{d.endpoint ?? ''}</td>
                        <td>{d.port ?? ''}</td>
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
                  key={chosen.identifier}
                  name={chosen.identifier}
                  target={{
                    kind: chosen.kind === 'Cluster' ? 'rds_cluster' : 'rds',
                    id: chosen.identifier,
                    id2: null,
                    region: context?.region ?? null,
                  }}
                >
                  <Detail db={chosen} onTunnel={onTunnel} />
                </WithMetrics>,
              ]),
        ]}
      />
    </section>
  );
}
