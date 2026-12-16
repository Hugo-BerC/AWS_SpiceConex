import { SHORTCUTS, shortcutLabel } from '../shortcuts';
import { useDialogFocus } from './useDialogFocus';

interface Props {
  onClose: () => void;
  /** Opens the Diagnostics panel of the context bar. */
  onOpenDiagnostics: () => void;
  /** Shows the notices the user dismissed again. */
  onRestoreNotices?: () => void;
  /** Overrides the platform detection (tests). */
  mac?: boolean;
}

/** Keyboard shortcuts, generated from the shortcut registry, and a pointer to the user guide. */
export function HelpPanel({ onClose, onOpenDiagnostics, onRestoreNotices, mac }: Props) {
  const ref = useDialogFocus(onClose);
  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-labelledby="help-title"
      tabIndex={-1}
      className="dialog help-panel"
    >
      <div className="dialog-head">
        <h2 id="help-title">Help</h2>
      </div>
      <div className="dialog-body">
        <h3>Keyboard shortcuts</h3>
        <table className="help-shortcuts">
          <tbody>
            {SHORTCUTS.map((s) => (
              <tr key={s.id}>
                <th scope="row">
                  <kbd>{shortcutLabel(s, mac)}</kbd>
                </th>
                <td>{s.description}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <h3>More</h3>
        {onRestoreNotices !== undefined && (
          <p>
            <button type="button" onClick={onRestoreNotices}>
              Show dismissed notices
            </button>
          </p>
        )}
        <p>
          The user guide is in the docs folder of the project, file{' '}
          <code>docs/19-user-guide.md</code>. It covers profiles, sign-in, sessions, tunnels and the
          audit log.
        </p>
        <p>
          <button
            type="button"
            onClick={() => {
              onClose();
              onOpenDiagnostics();
            }}
          >
            Diagnostics
          </button>{' '}
          shows the AWS CLI path, version and the last profile and sign-in runs.
        </p>
      </div>
      <div className="dialog-actions">
        <button type="button" className="primary" onClick={onClose}>
          Close
        </button>
      </div>
    </div>
  );
}
