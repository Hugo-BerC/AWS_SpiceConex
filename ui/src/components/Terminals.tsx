import { FitAddon } from '@xterm/addon-fit';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, toAppError } from '../api';
import type { AppErrorDto } from '../generated/AppErrorDto';
import type { RunDto } from '../generated/RunDto';
import { matchesShortcut } from '../shortcuts';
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

const COLLAPSE_KEY = 'spiceconex.sessions.collapsed';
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
    // Refit when the container changes size (list collapsed, window resized). The fit changes
    // rows and cols, which sends terminal_resize through onResize above.
    const watch =
      typeof ResizeObserver === 'undefined'
        ? null
        : new ResizeObserver(() => {
            try {
              fit.fit();
            } catch {
              // Hidden: the next change fits it.
            }
          });
    watch?.observe(el);
    return () => {
      watch?.disconnect();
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
  /** Name tags by instance ID. The Name is the main label, the ID the secondary text. */
  names?: Record<string, string>;
  activeRun: string | null;
  onActivate: (runId: string) => void;
  onStop: (runId: string) => void;
  onError: (e: AppErrorDto) => void;
}

export function Terminals({ runs, names, activeRun, onActivate, onStop, onError }: Props) {
  const label = (r: RunDto) => names?.[r.node_id] ?? r.node_id;
  const detail = (r: RunDto) => `${r.node_id} · ${r.account_id} · ${r.region}`;
  // An Ended session leaves the list and its tab closes by itself. A Failed one stays, with its
  // error, until the user closes it with X. Runs stay in the backend registry and the audit log.
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set());
  const sessions = runs.filter(
    (r) =>
      r.kind === 'session' && r.state !== 'Ended' && !(closed.has(r.run_id) && isFinished(r.state)),
  );
  const close = (r: RunDto) => {
    setClosed((c) => new Set([...c, r.run_id]));
    if (!isFinished(r.state)) onStop(r.run_id);
  };
  const active = sessions.find((r) => r.run_id === activeRun) ?? sessions[0];
  const [collapsed, setCollapsed] = useState(() => {
    try {
      return localStorage.getItem(COLLAPSE_KEY) === '1';
    } catch {
      return false;
    }
  });
  const toggle = useCallback(() => {
    setCollapsed((c) => {
      try {
        localStorage.setItem(COLLAPSE_KEY, c ? '0' : '1');
      } catch {
        // Not persisted.
      }
      return !c;
    });
  }, []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (matchesShortcut(e, 'sessions-list')) {
        e.preventDefault();
        toggle();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [toggle]);
  return (
    <section aria-label="Sessions">
      <div className="screen-head">
        <h2>Sessions</h2>
      </div>
      {sessions.length === 0 && (
        <p className="empty">No sessions. Select nodes in the fleet and open a session.</p>
      )}
      {sessions.length > 0 && (
        <div className={`sessions-layout${collapsed ? ' collapsed' : ''}`}>
          <button
            type="button"
            className="sessions-toggle"
            aria-expanded={!collapsed}
            aria-label={collapsed ? 'Expand session list' : 'Collapse session list'}
            title="Cmd/Ctrl+B"
            onClick={toggle}
          >
            {collapsed ? '\u203A' : '\u2039'}
          </button>
          {collapsed && (
            <div className="sessions-rail" aria-label="Sessions">
              <span className="badge">{sessions.length}</span>
              {sessions.map((r) => (
                <button
                  key={r.run_id}
                  type="button"
                  className="rail-dot"
                  data-state={runState(r.state)}
                  title={`${r.node_id} (${r.state})`}
                  aria-label={`${label(r)} ${r.state}`}
                  onClick={() => onActivate(r.run_id)}
                />
              ))}
            </div>
          )}
          <div className="sessions-list" hidden={collapsed}>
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
                    <td className="id" title={detail(r)}>
                      {label(r)}
                      <span className="sub">
                        {label(r) === r.node_id ? '' : `${r.node_id} · `}
                        {r.account_id} · {r.region}
                      </span>
                      <button type="button" className="row-stop" onClick={() => close(r)}>
                        Stop {label(r)}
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
                    title={detail(r)}
                    onClick={() => onActivate(r.run_id)}
                  >
                    {label(r)} ({r.state})
                  </button>
                  <button
                    type="button"
                    className="tab-close"
                    aria-label={`Close session ${label(r)}`}
                    onClick={() => close(r)}
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
            {active !== undefined && (
              <div className="term-header">
                {label(active)} · {active.account_id} · {active.region} · {active.state}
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
