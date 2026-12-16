import { useEffect, useMemo, useState } from 'react';
import { DrillView, useDrillPath, useDrillRefresh } from './DrillView';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { StorageDetailDto } from '../generated/StorageDetailDto';
import type { StorageFsDto } from '../generated/StorageFsDto';
import { WithMetrics } from './MetricsPanel';
import type { StorageListDto } from '../generated/StorageListDto';

interface Props {
  context: ContextDto | null;
  onList: () => Promise<StorageListDto>;
  onDetail: (service: string, fsId: string, fsType: string) => Promise<StorageDetailDto>;
}

const yn = (b: boolean) => (b ? 'Yes' : 'No');
const dash = (v: string | number | null | undefined) => (v === null || v === undefined ? '' : v);

function gib(bytes: number | null): string {
  if (bytes === null) return '';
  return `${(bytes / 1024 ** 3).toFixed(2)} GiB`;
}

function size(f: StorageFsDto): string {
  if (f.storage_capacity_gib !== null) return `${f.storage_capacity_gib} GiB`;
  return gib(f.size_bytes);
}

function Row({ label, value }: { label: string; value: string | number | null | undefined }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="mono">{dash(value)}</td>
    </tr>
  );
}

function Detail({ fs, onDetail }: { fs: StorageFsDto; onDetail: Props['onDetail'] }) {
  const [detail, setDetail] = useState<StorageDetailDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [again, setAgain] = useState(0);
  useDrillRefresh(() => {
    setDetail(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    onDetail(fs.service, fs.id, fs.fs_type).then(
      (d) => {
        if (alive) setDetail(d);
      },
      (e: unknown) => {
        if (alive) setError(toAppError(e).user_message);
      },
    );
    return () => {
      alive = false;
    };
  }, [fs.service, fs.id, fs.fs_type, onDetail, again]);
  const copy = (text: string) => void navigator.clipboard?.writeText(text);
  return (
    <section className="disks-panel" aria-label={`Details of ${fs.id}`}>
      <h3>
        {fs.service} {fs.fs_type} {fs.id}
      </h3>
      <div className="toolbar">
        {fs.dns_name !== null && (
          <button type="button" onClick={() => copy(fs.dns_name ?? '')}>
            Copy DNS name
          </button>
        )}
      </div>
      <table>
        <tbody>
          <Row label="Name" value={fs.name} />
          <Row label="Lifecycle" value={fs.lifecycle} />
          <Row label="Performance mode" value={fs.performance_mode} />
          <Row label="Throughput mode" value={fs.throughput_mode} />
          <Row label="Provisioned throughput (MiB/s)" value={fs.provisioned_mibps} />
          <Row label="Size" value={gib(fs.size_bytes)} />
          <Row label="Storage capacity (GiB)" value={fs.storage_capacity_gib} />
          <Row label="Storage type" value={fs.storage_type} />
          <Row label="Throughput capacity (MiB/s)" value={fs.throughput_capacity_mibps} />
          <Row label="Deployment type" value={fs.deployment_type} />
          <Row label="DNS name" value={fs.dns_name} />
          <Row label="VPC" value={fs.vpc_id} />
          <Row label="Subnets" value={fs.subnet_ids.join(', ')} />
          <Row label="Encrypted" value={yn(fs.encrypted)} />
          <Row label="Created" value={fs.created} />
          <Row label="Tags" value={fs.tags.join(', ')} />
          {fs.props.map((p) => {
            const i = p.indexOf(': ');
            return (
              <Row key={p} label={i < 0 ? p : p.slice(0, i)} value={i < 0 ? '' : p.slice(i + 2)} />
            );
          })}
        </tbody>
      </table>
      {error !== null && <p role="alert">{error}</p>}
      {detail === null && error === null && <p>Loading details...</p>}
      {detail?.denied.map((d) => (
        <p role="alert" key={d}>
          {d}
        </p>
      ))}
      {detail !== null && detail.children.length > 0 && (
        <>
          <h4>Mount targets, access points, volumes and SVMs</h4>
          <table>
            <thead>
              <tr>
                <th scope="col">Kind</th>
                <th scope="col">ID</th>
                <th scope="col">Name</th>
                <th scope="col">Status</th>
                <th scope="col">Details</th>
              </tr>
            </thead>
            <tbody>
              {detail.children.map((c) => (
                <tr key={`${c.kind}-${c.id}`}>
                  <td>{c.kind}</td>
                  <td className="id">{c.id}</td>
                  <td>{c.name ?? ''}</td>
                  <td>{c.status ?? ''}</td>
                  <td className="mono">{c.details.join('; ')}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      {detail !== null && detail.children.length === 0 && detail.denied.length === 0 && (
        <p className="empty">No mount targets, access points, volumes or SVMs.</p>
      )}
    </section>
  );
}

/** EFS and FSx file systems of the context (M11). Read-only. Every value came from AWS and is
 * rendered as text. The screen is keyed by context generation, so a switch clears it. */
export function Storage({
  context,
  onList,
  onDetail,
  service = 'EFS',
}: Props & { service?: 'EFS' | 'FSx' }) {
  const [data, setData] = useState<StorageListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [fsType, setFsType] = useState('');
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
  const types = useMemo(
    () => [...new Set((data?.items ?? []).map((f) => f.fs_type))].sort(),
    [data],
  );
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.items ?? []).filter(
      (f) =>
        f.service === service &&
        (fsType === '' || f.fs_type === fsType) &&
        (q === '' ||
          [f.id, f.name ?? '', f.fs_type, f.lifecycle, f.dns_name ?? '', ...f.tags]
            .join(' ')
            .toLowerCase()
            .includes(q)),
    );
  }, [data, query, service, fsType]);
  const chosen = data?.items.find((f) => f.id === drill.path[0]?.key) ?? null;

  if (context === null) {
    return (
      <section aria-label={service}>
        <div className="screen-head">
          <h2>{service}</h2>
        </div>
        <p className="empty">Select a profile and region first.</p>
      </section>
    );
  }
  return (
    <section aria-label={service}>
      <div className="screen-head">
        <h2>{service}</h2>
      </div>
      <DrillView
        rootLabel={service}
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
                Type
                <select value={fsType} onChange={(e) => setFsType(e.target.value)}>
                  <option value="">All types</option>
                  {types.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            {error !== null && <p role="alert">{error}</p>}
            {data?.efs_denied != null && <p role="alert">{data.efs_denied}</p>}
            {data?.fsx_denied != null && <p role="alert">{data.fsx_denied}</p>}
            {data === null && error === null && <p>Loading file systems...</p>}
            {data !== null && rows.length === 0 && <p className="empty">No file systems found.</p>}
            {rows.length > 0 && (
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th scope="col">ID</th>
                      <th scope="col">Name</th>
                      <th scope="col">Service</th>
                      <th scope="col">Type</th>
                      <th scope="col">Lifecycle</th>
                      <th scope="col">Size</th>
                      <th scope="col">Throughput</th>
                      <th scope="col">Encrypted</th>
                      <th scope="col">Created</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((f) => (
                      <tr key={`${f.service}-${f.id}`}>
                        <td className="id">
                          <button
                            type="button"
                            onClick={() => drill.enter({ key: f.id, label: f.id })}
                          >
                            {f.id}
                          </button>
                        </td>
                        <td>{f.name ?? ''}</td>
                        <td>{f.service}</td>
                        <td>{f.fs_type}</td>
                        <td>{f.lifecycle}</td>
                        <td>{size(f)}</td>
                        <td>
                          {f.throughput_capacity_mibps !== null
                            ? `${f.throughput_capacity_mibps} MiB/s`
                            : (f.throughput_mode ?? '')}
                        </td>
                        <td>{yn(f.encrypted)}</td>
                        <td>{f.created ?? ''}</td>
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
                  target={{
                    kind: chosen.service === 'FSx' ? 'fsx' : 'efs',
                    id: chosen.id,
                    id2: null,
                    region: context.region,
                  }}
                >
                  <Detail fs={chosen} onDetail={onDetail} />
                </WithMetrics>,
              ]),
        ]}
      />
    </section>
  );
}
