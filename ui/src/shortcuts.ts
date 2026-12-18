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

/** True when the event comes from inside an xterm.js terminal (its hidden textarea has focus). */
export function inTerminal(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest('.xterm') !== null;
}

/** Label for one shortcut, for example `Cmd+K` on macOS and `Ctrl+K` elsewhere. On Windows and
 * Linux a global shortcut needs Ctrl+Shift while the terminal has focus, and the label says so.
 * Keys listed as alternatives (Up, Down) are joined with a slash. */
export function shortcutLabel(s: Shortcut, mac: boolean = isMac()): string {
  if (!s.keys.includes('Mod')) return s.keys.join(' / ');
  const named = s.keys.map((k) => (k === 'Mod' ? (mac ? 'Cmd' : 'Ctrl') : k));
  const base = named.join('+');
  if (mac || !s.global) return base;
  const shifted = named.map((k) => (k === 'Ctrl' ? 'Ctrl+Shift' : k)).join('+');
  return `${base} (${shifted} in the terminal)`;
}

/** True when the keyboard event is the global shortcut `id`.
 *
 * macOS: Cmd only. Ctrl+K, Ctrl+B and Ctrl+W always belong to the shell.
 * Windows and Linux: Ctrl, no Shift, outside the terminal. With the terminal focused the shell
 * owns plain Ctrl+letter, so the shortcut needs Ctrl+Shift. */
export function matchesShortcut(
  e: KeyboardEvent,
  id: string,
  mac: boolean = isMac(),
  terminal: boolean = inTerminal(e.target),
): boolean {
  const s = SHORTCUTS.find((x) => x.id === id && x.global);
  const key = s?.keys.find((k) => k !== 'Mod');
  if (s === undefined || key === undefined) return false;
  const k = e.key.toLowerCase();
  if (mac) {
    return e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && k === key.toLowerCase();
  }
  if (e.metaKey || e.altKey || !e.ctrlKey) return false;
  if (terminal) {
    // Shift turns "/" into "?" on most layouts.
    const names = key === '/' ? ['/', '?'] : [key.toLowerCase()];
    return e.shiftKey && names.includes(k);
  }
  return !e.shiftKey && k === key.toLowerCase();
}
