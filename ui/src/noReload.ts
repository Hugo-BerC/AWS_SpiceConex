// Release builds have no webview reload: the default context menu (with "Reload") and the reload keys
// would restart the UI and lose the user's tabs, filters and terminal views while sessions and tunnels
// keep running in the backend. Each screen has its own Refresh for AWS data. Dev builds keep both.

/** True for the keys that make the webview reload the page. */
export function isReloadKey(e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey'>): boolean {
  if (e.key === 'F5') return true;
  return (e.ctrlKey || e.metaKey) && (e.key === 'r' || e.key === 'R');
}

/** Text fields keep the native menu (copy, paste); everywhere else it is suppressed. */
export function keepsNativeMenu(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  return target.closest('input, textarea, [contenteditable="true"], .xterm') !== null;
}

export function installNoReload(doc: Document = document): () => void {
  const onMenu = (e: MouseEvent) => {
    if (!keepsNativeMenu(e.target)) e.preventDefault();
  };
  const onKey = (e: KeyboardEvent) => {
    if (isReloadKey(e)) e.preventDefault();
  };
  doc.addEventListener('contextmenu', onMenu);
  doc.addEventListener('keydown', onKey, true);
  return () => {
    doc.removeEventListener('contextmenu', onMenu);
    doc.removeEventListener('keydown', onKey, true);
  };
}
