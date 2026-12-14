import { FitAddon } from '@xterm/addon-fit';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { useEffect, useRef, useState } from 'react';
import { api, toAppError } from '../api';
import type { AppErrorDto } from '../generated/AppErrorDto';
import type { RunDto } from '../generated/RunDto';
import { subscribeTerminal } from '../terminalBus';
import { runState, StateChip } from './StateChip';

/** Terminal options. Links and clipboard writes from the remote side stay off (docs/11 section 3):
 * no link handler, no web-links addon, no clipboard addon (OSC 52 is ignored), no proposed API. */
export const TERMINAL_OPTIONS = {
  allowProposedApi: false,
  linkHandler: null,
  cursorBlink: true,
  scrollback: 5000,
  convertEol: false,
} as const;

function isFinished(state: string): boolean {
  return state === 'Ended' || state.startsWith('Failed');
}
function TerminalView({ runId, onError }: { runId: string; onError: (e: AppErrorDto) => void }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = host.current;
    if (el === null) return;
    const term = new Terminal({ ...TERMINAL_OPTIONS });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    try {
      fit.fit();
    } catch {
      // No layout yet (hidden tab): the next resize fits it.
    }
    const input = term.onData((d) => {
      api.terminalInput(runId, d).catch((e: unknown) => onError(toAppError(e)));
    });
    const size = term.onResize(({ rows, cols }) => {
      api.terminalResize(runId, rows, cols).catch((e: unknown) => onError(toAppError(e)));
    });
    const off = subscribeTerminal(runId, (bytes) => term.write(bytes));
    return () => {
      off();
      input.dispose();
      size.dispose();
      term.dispose();
    };
  }, [runId, onError]);
  return <div className="terminal" ref={host} data-testid={`terminal-${runId}`} />;
}

interface Props {
  runs: RunDto[];
  activeRun: string | null;
  onActivate: (runId: string) => void;
  onStop: (runId: string) => void;
  onError: (e: AppErrorDto) => void;
}

export function Terminals({ runs, activeRun, onActivate, onStop, onError }: Props) {
  // A closed tab is hidden once its run is finished. The run stays in the backend registry and
  // the audit log.
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set());
  const sessions = runs.filter(
    (r) => r.kind === 'session' && !(closed.has(r.run_id) && isFinished(r.state)),
  );
  const close = (r: RunDto) => {
    setClosed((c) => new Set([...c, r.run_id]));
    if (!isFinished(r.state)) onStop(r.run_id);
  };
  const active = sessions.find((r) => r.run_id === activeRun) ?? sessions[0];
  return (
    <section aria-label="Sessions">
      <div className="screen-head">
        <h2>Sessions</h2>
      </div>
      {sessions.length === 0 && (
        <p className="empty">No sessions. Select nodes in the fleet and open a session.</p>
      )}
      {sessions.length > 0 && (
        <div className="sessions-layout">
          <div className="sessions-list">
            <table>
              <thead>
                <tr>
                  <th scope="col">Node</th>
                  <th scope="col">State</th>
                </tr>
              </thead>
              <tbody>
                {sessions.map((r) => (
                  <tr
                    key={r.run_id}
                    className={r.run_id === active?.run_id ? 'selected' : undefined}
                  >
                    <td className="id">
                      {r.node_id}
                      <span className="sub">
                        {r.account_id} · {r.region}
                      </span>
                      <button type="button" className="row-stop" onClick={() => close(r)}>
                        Stop {r.node_id}
                      </button>
                    </td>
                    <td>
                      <StateChip state={runState(r.state)}>{r.state}</StateChip>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <div className="sessions-main">
            <div role="tablist" className="tabstrip">
              {sessions.map((r) => (
                <span key={r.run_id} className="tab-wrap">
                  <button
                    role="tab"
                    type="button"
                    aria-selected={r.run_id === active?.run_id}
                    onClick={() => onActivate(r.run_id)}
                  >
                    {r.node_id} ({r.state})
                  </button>
                  <button
                    type="button"
                    className="tab-close"
                    aria-label={`Close session ${r.node_id}`}
                    onClick={() => close(r)}
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
            {active !== undefined && (
              <div className="term-header">
                {active.node_id} · {active.account_id} · {active.region} · {active.state}
              </div>
            )}
            {active !== undefined && (
              <TerminalView key={active.run_id} runId={active.run_id} onError={onError} />
            )}
          </div>
        </div>
      )}
    </section>
  );
}
