import type { RunDto } from '../generated/RunDto';

interface Props {
  runs: RunDto[];
  onStopAll: () => void;
  onCancel: () => void;
}

/** Quitting with sessions or tunnels running: list them, stop all or cancel. */
export function QuitDialog({ runs, onStopAll, onCancel }: Props) {
  return (
    <div role="dialog" aria-modal="true" aria-labelledby="quit-title" className="dialog">
      <h2 id="quit-title">Sessions and tunnels are still running</h2>
      <ul>
        {runs.map((r) => (
          <li key={r.run_id}>
            {r.kind} on {r.node_id} in {r.account_id} {r.region} ({r.state})
          </li>
        ))}
      </ul>
      <div className="dialog-actions">
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        <button type="button" onClick={onStopAll}>
          Stop all and quit
        </button>
      </div>
    </div>
  );
}
