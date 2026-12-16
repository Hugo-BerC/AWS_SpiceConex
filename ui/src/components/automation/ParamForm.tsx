import { useState } from 'react';
import type { AutomationDocDto } from '../../generated/AutomationDocDto';
import type { AutomationParamSpecDto } from '../../generated/AutomationParamSpecDto';
import type { FleetDto } from '../../generated/FleetDto';
import { baseReason, InstanceNames, nodeLabel, useLogPicker } from '../commands/NodePicker';
import {
  addInstance,
  ASSUME_ROLE,
  isJsonKind,
  isListKind,
  kindHint,
  validateValue,
} from './automationModel';

interface Props {
  doc: AutomationDocDto;
  version: string;
  values: Record<string, string>;
  fleet: FleetDto | null;
  principal: string;
  disabledReason: string | null;
  busy: boolean;
  onVersion: (v: string) => void;
  onChange: (name: string, value: string) => void;
  onPlan: () => void;
}

const MAX_PICK = 500;
const noRule = () => null;

function FleetPick({
  param,
  value,
  fleet,
  onChange,
}: {
  param: AutomationParamSpecDto;
  value: string;
  fleet: FleetDto | null;
  onChange: (v: string) => void;
}) {
  const [pick, setPick] = useState('');
  const [filter, setFilter] = useState('');
  const f = filter.trim().toLowerCase();
  useLogPicker('automation', fleet, noRule);
  // Every instance of the fleet: an Automation runbook may act on an instance SSM does not manage
  // (AWS-RestartEC2Instance), so nothing is hidden. The SSM state is shown next to the name.
  const nodes = (fleet?.rows ?? [])
    .filter(
      (n) => f === '' || n.id.toLowerCase().includes(f) || (n.name ?? '').toLowerCase().includes(f),
    )
    .slice(0, MAX_PICK);
  if (fleet === null) return <p className="note">Loading the fleet of this context…</p>;
  return (
    <span className="auto-pick">
      <input
        type="search"
        aria-label={`Search instances for ${param.name}`}
        placeholder="Search by name or ID"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      <select
        aria-label={`Pick an instance for ${param.name}`}
        value={pick}
        onChange={(e) => setPick(e.target.value)}
      >
        <option value="">{`Pick from the fleet (${fleet.rows.length} instances)`}</option>
        {nodes.map((n) => (
          <option key={n.id} value={n.id}>
            {`${nodeLabel(n)}${n.platform !== null ? `, ${n.platform}` : ''}, ${
              n.managed ? (n.readiness === 'Ready' ? 'Online' : n.readiness) : (baseReason(n) ?? '')
            }`}
          </option>
        ))}
      </select>
      <button
        type="button"
        disabled={pick === ''}
        onClick={() => onChange(addInstance(param.kind, value, pick))}
      >
        {param.kind === 'instance_id' ? 'Use' : 'Add'}
      </button>
      <InstanceNames fleet={fleet} text={value} />
    </span>
  );
}

export function Field({
  p,
  value,
  fleet,
  onChange,
}: {
  p: AutomationParamSpecDto;
  value: string;
  fleet: FleetDto | null;
  onChange: (v: string) => void;
}) {
  const id = `auto-param-${p.name}`;
  const error = validateValue(p, value);
  const hint = kindHint(p.kind);
  const describedBy = `${id}-help`;
  const common = {
    id,
    'aria-describedby': describedBy,
    'aria-invalid': error !== null && value !== '' ? true : undefined,
  };
  let input;
  if (p.allowed_values.length > 0 && !isListKind(p.kind)) {
    input = (
      <select {...common} value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="">{p.required ? 'Choose a value' : `Default (${p.default ?? ''})`}</option>
        {p.allowed_values.map((v) => (
          <option key={v} value={v}>
            {v}
          </option>
        ))}
      </select>
    );
  } else if (p.kind === 'boolean') {
    input = (
      <select {...common} value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="">{p.required ? 'Choose a value' : `Default (${p.default ?? ''})`}</option>
        <option value="true">true</option>
        <option value="false">false</option>
      </select>
    );
  } else if (isListKind(p.kind) || isJsonKind(p.kind)) {
    input = (
      <textarea
        {...common}
        className={isJsonKind(p.kind) ? 'mono' : undefined}
        rows={isJsonKind(p.kind) ? 5 : 3}
        spellCheck={false}
        value={value}
        placeholder={p.default ?? ''}
        onChange={(e) => onChange(e.target.value)}
      />
    );
  } else {
    input = (
      <input
        {...common}
        type="text"
        inputMode={p.kind === 'integer' ? 'numeric' : undefined}
        spellCheck={false}
        value={value}
        placeholder={p.default ?? ''}
        onChange={(e) => onChange(e.target.value)}
      />
    );
  }
  return (
    <div className="auto-field">
      <label htmlFor={id}>
        <span className="mono">{p.name}</span> <span className="note">{p.declared_type}</span>
        {p.required && <span className="auto-required"> required</span>}
      </label>
      {input}
      {(p.kind === 'instance_id' || p.kind === 'instance_id_list') && (
        <FleetPick param={p} value={value} fleet={fleet} onChange={onChange} />
      )}
      <p id={describedBy} className="note">
        {p.description}
        {hint !== '' && <> {hint}</>}
        {!p.required && p.default !== null && p.default !== '' && <> Default: {p.default}.</>}
        {p.allowed_pattern !== null && (
          <>
            {' '}
            Pattern: <code>{p.allowed_pattern}</code>
          </>
        )}
      </p>
      {error !== null && value !== '' && (
        <p className="auto-field-error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/** The plan form, built from the document's parameter schema. `AutomationAssumeRole` comes first
 * and is flagged when empty. Values go to the backend as typed text; the backend validates them
 * against the schema again and resolves the version to a number. */
export function ParamForm(p: Props) {
  const role = p.doc.parameters.find((x) => x.name === ASSUME_ROLE);
  const others = p.doc.parameters.filter((x) => x.name !== ASSUME_ROLE);
  const invalid = p.doc.parameters.some((x) => validateValue(x, p.values[x.name] ?? '') !== null);
  const roleValue = (p.values[ASSUME_ROLE] ?? '').trim();
  const roleEffective = roleValue !== '' ? roleValue : (role?.default ?? '').trim();
  return (
    <form
      className="plan-form"
      aria-label="Runbook parameters"
      onSubmit={(e) => {
        e.preventDefault();
        if (p.disabledReason === null && !invalid) p.onPlan();
      }}
    >
      <h3>
        <span className="mono">{p.doc.name}</span>
      </h3>
      <p>
        Owner {p.doc.owner}, version {p.doc.version}
        {p.doc.schema_version !== '' && <>, schema {p.doc.schema_version}</>}
        {p.doc.platform_types.length > 0 && <>, platforms {p.doc.platform_types.join(', ')}</>}
      </p>
      {p.doc.description !== '' && <p className="auto-desc">{p.doc.description}</p>}
      <label>
        Version
        <select value={p.version} onChange={(e) => p.onVersion(e.target.value)}>
          <option value="$DEFAULT">Default version</option>
          <option value="$LATEST">Latest version</option>
          <option value={p.doc.version}>Version {p.doc.version}</option>
        </select>
      </label>
      <p className="note">The version is resolved to a number when you plan.</p>
      {p.doc.schema_limited && (
        <p className="warnbox" role="note">
          The document content could not be read. Types come from DescribeDocument, and allowed
          values and patterns are checked by AWS only.
        </p>
      )}
      <fieldset disabled={p.disabledReason !== null || p.busy} className="params-grid">
        <legend>Parameters ({p.doc.parameters.length})</legend>
        {role !== undefined && (
          <div className="auto-role">
            <Field
              p={role}
              value={p.values[ASSUME_ROLE] ?? ''}
              fleet={p.fleet}
              onChange={(v) => p.onChange(ASSUME_ROLE, v)}
            />
            {roleEffective === '' ? (
              <p className="warnbox" role="note">
                AutomationAssumeRole is empty. The runbook runs with the permissions of the caller{' '}
                <code>{p.principal}</code>.
              </p>
            ) : (
              <p>
                The runbook assumes <code>{roleEffective}</code>.
              </p>
            )}
          </div>
        )}
        {others.map((x) => (
          <Field
            key={x.name}
            p={x}
            value={p.values[x.name] ?? ''}
            fleet={p.fleet}
            onChange={(v) => p.onChange(x.name, v)}
          />
        ))}
        {p.doc.parameters.length === 0 && <p className="empty">This runbook has no parameters.</p>}
      </fieldset>
      <p className="note">
        Mode Auto. Targets only through parameters: no target locations, no other accounts or
        Regions.
      </p>
      <div className="form-actions">
        <button
          type="submit"
          className="primary"
          disabled={p.disabledReason !== null || p.busy || invalid}
        >
          Plan runbook
        </button>
        {p.disabledReason !== null && <span role="note">{p.disabledReason}</span>}
      </div>
    </form>
  );
}
