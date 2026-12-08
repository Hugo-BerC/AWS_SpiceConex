import { useState } from 'react';

const KEY = 'spiceconex.markerNoticeDismissed';

function dismissed(): boolean {
  try {
    return window.localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

/** One-time compact notice: with no production pattern, nothing is marked production. It sits in
 * the context bar's switcher row, has a glyph and text (not colour only) and stays until dismissed. */
export function MarkerNotice({
  patternsEmpty,
  onOpenSettings,
}: {
  patternsEmpty: boolean;
  onOpenSettings?: () => void;
}) {
  const [hidden, setHidden] = useState(dismissed);
  if (!patternsEmpty || hidden) return null;
  return (
    <div className="marker-notice" role="status">
      <span className="glyph">
        No production or read-only pattern set
        <span className="sr-only">, so no context is marked PRODUCTION.</span>
      </span>
      {onOpenSettings !== undefined && (
        <button type="button" className="link" aria-label="Open Settings" onClick={onOpenSettings}>
          Settings
        </button>
      )}
      <button
        type="button"
        onClick={() => {
          try {
            window.localStorage.setItem(KEY, '1');
          } catch {
            // Storage unavailable: the notice returns next start.
          }
          setHidden(true);
        }}
      >
        Dismiss
      </button>
    </div>
  );
}
