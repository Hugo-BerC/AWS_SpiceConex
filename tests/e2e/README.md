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

Every page runs with `Object.freeze(Object.prototype)` when `tauri.conf.json` has `freezePrototype: true` (B60), so a bundled dependency that assigns an inherited read-only property fails here as it does in the real window. If the page does not render, the run fails and prints the console exception. An environment is ready only when the Screens navigation is visible and the three start-up calls (list_profiles, get_settings, preflight) have been answered, within one 30 s budget (B66). Before the first environment the run lays out every font family of the built CSS once in a throwaway page (`warmFonts`, B66): on a cold Windows runner the first font lookup can block the renderer for seconds, and that cost must not land inside a scenario. Every run prints the start-up phases, the start-up call times and the main-frame documents. On a failed scenario the run prints the backend call timeline, the host events, the main-frame documents, the console errors and a DOM probe, and writes `trace-<scenario>.zip` (Playwright trace, no sources) next to the screenshot. CI uploads `tests/e2e/out/` as an artifact only when the job fails. It holds synthetic demo data only.
What it does not cover: the Tauri window, the WebView's CSP injection, capability ACLs, the real plugin. See the owner checklists.
