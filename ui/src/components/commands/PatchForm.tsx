import { useMemo, useState } from 'react';
import type { AppErrorDto } from '../../generated/AppErrorDto';
import type { FleetDto } from '../../generated/FleetDto';
import type { PatchPlanRequest } from '../../generated/PatchPlanRequest';
import { DeniedNotice } from '../DeniedNotice';
import { NodePicker } from './NodePicker';
import { checkPatchForm, type PatchForm as PatchValues } from './patchModel';

interface Props {
  values: PatchValues;
  onChange: (v: PatchValues) => void;
  fleet: FleetDto | null;
  production: boolean;
  /** Why the form is disabled, or null when it can be used. */
  disabledReason: string | null;
  busy: boolean;
  error: AppErrorDto | null;
  onPlan: (r: PatchPlanRequest) => void;
}

/** Patch baseline form: the document is `AWS-RunPatchBaseline` and cannot be changed. Scan only
 * reports. Install installs patches and may reboot the node. Same review and one Execute button
 * as every other command. */
export function PatchForm(p: Props) {
  const [touched, setTouched] = useState(false);
  const { problems, request } = useMemo(
    () => checkPatchForm(p.values, p.production),
    [p.values, p.production],
  );
  const set = (patch: Partial<PatchValues>) => p.onChange({ ...p.values, ...patch });
  const show = (k: string) => (touched ? problems[k] : undefined);
  const off = p.disabledReason !== null || p.busy;
  return (
    <form
      className="card plan-form patch-form"
      aria-label="Patch baseline form"
      onSubmit={(e) => {
        e.preventDefault();
        setTouched(true);
        if (request !== null && p.disabledReason === null) p.onPlan(request);
      }}
    >
      <p className="note">
        Runs the document <code>AWS-RunPatchBaseline</code> with the patch baseline of each node. It
        is a Run Command document, so it is not in Automation.
      </p>
      <fieldset disabled={off} className="half">
        <legend>Operation</legend>
        <label className="inline">
          <input
            type="radio"
            name="patch-operation"
            checked={p.values.operation === 'Scan'}
            onChange={() => set({ operation: 'Scan' })}
          />
          Scan (read only: reports missing patches)
        </label>
        <label className="inline">
          <input
            type="radio"
            name="patch-operation"
            checked={p.values.operation === 'Install'}
            onChange={() => set({ operation: 'Install' })}
          />
          Install (installs patches and may reboot)
        </label>
        <label>
          Reboot option
          <select
            value={p.values.reboot}
            onChange={(e) =>
              set({ reboot: e.target.value === 'RebootIfNeeded' ? 'RebootIfNeeded' : 'NoReboot' })
            }
          >
            <option value="NoReboot">NoReboot</option>
            <option value="RebootIfNeeded">RebootIfNeeded</option>
          </select>
        </label>
      </fieldset>
      <fieldset disabled={off} className="limits half">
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
      </fieldset>
      <fieldset disabled={off}>
        <NodePicker
          screen="patch"
          fleet={p.fleet}
          selected={p.values.selected}
          onChange={(selected) => set({ selected })}
          legend="Targets (1 to 50, Online nodes only)"
          unavailable={(r) =>
            r.readiness === 'Ready' ? null : `not Online (${r.not_ready_cause ?? r.readiness})`
          }
        />
        {show('targets') !== undefined && <p role="alert">{show('targets')}</p>}
      </fieldset>
      <fieldset disabled={off}>
        <legend>Optional overrides</legend>
        <label>
          Install override list (S3 or HTTPS location of a patch list)
          <textarea
            rows={2}
            value={p.values.installOverride}
            spellCheck={false}
            onChange={(e) => set({ installOverride: e.target.value })}
          />
        </label>
        {show('installOverride') !== undefined && <p role="alert">{show('installOverride')}</p>}
        <label>
          Baseline override (JSON)
          <textarea
            rows={3}
            value={p.values.baselineOverride}
            spellCheck={false}
            onChange={(e) => set({ baselineOverride: e.target.value })}
          />
        </label>
        {show('baselineOverride') !== undefined && <p role="alert">{show('baselineOverride')}</p>}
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
        <button type="submit" className="primary" disabled={off || (touched && request === null)}>
          Create plan
        </button>
        {p.disabledReason !== null && <span role="note">{p.disabledReason}</span>}
      </div>
    </form>
  );
}
