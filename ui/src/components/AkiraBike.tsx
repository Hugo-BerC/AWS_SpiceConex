/** The rider of the NeoTokyo skin: a low, long motorbike in side view with a red light trail. An
 * original drawing, decorative only (hidden from assistive technology). Every other skin hides it
 * with CSS, and NeoTokyo animates it only when motion is allowed. */
export function AkiraBike() {
  return (
    <div className="akira-ride" aria-hidden="true">
      <span className="akira-trail" />
      <svg className="akira-bike" viewBox="0 0 120 40" focusable="false">
        <path
          stroke="none"
          d="M10 27 C18 21 34 19 50 18 L66 11 C75 8 84 9 92 13 L112 22 L110 27 L86 24 L60 26 L40 30 L14 31 Z"
        />
        <path stroke="none" d="M88 13 L98 7 L103 9 L96 17 Z" />
        <circle cx="24" cy="31" r="7" fill="none" strokeWidth="3" />
        <circle cx="100" cy="31" r="7" fill="none" strokeWidth="3" />
        <circle cx="24" cy="31" r="2" stroke="none" />
        <circle cx="100" cy="31" r="2" stroke="none" />
      </svg>
    </div>
  );
}
