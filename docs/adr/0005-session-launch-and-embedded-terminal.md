# ADR-0005: Launch sessions through the plugin in an embedded terminal

- Status: Proposed. Depends on ADR-0001 and ADR-0004.
- Date: 2026-12-03

## Context

The legacy app built an `aws ssm start-session` string and opened it in one of seven terminal emulators. It kept no handle, reported success at spawn time and could not list or stop sessions or tunnels. The mandatory areas need real state and control.

Verified from the AWS CLI and plugin sources (Apache-2.0): the CLI calls `StartSession`, then runs `session-manager-plugin <response> <region> StartSession <profile> <request-json> <endpoint>`, optionally passing the response through an environment variable whose name starts with `AWS_SSM_START_SESSION_RESPONSE`. If the plugin is missing, the CLI calls `TerminateSession`. `StartSession` returns `SessionId`, `StreamUrl` and `TokenValue`, and accepts a `Reason` of 1 to 256 characters.

## Options

1. **Spawn `aws ssm start-session` in an external terminal** (legacy). No PTY work. No tracking.
2. **Spawn `aws ssm start-session` in an embedded PTY.** Documented interface, tracking by process. Session ID known only from output. Needs the full CLI per session.
3. **Call `StartSession` with the SDK and spawn the plugin directly in an embedded PTY** (interactive) or with piped stdio (tunnels).
4. **Implement the Session Manager WebSocket protocol in the app.** Unnecessary and high risk.

## Decision

**Option 3**, with Option 2 as the documented fallback.

- The app calls `ssm:StartSession` (document name and parameters for tunnels, `Reason` for sessions) with its in-memory credentials, then spawns the plugin with: the environment variable carrying the response JSON, the region, `StartSession`, the profile name, the request JSON and the SSM endpoint (taken from the SDK configuration, else `https://ssm.<region>.<partition suffix>`). Argument construction lives in a single adapter module so a contract change touches one place.
- Interactive sessions: PTY via `portable-pty`, rendered with xterm.js, one tab per session. Resize events are forwarded to the PTY.
- Tunnels: no PTY. Piped stdout and stderr. Ready on the plugin's "waiting for connections" line (spike S4), with a local-port probe as a cross-check.
- Registry holds the session ID, so Stop calls `TerminateSession` and then ends the process. If `StartSession` succeeds and the plugin fails to start, the app calls `TerminateSession` immediately, as the CLI does.
- There is no external-terminal launcher. "Copy equivalent CLI command" covers users who prefer their own terminal.
- The response token is passed only by environment variable and the child's environment is otherwise minimal. It is never logged or sent to the UI.
- The plugin binary is found on `PATH` or at a user-configured path. The app does not download or bundle it (backlog B15).

## Consequences

- Session and tunnel state, stop control and audit records are accurate.
- Terminal rendering and PTY behaviour become the app's responsibility (spikes S1, S2).
- The plugin argument list is a de facto contract, not a documented API. Mitigations: single adapter, nightly contract test against the newest released plugin, startup version check (minimum 1.2.764.0), and the Option 2 fallback.
- Whether the plugin uses the profile argument for reconnects must be confirmed in S1. Contexts therefore require a named profile.
- Terminal keybindings follow xterm.js and the app's shortcuts. A conflict policy (for example a prefix key) is a UI design item.
- Session Manager does not log port-forwarding or SSH payloads, so the app audit log is the only local record for those, alongside CloudTrail.
