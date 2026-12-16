import { useEffect, useMemo, useState } from 'react';
import { DrillView, useDrillPath, useDrillRefresh } from './DrillView';
import type { CertificateDto } from '../generated/CertificateDto';
import type { CertificateListDto } from '../generated/CertificateListDto';
import type { DistributionDto } from '../generated/DistributionDto';
import type { DistributionListDto } from '../generated/DistributionListDto';
import { WithMetrics } from './MetricsPanel';
import { CopyButton, errorText } from './InstanceDetail';

/** Read-only calls of the CloudFront and ACM lists. */
export interface EdgeApi {
  distributions: () => Promise<DistributionListDto>;
  certificates: (includeUsEast1: boolean) => Promise<CertificateListDto>;
  certificate: (region: string, arn: string) => Promise<CertificateDto>;
}

const dash = (v: string | number | boolean | null | undefined) =>
  v === null || v === undefined ? '' : typeof v === 'boolean' ? (v ? 'Yes' : 'No') : String(v);

function Row({
  label,
  value,
}: {
  label: string;
  value: string | number | boolean | null | undefined;
}) {
  return (
    <tr>
      <th scope="row">{label}</th>
      <td className="mono">{dash(value)}</td>
    </tr>
  );
}

/** A distribution that is switched off or still deploying. */
export const distributionProblem = (d: DistributionDto) => !d.enabled || d.status !== 'Deployed';

function DistributionDetail({ d }: { d: DistributionDto }) {
  return (
    <section className="disks-panel" aria-label={`Details of ${d.id}`}>
      <h3>
        {d.domain_name} <span className="id">{d.id}</span>{' '}
        <CopyButton text={d.id} label="distribution ID" />
      </h3>
      <table>
        <tbody>
          <Row label="Status" value={d.status} />
          <Row label="Enabled" value={d.enabled} />
          <Row label="Aliases (CNAMEs)" value={d.aliases.join(', ')} />
          <Row label="Viewer protocol policy" value={d.viewer_protocol_policy} />
          <Row label="Price class" value={d.price_class} />
          <Row label="WAF web ACL" value={d.web_acl_id} />
          <Row label="Certificate" value={d.certificate} />
          <Row label="HTTP version" value={d.http_version} />
          <Row label="Last modified" value={d.last_modified} />
          <Row label="Comment" value={d.comment} />
          <Row label="ARN" value={d.arn} />
        </tbody>
      </table>
      <h4>Origins</h4>
      {d.origins.length === 0 ? (
        <p className="empty">No origins.</p>
      ) : (
        <ul>
          {d.origins.map((o) => (
            <li key={o.domain}>
              {o.domain} ({o.kind})
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function CloudFront({ api }: { api: EdgeApi }) {
  const [data, setData] = useState<DistributionListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const [problemsOnly, setProblemsOnly] = useState(false);
  const drill = useDrillPath();
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    api.distributions().then(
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
  }, [api, tick]);
  const statuses = useMemo(
    () => [...new Set((data?.items ?? []).map((d) => d.status))].sort(),
    [data],
  );
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.items ?? []).filter(
      (d) =>
        (status === '' || d.status === status) &&
        (!problemsOnly || distributionProblem(d)) &&
        (q === '' ||
          [d.id, d.domain_name, d.aliases.join(' '), d.origins.map((o) => o.domain).join(' ')]
            .join(' ')
            .toLowerCase()
            .includes(q)),
    );
  }, [data, query, status, problemsOnly]);
  const chosen = data?.items.find((d) => d.id === drill.path[0]?.key) ?? null;
  const reload = () => {
    setError(null);
    setTick((n) => n + 1);
  };
  return (
    <DrillView
      rootLabel="Distributions"
      drill={drill}
      onRefresh={reload}
      levels={[
        <>
          <p>
            CloudFront is a global service: distributions are not tied to the region of the context.
          </p>
          <div className="toolbar">
            <label>
              Search distributions
              <input value={query} onChange={(e) => setQuery(e.target.value)} />
            </label>
            <label>
              Status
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
              Problems only (disabled or not deployed)
            </label>
          </div>
          {error !== null && <p role="alert">{error}</p>}
          {data?.denied != null && <p role="alert">{data.denied}</p>}
          {data === null && error === null && <p>Loading distributions...</p>}
          {data !== null && data.denied === null && rows.length === 0 && (
            <p className="empty">No distributions found.</p>
          )}
          {rows.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Distribution</th>
                    <th scope="col">Domain name</th>
                    <th scope="col">Aliases</th>
                    <th scope="col">Status</th>
                    <th scope="col">Enabled</th>
                    <th scope="col">Origins</th>
                    <th scope="col">Viewer policy</th>
                    <th scope="col">Price class</th>
                    <th scope="col">WAF</th>
                    <th scope="col">Certificate</th>
                    <th scope="col">HTTP</th>
                    <th scope="col">Last modified</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((d) => (
                    <tr key={d.id}>
                      <td className="id">
                        <button
                          type="button"
                          onClick={() => drill.enter({ key: d.id, label: d.id })}
                        >
                          {d.id}
                        </button>
                      </td>
                      <td className="mono">{d.domain_name}</td>
                      <td className="mono">{d.aliases.join(', ')}</td>
                      <td>{d.status}</td>
                      <td className={d.enabled ? undefined : 'dist-disabled'}>{dash(d.enabled)}</td>
                      <td className="mono">
                        {d.origins.map((o) => `${o.domain} (${o.kind})`).join(', ')}
                      </td>
                      <td>{dash(d.viewer_protocol_policy)}</td>
                      <td>{dash(d.price_class)}</td>
                      <td className="mono">{dash(d.web_acl_id)}</td>
                      <td className="mono">{d.certificate}</td>
                      <td>{dash(d.http_version)}</td>
                      <td>{dash(d.last_modified)}</td>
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
                target={{ kind: 'cloudfront', id: chosen.id, id2: null, region: null }}
              >
                <DistributionDetail d={chosen} />
              </WithMetrics>,
            ]),
      ]}
    />
  );
}

const daysText = (c: CertificateDto) =>
  c.days_left === null
    ? ''
    : c.days_left < 0
      ? `expired ${-c.days_left} days ago`
      : `${c.days_left} days`;

function CertDetail({ c, api }: { c: CertificateDto; api: EdgeApi }) {
  const [full, setFull] = useState<CertificateDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [again, setAgain] = useState(0);
  useDrillRefresh(() => {
    setFull(null);
    setError(null);
    setAgain((n) => n + 1);
  });
  useEffect(() => {
    let alive = true;
    api.certificate(c.region, c.arn).then(
      (d) => {
        if (alive) setFull(d);
      },
      (e: unknown) => {
        if (alive) setError(errorText(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [api, c.region, c.arn, again]);
  const x = full ?? c;
  return (
    <section className="disks-panel" aria-label={`Details of ${c.domain}`}>
      <h3>
        {x.domain} <CopyButton text={x.arn} label="certificate ARN" />
      </h3>
      {error !== null && <p role="alert">{error}</p>}
      {full === null && error === null && <p>Loading certificate...</p>}
      <table>
        <tbody>
          <Row label="ARN" value={x.arn} />
          <Row label="Region" value={x.region} />
          <Row label="Status" value={x.status} />
          <Row label="Failure reason" value={x.failure_reason} />
          <Row label="Type" value={x.cert_type} />
          <Row label="Key algorithm" value={x.key_algorithm} />
          <Row label="Names (SANs)" value={x.sans.join(', ')} />
          <Row label="Issued" value={x.issued_at} />
          <Row label="Expires" value={x.not_after} />
          <Row label="Days left" value={daysText(x)} />
          <Row label="Renewal eligibility" value={x.renewal_eligibility} />
          <Row label="Renewal status" value={x.renewal_status} />
        </tbody>
      </table>
      <h4>In use by</h4>
      {x.in_use_by.length === 0 ? (
        <p className="empty">{x.in_use && full === null ? 'Loading...' : 'Not in use.'}</p>
      ) : (
        <ul>
          {x.in_use_by.map((u) => (
            <li key={u} className="mono">
              {u}
            </li>
          ))}
        </ul>
      )}
      <h4>Domain validation</h4>
      {x.validations.length === 0 ? (
        <p className="empty">No validation entries.</p>
      ) : (
        <table>
          <thead>
            <tr>
              <th scope="col">Domain</th>
              <th scope="col">Method</th>
              <th scope="col">Status</th>
            </tr>
          </thead>
          <tbody>
            {x.validations.map((v) => (
              <tr key={v.domain}>
                <td className="mono">{v.domain}</td>
                <td>{dash(v.method)}</td>
                <td>{dash(v.status)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

export function Certificates({ api, region }: { api: EdgeApi; region: string }) {
  const [both, setBoth] = useState(false);
  const [data, setData] = useState<CertificateListDto | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const [problemsOnly, setProblemsOnly] = useState(false);
  const drill = useDrillPath();
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let alive = true;
    api.certificates(both).then(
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
  }, [api, both, tick]);
  const statuses = useMemo(
    () => [...new Set((data?.items ?? []).map((c) => c.status))].sort(),
    [data],
  );
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.items ?? []).filter(
      (c) =>
        (status === '' || c.status === status) &&
        (!problemsOnly || c.problem || c.validation_problem) &&
        (q === '' || [c.domain, c.sans.join(' '), c.arn].join(' ').toLowerCase().includes(q)),
    );
  }, [data, query, status, problemsOnly]);
  const chosen = data?.items.find((c) => c.arn === drill.path[0]?.key) ?? null;
  const reload = () => {
    setError(null);
    setTick((n) => n + 1);
  };
  return (
    <DrillView
      rootLabel="Certificates"
      drill={drill}
      onRefresh={reload}
      levels={[
        <>
          <p>
            ACM certificates are regional: shown for {region}. CloudFront uses certificates from
            us-east-1.
          </p>
          <div className="toolbar">
            <label>
              Search certificates
              <input value={query} onChange={(e) => setQuery(e.target.value)} />
            </label>
            <label>
              Status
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
              Problems only (expiring within 30 days, pending or failed)
            </label>
            <label>
              <input type="checkbox" checked={both} onChange={(e) => setBoth(e.target.checked)} />
              Also show us-east-1 (CloudFront)
            </label>
          </div>
          {error !== null && <p role="alert">{error}</p>}
          {data?.notes.map((n) => (
            <p role="alert" key={n}>
              {n}
            </p>
          ))}
          {data === null && error === null && <p>Loading certificates...</p>}
          {data !== null && data.notes.length === 0 && rows.length === 0 && (
            <p className="empty">No certificates found.</p>
          )}
          {rows.length > 0 && (
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th scope="col">Domain</th>
                    <th scope="col">Region</th>
                    <th scope="col">Status</th>
                    <th scope="col">Type</th>
                    <th scope="col">Key</th>
                    <th scope="col">In use</th>
                    <th scope="col">Expires</th>
                    <th scope="col">Renewal</th>
                    <th scope="col">Attention</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((c) => (
                    <tr key={c.arn}>
                      <td>
                        <button
                          type="button"
                          onClick={() => drill.enter({ key: c.arn, label: c.domain })}
                        >
                          {c.domain}
                        </button>
                      </td>
                      <td>{c.region}</td>
                      <td>{c.status}</td>
                      <td>{c.cert_type}</td>
                      <td>{dash(c.key_algorithm)}</td>
                      <td>{dash(c.in_use)}</td>
                      <td>
                        {dash(c.not_after)} {daysText(c) !== '' && <>({daysText(c)})</>}
                      </td>
                      <td>
                        {[c.renewal_eligibility, c.renewal_status].filter(Boolean).join(' / ')}
                      </td>
                      <td
                        className={c.problem || c.validation_problem ? 'cert-problem' : undefined}
                      >
                        {c.days_left !== null && c.days_left <= 30 && c.status === 'ISSUED'
                          ? 'Expires soon'
                          : c.problem || c.validation_problem
                            ? 'Needs attention'
                            : ''}
                      </td>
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
                key={chosen.arn}
                name={chosen.domain}
                target={{ kind: 'acm', id: chosen.arn, id2: null, region: chosen.region }}
              >
                <CertDetail c={chosen} api={api} />
              </WithMetrics>,
            ]),
      ]}
    />
  );
}
