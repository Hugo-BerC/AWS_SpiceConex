# ADR-0012: End-to-end tests drive the built UI in Playwright against the real demo backend over a stdio bridge

- Status: Accepted (autonomous-execution policy, 2026-12). Depends on ADR-0001, ADR-0006, ADR-0007.
- Date: 2026-12-06
- Details: `tests/e2e/`, `crates/app/examples/e2e_host.rs`, `docs/15-testing-strategy.md`, backlog "choose e2e driver" (closed here)

## Context

M5 needs a demo-mode end-to-end test that opens a context, loads the fleet, opens a session and a tunnel, confirms in production, stops, and quits through the dialog. It must run in CI on Windows, macOS and Linux with no network and no credentials, and it must not weaken the CSP, the IPC allowlist, redaction or the audit-first rule.

## Options

1. **`tauri-driver` (WebDriver on the real Tauri window).** It has no macOS support, because WKWebView has no WebDriver server, so it cannot satisfy "three operating systems".
2. **Playwright with mocked IPC.** Already what `ui/src/App.test.tsx` does under Vitest. It never runs the Rust demo services, so it proves nothing new.
3. **Playwright against a localhost HTTP bridge to the backend.** It adds a network listener to a process that holds the demo services, which the design avoids (ADR-0007: no listener).
4. **Playwright driving `ui/dist` against the real demo backend through a stdio bridge** (this decision).

## Decision

Option 4.

- **Browser.** Playwright (already a devDependency since spike S2): the `msedge` channel on Windows (WebView2 is Chromium, as in S2), WebKit on macOS and Linux (closest to WKWebView and WebKitGTK).
- **Page.** Served from `ui/dist` by request interception on the fake origin `http://spiceconex.test`. No HTTP server and no port. The CSP header is read from `crates/app/tauri.conf.json` at run time, so the test uses the CSP the app ships. Any request to another origin is aborted and fails the run (`e2e_no_non_loopback_request`).
- **Bridge.** `crates/app/examples/e2e_host.rs` builds the demo composition (`build_state(demo = true)`, fakes only) and reads one JSON command per stdin line. It calls the same `AppState` methods the Tauri handlers call and writes replies and events (same names and payloads as `shell.rs`). It accepts only names in `COMMAND_NAMES`, refuses to start unless `SPICECONEX_DEMO=1` or `--demo` is set, and has no way to build the real runtime. Two harness operations (`info`, `close`) exist for the driver only. The page cannot reach them: the injected shim forwards `invoke` calls to the command path only.
- **Shim.** `tests/e2e/tauri-shim.mjs` provides `__TAURI_INTERNALS__` with `invoke`, `transformCallback` and the event plugin's listen and unlisten. It has no other capability.
- **Network.** On the Linux CI leg the host runs inside a network namespace through `scripts/run-no-network.mjs` (B54), so any connection attempt by the backend fails at once. `scripts/netdeny-probe.mjs` proves the namespace has no external interface and that a connect fails with `ENETUNREACH`.
- **Environment.** The host gets a minimal environment with no credential variable. Data goes to a temporary directory, and the test asserts audit files exist only under `<data>/demo/audit`.

## Limits (stated, not hidden)

This proves the UI, the command layer and the demo services together. It does not exercise the Tauri window, the WebView's own CSP injection, the capability ACLs or the real plugin. Those stay on the owner checklist (`docs/release/m4-checklist.md`, `docs/release/m5-checklist.md`) and in `tests/ipc_allowlist.rs`.

The scenario that marks production uses a second host whose demo `settings.toml` holds `production_patterns = ["demo"]`, read through the normal settings path.

## Consequences

- One more Playwright browser install in CI on macOS and Linux (WebKit, already installed for S2). No new npm or crate dependency.
- The example is never bundled in a release artifact (Cargo examples are not part of the Tauri bundle). `scripts/check-deps.mjs` still applies.
- A change to the command list or to event names must also update the host. The host reuses `COMMAND_NAMES`, and `host_rejects_unknown_command_name` and `ipc_allowlist` keep the list closed.
- B49 is probed by `--strict-style`: the same flow under `style-src 'self'`.

## Revisit trigger

A Tauri WebDriver that supports macOS, or a Playwright mode for WKWebView with the real Tauri window, becomes available. Then run the same scenarios against the real window and keep this host only for the network-denied leg.
