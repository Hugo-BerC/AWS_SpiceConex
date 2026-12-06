// Stand-in for the Tauri webview bridge (ADR-0012). It is injected into the page before any
// script runs and implements only what `@tauri-apps/api` calls: `invoke`, `transformCallback`,
// the event plugin's listen/unlisten and `unregisterListener`. Every other command is forwarded
// through one exposed function to the stdio demo host, which accepts only the closed command list.
// The page gets no other capability: no file, no process, no network.

/** Source of the init script. `invokeName` is the name of the function the driver exposes. */
export function shimSource(invokeName) {
  return `(() => {
  const callbacks = new Map();
  const listeners = new Map();
  let next = 1;
  const state = { violations: [], lastFleet: null };
  window.__e2e = state;
  window.addEventListener('securitypolicyviolation', (e) => {
    state.violations.push({ directive: e.violatedDirective, blocked: String(e.blockedURI || '').slice(0, 80) });
  });
  window.__TAURI_INTERNALS__ = {
    transformCallback(cb, once) {
      const id = next++;
      callbacks.set(id, (arg) => {
        if (once) callbacks.delete(id);
        return cb(arg);
      });
      return id;
    },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc(p) { return String(p); },
    invoke(cmd, args) {
      if (cmd === 'plugin:event|listen') {
        const set = listeners.get(args.event) || new Set();
        set.add(args.handler);
        listeners.set(args.event, set);
        return Promise.resolve(args.handler);
      }
      if (cmd === 'plugin:event|unlisten') {
        listeners.get(args.event)?.delete(args.eventId);
        return Promise.resolve(null);
      }
      return window[${JSON.stringify(invokeName)}](cmd, args === undefined ? {} : args).then((r) => {
        if (r.err !== undefined) throw r.err;
        return r.ok;
      });
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener(event, id) { listeners.get(event)?.delete(id); },
  };
  window.__e2eEmit = (event, payload) => {
    if (event === 'fleet_loaded') state.lastFleet = payload;
    for (const id of [...(listeners.get(event) || [])]) {
      const cb = callbacks.get(id);
      if (cb) cb({ event, id, payload });
    }
  };
})();`;
}
