import { useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../../api';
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

/** The screens that report their picker to the Log panel. */
export type PickerScreen = 'commands' | 'patch' | 'connectivity' | 'automation';
/** Why a fleet row cannot be a target whatever the screen: not an SSM managed node, or its SSM
 * state is unknown because the listing was refused. Null when the screen's own rule applies. */
export function baseReason(n: NodeDto): string | null {
  if (n.managed) return null;
  if (n.readiness === 'Unknown')
    return 'SSM status unknown (ssm:DescribeInstanceInformation was refused)';
  return 'not managed by SSM';
}
/** Counts the Log panel line carries: rows, managed rows, rows the screen lets you pick. */
export function pickerCounts(
  fleet: FleetDto | null,
  unavailable: (n: NodeDto) => string | null,
): { total: number; managed: number; selectable: number } {
  const rows = fleet?.rows ?? [];
  return {
    total: rows.length,
    managed: rows.filter((r) => r.managed).length,
    selectable: rows.filter((r) => baseReason(r) === null && unavailable(r) === null).length,
  };
}
/** One Log panel line per fleet a picker shows. Fixed words and numbers only. */
export function useLogPicker(
  screen: PickerScreen,
  fleet: FleetDto | null,
  unavailable: (n: NodeDto) => string | null,
) {
  const rule = useRef(unavailable);
  useEffect(() => {
    rule.current = unavailable;
  });
  useEffect(() => {
    const c = pickerCounts(fleet, rule.current);
    // Best effort: the log line never blocks or breaks the picker.
    Promise.resolve()
      .then(() =>
        api.logPicker(
          screen,
          fleet === null ? 'empty' : 'fleet-store',
          c.total,
          c.managed,
          c.selectable,
        ),
      )
      .catch(() => undefined);
  }, [screen, fleet]);
}
interface Props {
  screen: PickerScreen;
  fleet: FleetDto | null;
  selected: string[];
  onChange: (ids: string[]) => void;
  /** A reason the node cannot be chosen on this screen, or null. */
  unavailable: (n: NodeDto) => string | null;
  legend: string;
}
/** Checkbox list of every node of the loaded fleet: name, ID, platform and ping status. A node
 * that cannot be chosen stays in the list, disabled, with the reason next to it. The filter finds
 * a node by name or ID. Names came from AWS and are rendered as text. */
export function NodePicker({ screen, fleet, selected, onChange, unavailable, legend }: Props) {
  const [filter, setFilter] = useState('');
  useLogPicker(screen, fleet, unavailable);
  const all = useMemo(() => fleet?.rows ?? [], [fleet]);
  const rows = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return all.filter(
      (r) => f === '' || r.id.toLowerCase().includes(f) || (r.name ?? '').toLowerCase().includes(f),
    );
  }, [all, filter]);
  const counts = pickerCounts(fleet, unavailable);
  return (
    <>
      <legend>{legend}</legend>
      {fleet === null ? (
        <p className="empty">Loading the fleet of this context…</p>
      ) : (
        <>
          <label>
            Filter nodes
            <input value={filter} onChange={(e) => setFilter(e.target.value)} />
          </label>
          <p className="note">
            {counts.total} nodes, {counts.selectable} selectable
          </p>
          {all.length === 0 && (
            <p className="empty">The fleet of this context has no nodes. Refresh it in Fleet.</p>
          )}
          {all.length > 0 && counts.managed === 0 && (
            <p role="note" className="warnbox">
              No node is listed as managed by SSM. Run Command needs nodes that SSM reports as
              Online. Check the SSM agent, the instance profile and that this identity may call
              ssm:DescribeInstanceInformation.
            </p>
          )}
          <ul className="target-list" aria-label="Nodes">
            {rows.map((r) => {
              const why = baseReason(r) ?? unavailable(r);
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
                    <span>{r.name ?? ''}</span>
                    <span className="mono">{r.id}</span>
                    <span>{r.platform ?? ''}</span>
                    <span>{r.readiness === 'Ready' ? 'Online' : r.readiness}</span>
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
