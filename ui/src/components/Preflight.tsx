import type { PreflightDto } from '../generated/PreflightDto';
import { StateChip } from './StateChip';

interface Props {
  report: PreflightDto | null;
  onRecheck: () => void;
}

/** Findings with install links as text to copy. Nothing is opened or downloaded. */
export function Preflight({ report, onRecheck }: Props) {
  return (
    <section aria-label="Preflight" className="narrow">
      <div className="screen-head">
        <h2>Preflight</h2>
      </div>
      {report === null ? (
        <p>Checking…</p>
      ) : (
        <>
          <p>
            AWS CLI: {report.cli_version ?? 'not found'}. Session Manager plugin:{' '}
            {report.plugin_version ?? 'not found'}.
          </p>
          {report.connect_allowed ? (
            <p role="status">
              <StateChip state="ready">Preflight OK. Sessions and tunnels are enabled.</StateChip>
            </p>
          ) : (
            <p role="alert">
              <StateChip state="not-ready">
                Sessions and tunnels are disabled until these are fixed:
              </StateChip>
            </p>
          )}
          <ul className="rows">
            {report.findings.map((f) => (
              <li key={`${f.tool}-${f.kind}`}>
                <span className="grow">
                  {f.message}. Install guide (copy and open in a browser):{' '}
                  <code>{f.install_url}</code>
                </span>
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(f.install_url);
                  }}
                >
                  Copy link
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      <p>
        <button type="button" onClick={onRecheck}>
          Check again
        </button>
      </p>
    </section>
  );
}
