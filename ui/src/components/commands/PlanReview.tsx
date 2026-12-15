import { useEffect, useRef } from 'react';
import type { FleetDto } from '../../generated/FleetDto';
import type { PlanDto } from '../../generated/PlanDto';
import { lineCount, mmss, shortId } from './format';
import { nodeName } from './NodePicker';

interface Props {
  plan: PlanDto;
  /** The loaded fleet, for the Name tag of excluded nodes. */
  fleet?: FleetDto | null;
  /** Seconds until the plan expires, counted down by the parent. */
  left: number;
  busy: boolean;
  readOnly: boolean;
  onExecute: () => void;
  onDiscard: () => void;
}

const REASON: Record<string, string> = {
  not_managed: 'not managed by SSM',
  not_online: 'not Online',
  platform_mismatch: 'platform does not match the document',
  preset_platform: 'not selectable: preset is Linux only',
};

const EFFECT: Record<string, string> = {
  ArbitraryCode:
    'ARBITRARY CODE. Runs commands as root or SYSTEM and can change or delete anything on the node.',
  Mutating: 'MUTATING. Changes state on the node.',
  ReadOnly: 'Read only.',
  Unknown: 'UNKNOWN effect. Treat as destructive.',
};

const PATCH_EFFECT: Record<string, string> = {
  ReadOnly: 'Read only. Scan reports missing patches and installs nothing.',
  Mutating: 'INSTALLS PATCHES and may reboot the node, depending on the reboot option.',
};
/** Plan review (design section 3). Every value is a text child. The one Execute button is the
 * action itself: no dialog, no typed text, no second step (ADR-0014). Focus starts on the heading
 * so that Enter on load does nothing. */
export function PlanReview({
  plan,
  fleet = null,
  left,
  busy,
  readOnly,
  onExecute,
  onDiscard,
}: Props) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    heading.current?.focus();
  }, []);
  const script = plan.parameters.find((q) => q.name === 'commands');
  const others = plan.parameters.filter((q) => q.name !== 'commands');
  const n = plan.targets.length;
  const scriptText = script?.values.join('\n') ?? '';
  return (
    <section
      className={plan.production ? 'review production' : 'review'}
      aria-labelledby="h-review"
    >
      <h3 id="h-review" tabIndex={-1} ref={heading}>
        Review plan {shortId(plan.plan_id)}
        {plan.production && <span className="prod-tag">PRODUCTION</span>}
        <span className="note"> expires in {mmss(left)}</span>
      </h3>
      <h4>Context</h4>
      <p>
        Account <strong>{plan.account_id}</strong>
        {plan.matched_pattern !== null && (
          <> (matches pattern &quot;{plan.matched_pattern}&quot;)</>
        )}
        , region <strong>{plan.region}</strong>
      </p>
      <p>
        Principal <code>{plan.principal_arn}</code>
      </p>
      <h4>Document</h4>
      <p>
        <code>{plan.document_name}</code>, owner {plan.document_owner}, version{' '}
        {plan.document_version} (numeric), hash {plan.document_hash_type}:{' '}
        <code>{plan.document_hash}</code>, platforms {plan.platform_types.join(', ')}
      </p>
      <p className="warnbox">
        <strong>Effect: </strong>
        {(plan.document_name === 'AWS-RunPatchBaseline'
          ? PATCH_EFFECT[plan.effect_class]
          : undefined) ??
          EFFECT[plan.effect_class] ??
          EFFECT.Unknown}
      </p>
      {plan.preset !== null && (
        <section className="preset-block" aria-label="Connectivity check preset">
          <h4>Connectivity check</h4>
          <p>
            Preset <code>{plan.preset.id}</code>. {plan.preset.fixed_script_text}
          </p>
          <p>
            Script SHA-256 <code>{plan.preset.script_sha256}</code>
          </p>
          <p>{plan.preset.effect_text}</p>
          <table>
            <caption>Checks (decoded from the data line)</caption>
            <thead>
              <tr>
                <th scope="col">Row</th>
                <th scope="col">Host</th>
                <th scope="col">Port</th>
              </tr>
            </thead>
            <tbody>
              {plan.preset.rows.map((r, i) => (
                <tr key={i}>
                  <th scope="row">{i + 1}</th>
                  <td className="mono">{r.host}</td>
                  <td className="mono">{r.port}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
      {script !== undefined && (
        <>
          <h4>
            Script (full, text only, {lineCount(scriptText)}{' '}
            {lineCount(scriptText) === 1 ? 'line' : 'lines'})
          </h4>
          <pre className="script-box" tabIndex={0} aria-label="Script">
            {scriptText}
          </pre>
          {script?.redacted === true && <p className="note">Parts of the script were redacted.</p>}
        </>
      )}
      {others.length > 0 && (
        <>
          <h4>Other parameters</h4>
          <ul>
            {others.map((q) => (
              <li key={q.name}>
                <code>{q.name}</code>: {q.values.join(', ')}
              </li>
            ))}
          </ul>
        </>
      )}
      <h4>Targets: {n}</h4>
      <ul className="plan-targets">
        {plan.targets.map((t) => (
          <li key={t.id}>
            <span>{t.name ?? ''}</span> <code>{t.id}</code> <span>{t.platform}</span>{' '}
            <span>{t.ping_status}</span>
          </li>
        ))}
      </ul>
      <h4>Excluded: {plan.excluded.length}</h4>
      {plan.excluded.length === 0 ? (
        <p className="empty">None.</p>
      ) : (
        <ul className="plan-excluded">
          {plan.excluded.map((x) => (
            <li key={x.id}>
              {nodeName(fleet, x.id) !== null && <span>{nodeName(fleet, x.id)} </span>}
              <code>{x.id}</code>: {REASON[x.reason] ?? x.reason}
            </li>
          ))}
        </ul>
      )}
      <h4>Limits</h4>
      <ul className="plan-limits">
        <li>Concurrency {plan.limits.max_concurrency}</li>
        <li>
          Errors allowed {plan.limits.max_errors}: sending to further nodes stops when one more
          error than that occurs
        </li>
        <li>
          Delivery timeout {plan.limits.timeout_seconds} s. {plan.delivery_timeout_text}
        </li>
        <li>
          Output is read from AWS when you open a node: the first 24,000 characters of output and
          8,000 of errors.
        </li>
        <li>{plan.cloudtrail_note}</li>
        <li>
          <strong>{plan.cancel_text}</strong>
        </li>
      </ul>
      <div className="form-actions between">
        <button type="button" onClick={onDiscard} disabled={busy}>
          Discard plan
        </button>
        <button
          type="button"
          className={plan.production ? 'danger' : 'primary'}
          disabled={busy || readOnly || left <= 0}
          onClick={onExecute}
        >
          Execute on {n} {n === 1 ? 'node' : 'nodes'}
        </button>
      </div>
    </section>
  );
}
