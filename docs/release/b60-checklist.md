# B60 manual checklist (owner)
Not part of CI. The Windows real-window smoke was run by an agent (command and output in the PR). Nothing for macOS or Linux has been run. Do not paste credentials, account IDs or ARNs.
- [ ] macOS (WKWebView): `cd ui && npm ci --ignore-scripts && npm run build`, then `cargo build -p app --features tauri/custom-protocol`, then `SPICECONEX_DEMO=1 target/debug/app`. The window shows the UI with the "DEMO MODE" banner and the context bar. Record the macOS version.
- [ ] Linux (WebKitGTK): same steps, with the Tauri system packages from `CONTRIBUTING.md` installed. Record the distribution and WebKitGTK version.
- [ ] On both: open the Sessions screen and a demo session so xterm.js is created under the frozen prototype. The terminal shows the scripted output.
- [ ] On both: open the web inspector (if available in the debug build) and confirm the console shows no uncaught exception at load.
- [ ] The real-window accessibility items that waited for B60 are in `docs/release/m6-checklist.md` (section "Accessibility (layer a)"). Run them on Windows now, and on macOS and Linux after the items above pass.
