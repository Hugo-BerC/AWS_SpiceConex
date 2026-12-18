import { Fragment, useEffect, useState, type ReactNode } from 'react';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DashboardDto } from '../generated/DashboardDto';
import type { DashboardPreviewDto } from '../generated/DashboardPreviewDto';
import type { InstanceDetailDto } from '../generated/InstanceDetailDto';
import type { NodeDto } from '../generated/NodeDto';
import type { RecommendationsDto } from '../generated/RecommendationsDto';
import type { SgRuleDto } from '../generated/SgRuleDto';
import type { VolumeDto } from '../generated/VolumeDto';
import type { VolumeSizingListDto } from '../generated/VolumeSizingListDto';
import { DisksPanel } from './DisksPanel';
import { MetricsPanel } from './MetricsPanel';
import { VolumeSizingPanel } from './VolumeSizingPanel';

/** Calls of the detail panel. Every one is read-only except create and delete of the dashboard. */
export interface InstanceDetailApi {
  detail: (instanceId: string, section: string) => Promise<InstanceDetailDto>;
  recommendations: (instanceId: string) => Promise<RecommendationsDto>;
  previewDashboard: (instanceId: string) => Promise<DashboardPreviewDto>;
  listVolumes: (instanceId: string) => Promise<VolumeDto[]>;
  volumeSizing: (instanceId: string) => Promise<VolumeSizingListDto>;
  createDashboard: (instanceId: string) => Promise<DashboardDto>;
  deleteDashboard: (instanceId: string) => Promise<null>;
}

interface Props {
  node: NodeDto;
  context: ContextDto;
  api: InstanceDetailApi;
}

const TABS = [
  ['summary', 'Summary'],
  ['ami', 'AMI'],
  ['storage', 'Storage'],
  ['security', 'Security'],
  ['network', 'Network'],
  ['monitoring', 'Monitoring'],
  ['metrics', 'Metrics'],
  ['performance', 'Performance'],
  ['tags', 'Tags'],
] as const;
type TabId = (typeof TABS)[number][0];

/** A refused action shows its name. Everything else shows the backend message. */
export function errorText(e: unknown): string {
  const err = toAppError(e);
  return err.denied_action !== null
    ? `Access denied: this identity cannot call ${err.denied_action.action}`
    : err.user_message;
}

export function CopyButton({ text, label }: { text: string; label: string }) {
  const [done, setDone] = useState<boolean | null>(null);
  return (
    <button
      type="button"
      className="copy-btn"
      aria-label={`Copy ${label}`}
      onClick={() => {
        navigator.clipboard?.writeText(text).then(
          () => setDone(true),
          () => setDone(false),
        );
      }}
    >
      {done === null ? 'Copy' : done ? 'Copied' : 'Copy failed'}
    </button>
  );
}

const show = (v: string | number | boolean | null | undefined): string =>
  v === null || v === undefined || v === ''
    ? ''
    : typeof v === 'boolean'
      ? v
        ? 'Yes'
        : 'No'
      : String(v);

type DefRow = [label: string, value: ReactNode, copy?: string | null];
function Defs({ rows }: { rows: DefRow[] }) {
  return (
    <dl className="defs">
      {rows
        .filter(([, v]) => v !== null && v !== undefined && v !== '')
        .map(([k, v, copy]) => (
          <Fragment key={k}>
            <dt>{k}</dt>
            <dd>
              {v}
              {copy !== undefined && copy !== null && copy !== '' && (
                <>
                  {' '}
                  <CopyButton text={copy} label={k} />
                </>
              )}
            </dd>
          </Fragment>
        ))}
    </dl>
  );
}

type Load =
  | { status: 'loading' }
  | { status: 'error'; message: string }
  | { status: 'ok'; data: InstanceDetailDto };

/** Loads one section when it is first shown. The panel is keyed by instance and context
 * generation, so a late answer only lands in the panel that asked. */
function Section({
  instanceId,
  section,
  api,
  children,
}: {
  instanceId: string;
  section: string;
  api: InstanceDetailApi;
  children: (d: InstanceDetailDto) => ReactNode;
}) {
  const [state, setState] = useState<Load>({ status: 'loading' });
  useEffect(() => {
    let alive = true;
    api.detail(instanceId, section).then(
      (data) => {
        if (alive) setState({ status: 'ok', data });
      },
      (e: unknown) => {
        if (alive) setState({ status: 'error', message: errorText(e) });
      },
    );
    return () => {
      alive = false;
    };
  }, [api, instanceId, section]);
  if (state.status === 'loading') return <p>Loading {section}...</p>;
  if (state.status === 'error') return <p role="alert">{state.message}</p>;
  const d = state.data as InstanceDetailDto | null;
  if (d === null) return <p className="empty">No data.</p>;
  if (d.not_found) return <p className="empty">This instance no longer exists.</p>;
  if (d.denied !== null) return <p role="alert">{d.denied}</p>;
  return (
    <>
      {d.notes.map((n) => (
        <p key={n} role="alert">
          {n}
        </p>
      ))}
      {children(d)}
    </>
  );
}

function Summary({ node, d }: { node: NodeDto; d: InstanceDetailDto }) {
  const s = d.summary;
  if (s === null) return null;
  return (
    <>
      <Defs
        rows={[
          ['Name', s.name],
          ['Instance ID', s.id, s.id],
          ['State', s.state],
          ['Type', s.instance_type],
          ['Platform', s.platform],
          ['Architecture', s.architecture],
          ['Launch time', s.launch_time],
          ['Availability zone', s.availability_zone],
          ['Tenancy', s.tenancy],
          ['AMI', s.image_id, s.image_id],
          ['EBS optimized', show(s.ebs_optimized)],
          [
            'SSM',
            node.managed
              ? `${node.readiness}${node.not_ready_cause !== null ? `: ${node.not_ready_cause}` : ''}`
              : 'Not managed by Systems Manager',
          ],
          ['SSM agent version', node.agent_version],
        ]}
      />
      {s.tags.length > 0 && (
        <p className="note">{s.tags.length} tags. See the Tags tab to search them.</p>
      )}
    </>
  );
}
/** Tags as a searchable key and value table. Long values wrap. Every string is a text child. */
export function TagTable({ tags }: { tags: { key: string; value: string }[] }) {
  const [q, setQ] = useState('');
  const f = q.trim().toLowerCase();
  const shown = tags.filter(
    (t) => f === '' || t.key.toLowerCase().includes(f) || t.value.toLowerCase().includes(f),
  );
  return (
    <div className="tag-table">
      <div className="toolbar">
        <label>
          Search tags
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Key or value" />
        </label>
        <p className="count">
          {shown.length} of {tags.length} tags
        </p>
      </div>
      {tags.length === 0 ? (
        <p className="empty">No tags.</p>
      ) : (
        <div className="table-wrap">
          <table aria-label="Tags">
            <thead>
              <tr>
                <th scope="col">Key</th>
                <th scope="col">Value</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((t) => (
                <tr key={t.key}>
                  <td className="mono wrap">{t.key}</td>
                  <td className="mono wrap">{t.value}</td>
                </tr>
              ))}
              {shown.length === 0 && (
                <tr>
                  <td colSpan={2} className="empty">
                    No tag matches.
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
function Tags({ d }: { d: InstanceDetailDto }) {
  const s = d.summary;
  if (s === null) return null;
  return <TagTable tags={s.tags} />;
}

function Ami({ d }: { d: InstanceDetailDto }) {
  const a = d.ami;
  if (a === null) return null;
  if (a.image_id === null) return <p className="empty">The instance reports no image.</p>;
  return (
    <>
      {a.deregistered && (
        <p role="status" className="fleet-warning">
          This AMI is deregistered or not visible to this account. Its details are not available.
        </p>
      )}
      {a.deprecated && (
        <p role="status" className="fleet-warning">
          Deprecated: this AMI passed its deprecation time.
        </p>
      )}
      <Defs
        rows={[
          ['Image ID', a.image_id, a.image_id],
          ['Name', a.name],
          ['Description', a.description],
          ['Owner', a.owner_alias ?? a.owner_id],
          ['Owner account', a.owner_id],
          ['Created', a.created],
          ['Platform details', a.platform],
          ['Architecture', a.architecture],
          ['State', a.state],
          ['Public', a.deregistered ? '' : show(a.public)],
          ['Deprecation time', a.deprecation_time],
        ]}
      />
    </>
  );
}

function Storage({ d }: { d: InstanceDetailDto }) {
  const s = d.storage;
  if (s === null) return null;
  return (
    <>
      <Defs rows={[['Root device', s.root_device]]} />
      {s.volumes.length === 0 ? (
        <p className="empty">No EBS volumes.</p>
      ) : (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Volume</th>
                <th scope="col">Device</th>
                <th scope="col">Size (GiB)</th>
                <th scope="col">Type</th>
                <th scope="col">IOPS</th>
                <th scope="col">Throughput (MiB/s)</th>
                <th scope="col">Encrypted</th>
                <th scope="col">KMS key</th>
                <th scope="col">Delete on termination</th>
                <th scope="col">State</th>
              </tr>
            </thead>
            <tbody>
              {s.volumes.map((v) => (
                <tr key={v.id}>
                  <td className="id">
                    {v.id} <CopyButton text={v.id} label={`volume ${v.id}`} />
                  </td>
                  <td>{show(v.device)}</td>
                  <td>{v.size_gib}</td>
                  <td>{v.volume_type}</td>
                  <td>{show(v.iops)}</td>
                  <td>{show(v.throughput_mibps)}</td>
                  <td>{show(v.encrypted)}</td>
                  <td className="mono">{show(v.kms_key_id)}</td>
                  <td>{show(v.delete_on_termination)}</td>
                  <td>{v.state}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <h4>Instance store</h4>
      {s.instance_store.length === 0 ? (
        <p className="empty">No instance store volumes in the image mapping.</p>
      ) : (
        <ul>
          {s.instance_store.map((i) => (
            <li key={i}>{i}</li>
          ))}
        </ul>
      )}
    </>
  );
}

function Rules({ title, rules }: { title: string; rules: SgRuleDto[] }) {
  return (
    <>
      <h5>{title}</h5>
      {rules.length === 0 ? (
        <p className="empty">No rules.</p>
      ) : (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Protocol</th>
                <th scope="col">Ports</th>
                <th scope="col">Source or destination</th>
                <th scope="col">Description</th>
              </tr>
            </thead>
            <tbody>
              {rules.map((r, i) => (
                <tr key={`${r.protocol}-${r.ports}-${i}`}>
                  <td>{r.protocol}</td>
                  <td>{r.ports}</td>
                  <td className="mono">
                    {r.sources.join(', ')}
                    {r.open_to_world && <strong> (open to the internet)</strong>}
                  </td>
                  <td>{show(r.description)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

function Security({ d }: { d: InstanceDetailDto }) {
  const s = d.security;
  if (s === null) return null;
  return (
    <>
      <Defs
        rows={[
          ['Instance profile', s.instance_profile_name],
          ['Instance profile ARN', s.instance_profile_arn, s.instance_profile_arn],
          ['Key pair', s.key_name],
          [
            'IMDS tokens',
            s.imds_tokens === null
              ? null
              : `${s.imds_tokens} (${s.imds_tokens === 'required' ? 'IMDSv2 only' : 'IMDSv1 allowed'})`,
          ],
          ['IMDS hop limit', show(s.imds_hop_limit)],
          ['IMDS endpoint', s.imds_endpoint],
          ['EBS encryption', s.encryption],
        ]}
      />
      {s.instance_profile_arn === null && <p className="empty">No instance profile attached.</p>}
      <h4>Security groups</h4>
      {s.groups.length === 0 && s.group_ids.length > 0 && (
        <ul>
          {s.group_ids.map((g) => (
            <li key={g}>{g}</li>
          ))}
        </ul>
      )}
      {s.groups.map((g) => (
        <section key={g.id} className="sg-block" aria-label={`Security group ${g.id}`}>
          <h5>
            {g.name} <span className="id">{g.id}</span>{' '}
            <CopyButton text={g.id} label={`group ${g.id}`} />
          </h5>
          {g.description !== null && <p>{g.description}</p>}
          <Rules title="Inbound" rules={g.inbound} />
          <Rules title="Outbound" rules={g.outbound} />
        </section>
      ))}
    </>
  );
}

function Network({ d }: { d: InstanceDetailDto }) {
  const n = d.network;
  if (n === null) return null;
  return (
    <>
      <Defs
        rows={[
          ['VPC', n.vpc_id, n.vpc_id],
          ['Subnet', n.subnet_id, n.subnet_id],
          ['Subnet CIDR', n.subnet_cidr],
          ['Private IP', n.private_ip, n.private_ip],
          ['Private DNS', n.private_dns],
          ['Public IP', n.public_ip, n.public_ip],
          ['Public DNS', n.public_dns],
          ['Elastic IPs', n.elastic_ips.length === 0 ? 'None' : n.elastic_ips.join(', ')],
          [
            'Source/destination check',
            n.source_dest_check === null ? null : show(n.source_dest_check),
          ],
        ]}
      />
      <h4>Network interfaces</h4>
      {n.enis.length === 0 ? (
        <p className="empty">No network interfaces.</p>
      ) : (
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                <th scope="col">Interface</th>
                <th scope="col">Index</th>
                <th scope="col">Subnet</th>
                <th scope="col">Private IPs</th>
                <th scope="col">Public IP</th>
                <th scope="col">Security groups</th>
                <th scope="col">Status</th>
              </tr>
            </thead>
            <tbody>
              {n.enis.map((e) => (
                <tr key={e.id}>
                  <td className="id">
                    {e.id} <CopyButton text={e.id} label={`interface ${e.id}`} />
                  </td>
                  <td>{e.device_index}</td>
                  <td className="id">{show(e.subnet_id)}</td>
                  <td className="mono">{e.private_ips.join(', ')}</td>
                  <td className="mono">{show(e.public_ip)}</td>
                  <td className="mono">{e.security_groups.join(', ')}</td>
                  <td>{show(e.status)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}

function Monitoring({ d }: { d: InstanceDetailDto }) {
  const m = d.monitoring;
  if (m === null) return null;
  return (
    <>
      <Defs
        rows={[
          [
            'Detailed monitoring',
            m.detailed === null ? null : m.detailed === 'enabled' ? 'On' : `Off (${m.detailed})`,
          ],
          ['Instance status check', m.checks?.instance_status],
          ['System status check', m.checks?.system_status],
        ]}
      />
      {m.checks === null && (
        <p className="empty">No status checks are reported (the instance is not running).</p>
      )}
      {m.checks !== null && m.checks.events.length > 0 && (
        <>
          <h4>Scheduled events</h4>
          <ul>
            {m.checks.events.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}

const money = (v: number | null, cur: string | null) =>
  v === null ? '' : `${v.toFixed(2)} ${cur ?? ''}`.trim();

function Recommendations({ instanceId, api }: { instanceId: string; api: InstanceDetailApi }) {
  const [data, setData] = useState<RecommendationsDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    api.recommendations(instanceId).then(
      (d) => {
        if (alive) setData(d);
      },
      (e: unknown) => {
        if (alive) setError(errorText(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [api, instanceId]);
  const i = data?.instance ?? null;
  return (
    <section className="reco-panel" aria-label="Compute Optimizer">
      <h4>Compute Optimizer</h4>
      {error !== null && <p role="alert">{error}</p>}
      {data === null && error === null && <p>Loading recommendations...</p>}
      {data?.instance_note != null && <p role="status">{data.instance_note}</p>}
      {i !== null && (
        <>
          <Defs
            rows={[
              ['Finding', i.finding],
              ['Finding reasons', i.reasons.join(', ')],
              ['Current type', i.current_type],
              ['Current utilisation', i.utilization.join('; ')],
              ['Lookback period', i.lookback_days === null ? null : `${i.lookback_days} days`],
              ['Last refresh', i.last_refresh],
            ]}
          />
          {i.options.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Rank</th>
                    <th scope="col">Instance type</th>
                    <th scope="col">Performance risk</th>
                    <th scope="col">Projected utilisation</th>
                    <th scope="col">Savings</th>
                    <th scope="col">Estimated monthly savings</th>
                  </tr>
                </thead>
                <tbody>
                  {i.options.map((o) => (
                    <tr key={o.rank}>
                      <td>{o.rank}</td>
                      <td>{o.instance_type}</td>
                      <td>{o.performance_risk === null ? '' : o.performance_risk.toFixed(1)}</td>
                      <td>{o.projected.join('; ')}</td>
                      <td>
                        {o.savings_percent === null ? '' : `${o.savings_percent.toFixed(1)}%`}
                      </td>
                      <td>{money(o.savings_monthly, o.savings_currency)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
      {data !== null && !data.opt_in_required && (
        <>
          <h5>EBS volumes</h5>
          {data.volumes_note !== null && <p role="status">{data.volumes_note}</p>}
          {data.volumes.map((v) => (
            <div key={v.volume_id} className="reco-volume">
              <strong>{v.volume_id}</strong>: {v.finding}. Current: {v.current}.
              {v.options.length > 0 && <> Options: {v.options.join(' | ')}</>}
            </div>
          ))}
        </>
      )}
    </section>
  );
}

function Performance({ node, context, api }: Props) {
  return (
    <>
      <DisksPanel
        instanceId={node.id}
        context={context}
        onList={api.listVolumes}
        onCreate={api.createDashboard}
        onDelete={api.deleteDashboard}
        onPreview={api.previewDashboard}
      />
      <VolumeSizingPanel instanceId={node.id} load={api.volumeSizing} />
      <Recommendations instanceId={node.id} api={api} />
    </>
  );
}

/** Complete detail of one EC2 instance, one tab per section. A tab loads when it is first
 * opened and keeps its data afterwards. Every value came from AWS and is rendered as text. */
export function InstanceDetail({ node, context, api }: Props) {
  const [tab, setTab] = useState<TabId>('summary');
  const [visited, setVisited] = useState<TabId[]>(['summary']);
  const open = (id: TabId) => {
    setTab(id);
    setVisited((v) => (v.includes(id) ? v : [...v, id]));
  };
  const body = (id: TabId): ReactNode => {
    const s = (render: (d: InstanceDetailDto) => ReactNode) => (
      <Section instanceId={node.id} section={id} api={api}>
        {render}
      </Section>
    );
    switch (id) {
      case 'summary':
        return s((d) => <Summary node={node} d={d} />);
      case 'tags':
        return (
          <Section instanceId={node.id} section="summary" api={api}>
            {(d) => <Tags d={d} />}
          </Section>
        );
      case 'ami':
        return s((d) => <Ami d={d} />);
      case 'storage':
        return s((d) => <Storage d={d} />);
      case 'security':
        return s((d) => <Security d={d} />);
      case 'network':
        return s((d) => <Network d={d} />);
      case 'monitoring':
        return s((d) => <Monitoring d={d} />);
      case 'performance':
        return <Performance node={node} context={context} api={api} />;
      case 'metrics':
        return (
          <MetricsPanel target={{ kind: 'ec2', id: node.id, id2: null, region: context.region }} />
        );
    }
  };
  return (
    <section className="instance-detail" aria-label={`Details of ${node.id}`}>
      <h3>
        {node.name ?? node.id} <span className="id">{node.id}</span>{' '}
        <CopyButton text={node.id} label="instance ID" />
      </h3>
      <div role="tablist" className="tabstrip" aria-label="Instance sections">
        {TABS.map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            id={`idetail-tab-${id}`}
            aria-selected={tab === id}
            aria-controls={`idetail-panel-${id}`}
            onClick={() => open(id)}
          >
            {label}
          </button>
        ))}
      </div>
      {TABS.filter(([id]) => visited.includes(id)).map(([id]) => (
        <div
          key={id}
          role="tabpanel"
          id={`idetail-panel-${id}`}
          aria-labelledby={`idetail-tab-${id}`}
          hidden={tab !== id}
        >
          {body(id)}
        </div>
      ))}
    </section>
  );
}
