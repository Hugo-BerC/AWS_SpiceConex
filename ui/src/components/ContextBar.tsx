import { useState } from 'react';
import type { ContextDto } from '../generated/ContextDto';
import type { ProfileDto } from '../generated/ProfileDto';

interface Props {
  context: ContextDto | null;
  profiles: ProfileDto[];
  signInPending: boolean;
  onSelect: (profile: string, region: string) => void;
  onSignIn: (profile: string) => void;
  onCancelSignIn: () => void;
}

/** Always visible. Shows the full account ID and, for production, text plus a border pattern. */
export function ContextBar({
  context,
  profiles,
  signInPending,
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
      {context?.production === true && (
        <div className="banner production" role="alert">
          <span aria-hidden="true">{'\u26A0 \u26A0 \u26A0 '}</span>
          PRODUCTION
          {context.matched_pattern !== null && ` (matches ${context.matched_pattern})`}
        </div>
      )}
      {context?.read_only === true && (
        <div className="banner read-only" role="status">
          READ-ONLY context: sessions and tunnels are disabled
        </div>
      )}
      <dl className="context-fields">
        <dt>Profile</dt>
        <dd data-testid="ctx-profile">{context?.profile ?? 'none'}</dd>
        <dt>Account</dt>
        <dd data-testid="ctx-account">{context?.account_id ?? 'none'}</dd>
        <dt>Region</dt>
        <dd data-testid="ctx-region">{context?.region ?? 'none'}</dd>
        <dt>Principal</dt>
        <dd data-testid="ctx-principal">{context?.principal_arn ?? 'none'}</dd>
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
        <button type="submit" disabled={chosen === '' || region.trim() === ''}>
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
      </form>
    </header>
  );
}
