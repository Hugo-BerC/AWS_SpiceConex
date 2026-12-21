import { act } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installNoReload } from './noReload';
import { matchesShortcut, SHORTCUTS, shortcutLabel } from './shortcuts';
import { terminalKeyHandler } from './components/Terminals';
import { createInputQueue, createSizeReporter } from './terminalIo';

const ev = (init: KeyboardEventInit) => new KeyboardEvent('keydown', init);

describe('app shortcut routing', () => {
  const ids = ['log', 'sessions-list', 'close-tab'] as const;
  const letter = { log: 'k', 'sessions-list': 'b', 'close-tab': 'w' } as const;

  it('macOS: only Cmd takes app shortcuts, Ctrl+K/B/W go to the shell, in and out of the terminal', () => {
    for (const id of ids) {
      const key = letter[id];
      for (const terminal of [false, true]) {
        expect(matchesShortcut(ev({ key, metaKey: true }), id, true, terminal)).toBe(true);
        expect(matchesShortcut(ev({ key, ctrlKey: true }), id, true, terminal)).toBe(false);
        expect(matchesShortcut(ev({ key, altKey: true }), id, true, terminal)).toBe(false);
      }
    }
    expect(matchesShortcut(ev({ key: '/', metaKey: true }), 'help', true, true)).toBe(true);
  });

  it('Windows and Linux: Ctrl takes them outside the terminal, Ctrl+Shift inside it', () => {
    for (const id of ids) {
      const key = letter[id];
      expect(matchesShortcut(ev({ key, ctrlKey: true }), id, false, false)).toBe(true);
      expect(matchesShortcut(ev({ key, ctrlKey: true }), id, false, true)).toBe(false);
      expect(
        matchesShortcut(
          ev({ key: key.toUpperCase(), ctrlKey: true, shiftKey: true }),
          id,
          false,
          true,
        ),
      ).toBe(true);
      expect(
        matchesShortcut(
          ev({ key: key.toUpperCase(), ctrlKey: true, shiftKey: true }),
          id,
          false,
          false,
        ),
      ).toBe(false);
    }
    // Ctrl+/ is the shell's undo (^_). Help needs Ctrl+Shift+/ (reported as "?") in the terminal.
    expect(matchesShortcut(ev({ key: '/', ctrlKey: true }), 'help', false, true)).toBe(false);
    expect(
      matchesShortcut(ev({ key: '?', ctrlKey: true, shiftKey: true }), 'help', false, true),
    ).toBe(true);
    expect(matchesShortcut(ev({ key: '/', ctrlKey: true }), 'help', false, false)).toBe(true);
  });

  it('derives the context from the event target', () => {
    const term = document.createElement('div');
    term.className = 'xterm';
    const area = document.createElement('textarea');
    term.appendChild(area);
    document.body.appendChild(term);
    let seen: boolean | null = null;
    area.addEventListener('keydown', (e) => {
      seen = matchesShortcut(e, 'log', false);
    });
    area.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true }));
    expect(seen).toBe(false);
    term.remove();
  });

  it('Help lists the right combination per platform', () => {
    const log = SHORTCUTS.find((s) => s.id === 'log');
    if (log === undefined) throw new Error('missing');
    expect(shortcutLabel(log, true)).toBe('Cmd+K');
    expect(shortcutLabel(log, false)).toBe('Ctrl+K (Ctrl+Shift+K in the terminal)');
  });
});

describe('no-reload and the terminal', () => {
  let off: () => void;
  beforeEach(() => {
    off = installNoReload(document);
  });
  afterEach(() => off());

  const press = (target: Element, init: KeyboardEventInit) => {
    const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
    target.dispatchEvent(e);
    return e;
  };

  it('the terminal receives Ctrl+R (reverse-i-search) and F5: nothing is prevented there', () => {
    const term = document.createElement('div');
    term.className = 'xterm';
    const area = document.createElement('textarea');
    term.appendChild(area);
    document.body.appendChild(term);
    expect(press(area, { key: 'r', ctrlKey: true }).defaultPrevented).toBe(false);
    expect(press(area, { key: 'F5' }).defaultPrevented).toBe(false);
    term.remove();
  });

  it('still blocks F5 and Ctrl+R outside the terminal on Windows and Linux', () => {
    const div = document.createElement('div');
    document.body.appendChild(div);
    expect(press(div, { key: 'F5' }).defaultPrevented).toBe(true);
    expect(press(div, { key: 'r', ctrlKey: true }).defaultPrevented).toBe(true);
    div.remove();
  });
});

describe('input queue', () => {
  it('sends the first key at once and joins keys typed while a send is in flight, in order', async () => {
    const sent: string[] = [];
    const resolvers: (() => void)[] = [];
    const send = (d: string) =>
      new Promise<void>((resolve) => {
        sent.push(d);
        resolvers.push(resolve);
      });
    const queue = createInputQueue(send, () => {});
    queue('a');
    expect(sent).toEqual(['a']);
    queue('b');
    queue('\u0012');
    expect(sent).toEqual(['a']);
    await act(async () => {
      resolvers[0]?.();
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(sent).toEqual(['a', 'b\u0012']);
  });
});

describe('size reporter', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('debounces, sends the final size, skips 0x0 and repeats', () => {
    const send = vi.fn();
    const r = createSizeReporter(send, 40);
    r.schedule(0, 0);
    r.schedule(Number.NaN, 80);
    r.flush();
    expect(send).not.toHaveBeenCalled();
    r.schedule(30, 100);
    r.schedule(31, 101);
    r.schedule(35, 120);
    expect(send).not.toHaveBeenCalled();
    vi.advanceTimersByTime(40);
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenLastCalledWith(35, 120);
    r.schedule(35, 120);
    vi.advanceTimersByTime(40);
    expect(send).toHaveBeenCalledTimes(1);
    r.schedule(35, 121);
    r.flush();
    expect(send).toHaveBeenLastCalledWith(35, 121);
  });
});

describe('terminal key handler', () => {
  const term = { hasSelection: () => false, getSelection: () => '' };
  it('passes every shell key through and releases only the app shortcuts', () => {
    const shellKeys: KeyboardEventInit[] = [
      ...'aekuwyrslcdz\\'.split('').map((key) => ({ key, ctrlKey: true })),
      { key: 'ArrowLeft', ctrlKey: true },
      { key: 'ArrowRight', ctrlKey: true },
      { key: '_', ctrlKey: true },
      { key: 'b', altKey: true },
      { key: 'f', altKey: true },
      { key: 'd', altKey: true },
      { key: 'Backspace', altKey: true },
      { key: '.', altKey: true },
      { key: 'Tab' },
      { key: 'Escape' },
      { key: 'Home' },
      { key: 'PageUp' },
    ];
    for (const mac of [true, false]) {
      const handler = terminalKeyHandler(term, mac);
      for (const init of shellKeys) expect(handler(ev(init))).toBe(true);
    }
    // Ctrl+K is the shell's kill-line on every platform.
    expect(terminalKeyHandler(term, true)(ev({ key: 'k', ctrlKey: true }))).toBe(true);
    expect(terminalKeyHandler(term, false)(ev({ key: 'k', ctrlKey: true }))).toBe(true);
    // Cmd+K on macOS and Ctrl+Shift+K elsewhere are released to the app.
    expect(terminalKeyHandler(term, true)(ev({ key: 'k', metaKey: true }))).toBe(false);
    expect(terminalKeyHandler(term, false)(ev({ key: 'K', ctrlKey: true, shiftKey: true }))).toBe(
      false,
    );
  });
  it('keeps Option combinations typeable on macOS and maps only word-editing keys', () => {
    const input = vi.fn();
    const t = { hasSelection: () => false, getSelection: () => '', input };
    const handler = terminalKeyHandler(t, true);
    // Spanish layout: | is Option+1, @ Option+2, # Option+3, \\ Option+Shift+º. They reach the terminal.
    for (const init of [
      { key: '|', code: 'Digit1', altKey: true },
      { key: '@', code: 'Digit2', altKey: true },
      { key: '#', code: 'Digit3', altKey: true },
      { key: '\\\\', code: 'Backquote', altKey: true, shiftKey: true },
      { key: '[', code: 'Digit5', altKey: true },
    ] as KeyboardEventInit[]) {
      expect(handler(ev(init))).toBe(true);
    }
    expect(input).not.toHaveBeenCalled();
    // Option+B/F/D/Backspace and Option+arrows send the Esc sequences a shell expects.
    for (const [code, seq] of [
      ['KeyB', '\u001bb'],
      ['KeyF', '\u001bf'],
      ['KeyD', '\u001bd'],
      ['Backspace', '\u001b\u007f'],
      ['ArrowLeft', '\u001bb'],
      ['ArrowRight', '\u001bf'],
    ] as const) {
      input.mockClear();
      expect(handler(ev({ key: 'x', code, altKey: true }))).toBe(false);
      expect(input).toHaveBeenCalledWith(seq, true);
    }
    // Not on Windows and Linux (AltGr is Ctrl+Alt there and must reach the layout).
    const other = terminalKeyHandler(t, false);
    input.mockClear();
    expect(other(ev({ key: 'b', code: 'KeyB', altKey: true }))).toBe(true);
    expect(other(ev({ key: '|', code: 'Digit1', altKey: true, ctrlKey: true }))).toBe(true);
    expect(input).not.toHaveBeenCalled();
  });
});
