import { useState } from 'react';
import type { AuditStatusDto } from '../generated/AuditStatusDto';
import { useDialogFocus } from './useDialogFocus';

interface Props {
  status: AuditStatusDto;
  onArchive: () => Promise<void>;
}

/** Shown for as long as the audit log is unavailable (a degraded start). It cannot be dismissed.
 * Sessions, tunnels, Run Command, Automation and writes are closed by the backend (the audit
 * intent record fails closed). Archiving renames the folder, never deletes it. */
export function AuditBanner({ status, onArchive }: Props) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const close = () => setAsking(false);
  const ref = useDialogFocus(close);
  return (
    <>
      <div className="banner audit-unavailable" role="alert">
        <span>Audit log unavailable: {status.reason ?? 'unknown reason'}.</span>{' '}
        <span>Sessions, tunnels, commands, automation and writes are disabled.</span>{' '}
        <button type="button" onClick={() => setAsking(true)}>
          Archive audit log and start a new one
        </button>
      </div>
      {asking && (
        <div
          ref={ref}
          role="dialog"
          aria-modal="true"
          aria-labelledby="audit-archive-title"
          tabIndex={-1}
          className="dialog"
        >
          <div className="dialog-head">
            <h2 id="audit-archive-title">Archive the audit log?</h2>
          </div>
          <div className="dialog-body">
            <p>
              The folder <code className="mono">{status.folder}</code> is renamed to{' '}
              <code className="mono">audit.broken-&lt;UTC time&gt;</code> next to it. Nothing is
              deleted. A new chain starts with an <code className="mono">audit_reset</code> record
              that names the archived folder and the reason.
            </p>
          </div>
          <div className="dialog-actions">
            <button type="button" onClick={close}>
              Cancel
            </button>
            <button
              type="button"
              className="primary"
              disabled={busy}
              onClick={() => {
                setBusy(true);
                onArchive().finally(() => {
                  setBusy(false);
                  setAsking(false);
                });
              }}
            >
              Archive and start a new log
            </button>
          </div>
        </div>
      )}
    </>
  );
}
