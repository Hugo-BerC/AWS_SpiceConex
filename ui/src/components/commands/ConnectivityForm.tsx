import { useMemo, useState } from 'react';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { ConnectivityPlanRequest } from '../../generated/ConnectivityPlanRequest';
import type { FleetDto } from '../../generated/FleetDto';
import { DeniedNotice } from '../DeniedNotice';
import { checkConnForm, MAX_ROWS, type ConnForm } from './connModel';

interface Props {
  values: ConnForm;
  onChange: (v: ConnForm) => void;
  fleet: FleetDto | null;
  production: boolean;
  /** Why the form is disabled, or null when it can be used. */
  disabledReason: string | null;
  busy: boolean;
  error: AppErrorDto | null;
  onPlan: (r: ConnectivityPlanRequest) => void;
}

/** Connectivity check form (spec connectivity-preset 6.1). Linux nodes, rows of host and port and
 * the Run Command limits. There is no field for script text: the backend builds the command. */
export function ConnectivityForm(p: Props) {
  const [filter, setFilter] = useState('');
  const [touched, setTouched] = useState(false);
  const { problems, request } = useMemo(
    () => checkConnForm(p.values, p.production),
    [p.values, p.production],
  );
  const nodes = useMemo(() => {
    const f = filter.trim().toLowerCase();
    return (p.fleet?.rows ?? []).filter(
      (r) =>
        r.managed &&
        (f === '' || r.id.toLowerCase().includes(f) || (r.name ?? '').toLowerCase().includes(f)),
    );
  }, [p.fleet, filter]);
  const set = (patch: Partial<ConnForm>) => p.onChange({ ...p.values, ...patch });
  const toggle = (id: string, on: boolean) =>
    set({ selected: on ? [...p.values.selected, id] : p.values.selected.filter((x) => x !== id) });
  const setRow = (i: number, patch: Partial<{ host: string; port: string }>) =>
    set({ rows: p.values.rows.map((r, j) => (j === i ? { ...r, ...patch } : r)) });
  const show = (k: string) => (touched ? problems[k] : undefined);
  const off = p.disabledReason !== null || p.busy;
  const errorList = touched ? Object.values(problems) : [];
  return (
    <form
      className="card plan-form conn-form"
      aria-label="Connectivity check form"
      onSubmit={(e) => {
        e.preventDefault();
        setTouched(true);
        if (request !== null && p.disabledReason === null) p.onPlan(request);
      }}
    >
      <p className="note">
        Checks whether each selected node can open a TCP connection to each host and port. The
        script is fixed and runs on Linux nodes only.
      </p>
      <fieldset disabled={off}>
        <legend>Nodes (1 to 50, Online Linux nodes only)</legend>
        {p.fleet === null ? (
          <p className="empty">Load the fleet first (Fleet screen).</p>
        ) : (
          <>
            <label>
              Filter nodes
              <input value={filter} onChange={(e) => setFilter(e.target.value)} />
            </label>
            <ul className="target-list" aria-label="Nodes">
              {nodes.map((r) => {
                const online = r.readiness === 'Ready';
                const linux = (r.platform ?? '').toLowerCase() === 'linux';
                const why = !online
                  ? `not Online (${r.not_ready_cause ?? r.readiness})`
                  : !linux
                    ? 'not selectable: preset is Linux only'
                    : null;
                return (
                  <li key={r.id}>
                    <label className="inline">
                      <input
                        type="checkbox"
                        aria-label={`Target ${r.id}`}
                        checked={p.values.selected.includes(r.id)}
                        disabled={why !== null}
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
      <fieldset disabled={off}>
        <legend>Checks (host and port)</legend>
        <ul className="conn-rows" aria-label="Checks">
          {p.values.rows.map((r, i) => (
            // The row index is the key between the script output and the row: rows have no id.
            <li key={i}>
              <label>
                Host
                <input
                  aria-label={`Host, row ${i + 1}`}
                  value={r.host}
                  spellCheck={false}
                  autoComplete="off"
                  aria-invalid={show(`row-${i}-host`) !== undefined}
                  onChange={(e) => setRow(i, { host: e.target.value })}
                />
              </label>
              <label>
                Port
                <input
                  aria-label={`Port, row ${i + 1}`}
                  inputMode="numeric"
                  value={r.port}
                  autoComplete="off"
                  aria-invalid={show(`row-${i}-port`) !== undefined}
                  onChange={(e) => setRow(i, { port: e.target.value })}
                />
              </label>
              <button
                type="button"
                aria-label={`Remove row ${i + 1}`}
                disabled={p.values.rows.length <= 1}
                onClick={() => set({ rows: p.values.rows.filter((_, j) => j !== i) })}
              >
                Remove row
              </button>
              {show(`row-${i}-host`) !== undefined && (
                <p role="alert">{`Row ${i + 1}: ${show(`row-${i}-host`) ?? ''}`}</p>
              )}
              {show(`row-${i}-port`) !== undefined && (
                <p role="alert">{`Row ${i + 1}: ${show(`row-${i}-port`) ?? ''}`}</p>
              )}
            </li>
          ))}
        </ul>
        <div className="form-actions">
          <button
            type="button"
            disabled={p.values.rows.length >= MAX_ROWS}
            onClick={() => set({ rows: [...p.values.rows, { host: '', port: '' }] })}
          >
            Add row
          </button>
          <span className="count">
            {p.values.rows.length} of {MAX_ROWS} rows
          </span>
        </div>
        {show('rows') !== undefined && <p role="alert">{show('rows')}</p>}
      </fieldset>
      <fieldset disabled={off} className="limits">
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
      <div className="sr-only" role="status" aria-live="polite">
        {errorList.length === 0 ? '' : `${errorList.length} fields need attention`}
      </div>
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
