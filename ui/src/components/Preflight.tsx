import type { PreflightDto } from '../generated/PreflightDto';

interface Props {
  report: PreflightDto | null;
  onRecheck: () => void;
}

/** Findings with install links as text to copy. Nothing is opened or downloaded. */
export function Preflight({ report, onRecheck }: Props) {
  return (
    <section aria-label="Preflight">
      <h2>Preflight</h2>
      {report === null ? (
        <p>Checking…</p>
      ) : (
        <>
          <p>
            AWS CLI: {report.cli_version ?? 'not found'}. Session Manager plugin:{' '}
            {report.plugin_version ?? 'not found'}.
          </p>
          {report.connect_allowed ? (
            <p role="status">Preflight OK. Sessions and tunnels are enabled.</p>
          ) : (
            <p role="alert">Sessions and tunnels are disabled until these are fixed:</p>
          )}
          <ul>
            {report.findings.map((f) => (
              <li key={`${f.tool}-${f.kind}`}>
                {f.message}. Install guide (copy and open in a browser):{' '}
                <code>{f.install_url}</code>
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
      <button type="button" onClick={onRecheck}>
        Check again
      </button>
    </section>
  );
}
