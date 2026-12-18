// Release builds have no webview reload: the default context menu (with "Reload") and the reload keys
// would restart the UI and lose the user's tabs, filters and terminal views while sessions and tunnels
// keep running in the backend. Each screen has its own Refresh for AWS data. Dev builds keep both.

import { inTerminal, isMac } from './shortcuts';

/** True for the keys that make the webview reload the page: F5, Cmd+R on macOS, Ctrl+R elsewhere.
 * Ctrl+R on macOS is the shell's reverse-i-search and is never a reload key there. */
export function isReloadKey(
  e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey'>,
  mac: boolean = isMac(),
): boolean {
  if (e.key === 'F5') return true;
  const r = e.key === 'r' || e.key === 'R';
  return r && (mac ? e.metaKey : e.ctrlKey);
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
    // Inside the terminal every key belongs to the shell (Ctrl+R is reverse-i-search, F5 an escape
    // sequence). xterm already cancels the keys it sends, so the page does not reload. Cmd+R is
    // not a shell key, so it stays blocked there on macOS.
    if (inTerminal(e.target) && !(isMac() && e.metaKey)) return;
    if (isReloadKey(e)) e.preventDefault();
  };
  doc.addEventListener('contextmenu', onMenu);
  doc.addEventListener('keydown', onKey, true);
  return () => {
    doc.removeEventListener('contextmenu', onMenu);
    doc.removeEventListener('keydown', onKey, true);
  };
}
