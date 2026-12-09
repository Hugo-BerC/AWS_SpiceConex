# Smoke: production confirmation without typed last 4 (2026-12-09)

Real window, Windows WebView2, demo mode, branch feat/remove-typed-last4.

Build: `npm run build` in `ui/`, then `cargo build -p app --features tauri/custom-protocol`.
Launch: `SPICECONEX_DEMO=1`, `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`, and `LOCALAPPDATA` pointed at a temp folder holding `SpiceConex/demo/settings.toml` with `production_patterns = ["demo"]` (the owner's real data directory was not touched). Driven over CDP with Playwright, as in the B60 smoke.

Steps and results:
- Selected profile `demo`, region `us-east-1`: banner "PRODUCTION (matches demo)".
- Loaded the fleet, selected one node, pressed "Open 1 session".
- Dialog shows Account 123456789012, Region us-east-1, Principal, Marked production by `demo`, Operation, Targets. No input or textarea in the dialog (count 0), no text about digits.
- Confirm pressed: dialog closed, session registered as Active.
- Uncaught exceptions and console errors after reload and flow: none.

Screenshot: `docs/reviews/screenshots/remove-typed-last4-production-dialog.png`.
Cleanup: app.exe stopped; no app, e2e_host, cargo, rustc or node process remained.
