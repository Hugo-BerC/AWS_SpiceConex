import { useState } from 'react';

const KEY = 'spiceconex.markerNoticeDismissed';

function dismissed(): boolean {
  try {
    return window.localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

/** One-time notice: with no production pattern, nothing is marked production. */
export function MarkerNotice({ patternsEmpty }: { patternsEmpty: boolean }) {
  const [hidden, setHidden] = useState(dismissed);
  if (!patternsEmpty || hidden) return null;
  return (
    <div className="notice" role="status">
      No production or read-only pattern is set, so no context is marked PRODUCTION. Add patterns in
      Settings.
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
