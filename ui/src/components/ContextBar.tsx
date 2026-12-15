import { useMemo, useState, type ReactNode } from 'react';
import { usePreselectRegion } from './usePreselectRegion';
import type { ContextDto } from '../generated/ContextDto';
import type { ProfileDto } from '../generated/ProfileDto';
import type { ProfileListDto } from '../generated/ProfileListDto';
import { Combobox } from './Combobox';
import { ProfileDiscovery } from './ProfileDiscovery';
import { DiagnosticsPanel } from './DiagnosticsPanel';
import type { DiagnosticsDto } from '../generated/DiagnosticsDto';
import type { AppErrorDto } from '../generated/AppErrorDto';
import { AWS_REGIONS, DEFAULT_REGION } from '../regions';
import { isMac } from '../shortcuts';

const REGION_OPTIONS = AWS_REGIONS.map((r) => ({ value: r.code, label: r.code, hint: r.name }));

interface Props {
  context: ContextDto | null;
  profiles: ProfileDto[];
  discovery?: ProfileListDto | null;
  signInPending: boolean;
  /** Compact indicator shown at the end of the switcher row (the marker notice). */
  notice?: ReactNode;
  onSelect: (profile: string, region: string) => void;
  /** `signInPending` text: `started` (waiting for the browser) or `selecting` (CLI exited 0). */
  signInState?: string | null;
  /** Resolves true when the CLI exited 0: the bar then selects the context by itself. */
  onSignIn: (profile: string) => unknown;
  /** Collects the CLI diagnostics of the chosen profile. Opened from the Help panel. */
  loadDiagnostics?: (profile: string) => Promise<DiagnosticsDto>;
  showDiagnostics?: boolean;
  onCloseDiagnostics?: () => void;
  /** Why the last profile listing failed. Shown with a Retry button until a list loads. */
  profilesError?: AppErrorDto | null;
  /** Lists the profiles again. Also called when the dropdown opens while the list is empty. */
  onReloadProfiles?: () => void;
  onCancelSignIn: () => void;
  /** The profile's configured region, `null` when it has none. When given, choosing a profile
   * preselects that region (eu-west-1 when unset); the user can still change it. */
  loadRegion?: (profile: string) => Promise<string | null>;
  /** Opens the Create config file dialog. */
  onCreateConfig?: () => void;
}

/** Always visible. Shows the full account ID and, for production, text plus a border pattern. */
export function ContextBar({
  context,
  profiles,
  discovery = null,
  signInPending,
  signInState = null,
  loadDiagnostics,
  showDiagnostics = false,
  onCloseDiagnostics,
  profilesError = null,
  onReloadProfiles,
  notice,
  onSelect,
  onSignIn,
  onCancelSignIn,
  loadRegion,
  onCreateConfig,
}: Props) {
  const [profile, setProfile] = useState('');
  // The bar stays mounted for the whole app session. A profile with its own region preselects
  // it when the profile is chosen; otherwise the last chosen Region is kept.
  const [region, setRegion] = useState(DEFAULT_REGION);
  const chosen = profile !== '' ? profile : (profiles[0]?.name ?? '');
  usePreselectRegion(chosen, loadRegion, setRegion);
  const profileOptions = useMemo(
    () => profiles.map((p) => ({ value: p.name, label: p.name })),
    [profiles],
  );
  const chosenInfo = profiles.find((p) => p.name === chosen);
  return (
    <header
      className={context?.production === true ? 'context-bar production-frame' : 'context-bar'}
      aria-label="Context"
    >
      {context?.read_only === true && (
        <div className="banner read-only" role="status">
          READ-ONLY context: sessions and tunnels are disabled
        </div>
      )}
      {context?.production === true && (
        <div className="banner production" role="alert">
          <span aria-hidden="true">{'\u26A0 \u26A0 \u26A0 '}</span>
          PRODUCTION
          {context.matched_pattern !== null && ` (matches ${context.matched_pattern})`}
        </div>
      )}
      <dl className="context-facts">
        <div>
          <dt>Profile</dt>
          <dd data-testid="ctx-profile">{context?.profile ?? 'none'}</dd>
        </div>
        <div>
          <dt>Account</dt>
          <dd data-testid="ctx-account">{context?.account_id ?? 'none'}</dd>
        </div>
        <div>
          <dt>Region</dt>
          <dd data-testid="ctx-region">{context?.region ?? 'none'}</dd>
        </div>
        <div>
          <dt>Principal</dt>
          <dd data-testid="ctx-principal">{context?.principal_arn ?? 'none'}</dd>
        </div>
      </dl>
      <form
        className="context-form"
        onSubmit={(e) => {
          e.preventDefault();
          if (chosen !== '' && region.trim() !== '') onSelect(chosen, region.trim());
        }}
      >
        <Combobox
          label="Profile"
          className="profile-select"
          options={profileOptions}
          value={chosen}
          placeholder="type to search"
          onChange={setProfile}
          onOpen={() => {
            if (profiles.length === 0) onReloadProfiles?.();
          }}
        />
        <Combobox
          label="Region"
          className="region-select"
          options={REGION_OPTIONS}
          value={region}
          placeholder="type to search"
          onChange={setRegion}
        />
        <button type="submit" className="primary" disabled={chosen === '' || region.trim() === ''}>
          Select context
        </button>
        {signInPending ? (
          <button type="button" onClick={onCancelSignIn}>
            Cancel sign-in
          </button>
        ) : (
          <button
            type="button"
            disabled={chosen === ''}
            onClick={() => {
              const profileName = chosen;
              const regionName = region.trim();
              void Promise.resolve(onSignIn(profileName)).then((ok) => {
                if (ok === true && regionName !== '') onSelect(profileName, regionName);
              });
            }}
          >
            Sign in
          </button>
        )}
        {onCreateConfig !== undefined && (
          <button type="button" onClick={onCreateConfig}>
            Create config file
          </button>
        )}
        {notice}
        {chosenInfo !== undefined && (
          <span className="profile-detail" data-testid="profile-detail">
            <code className="profile-full-name">{chosenInfo.name}</code>{' '}
            {chosenInfo.kind !== 'unknown' && (
              <span className="profile-kind">{chosenInfo.kind}</span>
            )}{' '}
            <button
              type="button"
              onClick={() => void navigator.clipboard?.writeText(chosenInfo.name)}
            >
              Copy name
            </button>
          </span>
        )}{' '}
      </form>
      {signInPending && (
        <p role="status" data-testid="signin-status">
          {signInState === 'selecting'
            ? 'Signed in. Selecting the context…'
            : `Signing in with "aws sso login --profile ${chosen}": approve in the browser window that opened. This waits until the AWS CLI exits. Use Cancel sign-in to stop.`}
        </p>
      )}
      {profilesError !== null && (
        <section className="profile-error error" role="alert" aria-label="Profile list error">
          <strong>Could not list the AWS profiles: {profilesError.user_message}</strong>
          {profilesError.detail_redacted !== '' && <pre>{profilesError.detail_redacted}</pre>}
          <p>
            Open the log with {isMac() ? 'Cmd' : 'Ctrl'}+K to see the command, its exit code and its
            error output.
          </p>
          {onReloadProfiles !== undefined && (
            <button type="button" onClick={onReloadProfiles}>
              Retry
            </button>
          )}
        </section>
      )}
      {showDiagnostics && loadDiagnostics !== undefined && chosen !== '' && (
        <DiagnosticsPanel
          key={chosen}
          profile={chosen}
          load={loadDiagnostics}
          onClose={() => onCloseDiagnostics?.()}
        />
      )}
      <ProfileDiscovery discovery={discovery} />
    </header>
  );
}
