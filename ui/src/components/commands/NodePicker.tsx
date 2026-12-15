import { useMemo, useState } from 'react';
import type { FleetDto } from '../../generated/FleetDto';
import type { NodeDto } from '../../generated/NodeDto';

/** Text a picker shows and searches: the Name tag next to the ID. */
export const nodeLabel = (n: Pick<NodeDto, 'id' | 'name'>) =>
  n.name !== null && n.name !== '' ? `${n.name} (${n.id})` : n.id;

/** The name of a node from the loaded fleet, or null when the fleet is not loaded or has none. */
export function nodeName(fleet: FleetDto | null, id: string): string | null {
  const n = fleet?.rows.find((r) => r.id === id);
  return n?.name != null && n.name !== '' ? n.name : null;
}

interface Props {
  fleet: FleetDto | null;
  selected: string[];
  onChange: (ids: string[]) => void;
  /** A reason the node cannot be chosen, or null. */
  unavailable: (n: NodeDto) => string | null;
  legend: string;
}
/** Checkbox list of managed nodes. Every row shows the Name tag next to the ID, and the filter
 * finds a node by name or ID. Names came from AWS and are rendered as text. */
export function NodePicker({ fleet, selected, onChange, unavailable, legend }: Props) {
  const [filter, setFilter] = useState('');
  const rows = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return (fleet?.rows ?? []).filter(
      (r) =>
        r.managed &&
        (f === '' || r.id.toLowerCase().includes(f) || (r.name ?? '').toLowerCase().includes(f)),
    );
  }, [fleet, filter]);
  return (
    <>
      <legend>{legend}</legend>
      {fleet === null ? (
        <p className="empty">Load the fleet first (Fleet screen).</p>
      ) : (
        <>
          <label>
            Filter nodes
            <input value={filter} onChange={(e) => setFilter(e.target.value)} />
          </label>
          <ul className="target-list" aria-label="Nodes">
            {rows.map((r) => {
              const why = unavailable(r);
              return (
                <li key={r.id}>
                  <label className="inline">
                    <input
                      type="checkbox"
                      aria-label={`Target ${r.id}`}
                      checked={selected.includes(r.id)}
                      disabled={why !== null}
                      onChange={(e) =>
                        onChange(
                          e.target.checked
                            ? [...selected, r.id]
                            : selected.filter((x) => x !== r.id),
                        )
                      }
                    />
                    <span className="mono">{r.id}</span>
                    <span>{r.name ?? ''}</span>
                    <span>{r.platform ?? ''}</span>
                    {why !== null && <span className="note">{why}</span>}
                  </label>
                </li>
              );
            })}
          </ul>
        </>
      )}
      <p className="count">{selected.length} selected</p>
    </>
  );
}

const INSTANCE_ID = /\b(?:i-[0-9a-f]{8}(?:[0-9a-f]{9})?|mi-[0-9a-f]{17})\b/g;
/** Instance IDs found in a text, in order, without repeats. */
export function instanceIds(text: string): string[] {
  return [...new Set(text.match(INSTANCE_ID) ?? [])];
}
/** `name (id)` for every instance ID in `text` that the loaded fleet names. Nothing is shown when
 * the fleet is not loaded or no ID has a name, so the ID alone stays as it is. */
export function InstanceNames({ fleet, text }: { fleet: FleetDto | null; text: string }) {
  const named = instanceIds(text)
    .map((id) => ({ id, name: nodeName(fleet, id) }))
    .filter((x): x is { id: string; name: string } => x.name !== null);
  if (named.length === 0) return null;
  return (
    <ul className="instance-names" aria-label="Instance names">
      {named.map((x) => (
        <li key={x.id}>{`${x.name} (${x.id})`}</li>
      ))}
    </ul>
  );
}
