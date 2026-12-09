import { useDialogFocus } from './useDialogFocus';
import type { ConfirmationRequiredDto } from '../generated/ConfirmationRequiredDto';

interface Props {
  confirmation: ConfirmationRequiredDto;
  onConfirm: (token: string) => void;
  onCancel: () => void;
}

/**
 * Rendered from the backend prompt only. Confirm is an explicit button press that returns the
 * token; Cancel and Escape never confirm (ADR-0013).
 */
export function ConfirmDialog({ confirmation, onConfirm, onCancel }: Props) {
  const { prompt, token } = confirmation;
  const ref = useDialogFocus(onCancel);
  const req = prompt.requirement;
  const count = prompt.targets.length;
  const production = req.kind === 'production' || prompt.matched_pattern !== null;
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
      </div>
      <div className="dialog-actions">
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        <button
          type="button"
          className={production ? 'danger' : 'primary'}
          onClick={() => onConfirm(token)}
        >
          {req.kind === 'button'
            ? `Open ${req.count ?? count} ${(req.count ?? count) === 1 ? 'target' : 'targets'}`
            : 'Confirm'}
        </button>
      </div>
    </div>
  );
}
