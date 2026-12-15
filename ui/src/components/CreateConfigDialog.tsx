import { useState } from 'react';
import { api as realApi, toAppError } from '../api';
import type { AppErrorDto } from '../generated/AppErrorDto';
import type { ConfigDiscoverDto } from '../generated/ConfigDiscoverDto';
import type { ConfigPreviewDto } from '../generated/ConfigPreviewDto';
import type { ConfigSetupInput } from '../generated/ConfigSetupInput';
import type { ConfigWriteDto } from '../generated/ConfigWriteDto';
import { AWS_REGIONS, DEFAULT_REGION } from '../regions';
import { Combobox } from './Combobox';
import { useDialogFocus } from './useDialogFocus';

export type ConfigApi = Pick<
  typeof realApi,
  'configDiscover' | 'configPreview' | 'configWrite' | 'configCancel'
>;

const REGION_OPTIONS = AWS_REGIONS.map((r) => ({ value: r.code, label: r.code, hint: r.name }));
const ROLE_RE = /^[\w+=,.@-]{1,64}$/;
const ACCOUNT_RE = /^\d{12}$/;
const PROFILE_RE = /^[^\s[\]#;"'`\\]{1,128}$/;

/** Shown in the dialog (owner wording on access keys of the Organizations account). */
export const KEYS_NOTE =
  'The app lists your accounts from AWS Organizations using the Organizations account profile; you sign in to it with SSO in the browser. No access keys are typed or stored by SpiceConex.';

/** Problems the form can see before calling the backend, which validates again. */
export function formProblems(i: ConfigSetupInput): string[] {
  const out: string[] = [];
  if (!ROLE_RE.test(i.role_name) || i.role_name.startsWith('-'))
    out.push('Role name: 1 to 64 letters, digits or + = , . @ _ -');
  if (!/^https:\/\/[A-Za-z0-9.-]+\.[A-Za-z0-9-]+(\/\S*)?$/.test(i.start_url))
    out.push('SSO start URL: an https:// URL, usually https://<name>.awsapps.com/start');
  if (!ACCOUNT_RE.test(i.org_account_id)) out.push('Organizations account ID: 12 digits');
  if (!PROFILE_RE.test(i.org_profile) || i.org_profile.startsWith('-'))
    out.push('Organizations account profile: a name without spaces');
  return out;
}

const STATUS_MARK: Record<string, string> = {
  New: '+ new',
  Update: '~ update',
  Unchanged: '= unchanged',
  Conflict: '! conflict',
  Skipped: '- skipped',
};

interface Props {
  api?: ConfigApi;
  onClose: () => void;
  /** Called after profiles were written, so the caller refreshes the profile list. */
  onWritten: () => void;
}

type Step = 'form' | 'preview' | 'done';

/** Create config file (ADR-0019): generate inline IAM Identity Center profiles for every
 * account of an AWS Organization, preview them, and write them through the AWS CLI. */
export function CreateConfigDialog({ api = realApi, onClose, onWritten }: Props) {
  const [roleName, setRoleName] = useState('');
  const [startUrl, setStartUrl] = useState('');
  const [region, setRegion] = useState(DEFAULT_REGION);
  const [ssoRegion, setSsoRegion] = useState(DEFAULT_REGION);
  const [orgAccount, setOrgAccount] = useState('');
  const [orgProfile, setOrgProfile] = useState('');
  const [manual, setManual] = useState(false);
  const [manualText, setManualText] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [problems, setProblems] = useState<string[]>([]);
  const [step, setStep] = useState<Step>('form');
  const [found, setFound] = useState<ConfigDiscoverDto | null>(null);
  const [preview, setPreview] = useState<ConfigPreviewDto | null>(null);
  const [inactive, setInactive] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [result, setResult] = useState<ConfigWriteDto | null>(null);

  // While signing in or listing, Cancel stops that (the CLI child is killed) and keeps the form.
  const close = () => {
    if (busy) {
      void api.configCancel().catch(() => undefined);
      return;
    }
    onClose();
  };
  const ref = useDialogFocus(close);

  const input: ConfigSetupInput = {
    start_url: startUrl.trim(),
    sso_region: ssoRegion,
    region,
    role_name: roleName.trim(),
    org_account_id: orgAccount.trim(),
    org_profile: orgProfile.trim(),
  };

  const loadPreview = async (includeInactive: boolean) => {
    const p = await api.configPreview(input, includeInactive);
    setPreview(p);
    setSelected(
      new Set(p.rows.filter((r) => r.status === 'New' || r.status === 'Update').map((r) => r.name)),
    );
    setStep('preview');
  };

  const discover = async () => {
    const found = formProblems(input);
    setProblems(found);
    if (found.length > 0) return;
    setBusy(true);
    setError(null);
    try {
      const d = await api.configDiscover(input, manual ? manualText : null);
      setFound(d);
      await loadPreview(inactive);
    } catch (e) {
      const err = toAppError(e);
      setError(err);
      // Listing denied: offer the pasted list at once.
      if (err.kind === 'AccessDenied' || err.kind === 'NotFound') setManual(true);
    } finally {
      setBusy(false);
    }
  };

  const write = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await api.configWrite([...selected]);
      setResult(r);
      setStep('done');
      onWritten();
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setBusy(false);
    }
  };

  const toggle = (name: string) =>
    setSelected((s) => {
      const n = new Set(s);
      if (n.has(name)) n.delete(name);
      else n.add(name);
      return n;
    });

  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-labelledby="cfg-title"
      tabIndex={-1}
      className="dialog wide"
    >
      <div className="dialog-head">
        <h2 id="cfg-title">Create config file</h2>
      </div>
      <div className="dialog-body">
        {error !== null && (
          <p role="alert" className="error">
            {error.user_message}
          </p>
        )}
        {step === 'form' && (
          <div className="stack">
            <p className="hint" data-testid="keys-note">
              {KEYS_NOTE}
            </p>
            <label>
              Role name (permission set)
              <input
                value={roleName}
                placeholder="AWSAdministratorAccess"
                onChange={(e) => setRoleName(e.target.value)}
              />
            </label>
            <label>
              SSO start URL
              <input
                value={startUrl}
                placeholder="https://my-org.awsapps.com/start"
                onChange={(e) => setStartUrl(e.target.value)}
              />
            </label>
            <Combobox
              label="Default region"
              options={REGION_OPTIONS}
              value={region}
              onChange={setRegion}
            />
            <Combobox
              label="SSO region (IAM Identity Center)"
              options={REGION_OPTIONS}
              value={ssoRegion}
              onChange={setSsoRegion}
            />
            <label>
              Organizations account ID (management or delegated administrator)
              <input
                value={orgAccount}
                inputMode="numeric"
                placeholder="123456789012"
                onChange={(e) => setOrgAccount(e.target.value)}
              />
            </label>
            <label>
              Organizations account profile name (its account name)
              <input
                value={orgProfile}
                placeholder="my-management-account"
                onChange={(e) => setOrgProfile(e.target.value)}
              />
            </label>
            <label className="choice">
              <input
                type="checkbox"
                checked={manual}
                onChange={(e) => setManual(e.target.checked)}
              />
              <span>Enter the accounts by hand instead of listing them from AWS Organizations</span>
            </label>
            {manual && (
              <label>
                Accounts, one per line: account ID, then account name
                <textarea
                  value={manualText}
                  placeholder={'111111111111 shared-services\n222222222222 workload-prod'}
                  onChange={(e) => setManualText(e.target.value)}
                />
              </label>
            )}
            {problems.length > 0 && (
              <ul className="error" aria-label="Form problems">
                {problems.map((p) => (
                  <li key={p}>{p}</li>
                ))}
              </ul>
            )}
            {busy && !manual && (
              <p role="status">Waiting for the browser sign-in, then listing accounts…</p>
            )}
          </div>
        )}
        {step === 'preview' && preview !== null && (
          <div className="stack">
            {preview.start_url_warning !== null && (
              <p role="status" className="warning">
                {preview.start_url_warning}
              </p>
            )}
            {found?.org_profile_written === true && (
              <p>
                Profile <code>{input.org_profile}</code> was written first to sign in
                {found.backup_path !== null && (
                  <>
                    {' '}
                    (backup <code>{found.backup_path}</code>)
                  </>
                )}
                .
              </p>
            )}
            <p>
              Target file: <code data-testid="cfg-path">{preview.path ?? 'unknown'}</code>. A backup
              is made before writing. Profiles not selected are not touched and nothing is deleted.
            </p>
            <label className="choice">
              <input
                type="checkbox"
                checked={inactive}
                onChange={(e) => {
                  const v = e.target.checked;
                  setInactive(v);
                  loadPreview(v).catch((err: unknown) => setError(toAppError(err)));
                }}
              />
              <span>Include accounts that are not active (for example SUSPENDED)</span>
            </label>
            <table className="data">
              <thead>
                <tr>
                  <th scope="col">Write</th>
                  <th scope="col">Profile</th>
                  <th scope="col">Account</th>
                  <th scope="col">Name</th>
                  <th scope="col">Change</th>
                </tr>
              </thead>
              <tbody>
                {preview.rows.map((r) => {
                  const writable = r.status === 'New' || r.status === 'Update';
                  return (
                    <tr key={r.name} data-status={r.status}>
                      <td>
                        <input
                          type="checkbox"
                          aria-label={`Write ${r.name}`}
                          disabled={!writable}
                          checked={writable && selected.has(r.name)}
                          onChange={() => toggle(r.name)}
                        />
                      </td>
                      <td>
                        <code>{r.name}</code>
                      </td>
                      <td>{r.account_id}</td>
                      <td>
                        {r.account_name}
                        {r.account_status !== 'ACTIVE' && ` (${r.account_status})`}
                      </td>
                      <td>
                        {STATUS_MARK[r.status] ?? r.status}
                        {r.status === 'Update' && `: ${r.keys.join(', ')}`}
                        {r.note !== null && ` (${r.note})`}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
        {step === 'done' && result !== null && (
          <div className="stack" role="status">
            <p>
              Wrote {result.written.length} profile{result.written.length === 1 ? '' : 's'}. Sign in
              with <code>aws sso login --profile &lt;name&gt;</code> or the Sign in button.
            </p>
            {result.backup_path !== null ? (
              <p>
                Backup: <code>{result.backup_path}</code>. To restore, copy it back over the config
                file.
              </p>
            ) : (
              <p>There was no config file before, so no backup was needed.</p>
            )}
          </div>
        )}
      </div>
      <div className="dialog-actions">
        <button type="button" onClick={close}>
          {step === 'done' ? 'Close' : busy ? 'Cancel sign-in' : 'Cancel'}
        </button>
        {step === 'form' && (
          <button type="button" className="primary" disabled={busy} onClick={() => void discover()}>
            {manual ? 'Preview profiles' : 'Sign in and list accounts'}
          </button>
        )}
        {step === 'preview' && (
          <>
            <button type="button" disabled={busy} onClick={() => setStep('form')}>
              Back
            </button>
            <button
              type="button"
              className="primary"
              disabled={busy || selected.size === 0}
              onClick={() => void write()}
            >
              Write {selected.size} profile{selected.size === 1 ? '' : 's'}
            </button>
          </>
        )}
      </div>
    </div>
  );
}
