import type { DiagnosisDto } from '../generated/DiagnosisDto';
import { StateChip, type ChipState } from './StateChip';

/** What `Fleet` knows about one requested diagnosis. The fetch is started by the user's click and
 * never again until the user retries (requirement 6.5). */
export type DiagState =
  | { status: 'loading' }
  | { status: 'ready'; data: DiagnosisDto }
  | { status: 'error'; message: string };

interface Props {
  nodeId: string;
  /** `null` while the user has not opened the panel for this node (inspector copy only). */
  state: DiagState | null;
  /** Buttons are rendered only in the expansion row. The inspector copy is aria-hidden. */
  interactive: boolean;
  panelId?: string;
  onRetry?: () => void;
  onRefreshFleet?: () => void;
}

/** Status words come from the closed message table in `core`. Unknown words fall back to `unknown`. */
function chipState(status: string): ChipState {
  switch (status) {
    case 'Problem':
      return 'not-ready';
    case 'Clear':
      return 'ready';
    case 'Note':
      return 'unmanaged';
    default:
      return 'unknown';
  }
}

/** "Why not reachable?" for one node. Every value is a React text child: AWS-supplied strings never
 * become markup, and documentation links are copyable text, never opened by the app. */
export function Diagnosis({ nodeId, state, interactive, panelId, onRetry, onRefreshFleet }: Props) {
  return (
    <section className="diagnosis" id={panelId} aria-label={`Why not reachable? ${nodeId}`}>
      <h3>Why not reachable?</h3>
      {state === null && (
        <p className="diagnosis-hint">
          Use the “Why not reachable?” button in the row to read the checks for this node.
        </p>
      )}
      {state?.status === 'loading' && <p role="status">Reading loaded data</p>}
      {state?.status === 'error' && (
        <div className="diagnosis-error">
          <p role="alert">{state.message}</p>
          {interactive && onRetry !== undefined && (
            <button type="button" onClick={onRetry}>
              Retry
            </button>
          )}
        </div>
      )}
      {state?.status === 'ready' && (
        <>
          <p className="diagnosis-headline">{state.data.headline.message}</p>
          <p className="diagnosis-age">
            Based on the fleet loaded at {state.data.loaded_at} UTC
            {interactive && onRefreshFleet !== undefined && (
              <>
                {' '}
                <button type="button" onClick={onRefreshFleet}>
                  Refresh fleet
                </button>
              </>
            )}
          </p>
          <ul className="diagnosis-findings">
            {state.data.findings.map((f) => (
              <li key={f.check} className="diagnosis-finding" data-status={f.status}>
                <StateChip state={chipState(f.status)}>{f.status}</StateChip>{' '}
                <span className="diagnosis-message">{f.message}</span>
                {f.why_unknown !== null && <p className="diagnosis-why">{f.why_unknown}</p>}
                {f.evidence.length > 0 && (
                  <dl className="diagnosis-evidence">
                    {f.evidence.map((e, i) => (
                      <div key={`${e.label}-${i}`}>
                        <dt>{e.label}</dt>
                        <dd>{e.value}</dd>
                      </div>
                    ))}
                  </dl>
                )}
                {f.link !== null && (
                  <p className="diagnosis-link">
                    Documentation: <code>{f.link}</code>
                  </p>
                )}
              </li>
            ))}
          </ul>
          <h4>Not checked by this app</h4>
          <ul className="diagnosis-not-checked">
            {state.data.not_checked.map((t) => (
              <li key={t}>{t}</li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
