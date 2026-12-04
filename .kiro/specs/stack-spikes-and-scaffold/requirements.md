# Requirements: Stack spikes S1 to S4 and workspace scaffold

Scope: ADR-0001; MVP criterion 16. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Spikes prove the stack

- WHEN a spike runs on Windows, macOS and Linux THE SYSTEM SHALL record pass or fail with the evidence in docs/adr/0001-technology-stack.md.

Acceptance criteria:

**1.1** S1: the backend starts the Session Manager plugin in portable-pty with the response in `AWS_SSM_START_SESSION_RESPONSE`, resizes the terminal and passes Ctrl+C, on 3 of 3 OSes (stub plugin in CI, real plugin in the manual checklist).

**1.2** S2: xterm.js renders a 10 MB/s synthetic stream without dropping input in WebView2, WKWebView and WebKitGTK (DOM renderer allowed). Result recorded per OS.

**1.3** S3: `aws configure export-credentials` runs without a TTY for an SSO, a role-chain and a `credential_process` profile fixture, and the exit code and stderr for an expired SSO token are recorded (manual, needs a real profile).

**1.4** S4: the line printed by the plugin for "waiting for connections" is captured for both port-forward documents and a busy port result is recorded (manual).

## Requirement 2: Workspace scaffold

- WHEN the scaffold is built THE SYSTEM SHALL contain the five crates, `ui/`, and the dependency-rule check.

Acceptance criteria:

**2.1** `cargo build --workspace` and `npm ci --ignore-scripts && npm run build` exit 0 on 3 of 3 OSes.

**2.2** A script fails with exit 1 when `crates/core/Cargo.toml` gains a dependency on `aws-sdk-ssm`, `tauri`, or any adapter crate (test: add each, expect failure).

**2.3** `cargo deny check` and `cargo audit` exit 0 with committed lockfiles.

