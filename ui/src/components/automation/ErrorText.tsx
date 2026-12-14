import type { AppErrorDto } from '../../generated/AppErrorDto';

/** The message of one failed call, for the panel it belongs to. The rest of the screen keeps
 * working. Text children only. */
export function ErrorText({ error }: { error: AppErrorDto | null }) {
  if (error === null) return null;
  return (
    <p role="alert" className="error">
      {error.user_message}
      {error.denied_action !== null && (
        <>
          {' '}
          Denied action: <code>{error.denied_action.action}</code>
        </>
      )}
    </p>
  );
}
