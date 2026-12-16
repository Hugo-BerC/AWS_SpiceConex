import { useEffect, useState } from 'react';
import type { DiagnosticsDto } from '../generated/DiagnosticsDto';
import type { CliRunDto } from '../generated/CliRunDto';

interface Props {
  profile: string;
  /** Principal ARN of the selected context when it is this profile. Shown here, not in the bar. */
  principal?: string | null;
  load: (profile: string) => Promise<DiagnosticsDto>;
  onClose: () => void;
}

function run(label: string, r: CliRunDto | null) {
  if (r === null) return <li>{label}: not run yet</li>;
  return (
    <li>
      {label}: exit code{' '}
      {r.exit_code === null ? 'none (killed, timed out or not started)' : r.exit_code}
      {r.detail !== '' && <pre className="diag-pre">{r.detail}</pre>}
    </li>
  );
}

/** What the AWS CLI child is, and how its last runs ended. Backend-redacted text, shown as text. */
export function DiagnosticsPanel({ profile, principal, load, onClose }: Props) {
  const [d, setD] = useState<DiagnosticsDto | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    load(profile).then(
      (r) => {
        if (current) setD(r);
      },
      () => {
        if (current) setFailed('Could not collect diagnostics.');
      },
    );
    return () => {
      current = false;
    };
  }, [profile, load]);
  return (
    <section className="profile-discovery" aria-label="Diagnostics">
      <p>
        <strong>Diagnostics</strong> for profile <code>{profile}</code>{' '}
        <button type="button" onClick={onClose}>
          Close diagnostics
        </button>
      </p>
      {principal !== null && principal !== undefined && (
        <p>
          Principal: <code data-testid="diag-principal">{principal}</code>{' '}
          <button type="button" onClick={() => void navigator.clipboard?.writeText(principal)}>
            Copy principal
          </button>
        </p>
      )}
      {failed !== null && <p role="alert">{failed}</p>}
      {d === null && failed === null && <p>Collecting…</p>}
      {d !== null && (
        <>
          <p data-testid="diag-path">
            AWS CLI: <code>{d.aws_path ?? 'not found'}</code> ({d.aws_version ?? 'version unknown'})
          </p>
          <p data-testid="diag-config">
            Config file the CLI reads: <code>{d.config_path ?? 'unknown'}</code>
          </p>
          <p>aws configure list (values masked):</p>
          <pre className="diag-pre" data-testid="diag-list">
            {d.configure_list.join('\n')}
          </pre>
          <ul>
            {run('Last list-profiles', d.last_list_profiles)}
            {run('Last sso login', d.last_sso_login)}
          </ul>
        </>
      )}
    </section>
  );
}
