# ADR-0001: Technology stack

- Status: Proposed. Owner sign-off requested.
- Date: 2026-12-03
- Details and evidence: `docs/09-technology-stack.md`

## Context

AWS SpiceConex must start and own Session Manager plugin processes (interactive sessions in a PTY, tunnels with piped stdio), keep production credentials out of the least trusted layer, run on Windows, macOS and Linux, ship signed installers, stay light next to IDEs and browsers, and be maintainable by cloud engineers contributing under MIT. The legacy app was Python with Qt and launched external terminals it could not track.

Facts that constrain the choice:
- The AWS SDKs reference marks the IAM Identity Center provider as supported in Go v2, JavaScript v3, Python and others, but only "Partial, legacy non-refreshable configuration" for Rust (checked 2026-12-03).
- The Session Manager plugin is an Apache-2.0 Go binary. The CLI starts it with the `StartSession` response, preferably through an environment variable.
- Tauri's updater requires signature verification and cannot be disabled. Tauri 2.13.0 was published 2026-11-28.

## Options

| Option | For | Against |
|---|---|---|
| A. Tauri 2 + Rust core + React/TypeScript UI | Credentials and children live in a small compiled backend with a permission model for the webview. Small footprint. SDK for Rust is GA. Reusable core for a later CLI. | Rust barrier for contributors. Linux webview terminal quality unverified. Rust SDK SSO gap (handled by ADR-0004). `portable-pty` release cadence slow. |
| B. Electron + TypeScript | Best terminal stack (xterm.js, node-pty), full SDK SSO support, single language, largest contributor pool. | Large footprint. Privileged Node process with a big npm tree holds credentials and spawns children. |
| C. Python + PySide6 | boto3 is the reference SDK. Continuity with legacy. | No good embedded terminal, packaging and signing were the legacy's weakest area, Windows PTY needs third-party code. |
| D. Go + Wails 3 | Go is familiar to SREs. SDK v2 has full SSO. Plugin is Go. | v3 stable line has a short track record. Smaller ecosystem. No verified built-in signed updater. |
| E. Native per OS | Best platform fit. | Three codebases. |
| F. Localhost server + browser | Simple UI development. | A credential-holding localhost listener is an avoidable attack surface. Not a desktop app. |
| G. TUI | Light, SRE-friendly. | Not a desktop application as requested. |

## Decision

Choose **A: Tauri 2 with a Rust backend (Cargo workspace), a React + TypeScript (strict) + Vite UI, xterm.js, portable-pty, and the AWS SDK for Rust for SSM, EC2 and STS.** Credentials come from the AWS CLI (ADR-0004). Sessions and tunnels use the plugin (ADR-0005).

Reasoning: the decisive requirements are credential isolation (Q4), process and PTY ownership (Q1, Q2) and footprint (Q8). A is the only option that is strong on all three. Its main costs are contributor familiarity and the Linux terminal, and its main technical gap (Identity Center refresh in the Rust SDK) has a clean mitigation that also gives parity with the user's terminal.

The stack is locked once this ADR is accepted, except through the revisit triggers below.

## Revisit triggers

Reopen this ADR, with Electron + TypeScript as the default fallback, if any of these hold after the spikes in `09-technology-stack.md` section 7:
- S1: `portable-pty` cannot host the plugin acceptably on any target OS.
- S2: xterm.js is unusable in WebKitGTK even with the DOM renderer.
- Two or more maintainers state they cannot contribute in Rust.

## Consequences

- Two languages in the repo. Contributor docs must cover both toolchains. UI and backend are linked only by typed IPC commands.
- No Node runtime ships in the app. Node is a build-time tool only (`npm ci --ignore-scripts`).
- The AWS CLI v2 (2.9.0 or later) and the Session Manager plugin (1.2.764.0 or later) are runtime prerequisites that the app detects and explains, not installs.
- CI needs Windows, macOS and Linux runners, signing credentials and webview dependencies (WebView2, WKWebView, WebKitGTK).
- The Rust core stays free of Tauri types so it can back a CLI later.
- Dependency policy: `cargo deny`, `cargo audit`, lockfiles committed, SBOM and provenance on release.
