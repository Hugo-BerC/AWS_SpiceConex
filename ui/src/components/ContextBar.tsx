import { useState, type ReactNode } from 'react';
import type { ContextDto } from '../generated/ContextDto';
import type { ProfileDto } from '../generated/ProfileDto';
import type { ProfileListDto } from '../generated/ProfileListDto';
import { ProfileDiscovery } from './ProfileDiscovery';

interface Props {
  context: ContextDto | null;
  profiles: ProfileDto[];
  discovery?: ProfileListDto | null;
  signInPending: boolean;
  /** Compact indicator shown at the end of the switcher row (the marker notice). */
  notice?: ReactNode;
  onSelect: (profile: string, region: string) => void;
  onSignIn: (profile: string) => void;
  onCancelSignIn: () => void;
}

/** Always visible. Shows the full account ID and, for production, text plus a border pattern. */
export function ContextBar({
  context,
  profiles,
  discovery = null,
  signInPending,
  notice,
  onSelect,
  onSignIn,
  onCancelSignIn,
}: Props) {
  const [profile, setProfile] = useState('');
  const [region, setRegion] = useState('');
  const chosen = profile !== '' ? profile : (profiles[0]?.name ?? '');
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
        <label>
          Profile
          <select value={chosen} onChange={(e) => setProfile(e.target.value)}>
            {profiles.map((p) => (
              <option key={p.name} value={p.name}>
                {p.name} ({p.kind})
              </option>
            ))}
          </select>
        </label>
        <label>
          Region
          <input
            value={region}
            placeholder="us-east-1"
            onChange={(e) => setRegion(e.target.value)}
          />
        </label>
        <button type="submit" className="primary" disabled={chosen === '' || region.trim() === ''}>
          Select context
        </button>
        {signInPending ? (
          <button type="button" onClick={onCancelSignIn}>
            Cancel sign-in
          </button>
        ) : (
          <button type="button" disabled={chosen === ''} onClick={() => onSignIn(chosen)}>
            Sign in
          </button>
        )}
        {notice}
      </form>
      <ProfileDiscovery discovery={discovery} />
    </header>
  );
}
