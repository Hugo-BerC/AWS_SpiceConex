import type { RunDto } from '../generated/RunDto';
import { useDialogFocus } from './useDialogFocus';

interface Props {
  runs: RunDto[];
  onStopAll: () => void;
  onCancel: () => void;
}

/** Quitting with sessions or tunnels running: list them, stop all or cancel. */
export function QuitDialog({ runs, onStopAll, onCancel }: Props) {
  const ref = useDialogFocus(onCancel);
  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-labelledby="quit-title"
      tabIndex={-1}
      className="dialog"
    >
      <div className="dialog-head">
        <h2 id="quit-title">Sessions and tunnels are still running</h2>
      </div>
      <div className="dialog-body">
        <ul className="run-list">
          {runs.map((r) => (
            <li key={r.run_id}>
              {r.kind} on {r.node_id} in {r.account_id} {r.region} ({r.state})
            </li>
          ))}
        </ul>
      </div>
      <div className="dialog-actions">
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        <button type="button" className="primary" onClick={onStopAll}>
          Stop all and quit
        </button>
      </div>
    </div>
  );
}
