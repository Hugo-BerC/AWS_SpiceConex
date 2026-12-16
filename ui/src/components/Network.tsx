import { useEffect, useMemo, useState } from 'react';
import { DrillView, useDrillPath, useDrillRefresh } from './DrillView';
import { toAppError } from '../api';
import type { ContextDto } from '../generated/ContextDto';
import type { DnsRegionalDto } from '../generated/DnsRegionalDto';
import type { DnsZoneDetailDto } from '../generated/DnsZoneDetailDto';
import type { DnsZoneDto } from '../generated/DnsZoneDto';
import type { DnsZoneListDto } from '../generated/DnsZoneListDto';
import { Certificates, CloudFront, type EdgeApi } from './EdgePanels';

interface Props {
  context: ContextDto | null;
  onZones: () => Promise<DnsZoneListDto>;
  onZoneDetail: (zoneId: string, isPrivate: boolean) => Promise<DnsZoneDetailDto>;
  onRegional: () => Promise<DnsRegionalDto>;
  /** CloudFront and ACM. Without it the two parts are not offered. */
  edge?: EdgeApi;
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

function ZoneDetail({
  zone,
  onZoneDetail,
}: {
  zone: DnsZoneDto;
  onZoneDetail: Props['onZoneDetail'];
}) {
  const [detail, setDetail] = useState<DnsZoneDetailDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [rtype, setRtype] = useState('');
  const [again, setAgain] = useState(0);
  useDrillRefresh(() => {
    setDetail(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    onZoneDetail(zone.id, zone.private).then(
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
  }, [zone.id, zone.private, onZoneDetail, again]);
  const types = useMemo(
    () => [...new Set((detail?.records ?? []).map((r) => r.rtype))].sort(),
    [detail],
  );
  const records = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (detail?.records ?? []).filter(
      (r) =>
        (rtype === '' || r.rtype === rtype) &&
        (q === '' ||
          r.name.toLowerCase().includes(q) ||
          r.values.join(' ').toLowerCase().includes(q)),
    );
  }, [detail, query, rtype]);
  return (
    <section className="disks-panel" aria-label={`Details of ${zone.name}`}>
      <h3>
        {zone.name} {zone.id}
      </h3>
      <table>
        <tbody>
          <Row label="Type" value={zone.private ? 'Private' : 'Public'} />
          <Row label="Records" value={zone.record_count} />
          <Row label="Comment" value={zone.comment} />
          <Row label="Managed by" value={zone.linked_service} />
          {zone.private && <Row label="Associated VPCs" value={detail?.vpcs.join(', ')} />}
        </tbody>
      </table>
      {error !== null && <p role="alert">{error}</p>}
      {detail === null && error === null && <p>Loading records...</p>}
      {detail?.denied.map((d) => (
        <p role="alert" key={d}>
          {d}
        </p>
      ))}
      {detail !== null && detail.records.length > 0 && (
        <>
          <div className="toolbar">
            <label>
              Search records
              <input value={query} onChange={(e) => setQuery(e.target.value)} />
            </label>
            <label>
              Record type
              <select value={rtype} onChange={(e) => setRtype(e.target.value)}>
                <option value="">All types</option>
                {types.map((t) => (
                  <option key={t} value={t}>
                    {t}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="table-wrap">
            <table>
              <thead>
                <tr>
                  <th scope="col">Name</th>
                  <th scope="col">Type</th>
                  <th scope="col">TTL</th>
                  <th scope="col">Values</th>
                  <th scope="col">Alias target</th>
                  <th scope="col">Routing</th>
                  <th scope="col">Set identifier</th>
                </tr>
              </thead>
              <tbody>
                {records.map((r) => (
                  <tr key={`${r.name}-${r.rtype}-${r.set_identifier ?? ''}`}>
                    <td className="mono">{r.name}</td>
                    <td>{r.rtype}</td>
                    <td>{dash(r.ttl)}</td>
                    <td className="mono">{r.values.join('; ')}</td>
                    <td className="mono">{r.alias_target ?? ''}</td>
                    <td>{r.routing ?? ''}</td>
                    <td>{r.set_identifier ?? ''}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {records.length === 0 && <p className="empty">No records match.</p>}
        </>
      )}
      {detail !== null && detail.records.length === 0 && detail.denied.length === 0 && (
        <p className="empty">No records.</p>
      )}
    </section>
  );
}

function Zones({ props }: { props: Props }) {
  const { onZones, onZoneDetail } = props;
  const [data, setData] = useState<DnsZoneListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('private');
  const drill = useDrillPath();
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    onZones().then(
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
  }, [onZones, tick]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.items ?? []).filter(
      (z) =>
        (kind === '' || (kind === 'private') === z.private) &&
        (q === '' || [z.id, z.name, z.comment ?? ''].join(' ').toLowerCase().includes(q)),
    );
  }, [data, query, kind]);
  const chosen = data?.items.find((z) => z.id === drill.path[0]?.key) ?? null;
  const reload = () => {
    setError(null);
    setTick((n) => n + 1);
  };
  return (
    <DrillView
      rootLabel="Hosted zones"
      drill={drill}
      onRefresh={reload}
      levels={[
        <>
          <p>Route 53 is a global service: zones are not tied to the region of the context.</p>
          <div className="toolbar">
            <label>
              Search zones
              <input value={query} onChange={(e) => setQuery(e.target.value)} />
            </label>
            <label>
              Zone type
              <select value={kind} onChange={(e) => setKind(e.target.value)}>
                <option value="private">Private</option>
                <option value="public">Public</option>
                <option value="">All</option>
              </select>
            </label>
          </div>
          {error !== null && <p role="alert">{error}</p>}
          {data?.denied != null && <p role="alert">{data.denied}</p>}
          {data === null && error === null && <p>Loading hosted zones...</p>}
          {data !== null && rows.length === 0 && <p className="empty">No hosted zones found.</p>}
          {rows.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Name</th>
                    <th scope="col">ID</th>
                    <th scope="col">Private</th>
                    <th scope="col">Records</th>
                    <th scope="col">Comment</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((z) => (
                    <tr key={z.id}>
                      <td>
                        <button
                          type="button"
                          onClick={() => drill.enter({ key: z.id, label: z.name })}
                        >
                          {z.name}
                        </button>
                      </td>
                      <td className="id">{z.id}</td>
                      <td>{z.private ? 'Yes' : 'No'}</td>
                      <td>{dash(z.record_count)}</td>
                      <td>{z.comment ?? ''}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>,
        ...(chosen === null
          ? []
          : [<ZoneDetail key={chosen.id} zone={chosen} onZoneDetail={onZoneDetail} />]),
      ]}
    />
  );
}

function Regional({ context, onRegional }: Pick<Props, 'context' | 'onRegional'>) {
  const [data, setData] = useState<DnsRegionalDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    onRegional().then(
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
  }, [onRegional, tick]);
  return (
    <>
      <p>
        Profiles and Resolver are regional: shown for {context?.region ?? 'the context region'}.
      </p>
      <div className="toolbar">
        <button
          type="button"
          onClick={() => {
            setError(null);
            setTick((n) => n + 1);
          }}
        >
          Refresh
        </button>
      </div>
      {error !== null && <p role="alert">{error}</p>}
      {data === null && error === null && <p>Loading...</p>}
      {data !== null && (
        <>
          <h3>Route 53 Profiles</h3>
          {data.profiles_note !== null && <p role="alert">{data.profiles_note}</p>}
          {data.profiles_note === null && data.profiles.length === 0 && (
            <p className="empty">No profiles.</p>
          )}
          {data.profiles.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Profile</th>
                    <th scope="col">ID</th>
                    <th scope="col">Status</th>
                    <th scope="col">Share</th>
                    <th scope="col">Associated VPCs</th>
                    <th scope="col">Associated resources</th>
                  </tr>
                </thead>
                <tbody>
                  {data.profiles.map((p) => (
                    <tr key={p.id}>
                      <td>{p.name}</td>
                      <td className="id">{p.id}</td>
                      <td>{p.status}</td>
                      <td>{p.share_status ?? ''}</td>
                      <td className="mono">{p.vpcs.join(', ')}</td>
                      <td className="mono">{p.resources.join('; ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <h3>Resolver rules</h3>
          {data.rules_note !== null && <p role="alert">{data.rules_note}</p>}
          {data.rules_note === null && data.rules.length === 0 && (
            <p className="empty">No resolver rules.</p>
          )}
          {data.rules.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Name</th>
                    <th scope="col">ID</th>
                    <th scope="col">Domain</th>
                    <th scope="col">Type</th>
                    <th scope="col">Targets</th>
                    <th scope="col">Endpoint</th>
                    <th scope="col">Owner</th>
                    <th scope="col">Share</th>
                    <th scope="col">Associated VPCs</th>
                  </tr>
                </thead>
                <tbody>
                  {data.rules.map((r) => (
                    <tr key={r.id}>
                      <td>{r.name ?? ''}</td>
                      <td className="id">{r.id}</td>
                      <td className="mono">{r.domain}</td>
                      <td>{r.rule_type}</td>
                      <td className="mono">{r.targets.join(', ')}</td>
                      <td className="id">{r.endpoint_id ?? ''}</td>
                      <td>{r.owner_id ?? ''}</td>
                      <td>{r.share_status ?? ''}</td>
                      <td className="mono">{r.vpcs.join(', ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <h3>Resolver endpoints</h3>
          {data.endpoints_note !== null && <p role="alert">{data.endpoints_note}</p>}
          {data.endpoints_note === null && data.endpoints.length === 0 && (
            <p className="empty">No resolver endpoints.</p>
          )}
          {data.endpoints.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Name</th>
                    <th scope="col">ID</th>
                    <th scope="col">Direction</th>
                    <th scope="col">Status</th>
                    <th scope="col">VPC</th>
                    <th scope="col">IP addresses</th>
                  </tr>
                </thead>
                <tbody>
                  {data.endpoints.map((e) => (
                    <tr key={e.id}>
                      <td>{e.name ?? ''}</td>
                      <td className="id">{e.id}</td>
                      <td>{e.direction}</td>
                      <td>{e.status}</td>
                      <td className="id">{e.vpc_id ?? ''}</td>
                      <td className="mono">{e.ips.join(', ')}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </>
  );
}

/** Route 53 zones and records (global) and Profiles and Resolver (regional) (M12). Read-only.
 * Every value came from AWS and is rendered as text. The screen is keyed by context generation,
 * so a switch clears it. */
export type NetworkPart = 'route53' | 'cloudfront' | 'acm';
const NETWORK_TITLES: Record<NetworkPart, string> = {
  route53: 'Route 53',
  cloudfront: 'CloudFront',
  acm: 'Certificate Manager (ACM)',
};
export function Network({
  context,
  onZones,
  onZoneDetail,
  onRegional,
  edge,
  part = 'route53',
}: Props & { part?: NetworkPart }) {
  const [view, setView] = useState<'zones' | 'resolver'>('zones');
  const title = NETWORK_TITLES[part];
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
      {part === 'route53' && (
        <>
          <div className="toolbar" role="group" aria-label="Route 53 part">
            <button type="button" aria-pressed={view === 'zones'} onClick={() => setView('zones')}>
              Hosted zones
            </button>
            <button
              type="button"
              aria-pressed={view === 'resolver'}
              onClick={() => setView('resolver')}
            >
              Profiles and Resolver
            </button>
          </div>
          {view === 'zones' && <Zones props={{ context, onZones, onZoneDetail, onRegional }} />}
          {view === 'resolver' && <Regional context={context} onRegional={onRegional} />}
        </>
      )}
      {part === 'cloudfront' && edge !== undefined && <CloudFront api={edge} />}
      {part === 'acm' && edge !== undefined && <Certificates api={edge} region={context.region} />}
    </section>
  );
}
