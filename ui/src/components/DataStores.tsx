import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { DrillView, useDrillPath, useDrillRefresh } from './DrillView';
import { toAppError } from '../api';
import type { BucketDetailDto } from '../generated/BucketDetailDto';
import type { BucketDto } from '../generated/BucketDto';
import type { BucketListDto } from '../generated/BucketListDto';
import type { ContextDto } from '../generated/ContextDto';
import type { DynamoTableDetailDto } from '../generated/DynamoTableDetailDto';
import type { DynamoTableDto } from '../generated/DynamoTableDto';
import type { DynamoTableListDto } from '../generated/DynamoTableListDto';
import { CopyButton, errorText } from './InstanceDetail';
import { formatValue, WithMetrics } from './MetricsPanel';

function Row({ label, value }: { label: string; value: ReactNode }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="mono">{value ?? ''}</td>
    </tr>
  );
}

function useLoad<T>(context: ContextDto | null, load: () => Promise<T>) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (context === null) return;
    let alive = true;
    load().then(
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
  }, [context, load, tick]);
  const reload = () => {
    setError(null);
    setTick((n) => n + 1);
  };
  return { data, error, reload };
}

function Shell({
  title,
  context,
  children,
}: {
  title: string;
  context: ContextDto | null;
  children: ReactNode;
}) {
  return (
    <section aria-label={title}>
      <div className="screen-head">
        <h2>{title}</h2>
      </div>
      {context === null ? <p className="empty">Select a profile and region first.</p> : children}
    </section>
  );
}

function Problems({ items }: { items: string[] }) {
  if (items.length === 0) return null;
  return (
    <ul className="problems" aria-label="Problems">
      {items.map((p) => (
        <li key={p}>{p}</li>
      ))}
    </ul>
  );
}

const billing = (t: DynamoTableDto) =>
  t.billing_mode === 'PAY_PER_REQUEST'
    ? 'On-demand'
    : `Provisioned (RCU ${t.read_capacity ?? '-'}, WCU ${t.write_capacity ?? '-'})`;

function TableDetail({
  t,
  onDetail,
}: {
  t: DynamoTableDto;
  onDetail: (name: string) => Promise<DynamoTableDetailDto>;
}) {
  const [d, setD] = useState<DynamoTableDetailDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [again, setAgain] = useState(0);
  useDrillRefresh(() => {
    setD(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    onDetail(t.name).then(
      (x) => {
        if (alive) setD(x);
      },
      (e: unknown) => {
        if (alive) setError(errorText(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [t.name, onDetail, again]);
  const x = d?.table ?? t;
  const idx = (list: DynamoTableDto['gsis']) =>
    list.map((i) => `${i.name}: ${i.keys}${i.status !== null ? ` (${i.status})` : ''}`).join('; ');
  return (
    <section className="disks-panel" aria-label={`Details of ${t.name}`}>
      <h3>
        {x.name} {x.arn !== null && <CopyButton text={x.arn} label="table ARN" />}
      </h3>
      <table>
        <tbody>
          <Row label="Status" value={x.status} />
          <Row label="Items" value={x.item_count} />
          <Row label="Size" value={formatValue(x.size_bytes, 'bytes')} />
          <Row label="Billing" value={billing(x)} />
          <Row label="Table class" value={x.table_class} />
          <Row label="Keys" value={x.keys} />
          <Row label="Global secondary indexes" value={idx(x.gsis)} />
          <Row label="Local secondary indexes" value={idx(x.lsis)} />
          <Row label="Stream" value={x.stream ?? 'Off'} />
          <Row label="TTL" value={d?.ttl ?? (d === null ? '…' : 'Unknown')} />
          <Row label="Point-in-time recovery" value={d?.pitr ?? (d === null ? '…' : 'Unknown')} />
          <Row label="Encryption" value={x.encryption} />
          <Row label="Deletion protection" value={x.deletion_protection ? 'On' : 'Off'} />
          <Row label="Global table replicas" value={x.replicas.join(', ')} />
          <Row label="Created" value={x.created} />
          <Row label="Tags" value={d?.tags.join(', ')} />
        </tbody>
      </table>
      <Problems items={x.problems} />
      {error !== null && <p role="alert">{error}</p>}
      {d?.notes.map((n) => (
        <p role="alert" key={n}>
          {n}
        </p>
      ))}
    </section>
  );
}

/** DynamoDB tables of the context region (read-only). Every value came from AWS and is rendered
 * as text. Each table has a Metrics tab. */
export function DynamoDb({
  context,
  onList,
  onDetail,
}: {
  context: ContextDto | null;
  onList: () => Promise<DynamoTableListDto>;
  onDetail: (name: string) => Promise<DynamoTableDetailDto>;
}) {
  const { data, error, reload } = useLoad(context, onList);
  const [query, setQuery] = useState('');
  const drill = useDrillPath();
  const items = useMemo(() => data?.items ?? [], [data]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((t) => q === '' || t.name.toLowerCase().includes(q));
  }, [items, query]);
  const chosen = items.find((t) => t.name === drill.path[0]?.key) ?? null;
  return (
    <Shell title="DynamoDB" context={context}>
      <DrillView
        rootLabel="Tables"
        drill={drill}
        onRefresh={reload}
        levels={[
          <>
            <div className="toolbar">
              <label>
                Search tables
                <input value={query} onChange={(e) => setQuery(e.target.value)} />
              </label>
            </div>
            {error !== null && <p role="alert">{error}</p>}
            {data?.denied != null && <p role="alert">{data.denied}</p>}
            {data === null && error === null && <p>Loading tables…</p>}
            {data !== null && data.undescribed.length > 0 && (
              <p className="note">
                {data.undescribed.length} more tables listed by name only:{' '}
                {data.undescribed.join(', ')}
              </p>
            )}
            {data !== null && rows.length === 0 && <p className="empty">No tables found.</p>}
            {rows.length > 0 && (
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th scope="col">Table</th>
                      <th scope="col">Status</th>
                      <th scope="col">Items</th>
                      <th scope="col">Size</th>
                      <th scope="col">Billing</th>
                      <th scope="col">Class</th>
                      <th scope="col">Indexes</th>
                      <th scope="col">Deletion protection</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((t) => (
                      <tr key={t.name} className={t.problems.length > 0 ? 'problem' : undefined}>
                        <td>
                          <button
                            type="button"
                            onClick={() => drill.enter({ key: t.name, label: t.name })}
                          >
                            {t.name}
                          </button>
                        </td>
                        <td>{t.status}</td>
                        <td>{t.item_count ?? ''}</td>
                        <td>{formatValue(t.size_bytes, 'bytes')}</td>
                        <td>{billing(t)}</td>
                        <td>{t.table_class ?? ''}</td>
                        <td>{t.gsis.length + t.lsis.length}</td>
                        <td>{t.deletion_protection ? 'On' : 'Off'}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>,
          ...(chosen === null || context === null
            ? []
            : [
                <WithMetrics
                  key={chosen.name}
                  name={chosen.name}
                  target={{ kind: 'dynamodb', id: chosen.name, id2: null, region: context.region }}
                >
                  <TableDetail t={chosen} onDetail={onDetail} />
                </WithMetrics>,
              ]),
        ]}
      />
    </Shell>
  );
}

function BucketDetail({
  b,
  onDetail,
}: {
  b: BucketDto;
  onDetail: (name: string, region: string | null) => Promise<BucketDetailDto>;
}) {
  const [d, setD] = useState<BucketDetailDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [again, setAgain] = useState(0);
  useDrillRefresh(() => {
    setD(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    onDetail(b.name, b.region).then(
      (x) => {
        if (alive) setD(x);
      },
      (e: unknown) => {
        if (alive) setError(errorText(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [b.name, b.region, onDetail, again]);
  const nc = (v: string | null | undefined) => v ?? 'Not configured';
  return (
    <section className="disks-panel" aria-label={`Details of ${b.name}`}>
      <h3>
        {b.name} <CopyButton text={b.name} label="bucket name" />
      </h3>
      {error !== null && <p role="alert">{error}</p>}
      {d === null && error === null && <p>Loading bucket configuration…</p>}
      {d !== null && (
        <>
          <table>
            <tbody>
              <Row label="Region" value={d.region} />
              <Row label="Versioning" value={d.versioning} />
              <Row label="MFA delete" value={d.mfa_delete} />
              <Row label="Default encryption" value={nc(d.encryption)} />
              <Row
                label="Block Public Access"
                value={
                  d.public_access_block.length === 0
                    ? 'Not configured'
                    : d.public_access_block.join(', ')
                }
              />
              <Row
                label="Policy makes it public"
                value={d.policy_public === null ? 'Unknown' : d.policy_public ? 'Yes' : 'No'}
              />
              <Row label="Object Lock" value={nc(d.object_lock)} />
              <Row
                label="Lifecycle rules"
                value={d.lifecycle_rules === null ? 'Not configured' : d.lifecycle_rules}
              />
              <Row label="Replication" value={nc(d.replication)} />
              <Row label="Access logging" value={nc(d.logging)} />
              <Row label="Tags" value={d.tags.join(', ')} />
              <Row label="Created" value={b.created} />
            </tbody>
          </table>
          <Problems items={d.problems} />
          {d.notes.map((n) => (
            <p role="alert" key={n}>
              {n}
            </p>
          ))}
        </>
      )}
    </section>
  );
}

/** S3 buckets of the account and the configuration of one bucket, read in its Region. No object
 * is listed. Every value came from AWS and is rendered as text. */
export function S3({
  context,
  onList,
  onDetail,
}: {
  context: ContextDto | null;
  onList: () => Promise<BucketListDto>;
  onDetail: (name: string, region: string | null) => Promise<BucketDetailDto>;
}) {
  const { data, error, reload } = useLoad(context, onList);
  const [query, setQuery] = useState('');
  const drill = useDrillPath();
  const items = useMemo(() => data?.items ?? [], [data]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((b) => q === '' || `${b.name} ${b.region ?? ''}`.toLowerCase().includes(q));
  }, [items, query]);
  const chosen = items.find((b) => b.name === drill.path[0]?.key) ?? null;
  return (
    <Shell title="S3" context={context}>
      <DrillView
        rootLabel="Buckets"
        drill={drill}
        onRefresh={reload}
        levels={[
          <>
            <p className="note">
              Buckets of the whole account. The configuration of a bucket is read in its own Region.
            </p>
            <div className="toolbar">
              <label>
                Search buckets
                <input value={query} onChange={(e) => setQuery(e.target.value)} />
              </label>
            </div>
            {error !== null && <p role="alert">{error}</p>}
            {data?.denied != null && <p role="alert">{data.denied}</p>}
            {data === null && error === null && <p>Loading buckets…</p>}
            {data !== null && rows.length === 0 && <p className="empty">No buckets found.</p>}
            {rows.length > 0 && (
              <div className="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th scope="col">Bucket</th>
                      <th scope="col">Region</th>
                      <th scope="col">Created</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((b) => (
                      <tr key={b.name}>
                        <td>
                          <button
                            type="button"
                            onClick={() => drill.enter({ key: b.name, label: b.name })}
                          >
                            {b.name}
                          </button>
                        </td>
                        <td>{b.region ?? 'Read on open'}</td>
                        <td>{b.created ?? ''}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </>,
          ...(chosen === null || context === null
            ? []
            : [
                <WithMetrics
                  key={chosen.name}
                  name={chosen.name}
                  target={{ kind: 's3', id: chosen.name, id2: null, region: chosen.region }}
                >
                  <BucketDetail b={chosen} onDetail={onDetail} />
                </WithMetrics>,
              ]),
        ]}
      />
    </Shell>
  );
}
