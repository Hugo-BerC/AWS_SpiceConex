# Real-window smoke, UI themes (2026-12-08)

Windows, WebView2, demo mode, `freezePrototype: true`, binary built from commit 2b4e5e9 (`npm run build` in `ui/`, then `cargo build -p app --features tauri/custom-protocol`). Window attached over the DevTools protocol (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`, local diagnosis only). Window sized with `Browser.setWindowBounds`. Each run used its own temporary `LOCALAPPDATA`. The production run used demo settings with `production_patterns = ["demo"]`.

| File | Theme | State |
|---|---|---|
| `standard-start-1200.png` | Standard | start, no context, disabled "Select context" |
| `standard-fleet-1200.png` | Standard | context selected, 1,000 demo nodes loaded |
| `grid-start-1200.png` | Grid | start |
| `grid-fleet-1200.png` | Grid | context and fleet |
| `grid-glow-start-1200.png` | Grid Glow | start |
| `grid-glow-fleet-1200.png` | Grid Glow | context and fleet |
| `grid-glow-fleet-1920-inspector.png` | Grid Glow | 1920 px, node selected, inspector open |
| `grid-glow-production-1200.png` | Grid Glow | production context, fleet loaded |
| `grid-glow-confirm-production-1200.png` | Grid Glow | production confirmation dialog (closed with Escape) |

Results: 0 uncaught exceptions and 0 `console.error` in both runs. `Object.prototype` frozen, DEMO banner present, PRODUCTION banner present in the production run. Disabled buttons in every theme: computed opacity 1, dashed border, muted label, no box shadow. All started processes were stopped (no `app.exe`, no WebView2 with the debug flag, port 9222 closed, temporary folders removed).
