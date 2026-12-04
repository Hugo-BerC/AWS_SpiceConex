import { useMemo, useState } from 'react';
import type { FleetDto } from '../generated/FleetDto';

interface Props {
  fleet: FleetDto | null;
  selection: string[];
  blockedReason: string | null;
  onSelect: (ids: string[]) => void;
  onLoad: (refresh: boolean) => void;
  onOpenSessions: () => void;
}

/** Every string here came from AWS. React renders it as text, never as markup. */
export function Fleet({
  fleet,
  selection,
  blockedReason,
  onSelect,
  onLoad,
  onOpenSessions,
}: Props) {
  const [query, setQuery] = useState('');
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    const all = fleet?.rows ?? [];
    if (q === '') return all;
    return all.filter(
      (r) =>
        r.id.toLowerCase().includes(q) ||
        (r.name ?? '').toLowerCase().includes(q) ||
        Object.entries(r.tags).some(([k, v]) => `${k}=${v}`.toLowerCase().includes(q)),
    );
  }, [fleet, query]);
  const toggle = (id: string) =>
    onSelect(selection.includes(id) ? selection.filter((s) => s !== id) : [...selection, id]);
  return (
    <section aria-label="Fleet">
      <h2>Fleet</h2>
      <div className="toolbar">
        <button type="button" onClick={() => onLoad(true)}>
          Load fleet
        </button>
        <label>
          Search
          <input value={query} onChange={(e) => setQuery(e.target.value)} />
        </label>
        <button
          type="button"
          disabled={selection.length === 0 || blockedReason !== null}
          title={blockedReason ?? undefined}
          onClick={onOpenSessions}
        >
          Open {selection.length} session{selection.length === 1 ? '' : 's'}
        </button>
        {blockedReason !== null && <span role="note">{blockedReason}</span>}
      </div>
      {fleet?.warnings.map((w) => (
        <p key={w.action} role="alert">
          Could not read {w.action}: {w.message}
        </p>
      ))}
      {fleet !== null && (
        <p>
          {fleet.rows.length} nodes, {fleet.ssm_calls} SSM calls
        </p>
      )}
      <table>
        <thead>
          <tr>
            <th scope="col">Select</th>
            <th scope="col">Name</th>
            <th scope="col">ID</th>
            <th scope="col">Readiness</th>
            <th scope="col">Platform</th>
            <th scope="col">IP</th>
            <th scope="col">Tags</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.id}>
              <td>
                <input
                  type="checkbox"
                  aria-label={`Select ${r.id}`}
                  checked={selection.includes(r.id)}
                  onChange={() => toggle(r.id)}
                />
              </td>
              <td>{r.name ?? ''}</td>
              <td>{r.id}</td>
              <td>
                {r.readiness}
                {r.not_ready_cause !== null && `: ${r.not_ready_cause}`}
                {!r.managed && ' (not managed)'}
              </td>
              <td>{r.platform ?? ''}</td>
              <td>{r.ip_address ?? ''}</td>
              <td>
                {Object.entries(r.tags).map(([k, v]) => (
                  <span key={k} className="tag">
                    {k}={v}{' '}
                  </span>
                ))}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
