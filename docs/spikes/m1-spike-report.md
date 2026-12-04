# Milestone 1 spike report (S1 to S4)

Status: Windows run complete 2026-12-03 (local). macOS and Linux columns are pending the CI run of this branch. No AWS call was made and no credential was used. The user's `~/.aws` was not read.

Method: stub-based. `tests/contract/stub-plugin` is a compiled Rust binary standing in for the Session Manager plugin (`plugin`, `portforward`) and for a `credential_process` (`cred`). The installed real plugin (1.2.896.0) was never started. S3 runs the real AWS CLI 2.43.2 against a temporary config.

## Results

| Spike | Question | Windows (local) | macOS | Linux | Evidence |
|---|---|---|---|---|---|
| S1 | Plugin in `portable-pty`: token in env only, resize, Ctrl+C | PASS with findings | pending CI | pending CI | `crates/exec/tests/spike_s1_pty.rs` |
| S2 | xterm.js DOM renderer under a fast stream | PASS, 7.75 MB/s, msedge | pending CI (webkit) | pending CI (webkit) | `ui/spikes/s2/run.mjs` |
| S3 | `aws configure export-credentials` without TTY | PASS for `credential_process`; expired SSO mapped | pending CI | pending CI | `crates/exec/tests/spike_s3_export_credentials.rs` |
| S4 | Port-forward readiness line, busy port, probe fallback | PASS (stub line) | pending CI | pending CI | `crates/exec/tests/spike_s4_port_forward.rs` |

No spike failed, so no fallback from `docs/09-technology-stack.md` section 7 was applied. The ADR-0001 revisit triggers are not met on Windows.

### S1 findings (Windows ConPTY)
- The stub received the response through `AWS_SSM_START_SESSION_RESPONSE` (`env_present=true`, length 37) and `token_in_argv=false`. The token never appeared in the PTY output.
- Initial size 24x80 and a resize to 40x120 were both observed by the child (`SIZE rows=40 cols=120`).
- **ConPTY emits `ESC [ 6 n` (cursor position request) at start and stalls the child until the host answers.** Without an answer the first read returned only that sequence. `PtySession::read_until` answers `ESC [ 1 ; 1 R`. In the app, xterm.js answers it itself, so the terminal bridge must forward xterm.js replies to the PTY and must not drop them. This is a requirement for the `exec` and UI terminal work.
- **Ctrl+C**: writing byte `0x03` to the PTY did not reach the child as a byte. ConPTY turned it into a console control event and the stub, with no handler, exited with `0xC000013A` (decimal 3221225786, `STATUS_CONTROL_C_EXIT`). Unix PTYs deliver it as a byte or SIGINT depending on terminal mode. The real plugin puts the terminal in raw mode and handles Ctrl+C itself (not verified, manual item). Design consequence: `exec` must not assume the child survives a `0x03` write, and the session must be treated as ended if the process exits.
- The reader thread does not reach EOF reliably on Windows after the child exits, so helpers use timeouts.

### S2 findings
xterm.js 6 has no canvas renderer, so no addon means the DOM renderer. 10 MiB in 64 KiB writes took 1290 ms (7.75 MB/s) in headless msedge, and the final line was present in the buffer. msedge is Chromium, as WebView2 is. Real WebView2, WKWebView and WebKitGTK remain manual items. The pass threshold of 1 MB/s is a spike choice, not a product requirement.

### S3 findings
- Environment: cleared, only `PATH`, `SystemRoot`, `TEMP`, `TMP`, `PATHEXT`, `ComSpec` plus temp `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `HOME`, `USERPROFILE`, `AWS_ENDPOINT_URL=http://127.0.0.1:1`, `AWS_EC2_METADATA_DISABLED=true`. Stdin is null (no TTY).
- `credential_process` profile: exit 0, JSON contains `AccessKeyId`, `SecretAccessKey`, `SessionToken`, `Expiration`.
- Expired or missing SSO token (`sso_session`, empty cache): **exit code 255**, stderr `aws: [ERROR]: Error loading SSO Token: Token for fake does not exist`. For a real expired (not absent) token the message may differ, so the mapping to `SignInRequired` should key on exit code 255 plus the substring `SSO Token` and be confirmed manually.
- Role-chain profile: not run (it would call STS). Manual item.
- Plain `Command::new("aws")` failed to resolve the CLI in the Rust test process on this machine, while `aws.exe` resolved. The `auth` adapter must resolve the executable explicitly (settings override, else PATH search) and not rely on `std::process::Command` lookup. This also fits the ADR-0005 absolute-path rule.

### S4 findings
- The stub prints `Waiting for connections...` after binding. It was observed for both `AWS-StartPortForwardingSession` and `AWS-StartPortForwardingSessionToRemoteHost` over piped stdio, and a TCP probe then succeeded.
- Busy port: the stub failed with exit 1 and a bind error on stderr, and no waiting line was printed. The Windows OS error text is localised, so the app must not parse the message, only the absence of the line, the exit code and the pre-flight probe.
- Probe fallback: with the line suppressed, `probe_connect` detected the listener.
- The real plugin's exact line is **unverified** (stub only). Manual item.

## Dependencies added (justification)

| Dependency | Where | Why |
|---|---|---|
| `portable-pty` 0.9 (MIT) | `crates/exec` | Fixed by ADR-0001 for the PTY host. Brings `nix`, `winapi`, `serial2`, `filedescriptor` and others transitively. Reviewed by `cargo deny` and `cargo audit` in FEAT-002. |
| `terminal_size` 0.4 (MIT/Apache-2.0) | `tests/contract/stub-plugin` only (publish false, never shipped) | The stub must report its PTY size to prove resize. `std` has no API for it. |
| `@xterm/xterm` ^6 (MIT) | `ui` dev dependency | The terminal renderer under test in S2, fixed by ADR-0001. |
| `playwright` ^1.50 (Apache-2.0) | `ui` dev dependency | Drives msedge or webkit for S2. Installed with `--ignore-scripts`. Browsers are downloaded by `npx playwright install`, only in dev and CI. |

Deviations from the FEAT-001 steps: `vite` was not added because S2 does not use it (the harness injects the xterm bundle with Playwright), and it will arrive with the UI scaffold in FEAT-002. The stub is not std-only because of `terminal_size`. Tauri is deferred out of M1 (see the plan).

## Reproduce

```
cargo test -p exec --test spike_s1_pty --test spike_s3_export_credentials --test spike_s4_port_forward -- --nocapture --test-threads=1
cd ui && npm ci --ignore-scripts && npx playwright install chromium webkit && npm run spike:s2
```


## Scaffold dependencies (FEAT-002)

| Dependency | Where | Why |
|---|---|---|
| `zeroize` 1 | `crates/core` | `Secret<T>` zeroises on drop (tech-standards). No smaller way to guarantee the write is not optimised away. |
| `react`, `react-dom` | `ui` | Fixed by ADR-0001. |
| `vite`, `@vitejs/plugin-react` | `ui` dev | Fixed by ADR-0001 (build and dev server). |
| `typescript` | `ui` dev | Strict mode required by tech-standards. |
| `eslint`, `@eslint/js`, `typescript-eslint`, `eslint-plugin-react-hooks`, `globals` | `ui` dev | Lint gate (flat config, `no-explicit-any` error). |
| `prettier` | `ui` dev | Format gate. |
| `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom` | `ui` dev | Component tests with no browser (testing-strategy). |

No new Rust crates beyond `zeroize`. Tauri is not added in M1. `cargo deny check` and `cargo audit` pass with the committed `Cargo.lock`; `npm audit --audit-level=high` reports 0 vulnerabilities.

Note: Node 24 does not expand a directory argument, so `node --test scripts/` fails with "test failed" at `scripts:1:1`. Use `node --test "scripts/*.test.mjs"` (29 tests pass).

## CI and smoke script (FEAT-003)
No new Rust crates or npm packages. CI uses four GitHub Actions, each pinned to a full commit SHA (resolved with read-only `gh api`) and checked by `scripts/check-workflows.mjs`:
| Action | Why |
|---|---|
| `actions/checkout` v7.0.1 | Source checkout, `persist-credentials: false`. |
| `actions/setup-node` v7.2.0 | Node 24 and npm cache. |
| `Swatinem/rust-cache` v2.9.3 | Cargo build cache. |
| `taiki-e/install-action` v2.90.13 | Installs `cargo-deny` and `cargo-audit` as prebuilt binaries. |
The Rust toolchain is installed with `rustup` from `rust-toolchain.toml` (no third-party action). The workflow has `permissions: contents: read`, a three-OS matrix (windows, macos, ubuntu), and no AWS credentials.

## Smoke test, Windows local run
Command: `node scripts/smoke-m1.mjs` (exit 0). Steps and results:
| Step | Result |
|---|---|
| S1, S3, S4 spikes (`cargo test -p exec ...`) | PASS |
| S2 spike (`npm run spike:s2`) | PASS, msedge, 10485760 bytes, 1234 ms, 8.10 MB/s |
| `cargo test --workspace` | PASS |
| `scripts/check-deps.mjs` | PASS, dependency rule satisfied |
| `scripts/scan-aws-endpoints.mjs` | PASS |
| `scripts/check-workflows.mjs` | PASS, ci.yml |
| script tests (3 files) | PASS, 32 tests |
| `npm run build` in `ui` | PASS |
Also run: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`, both clean.

## Acceptance criteria (`.kiro/specs/stack-spikes-and-scaffold/requirements.md`)
| ID | Status | Evidence |
|---|---|---|
| 1.1 S1 | Met on Windows with stub. macOS and Linux pending CI. Real plugin: manual checklist. Ctrl+C under ConPTY terminates the child (see S1 findings) | `spike_s1_pty.rs` |
| 1.2 S2 | Met on Windows (msedge, DOM renderer). WebView2, WKWebView and WebKitGTK pending CI and manual | `ui/spikes/s2/run.mjs` |
| 1.3 S3 | Partly met. `credential_process` and expired-SSO exit 255 recorded. SSO and role-chain with real profiles are manual | `spike_s3_export_credentials.rs` |
| 1.4 S4 | Partly met. Stub line for both documents and busy-port result recorded. Real plugin line is manual | `spike_s4_port_forward.rs` |
| 2.1 | Met on Windows (`cargo build`, `npm run build` via smoke). macOS and Linux pending CI | smoke-m1 |
| 2.2 | Met. Forbidden-edge cases exit 1 | `scripts/check-deps.test.mjs` |
| 2.3 | Met locally (`cargo deny check`, `cargo audit`, lockfiles committed). CI runs them on 3 OSes, pending CI | FEAT-002 |

## Deferrals
- Tauri is not added in M1 (plan). The Tauri shell, `tauri.conf.json` and capabilities arrive with the `app` command layer.
- S5 (installer size and idle memory against Electron) is deferred to when a Tauri shell exists. It is informational in docs/09 section 7.
- Task 7 (security review) is a separate role and is not done by the author.
