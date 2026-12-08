# tests/e2e

Demo-mode end-to-end tests (ADR-0012). The built UI (`ui/dist`) runs in a real browser (msedge on Windows, WebKit elsewhere) against the real demo backend (`crates/app/examples/e2e_host.rs`) over a stdio bridge. No AWS, no credentials, no listener, no port.

```
cd ui && npm ci --ignore-scripts && npm run build
cargo build -p app --example e2e_host
cd ui && npm run e2e                                  # 15 scenarios, all must PASS (13 plus the two theme scenarios)
node ../tests/e2e/run.mjs --strict-style              # B49 probe: style-src 'self' only, never fails
node ../tests/e2e/run.mjs --host-wrapper no-network   # Linux only: backend inside a network namespace (B54)
node ../tests/e2e/run.mjs --only <scenario>           # one scenario (setup scenarios run first by order)
```

Files: `run.mjs` (browser, routing, CSP from `crates/app/tauri.conf.json`, environments), `scenarios.mjs` (scenarios and checks), `tauri-shim.mjs` (the only bridge the page gets), `host.mjs` (host process). Failure screenshots go to `tests/e2e/out/` (git-ignored).

Every page runs with `Object.freeze(Object.prototype)` when `tauri.conf.json` has `freezePrototype: true` (B60), so a bundled dependency that assigns an inherited read-only property fails here as it does in the real window. If the page does not render, the run fails and prints the console exception.
What it does not cover: the Tauri window, the WebView's CSP injection, capability ACLs, the real plugin. See the owner checklists.
