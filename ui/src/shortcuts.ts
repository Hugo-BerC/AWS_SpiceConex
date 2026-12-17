/** The one list of keyboard shortcuts. The Help panel renders it and the global key handler in App
 * matches against it, so a shortcut cannot be listed without working or work without being listed.
 * `Mod` is Cmd on macOS and Ctrl elsewhere. */
export interface Shortcut {
  id: string;
  /** Key names. `Mod` becomes Cmd or Ctrl. */
  keys: string[];
  description: string;
  /** True when App handles it on the whole window. The rest are listed for lists and dialogs. */
  global: boolean;
}

export const SHORTCUTS: Shortcut[] = [
  { id: 'log', keys: ['Mod', 'K'], description: 'Show or hide the log panel', global: true },
  { id: 'help', keys: ['Mod', '/'], description: 'Show or hide this help', global: true },
  {
    id: 'sessions-list',
    keys: ['Mod', 'B'],
    description: 'Collapse or expand the session list',
    global: true,
  },
  {
    id: 'close-tab',
    keys: ['Mod', 'W'],
    description: 'Close the active Inventory result tab (middle-click on a tab also closes it)',
    global: true,
  },
  {
    id: 'escape',
    keys: ['Esc'],
    description: 'Close the open dialog, panel or list',
    global: false,
  },
  { id: 'move', keys: ['Up', 'Down'], description: 'Move in a dropdown list', global: false },
  {
    id: 'choose',
    keys: ['Enter'],
    description: 'Choose the highlighted item in a list',
    global: false,
  },
  {
    id: 'edges',
    keys: ['Home', 'End'],
    description: 'Jump to the first or last list item',
    global: false,
  },
];

export function isMac(): boolean {
  return /mac/i.test(navigator.platform);
}

/** Label for one shortcut, for example `Cmd+K` on macOS and `Ctrl+K` elsewhere. Keys listed as
 * alternatives (Up, Down) are joined with a slash. */
export function shortcutLabel(s: Shortcut, mac: boolean = isMac()): string {
  const named = s.keys.map((k) => (k === 'Mod' ? (mac ? 'Cmd' : 'Ctrl') : k));
  return s.keys.includes('Mod') ? named.join('+') : named.join(' / ');
}

/** True when the keyboard event is the global shortcut `id` (Cmd or Ctrl, no Alt or Shift). */
export function matchesShortcut(e: KeyboardEvent, id: string): boolean {
  const s = SHORTCUTS.find((x) => x.id === id && x.global);
  const key = s?.keys.find((k) => k !== 'Mod');
  if (s === undefined || key === undefined) return false;
  return (
    (e.ctrlKey || e.metaKey) &&
    !e.altKey &&
    !e.shiftKey &&
    e.key.toLowerCase() === key.toLowerCase()
  );
}
