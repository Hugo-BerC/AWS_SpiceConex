import { useMemo, useState } from 'react';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { FleetDto } from '../../generated/FleetDto';
import type { PlanRequest } from '../../generated/PlanRequest';
import { DeniedNotice } from '../DeniedNotice';
import { byteLength, lineCount } from './format';
import type { FormValues } from './formValues';

export const MAX_TARGETS = 50;
export const MAX_LINES = 100;
export const MAX_BYTES = 32 * 1024;

const DIGITS = /^[0-9]{1,7}$/;

/** Field errors and, when there are none, the request. The backend checks everything again. */
export function checkForm(
  v: FormValues,
  production: boolean,
): { problems: Record<string, string>; request: PlanRequest | null } {
  const problems: Record<string, string> = {};
  if (v.selected.length === 0) problems.targets = 'Select at least one node';
  if (v.selected.length > MAX_TARGETS) problems.targets = 'Select at most 50 nodes';
  const lines = lineCount(v.commands);
  if (v.commands.trim() === '') problems.commands = 'Enter at least one line';
  else if (lines > MAX_LINES) problems.commands = 'At most 100 lines';
  else if (byteLength(v.commands) > MAX_BYTES) problems.commands = 'At most 32 KiB';
  // eslint-disable-next-line no-control-regex -- the point is to find control characters
  else if (/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/.test(v.commands)) {
    problems.commands = 'Control characters are not allowed (tab and line breaks are)';
  }
  const ceiling = production ? 10 : 50;
  const conc = DIGITS.test(v.concurrency.trim()) ? Number(v.concurrency.trim()) : -1;
  if (conc < 1 || conc > ceiling) problems.concurrency = `Whole number from 1 to ${ceiling}`;
  const errs = DIGITS.test(v.errors.trim()) ? Number(v.errors.trim()) : -1;
  if (errs < 0 || errs > Math.max(v.selected.length, 0)) {
    problems.errors = 'Whole number, not more than the selected nodes';
  }
  const secs = DIGITS.test(v.timeout.trim()) ? Number(v.timeout.trim()) : -1;
  if (secs < 30 || secs > 2_592_000) problems.timeout = 'Whole seconds from 30 to 2592000';
  if (Object.keys(problems).length > 0) return { problems, request: null };
  return {
    problems,
    request: {
      document: v.document,
      node_ids: v.selected,
      commands: v.commands,
      max_concurrency: conc,
      max_errors: errs,
      timeout_seconds: secs,
    },
  };
}

interface Props {
  values: FormValues;
  onChange: (v: FormValues) => void;
  fleet: FleetDto | null;
  production: boolean;
  /** Why the form is disabled, or null when it can be used. */
  disabledReason: string | null;
  busy: boolean;
  error: AppErrorDto | null;
  onPlan: (r: PlanRequest) => void;
}

/** Plan form (design section 2). Document, targets, script and limits. No free document name,
 * no tag targets, no percentages, no output location. */
export function PlanForm(p: Props) {
  const [filter, setFilter] = useState('');
  const [touched, setTouched] = useState(false);
  const { problems, request } = useMemo(
    () => checkForm(p.values, p.production),
    [p.values, p.production],
  );
  const rows = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return (p.fleet?.rows ?? []).filter(
      (r) =>
        r.managed &&
        (f === '' || r.id.toLowerCase().includes(f) || (r.name ?? '').toLowerCase().includes(f)),
    );
  }, [p.fleet, filter]);
  const set = (patch: Partial<FormValues>) => p.onChange({ ...p.values, ...patch });
  const toggle = (id: string, on: boolean) =>
    set({
      selected: on ? [...p.values.selected, id] : p.values.selected.filter((x) => x !== id),
    });
  const show = (k: string) => (touched ? problems[k] : undefined);
  return (
    <form
      className="card plan-form"
      aria-label="Plan form"
      onSubmit={(e) => {
        e.preventDefault();
        setTouched(true);
        if (request !== null && p.disabledReason === null) p.onPlan(request);
      }}
    >
      <fieldset disabled={p.disabledReason !== null || p.busy}>
        <legend>Document</legend>
        <label className="inline">
          <input
            type="radio"
            name="document"
            checked={p.values.document === 'shell'}
            onChange={() => set({ document: 'shell' })}
          />
          Shell script (AWS-RunShellScript)
        </label>
        <label className="inline">
          <input
            type="radio"
            name="document"
            checked={p.values.document === 'powershell'}
            onChange={() => set({ document: 'powershell' })}
          />
          PowerShell (AWS-RunPowerShellScript)
        </label>
        <p className="hint">
          Run Command offers only these two documents by design (ADR-0014). Other documents are in
          Automation.
        </p>
      </fieldset>
      <fieldset disabled={p.disabledReason !== null || p.busy}>
        <legend>Targets (1 to 50, Online nodes only)</legend>
        {p.fleet === null ? (
          <p className="empty">Load the fleet first (Fleet screen).</p>
        ) : (
          <>
            <label>
              Filter nodes
              <input value={filter} onChange={(e) => setFilter(e.target.value)} />
            </label>
            <ul className="target-list" aria-label="Nodes">
              {rows.map((r) => {
                const ok = r.readiness === 'Ready';
                const why = ok ? null : `not Online (${r.not_ready_cause ?? r.readiness})`;
                return (
                  <li key={r.id}>
                    <label className="inline">
                      <input
                        type="checkbox"
                        aria-label={`Target ${r.id}`}
                        checked={p.values.selected.includes(r.id)}
                        disabled={!ok}
                        onChange={(e) => toggle(r.id, e.target.checked)}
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
        <p className="count">{p.values.selected.length} selected</p>
        {show('targets') !== undefined && <p role="alert">{show('targets')}</p>}
      </fieldset>
      <fieldset disabled={p.disabledReason !== null || p.busy}>
        <legend>Commands</legend>
        <label>
          Commands (1 to 100 lines, 32 KiB at most)
          <textarea
            rows={5}
            value={p.values.commands}
            spellCheck={false}
            onChange={(e) => set({ commands: e.target.value })}
            aria-invalid={show('commands') !== undefined}
          />
        </label>
        <p className="count">
          {lineCount(p.values.commands)} lines, {byteLength(p.values.commands)} bytes
        </p>
        {show('commands') !== undefined && <p role="alert">{show('commands')}</p>}
      </fieldset>
      <fieldset disabled={p.disabledReason !== null || p.busy} className="limits">
        <legend>Limits</legend>
        <label>
          {`Concurrency (1 to ${p.production ? 10 : 50}${p.production ? ' in production' : ''})`}
          <input
            inputMode="numeric"
            value={p.values.concurrency}
            onChange={(e) => set({ concurrency: e.target.value })}
          />
        </label>
        {show('concurrency') !== undefined && <p role="alert">{show('concurrency')}</p>}
        <label>
          Errors allowed before sending stops
          <input
            inputMode="numeric"
            value={p.values.errors}
            onChange={(e) => set({ errors: e.target.value })}
          />
        </label>
        {show('errors') !== undefined && <p role="alert">{show('errors')}</p>}
        <label>
          Delivery timeout (seconds)
          <input
            inputMode="numeric"
            value={p.values.timeout}
            onChange={(e) => set({ timeout: e.target.value })}
          />
        </label>
        {show('timeout') !== undefined && <p role="alert">{show('timeout')}</p>}
        <p className="note">
          Delivery timeout: the command does not start if not delivered within this time.
        </p>
      </fieldset>
      {p.error !== null && (
        <div className="error" role="alert">
          {p.error.denied_action !== null ? (
            <DeniedNotice error={p.error} />
          ) : (
            <>
              <strong>{p.error.user_message}</strong>
              {p.error.detail_redacted !== '' && <pre>{p.error.detail_redacted}</pre>}
            </>
          )}
        </div>
      )}
      <div className="form-actions">
        <button
          type="submit"
          className="primary"
          disabled={p.disabledReason !== null || p.busy || (touched && request === null)}
        >
          Create plan
        </button>
        {p.disabledReason !== null && <span role="note">{p.disabledReason}</span>}
      </div>
    </form>
  );
}
