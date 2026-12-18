import { describe, expect, it } from 'vitest';
import { installNoReload, isReloadKey, keepsNativeMenu } from './noReload';

describe('noReload', () => {
  it('detects the reload keys', () => {
    expect(isReloadKey({ key: 'F5', ctrlKey: false, metaKey: false }, true)).toBe(true);
    expect(isReloadKey({ key: 'r', ctrlKey: true, metaKey: false }, false)).toBe(true);
    expect(isReloadKey({ key: 'R', ctrlKey: false, metaKey: true }, true)).toBe(true);
    // Ctrl+R on macOS is reverse-i-search, Cmd+R on Windows and Linux is not a reload key.
    expect(isReloadKey({ key: 'r', ctrlKey: true, metaKey: false }, true)).toBe(false);
    expect(isReloadKey({ key: 'r', ctrlKey: false, metaKey: true }, false)).toBe(false);
    expect(isReloadKey({ key: 'r', ctrlKey: false, metaKey: false }, true)).toBe(false);
    expect(isReloadKey({ key: 'k', ctrlKey: false, metaKey: true }, true)).toBe(false);
  });

  it('keeps the native menu only in text fields and the terminal', () => {
    const input = document.createElement('input');
    const div = document.createElement('div');
    const term = document.createElement('div');
    term.className = 'xterm';
    const inner = document.createElement('span');
    term.appendChild(inner);
    expect(keepsNativeMenu(input)).toBe(true);
    expect(keepsNativeMenu(inner)).toBe(true);
    expect(keepsNativeMenu(div)).toBe(false);
    expect(keepsNativeMenu(null)).toBe(false);
  });

  it('prevents the context menu and reload keys outside text fields', () => {
    const off = installNoReload(document);
    const div = document.createElement('div');
    document.body.appendChild(div);
    const menu = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    div.dispatchEvent(menu);
    expect(menu.defaultPrevented).toBe(true);
    const input = document.createElement('input');
    document.body.appendChild(input);
    const menuInInput = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    input.dispatchEvent(menuInInput);
    expect(menuInInput.defaultPrevented).toBe(false);
    const key = new KeyboardEvent('keydown', {
      key: 'r',
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    div.dispatchEvent(key);
    expect(key.defaultPrevented).toBe(true);
    off();
    div.remove();
    input.remove();
  });
});
