import { useEffect, useRef } from 'react';
import type { AutomationPlanDto } from '../../generated/AutomationPlanDto';
import type { FleetDto } from '../../generated/FleetDto';
import { mmss, shortId } from '../commands/format';
import { InstanceNames } from '../commands/NodePicker';

interface Props {
  plan: AutomationPlanDto;
  /** The loaded fleet, for the Name tag next to instance IDs in values. */
  fleet?: FleetDto | null;
  /** Seconds until the plan expires, counted down by the parent. */
  left: number;
  busy: boolean;
  readOnly: boolean;
  onExecute: () => void;
  onDiscard: () => void;
}

/** Review of an Automation plan (ADR-0018). Every value is a text child and shown in full. The
 * one Execute button is the action: no dialog, no typed text (ADR-0014). Focus starts on the
 * heading so that Enter on load does nothing. */
export function AutomationReview({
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
  return (
    <section
      className={plan.production ? 'review production' : 'review'}
      aria-labelledby="h-auto-review"
    >
      <h3 id="h-auto-review" tabIndex={-1} ref={heading}>
        Review runbook plan {shortId(plan.plan_id)}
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
      <h4>Runbook</h4>
      <p>
        <code>{plan.document_name}</code>, owner {plan.document_owner}, version{' '}
        <strong>{plan.document_version}</strong> (numeric)
        {plan.document_hash !== '' && (
          <>
            , hash {plan.document_hash_type}: <code>{plan.document_hash}</code>
          </>
        )}
        , mode {plan.mode}
      </p>
      {plan.description !== '' && <p className="auto-desc">{plan.description}</p>}
      <h4>Role the runbook assumes</h4>
      {!plan.assume_role_declared ? (
        <p>This runbook has no AutomationAssumeRole parameter. Its steps use the caller above.</p>
      ) : plan.assume_role === null ? (
        <p className="warnbox" role="note">
          AutomationAssumeRole is EMPTY. The steps run with the permissions of the caller{' '}
          <code>{plan.principal_arn}</code>.
        </p>
      ) : (
        <p className="auto-role-arn">
          <code>{plan.assume_role}</code>
        </p>
      )}
      <p className="warnbox">
        <strong>Effect: </strong>
        {plan.effect_text}
      </p>
      <h4>Parameters ({plan.parameters.length})</h4>
      {plan.parameters.length === 0 ? (
        <p className="empty">None.</p>
      ) : (
        <dl className="auto-params">
          {plan.parameters.map((q) => (
            <div key={q.name}>
              <dt>
                <code>{q.name}</code>
                {q.from_default && (
                  <span className="note"> (document default, applied by AWS)</span>
                )}
              </dt>
              <dd>
                <pre className="script-box" tabIndex={0} aria-label={`Value of ${q.name}`}>
                  {q.values.join('\n')}
                </pre>
                <InstanceNames fleet={fleet} text={q.values.join(' ')} />
                {q.redacted && <p className="note">Parts of this value were redacted.</p>}
              </dd>
            </div>
          ))}
        </dl>
      )}
      <ul className="plan-limits">
        <li>
          Client token <code>{plan.client_token}</code>. A network failure is retried once with this
          token, so AWS does not start the runbook twice.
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
          Execute runbook
        </button>
      </div>
      {left <= 0 && <p role="alert">The plan expired after 5 minutes. Create a new plan.</p>}
    </section>
  );
}
