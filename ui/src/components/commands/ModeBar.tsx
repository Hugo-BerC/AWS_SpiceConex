import { useState } from 'react';
import { api, toAppError } from '../../api';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { ExecModeDto } from '../../generated/ExecModeDto';
import { DeniedNotice } from '../DeniedNotice';
import { StateChip } from '../StateChip';
import { mmss } from './format';

interface Props {
  mode: ExecModeDto | null;
  /** Seconds left, counted down by the parent from the moment the status arrived. */
  left: number;
  production: boolean;
  readOnly: boolean;
  hasContext: boolean;
  onMode: (m: ExecModeDto) => void;
  /** Defaults to the backend command. Automation passes its own (injected) API. */
  toggle?: (on: boolean) => Promise<ExecModeDto>;
  /** Replaces the first sentence of the note. */
  note?: string;
}

/** Execute mode bar (design section 1). The state is text first (`OFF`, `ON, m:ss left`) with a
 * chip beside it, so colour is never the only signal. */
export function ModeBar(p: Props) {
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [busy, setBusy] = useState(false);
  const on = p.mode?.on === true;
  const reason = !p.hasContext
    ? 'Select a context first'
    : p.readOnly
      ? 'This context is read-only'
      : null;
  const toggle = () => {
    setBusy(true);
    setError(null);
    (p.toggle ?? api.setExecuteMode)(!on).then(
      (m) => {
        setBusy(false);
        p.onMode(m);
      },
      (e: unknown) => {
        setBusy(false);
        setError(toAppError(e));
      },
    );
  };
  return (
    <div className="exec-mode" role="group" aria-label="Execute mode">
      <p className="exec-mode-state">
        <strong>Execute mode: {on ? `ON, ${mmss(p.left)} left` : 'OFF'}</strong>{' '}
        <StateChip state={on ? 'ready' : 'ended'}>{on ? 'On' : 'Off'}</StateChip>
        {p.production && <span className="prod-tag">PRODUCTION</span>}
      </p>
      <p className="exec-mode-note">
        {p.note ?? 'Commands can run as root or SYSTEM on nodes.'} Off at every start and context
        change.
        {p.production ? ' In production it ends after 5 minutes.' : ' It ends after 15 minutes.'}
      </p>
      <div className="exec-mode-action">
        <button type="button" onClick={toggle} disabled={busy || (reason !== null && !on)}>
          {on ? 'Turn off' : 'Turn on for this context'}
        </button>
        {reason !== null && <span role="note">{reason}</span>}
      </div>
      {error !== null && (
        <div className="error" role="alert">
          {error.denied_action !== null ? (
            <DeniedNotice error={error} />
          ) : (
            <strong>{error.user_message}</strong>
          )}
        </div>
      )}
    </div>
  );
}
