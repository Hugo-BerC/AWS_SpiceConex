import { useEffect, useRef, useState } from 'react';
import { api, toAppError } from '../../api';
import type { CommandRunDto } from '../../generated/CommandRunDto';
import type { ConnectivityResultDto } from '../../generated/ConnectivityResultDto';
import type { ConnectivityRowDto } from '../../generated/ConnectivityRowDto';
import { StateChip, type ChipState } from '../StateChip';

interface Props {
  run: CommandRunDto;
  rows: ConnectivityRowDto[] | null;
  announce: (text: string) => void;
}

const KIND_CHIP: Record<string, ChipState> = {
  OK: 'ready',
  REFUSED: 'not-ready',
  TIMEOUT: 'not-ready',
  UNREACHABLE: 'failed',
  UNKNOWN: 'unknown',
  NO_RESULT: 'unknown',
};

const KIND_ORDER = ['OK', 'REFUSED', 'TIMEOUT', 'UNREACHABLE', 'UNKNOWN', 'NO_RESULT'];
const KIND_WORD: Record<string, string> = {
  OK: 'OK',
  REFUSED: 'refused',
  TIMEOUT: 'timeout',
  UNREACHABLE: 'unreachable',
  UNKNOWN: 'unknown',
  NO_RESULT: 'no result',
};

type Entry = { result: ConnectivityResultDto } | { failed: string };

/** The sentence of the live region: counts per kind, non-zero kinds only. */
export function summary(results: ConnectivityResultDto[]): string {
  const counts = new Map<string, number>();
  for (const r of results)
    for (const c of r.results) counts.set(c.kind, (counts.get(c.kind) ?? 0) + 1);
  const parts = KIND_ORDER.filter((k) => (counts.get(k) ?? 0) > 0).map(
    (k) => `${counts.get(k) ?? 0} ${KIND_WORD[k] ?? k}`,
  );
  return `Results ready: ${parts.join(', ')}`;
}

/** Results of a connectivity run (spec connectivity-preset 6.3 and 6.5). One request per finished
 * node, made by the node's own row. Everything the node reported is a text child: the cells carry
 * the kind as a word, the raw output sits in a collapsed section as text. */
export function ConnectivityResults({ run, rows, announce }: Props) {
  const [entries, setEntries] = useState<Record<string, Entry>>({});
  const asked = useRef(new Set<string>());
  const announced = useRef(false);
  useEffect(() => {
    for (const n of run.nodes) {
      if (!n.terminal || n.not_visible_yet || asked.current.has(n.id)) continue;
      asked.current.add(n.id);
      api.getConnectivityResult(run.run_id, n.id).then(
        (result) => setEntries((e) => ({ ...e, [n.id]: { result } })),
        (err: unknown) =>
          setEntries((e) => ({ ...e, [n.id]: { failed: toAppError(err).user_message } })),
      );
    }
  }, [run]);
  const nodes = run.nodes;
  const done = nodes.length > 0 && nodes.every((n) => entries[n.id] !== undefined);
  useEffect(() => {
    if (!done || announced.current) return;
    announced.current = true;
    const ok = nodes.flatMap((n) => {
      const e = entries[n.id];
      return e !== undefined && 'result' in e ? [e.result] : [];
    });
    if (ok.length > 0) announce(summary(ok));
  }, [done, nodes, entries, announce]);
  const first = nodes.map((n) => entries[n.id]).find((e) => e !== undefined && 'result' in e);
  const rowCount =
    rows?.length ?? (first !== undefined && 'result' in first ? first.result.results.length : 0);
  if (nodes.length === 0) return null;
  const label = (i: number) => {
    const r = rows?.[i];
    return r === undefined ? `Check ${i + 1}` : `${r.host}:${r.port}`;
  };
  return (
    <section className="conn-results" aria-label="Connectivity results">
      <h4>Connectivity results</h4>
      <div className="table-wrap">
        <table>
          <caption>Connectivity results, reported by the node</caption>
          <thead>
            <tr>
              <th scope="col">Check</th>
              {nodes.map((n) => {
                const e = entries[n.id];
                return (
                  <th scope="col" key={n.id}>
                    <span>{n.name ?? n.id}</span> <code>{n.id}</code>
                    <br />
                    <span className="note">
                      {n.not_visible_yet ? 'not visible yet' : n.status}
                      {e !== undefined && 'result' in e && e.result.tool_missing
                        ? ', tool missing'
                        : ''}
                    </span>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {Array.from({ length: rowCount }, (_, i) => (
              <tr key={i}>
                <th scope="row" className="mono">
                  {label(i)}
                </th>
                {nodes.map((n) => {
                  const e = entries[n.id];
                  if (e === undefined)
                    return <td key={n.id}>{n.terminal ? 'loading' : 'running'}</td>;
                  if ('failed' in e) return <td key={n.id}>not available</td>;
                  const cell = e.result.results[i];
                  if (cell === undefined) return <td key={n.id}>NO_RESULT</td>;
                  return (
                    <td key={n.id}>
                      <StateChip state={KIND_CHIP[cell.kind] ?? 'unknown'}>{cell.kind}</StateChip>
                      {cell.detail !== null && <span className="note"> {cell.detail}</span>}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {nodes.map((n) => {
        const e = entries[n.id];
        if (e === undefined) return null;
        if ('failed' in e) {
          return (
            <p key={n.id} role="note">
              Results of <code>{n.id}</code> could not be read: {e.failed}
            </p>
          );
        }
        const r = e.result;
        return (
          <div key={n.id} className="conn-node">
            {r.tool_missing && (
              <p className="warnbox" role="note">
                <code>{r.node_id}</code>: {r.tool_missing_text}
              </p>
            )}
            {r.truncated && (
              <p role="note">
                <code>{r.node_id}</code>: output may be longer than the 24,000 characters shown.
              </p>
            )}
            <details>
              <summary>Raw output of {n.name ?? r.node_id}</summary>
              <h5>stdout</h5>
              <pre className="output-box" tabIndex={0} aria-label={`stdout of ${r.node_id}`}>
                {r.raw_stdout}
              </pre>
              <h5>stderr</h5>
              <pre className="output-box" tabIndex={0} aria-label={`stderr of ${r.node_id}`}>
                {r.raw_stderr}
              </pre>
            </details>
          </div>
        );
      })}
      {first !== undefined && 'result' in first && (
        <dl className="conn-legend">
          {first.result.results.length > 0 &&
            KIND_ORDER.map((k) => {
              const cell = nodes
                .map((n) => entries[n.id])
                .flatMap((x) => (x !== undefined && 'result' in x ? x.result.results : []))
                .find((c) => c.kind === k);
              return cell === undefined ? null : (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{cell.meaning}</dd>
                </div>
              );
            })}
        </dl>
      )}
      <p className="note">
        {first !== undefined && 'result' in first
          ? first.result.reported_by_node_text
          : 'Reported by the node'}
        . A result says what the node saw at that moment.
      </p>
    </section>
  );
}
