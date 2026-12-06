import { FitAddon } from '@xterm/addon-fit';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { useEffect, useRef } from 'react';
import { api, toAppError } from '../api';
import type { AppErrorDto } from '../generated/AppErrorDto';
import type { RunDto } from '../generated/RunDto';
import { subscribeTerminal } from '../terminalBus';

/** Terminal options. Links and clipboard writes from the remote side stay off (docs/11 section 3):
 * no link handler, no web-links addon, no clipboard addon (OSC 52 is ignored), no proposed API. */
export const TERMINAL_OPTIONS = {
  allowProposedApi: false,
  linkHandler: null,
  cursorBlink: true,
  scrollback: 5000,
  convertEol: false,
} as const;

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
  const sessions = runs.filter((r) => r.kind === 'session');
  const active = sessions.find((r) => r.run_id === activeRun) ?? sessions[0];
  return (
    <section aria-label="Sessions">
      <h2>Sessions</h2>
      {sessions.length === 0 && <p>No sessions. Select nodes in the fleet and open a session.</p>}
      <div role="tablist">
        {sessions.map((r) => (
          <button
            key={r.run_id}
            role="tab"
            type="button"
            aria-selected={r.run_id === active?.run_id}
            onClick={() => onActivate(r.run_id)}
          >
            {r.node_id} ({r.state})
          </button>
        ))}
      </div>
      <table>
        <thead>
          <tr>
            <th scope="col">Node</th>
            <th scope="col">State</th>
            <th scope="col">Account</th>
            <th scope="col">Region</th>
            <th scope="col">Stop</th>
          </tr>
        </thead>
        <tbody>
          {sessions.map((r) => (
            <tr key={r.run_id}>
              <td>{r.node_id}</td>
              <td>{r.state}</td>
              <td>{r.account_id}</td>
              <td>{r.region}</td>
              <td>
                <button type="button" onClick={() => onStop(r.run_id)}>
                  Stop {r.node_id}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {active !== undefined && (
        <TerminalView key={active.run_id} runId={active.run_id} onError={onError} />
      )}
    </section>
  );
}
