import { useEffect, useMemo, useState } from 'react';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { EcsClusterListDto } from '../generated/EcsClusterListDto';
import type { EcsServiceDto } from '../generated/EcsServiceDto';
import type { EcsServiceListDto } from '../generated/EcsServiceListDto';
import type { EcsTaskListDto } from '../generated/EcsTaskListDto';
import type { EksClusterDto } from '../generated/EksClusterDto';
import type { EksClusterListDto } from '../generated/EksClusterListDto';
import { DrillView, useDrillPath, useDrillRefresh, type Crumb } from './DrillView';
import { WithMetrics } from './MetricsPanel';
import type { EksDetailDto } from '../generated/EksDetailDto';

interface Props {
  context: ContextDto | null;
  onEcsClusters: () => Promise<EcsClusterListDto>;
  onEcsServices: (cluster: string) => Promise<EcsServiceListDto>;
  onEcsTasks: (cluster: string, service: string) => Promise<EcsTaskListDto>;
  onEksClusters: () => Promise<EksClusterListDto>;
  onEksDetail: (cluster: string) => Promise<EksDetailDto>;
}

const dash = (v: string | number | null | undefined) => (v === null || v === undefined ? '' : v);

function Row({ label, value }: { label: string; value: string | number | null | undefined }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="mono">{dash(value)}</td>
    </tr>
  );
}

interface Loaded<T> {
  data: T | null;
  error: string | null;
  reload: () => void;
}

/** Runs `load` when `key` changes or `reload` is called. A stale answer is dropped. */
function useLoad<T>(load: () => Promise<T>, key: string): Loaded<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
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
    // `load` is a stable api function or a closure over `key`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, tick]);
  return {
    data,
    error,
    reload: () => {
      setData(null);
      setError(null);
      setTick((n) => n + 1);
    },
  };
}

function Issues({ title, items }: { title: string; items: string[] }) {
  if (items.length === 0) return null;
  return (
    <ul aria-label={title} className="mono">
      {items.map((i) => (
        <li key={i}>{i}</li>
      ))}
    </ul>
  );
}

function Notice({ error, denied }: { error: string | null; denied?: string | null }) {
  return (
    <>
      {error !== null && <p role="alert">{error}</p>}
      {denied != null && <p role="alert">{denied}</p>}
    </>
  );
}

function ServiceDetail({
  cluster,
  service,
  onEcsTasks,
}: {
  cluster: string;
  service: EcsServiceDto;
  onEcsTasks: Props['onEcsTasks'];
}) {
  const tasks = useLoad(() => onEcsTasks(cluster, service.name), `${cluster}/${service.name}`);
  useDrillRefresh(tasks.reload);
  const t = tasks.data;
  return (
    <section className="disks-panel" aria-label={`Details of ${service.name}`}>
      <h3>{service.name}</h3>
      <table>
        <tbody>
          <Row label="Status" value={service.status} />
          <Row label="Launch" value={service.launch} />
          <Row
            label="Tasks"
            value={`desired ${service.desired}, running ${service.running}, pending ${service.pending}`}
          />
          <Row label="Task definition" value={service.task_definition} />
          <Row label="Load balancers" value={service.load_balancers.join(', ')} />
          <Row label="Subnets" value={service.subnets.join(', ')} />
          <Row label="Security groups" value={service.security_groups.join(', ')} />
          <Row label="Public IP" value={service.public_ip} />
        </tbody>
      </table>
      <Issues title="Service problems" items={[...service.problems, ...(t?.problems ?? [])]} />
      <h4>Deployments</h4>
      <div className="table-wrap">
        <table>
          <thead>
            <tr>
              <th scope="col">ID</th>
              <th scope="col">Status</th>
              <th scope="col">Rollout</th>
              <th scope="col">Desired</th>
              <th scope="col">Running</th>
              <th scope="col">Pending</th>
              <th scope="col">Failed</th>
              <th scope="col">Task definition</th>
            </tr>
          </thead>
          <tbody>
            {service.deployments.map((d) => (
              <tr key={d.id} className={d.rollout_state === 'FAILED' ? 'problem' : undefined}>
                <td className="id">{d.id}</td>
                <td>{d.status}</td>
                <td title={d.rollout_reason ?? undefined}>
                  {d.rollout_state ?? ''}
                  {d.rollout_reason !== null && ` (${d.rollout_reason})`}
                </td>
                <td>{d.desired}</td>
                <td>{d.running}</td>
                <td>{d.pending}</td>
                <td>{d.failed_tasks}</td>
                <td className="mono">{d.task_definition ?? ''}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <h4>Latest events</h4>
      {service.events.length === 0 ? (
        <p className="empty">No events.</p>
      ) : (
        <ul className="mono">
          {service.events.map((e, i) => (
            <li key={`${i}-${e}`}>{e}</li>
          ))}
        </ul>
      )}
      <h4>Task health</h4>
      <Notice error={tasks.error} denied={t?.denied} />
      {t === null && tasks.error === null && <p>Loading tasks...</p>}
      {t !== null && (
        <>
          <p aria-label="Task health summary">
            <span className="badge">Healthy {t.summary.healthy}</span>{' '}
            <span className={t.summary.unhealthy > 0 ? 'badge badge-bad' : 'badge'}>
              Unhealthy {t.summary.unhealthy}
            </span>{' '}
            <span className="badge">Unknown {t.summary.unknown}</span>{' '}
            <span className="badge">Pending {t.summary.pending}</span>{' '}
            <span className="badge">Stopped recently {t.summary.stopped_recently}</span>
          </p>
          {t.items.length === 0 && t.denied === null && <p className="empty">No tasks.</p>}
          {t.items.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Task</th>
                    <th scope="col">Last status</th>
                    <th scope="col">Desired</th>
                    <th scope="col">Health</th>
                    <th scope="col">Containers</th>
                    <th scope="col">Stopped reason</th>
                    <th scope="col">Started</th>
                    <th scope="col">Stopped</th>
                    <th scope="col">AZ</th>
                    <th scope="col">Private IP</th>
                    <th scope="col">Revision</th>
                  </tr>
                </thead>
                <tbody>
                  {t.items.map((k) => (
                    <tr key={k.id} className={k.health === 'UNHEALTHY' ? 'problem' : undefined}>
                      <td className="id">{k.id}</td>
                      <td>{k.last_status}</td>
                      <td>{k.desired_status}</td>
                      <td>{k.health}</td>
                      <td className="mono">
                        {k.containers
                          .map(
                            (c) =>
                              `${c.name}: ${c.status ?? '-'}, ${c.health ?? '-'}` +
                              (c.exit_code !== null ? `, exit ${c.exit_code}` : ''),
                          )
                          .join('; ')}
                      </td>
                      <td>{k.stopped_reason ?? ''}</td>
                      <td>{k.started_at ?? ''}</td>
                      <td>{k.stopped_at ?? ''}</td>
                      <td>{k.availability_zone ?? ''}</td>
                      <td className="mono">{k.private_ip ?? ''}</td>
                      <td className="mono">{k.task_definition ?? ''}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </section>
  );
}

function Services({
  cluster,
  onEcsServices,
  onSelect,
}: {
  cluster: string;
  onEcsServices: Props['onEcsServices'];
  onSelect: (s: EcsServiceDto) => void;
}) {
  const list = useLoad(() => onEcsServices(cluster), cluster);
  useDrillRefresh(list.reload);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const [problemsOnly, setProblemsOnly] = useState(false);
  const items = useMemo(() => list.data?.items ?? [], [list.data]);
  const statuses = useMemo(() => [...new Set(items.map((s) => s.status))].sort(), [items]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter(
      (s) =>
        (status === '' || s.status === status) &&
        (!problemsOnly || s.problems.length > 0) &&
        (q === '' ||
          [s.name, s.launch, s.task_definition ?? ''].join(' ').toLowerCase().includes(q)),
    );
  }, [items, query, status, problemsOnly]);
  return (
    <section aria-label={`Services of ${cluster}`}>
      <h3>Services of {cluster}</h3>
      <div className="toolbar">
        <label>
          Search services
          <input value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <label>
          Service status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">All</option>
            {statuses.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={problemsOnly}
            onChange={(e) => setProblemsOnly(e.target.checked)}
          />
          Problems only
        </label>
      </div>
      <Notice error={list.error} denied={list.data?.denied} />
      {list.data === null && list.error === null && <p>Loading services...</p>}
      {list.data !== null && rows.length === 0 && <p className="empty">No services found.</p>}
      {rows.length > 0 && (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Service</th>
                <th scope="col">Status</th>
                <th scope="col">Launch</th>
                <th scope="col">Desired</th>
                <th scope="col">Running</th>
                <th scope="col">Pending</th>
                <th scope="col">Task definition</th>
                <th scope="col">Attention</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((s) => (
                <tr key={s.name} className={s.problems.length > 0 ? 'problem' : undefined}>
                  <td>
                    <button type="button" onClick={() => onSelect(s)}>
                      {s.name}
                    </button>
                  </td>
                  <td>{s.status}</td>
                  <td>{s.launch}</td>
                  <td>{s.desired}</td>
                  <td>{s.running}</td>
                  <td>{s.pending}</td>
                  <td className="mono">{s.task_definition ?? ''}</td>
                  <td>{s.problems.length > 0 ? `Problem: ${s.problems.join('; ')}` : ''}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}

function EcsClusters({ props, onSelect }: { props: Props; onSelect: (name: string) => void }) {
  const list = useLoad(props.onEcsClusters, 'ecs');
  useDrillRefresh(list.reload);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const items = useMemo(() => list.data?.items ?? [], [list.data]);
  const statuses = useMemo(() => [...new Set(items.map((c) => c.status))].sort(), [items]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter(
      (c) =>
        (status === '' || c.status === status) &&
        (q === '' ||
          [c.name, ...c.tags, ...c.capacity_providers].join(' ').toLowerCase().includes(q)),
    );
  }, [items, query, status]);
  return (
    <>
      <div className="toolbar">
        <label>
          Search clusters
          <input value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <label>
          Cluster status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">All</option>
            {statuses.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </label>
      </div>
      <Notice error={list.error} denied={list.data?.denied} />
      {list.data === null && list.error === null && <p>Loading ECS clusters...</p>}
      {list.data !== null && rows.length === 0 && <p className="empty">No ECS clusters found.</p>}
      {rows.length > 0 && (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Cluster</th>
                <th scope="col">Status</th>
                <th scope="col">Services</th>
                <th scope="col">Running</th>
                <th scope="col">Pending</th>
                <th scope="col">Container instances</th>
                <th scope="col">Capacity providers</th>
                <th scope="col">Container Insights</th>
                <th scope="col">Tags</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((c) => (
                <tr key={c.name} className={c.status !== 'ACTIVE' ? 'problem' : undefined}>
                  <td>
                    <button type="button" onClick={() => onSelect(c.name)}>
                      {c.name}
                    </button>
                  </td>
                  <td>{c.status}</td>
                  <td>{c.active_services}</td>
                  <td>{c.running_tasks}</td>
                  <td>{c.pending_tasks}</td>
                  <td>{c.container_instances}</td>
                  <td>{c.capacity_providers.join(', ')}</td>
                  <td>{c.container_insights ?? ''}</td>
                  <td className="mono">{c.tags.join(', ')}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
function Ecs({ props }: { props: Props }) {
  const drill = useDrillPath();
  const cluster = drill.path[0]?.key ?? null;
  const service = (drill.path[1] as Crumb<EcsServiceDto> | undefined) ?? null;
  return (
    <DrillView
      rootLabel="Clusters"
      drill={drill}
      levels={[
        <EcsClusters
          key="clusters"
          props={props}
          onSelect={(name) => drill.enter({ key: name, label: name })}
        />,
        ...(cluster === null
          ? []
          : [
              <Services
                key={`services-${cluster}`}
                cluster={cluster}
                onEcsServices={props.onEcsServices}
                onSelect={(s) => drill.enter({ key: s.name, label: s.name, data: s })}
              />,
            ]),
        ...(cluster === null || service?.data === undefined
          ? []
          : [
              <WithMetrics
                key={`${cluster}/${service.key}`}
                name={service.key}
                target={{ kind: 'ecs_service', id: cluster, id2: service.key, region: null }}
              >
                <ServiceDetail
                  cluster={cluster}
                  service={service.data}
                  onEcsTasks={props.onEcsTasks}
                />
              </WithMetrics>,
            ]),
      ]}
    />
  );
}

function EksDetail({
  cluster,
  onEksDetail,
}: {
  cluster: EksClusterDto;
  onEksDetail: Props['onEksDetail'];
}) {
  const d = useLoad(() => onEksDetail(cluster.name), cluster.name);
  useDrillRefresh(d.reload);
  const data = d.data;
  return (
    <section className="disks-panel" aria-label={`Details of ${cluster.name}`}>
      <h3>{cluster.name}</h3>
      <table>
        <tbody>
          <Row label="Status" value={cluster.status} />
          <Row label="Kubernetes version" value={cluster.version} />
          <Row label="Platform version" value={cluster.platform_version} />
          <Row label="Endpoint" value={cluster.endpoint} />
          <Row label="Public access" value={cluster.public_access ? 'Yes' : 'No'} />
          <Row label="Private access" value={cluster.private_access ? 'Yes' : 'No'} />
          <Row label="VPC" value={cluster.vpc_id} />
          <Row label="Subnets" value={cluster.subnets.join(', ')} />
          <Row label="Security groups" value={cluster.security_groups.join(', ')} />
          <Row label="Logging enabled" value={cluster.logging.join(', ') || 'none'} />
          <Row label="Tags" value={cluster.tags.join(', ')} />
        </tbody>
      </table>
      <Issues title="Cluster health issues" items={cluster.health_issues} />
      <Notice error={d.error} />
      {data === null && d.error === null && (
        <p>Loading node groups, Fargate profiles and add-ons...</p>
      )}
      {data !== null && (
        <>
          <h4>Node groups</h4>
          {data.nodegroups_note !== null && <p role="alert">{data.nodegroups_note}</p>}
          {data.nodegroups_note === null && data.nodegroups.length === 0 && (
            <p className="empty">No node groups.</p>
          )}
          {data.nodegroups.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Name</th>
                    <th scope="col">Status</th>
                    <th scope="col">Instance types</th>
                    <th scope="col">Capacity</th>
                    <th scope="col">Desired</th>
                    <th scope="col">Min</th>
                    <th scope="col">Max</th>
                    <th scope="col">AMI type</th>
                    <th scope="col">Release</th>
                    <th scope="col">Health issues</th>
                  </tr>
                </thead>
                <tbody>
                  {data.nodegroups.map((n) => (
                    <tr
                      key={n.name}
                      className={
                        n.status !== 'ACTIVE' || n.health_issues.length > 0 ? 'problem' : undefined
                      }
                    >
                      <td>{n.name}</td>
                      <td>{n.status}</td>
                      <td className="mono">{n.instance_types.join(', ')}</td>
                      <td>{n.capacity_type ?? ''}</td>
                      <td>{dash(n.desired)}</td>
                      <td>{dash(n.min)}</td>
                      <td>{dash(n.max)}</td>
                      <td>{n.ami_type ?? ''}</td>
                      <td className="mono">{n.release_version ?? ''}</td>
                      <td>{n.health_issues.join('; ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <h4>Fargate profiles</h4>
          {data.fargate_note !== null && <p role="alert">{data.fargate_note}</p>}
          {data.fargate_note === null && data.fargate.length === 0 && (
            <p className="empty">No Fargate profiles.</p>
          )}
          {data.fargate.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Name</th>
                    <th scope="col">Status</th>
                    <th scope="col">Selectors</th>
                    <th scope="col">Subnets</th>
                  </tr>
                </thead>
                <tbody>
                  {data.fargate.map((f) => (
                    <tr key={f.name} className={f.status !== 'ACTIVE' ? 'problem' : undefined}>
                      <td>{f.name}</td>
                      <td>{f.status}</td>
                      <td className="mono">{f.selectors.join('; ')}</td>
                      <td className="mono">{f.subnets.join(', ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <h4>Add-ons</h4>
          {data.addons_note !== null && <p role="alert">{data.addons_note}</p>}
          {data.addons_note === null && data.addons.length === 0 && (
            <p className="empty">No add-ons.</p>
          )}
          {data.addons.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Name</th>
                    <th scope="col">Version</th>
                    <th scope="col">Status</th>
                    <th scope="col">Health issues</th>
                  </tr>
                </thead>
                <tbody>
                  {data.addons.map((a) => (
                    <tr
                      key={a.name}
                      className={
                        a.status !== 'ACTIVE' || a.health_issues.length > 0 ? 'problem' : undefined
                      }
                    >
                      <td>{a.name}</td>
                      <td className="mono">{a.version ?? ''}</td>
                      <td>{a.status}</td>
                      <td>{a.health_issues.join('; ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </section>
  );
}

function EksClusters({ props, onSelect }: { props: Props; onSelect: (c: EksClusterDto) => void }) {
  const list = useLoad(props.onEksClusters, 'eks');
  useDrillRefresh(list.reload);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const [problemsOnly, setProblemsOnly] = useState(false);
  const items = useMemo(() => list.data?.items ?? [], [list.data]);
  const statuses = useMemo(() => [...new Set(items.map((c) => c.status))].sort(), [items]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter(
      (c) =>
        (status === '' || c.status === status) &&
        (!problemsOnly || c.status !== 'ACTIVE' || c.health_issues.length > 0) &&
        (q === '' || [c.name, c.version ?? '', ...c.tags].join(' ').toLowerCase().includes(q)),
    );
  }, [items, query, status, problemsOnly]);
  return (
    <>
      <div className="toolbar">
        <label>
          Search EKS clusters
          <input value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <label>
          EKS status
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">All</option>
            {statuses.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>
        </label>
        <label>
          <input
            type="checkbox"
            checked={problemsOnly}
            onChange={(e) => setProblemsOnly(e.target.checked)}
          />
          Problems only
        </label>
      </div>
      <Notice error={list.error} denied={list.data?.denied} />
      {list.data === null && list.error === null && <p>Loading EKS clusters...</p>}
      {list.data !== null && rows.length === 0 && <p className="empty">No EKS clusters found.</p>}
      {rows.length > 0 && (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Cluster</th>
                <th scope="col">Status</th>
                <th scope="col">Version</th>
                <th scope="col">Platform</th>
                <th scope="col">Public</th>
                <th scope="col">Private</th>
                <th scope="col">VPC</th>
                <th scope="col">Health issues</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((c) => (
                <tr
                  key={c.name}
                  className={
                    c.status !== 'ACTIVE' || c.health_issues.length > 0 ? 'problem' : undefined
                  }
                >
                  <td>
                    <button type="button" onClick={() => onSelect(c)}>
                      {c.name}
                    </button>
                  </td>
                  <td>{c.status}</td>
                  <td>{c.version ?? ''}</td>
                  <td>{c.platform_version ?? ''}</td>
                  <td>{c.public_access ? 'Yes' : 'No'}</td>
                  <td>{c.private_access ? 'Yes' : 'No'}</td>
                  <td className="id">{c.vpc_id ?? ''}</td>
                  <td>{c.health_issues.length}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
function Eks({ props }: { props: Props }) {
  const drill = useDrillPath();
  const chosen = (drill.path[0] as Crumb<EksClusterDto> | undefined) ?? null;
  return (
    <DrillView
      rootLabel="Clusters"
      drill={drill}
      levels={[
        <EksClusters
          key="clusters"
          props={props}
          onSelect={(c) => drill.enter({ key: c.name, label: c.name, data: c })}
        />,
        ...(chosen?.data === undefined
          ? []
          : [<EksDetail key={chosen.key} cluster={chosen.data} onEksDetail={props.onEksDetail} />]),
      ]}
    />
  );
}

/** ECS clusters, services and task health, and EKS clusters, node groups, Fargate profiles and
 * add-ons (M13). Read-only, AWS APIs only. Every value came from AWS and is rendered as text.
 * The screen is keyed by context generation, so a switch clears it. */
export function Containers(props: Props & { part?: 'ecs' | 'eks' }) {
  const part = props.part ?? 'ecs';
  const title = part === 'ecs' ? 'ECS' : 'EKS';
  if (props.context === null) {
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
      <p>Shown for {props.context.region}. Read-only: AWS APIs only, no Kubernetes API.</p>
      {part === 'ecs' ? <Ecs props={props} /> : <Eks props={props} />}
    </section>
  );
}
