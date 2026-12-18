import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';
import { clearDocumentCache } from './components/automation/documentCache';

// The backend is never reached in component tests: `invoke` and `listen` are mocks, and the
// tests push events through `emitBackendEvent` (src/test-utils.ts).
type Handler = (e: { payload: unknown }) => void;
const registry = new Map<string, Set<Handler>>();
(globalThis as { __tauriHandlers?: Map<string, Set<Handler>> }).__tauriHandlers = registry;

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, cb: Handler) => {
    const set = registry.get(name) ?? new Set<Handler>();
    set.add(cb);
    registry.set(name, set);
    return () => {
      set.delete(cb);
    };
  }),
}));

// jsdom has no canvas or matchMedia, so xterm.js cannot run here. Tests that care about the
// terminal mock it themselves (components/Terminals.test.tsx).
vi.mock('@xterm/xterm', () => ({
  Terminal: class {
    rows = 24;
    cols = 80;
    loadAddon() {}
    attachCustomKeyEventHandler() {}
    open() {}
    onData() {
      return { dispose() {} };
    }
    onResize() {
      return { dispose() {} };
    }
    write() {}
    dispose() {}
  },
}));
vi.mock('@xterm/addon-fit', () => ({
  FitAddon: class {
    fit() {}
  },
}));

afterEach(() => {
  cleanup();
  clearDocumentCache();
  registry.clear();
  window.localStorage.clear();
});
