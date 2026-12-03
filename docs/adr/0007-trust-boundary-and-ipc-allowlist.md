# ADR-0007: The UI is untrusted. Privileges live in the backend behind a fixed command list

- Status: Proposed. Depends on ADR-0001, ADR-0006.
- Date: 2026-12-03
- Details: `docs/10-architecture.md` section 6, `docs/11-aws-auth-and-security-model.md` section 3

## Context

The application holds credentials that may reach production accounts and starts child processes. The UI is a webview that renders data from AWS (instance names, tags, error messages, terminal output) which an attacker in the account can influence. A script injected through that data must not be able to start a session, read a credential or run a command.

## Options

1. **UI as a trusted peer.** The UI calls generic helpers (run process, read file, call AWS). Fast to build. A UI compromise equals a credential compromise.
2. **Fixed list of narrow backend commands, every command re-validated and re-authorised in the backend.** The UI sends intent and receives display data and events.
3. **Option 2 plus a signed user-presence step** (OS prompt) per sensitive action. High friction and platform-specific. Not needed when the backend gates actions itself.

## Decision

**Option 2.**

- The backend exposes a fixed set of named commands (list in `docs/10-architecture.md` section 6). There is no generic process, file, network or AWS command, and the Tauri shell, filesystem and HTTP plugins are not enabled for the webview.
- Every command validates its inputs in the backend. UI-side validation is only for convenience.
- The UI never receives: access keys, session tokens, `StartSession` responses, `StreamUrl` values, SSO tokens. Credentials and tokens use a `Secret<T>` type that has no `Serialize` implementation and prints as `[REDACTED]`.
- State-changing commands take identifiers of backend-held objects (a `plan_id`, a `session_id`), not raw request bodies. The backend, not the UI, holds the request that will be sent (ADR-0009).
- The webview loads only bundled assets with a strict Content Security Policy, no remote content, no `eval`. Data from AWS is rendered as text only, never as HTML.
- Terminal bytes are rendered by xterm.js. They are treated as untrusted display data and are never interpreted by the app or written to logs.

## Consequences

- Each new UI feature needs a new named command and a validation rule. This is intended friction.
- A webview compromise can still ask the backend for allowed actions, such as listing the fleet or opening a session on a non-production context. The gates in ADR-0009 (explicit confirmation owned by the backend, read-only contexts, execution mode) limit what such a compromise can do. They are not a defence against a compromised operating system account.
- Tauri capability and CSP syntax must be checked against the current Tauri 2 documentation when implemented (not verified in this step).
