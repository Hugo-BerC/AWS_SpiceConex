import type { AppErrorDto } from '../generated/AppErrorDto';

/** Errors as text. A denied AWS action shows the action and resource the backend redacted. */
export function ErrorList({ errors, onDismiss }: { errors: AppErrorDto[]; onDismiss: () => void }) {
  if (errors.length === 0) return null;
  return (
    <section className="errors" aria-label="Errors">
      {errors.map((e, i) => (
        <div key={`${e.kind}-${i}`} className="error" role="alert">
          {e.denied_action !== null ? (
            <DeniedNotice error={e} />
          ) : (
            <>
              <strong>{e.user_message}</strong>
              {e.detail_redacted !== '' && <pre>{e.detail_redacted}</pre>}
            </>
          )}
        </div>
      ))}
      <button type="button" onClick={onDismiss}>
        Dismiss
      </button>
    </section>
  );
}

export function DeniedNotice({ error }: { error: AppErrorDto }) {
  const d = error.denied_action;
  if (d === null) return null;
  return (
    <div className="denied">
      <strong>Access denied by AWS</strong>
      <div>
        Action: <code>{d.action}</code>
      </div>
      {d.resource !== null && (
        <div>
          Resource: <code>{d.resource}</code>
        </div>
      )}
      <div>Ask your administrator to allow this action, or use a profile that has it.</div>
    </div>
  );
}
