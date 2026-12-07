import { useState } from 'react';
import { useDialogFocus } from './useDialogFocus';
import type { ConfirmationRequiredDto } from '../generated/ConfirmationRequiredDto';

interface Props {
  confirmation: ConfirmationRequiredDto;
  onConfirm: (token: string, typed: string | null) => void;
  onCancel: () => void;
}

/** Rendered from the backend prompt only. The backend validates what is typed. */
export function ConfirmDialog({ confirmation, onConfirm, onCancel }: Props) {
  const { prompt, token } = confirmation;
  const ref = useDialogFocus(onCancel);
  const [typed, setTyped] = useState('');
  const req = prompt.requirement;
  const needsTyping = req.kind === 'type_last4';
  const ready = !needsTyping || typed.trim() === req.last4;
  const count = prompt.targets.length;
  const production = needsTyping || prompt.matched_pattern !== null;
  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-labelledby="confirm-title"
      tabIndex={-1}
      className={production ? 'dialog production' : 'dialog'}
    >
      <div className="dialog-head">
        <h2 id="confirm-title">Confirm {prompt.operation}</h2>
        {production && <span className="prod-tag">PRODUCTION</span>}
      </div>
      <div className="dialog-body">
        <dl className="defs">
          <dt>Account</dt>
          <dd data-testid="confirm-account">{prompt.account_id}</dd>
          <dt>Region</dt>
          <dd data-testid="confirm-region">{prompt.region}</dd>
          <dt>Principal</dt>
          <dd data-testid="confirm-principal">{prompt.principal_arn}</dd>
          {prompt.matched_pattern !== null && (
            <>
              <dt>Marked production by</dt>
              <dd>{prompt.matched_pattern}</dd>
            </>
          )}
          <dt>Operation</dt>
          <dd data-testid="confirm-operation">{prompt.operation}</dd>
          {prompt.ports.length > 0 && (
            <>
              <dt>Ports</dt>
              <dd>{prompt.ports.join(', ')}</dd>
            </>
          )}
          <dt>Targets</dt>
          <dd>
            <ul>
              {prompt.targets.map((t) => (
                <li key={t}>{t}</li>
              ))}
            </ul>
          </dd>
        </dl>
        {needsTyping && (
          <label className="typed">
            Type the last 4 digits of the account ID ({req.last4}) to continue
            <input
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              inputMode="numeric"
              autoComplete="off"
            />
          </label>
        )}
      </div>
      <div className="dialog-actions">
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        <button
          type="button"
          className={production ? 'danger' : 'primary'}
          disabled={!ready}
          onClick={() => onConfirm(token, needsTyping ? typed : null)}
        >
          {req.kind === 'button'
            ? `Open ${req.count ?? count} ${(req.count ?? count) === 1 ? 'target' : 'targets'}`
            : 'Confirm'}
        </button>
      </div>
    </div>
  );
}
