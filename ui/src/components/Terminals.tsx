import { FitAddon } from '@xterm/addon-fit';
import { Terminal } from '@xterm/xterm';
import '@xterm/xterm/css/xterm.css';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, toAppError } from '../api';
import type { AppErrorDto } from '../generated/AppErrorDto';
import type { RunDto } from '../generated/RunDto';
import { isMac, matchesShortcut } from '../shortcuts';
import { subscribeTerminal } from '../terminalBus';
import { createInputQueue, createSizeReporter } from '../terminalIo';
import { runState, StateChip } from './StateChip';

/** Terminal options. Links and clipboard writes from the remote side stay off (docs/11 section 3):
 * no link handler, no web-links addon, no clipboard addon (OSC 52 is ignored), no proposed API. */
export const TERMINAL_OPTIONS = {
  allowProposedApi: false,
  linkHandler: null,
  cursorBlink: true,
  scrollback: 5000,
  convertEol: false,
  // Option stays a character key: on Spanish, German and other Mac layouts |, @, #, \, [, { are Option
  // combinations. Word movement (Option+B/F/D/Backspace/arrows) is sent by the key hook below.
  macOptionIsMeta: false,
  altClickMovesCursor: true,
} as const;

const APP_SHORTCUT_IDS = ['log', 'help', 'sessions-list', 'close-tab'];

/** xterm key hook. Returning false keeps xterm from handling the key and from cancelling it, so it
 * bubbles to the window handlers. Only the app shortcuts (Cmd on macOS, Ctrl+Shift elsewhere) are
 * taken. Every other key, Ctrl+R and Ctrl+K included, goes to the shell. Ctrl+Shift+C copies the
 * selection on Windows and Linux. Cmd+C and Cmd+V use the browser's copy and paste on macOS. */
/** macOS Option shortcuts a shell uses for word editing, by physical key. Only these keys; every other
 * Option combination is left to the keyboard layout so |, @, # and \\ can be typed. */
const MAC_OPTION_SEQUENCES: Record<string, string> = {
  KeyB: '\u001bb',
  KeyF: '\u001bf',
  KeyD: '\u001bd',
  Backspace: '\u001b\u007f',
  ArrowLeft: '\u001bb',
  ArrowRight: '\u001bf',
};

export function terminalKeyHandler(
  term: {
    hasSelection(): boolean;
    getSelection(): string;
    input?(data: string, wasUserInput?: boolean): void;
  },
  mac: boolean = isMac(),
): (e: KeyboardEvent) => boolean {
  return (e) => {
    if (e.type !== 'keydown') return true;
    if (mac && e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && term.input) {
      const seq = MAC_OPTION_SEQUENCES[e.code];
      if (seq !== undefined) {
        e.preventDefault();
        term.input(seq, true);
        return false;
      }
    }
    if (APP_SHORTCUT_IDS.some((id) => matchesShortcut(e, id, mac, true))) return false;
    if (!mac && e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'c') {
      if (term.hasSelection()) void navigator.clipboard?.writeText(term.getSelection());
      return false;
    }
    return true;
  };
}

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
    term.attachCustomKeyEventHandler(terminalKeyHandler(term));
    const sizes = createSizeReporter((rows, cols) => {
      api.terminalResize(runId, rows, cols).catch((e: unknown) => onError(toAppError(e)));
    });
    // Fit to the container and report the final size. A hidden or collapsed container has no
    // size: skip it (never report 0x0) and fit again when it is shown (ResizeObserver).
    const refit = () => {
      if (el.clientWidth === 0 || el.clientHeight === 0) return;
      try {
        fit.fit();
      } catch {
        return;
      }
      sizes.schedule(term.rows, term.cols);
    };
    const sendInput = createInputQueue(
      (d) => api.terminalInput(runId, d),
      (e: unknown) => onError(toAppError(e)),
    );
    const input = term.onData(sendInput);
    const size = term.onResize(({ rows, cols }) => sizes.schedule(rows, cols));
    const off = subscribeTerminal(runId, (bytes) => term.write(bytes));
    // The first fit happens after onResize is subscribed and the size is sent at once, so the
    // PTY and the remote shell never stay at the default 80x24 (the old order lost the event).
    refit();
    sizes.flush();
    void document.fonts?.ready.then(refit);
    // Refit when the container changes size (list collapsed, window resized, tab shown).
    const watch = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(refit);
    watch?.observe(el);
    return () => {
      watch?.disconnect();
      sizes.dispose();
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
