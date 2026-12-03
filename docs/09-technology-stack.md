# Technology stack recommendation

Status: proposed, 2026-12-03, owner sign-off requested. Decision record: `docs/adr/0001-technology-stack.md`. Checked facts carry a source in section 7. Statements marked (unverified) come from general knowledge and must be confirmed in the spikes.

## 1. Recommendation

| Layer | Choice |
|---|---|
| Desktop shell | **Tauri 2** (Rust). Stable line, version 2.13.0 published 2026-11-28. |
| Backend language | **Rust**, in a Cargo workspace. |
| UI | **TypeScript (strict) + React + Vite**, rendered in the OS webview. |
| Terminal | **xterm.js** in the UI, **portable-pty** (Rust, MIT) in the backend. |
| AWS service calls | **AWS SDK for Rust** (`aws-sdk-ssm`, `aws-sdk-ec2`, `aws-sdk-sts`). SDK for Rust 1.x is GA (since 2023-11-27). |
| Credentials | **AWS CLI v2 as credential source** (`aws configure export-credentials`) and `aws sso login` for sign-in. See ADR-0004. |
| Session and tunnel transport | **Session Manager plugin** launched by the backend, with the `StartSession` response from the SDK. See ADR-0005. |
| Persistence | Plain files in the OS config and data directories: TOML for settings and favourites, JSON Lines for audit. No database. |
| Tests | Rust unit and integration tests with a fake AWS port and SDK replay clients. Vitest and Testing Library for UI with mocked IPC. No AWS calls in CI. |
| Packaging | Tauri bundler: MSI or NSIS, DMG, deb, rpm and AppImage. Signed in CI. Updater opt-in later. |

## 2. Requirements that decide the stack

These come from the product, not from preference.

| # | Requirement | Consequence |
|---|---|---|
| Q1 | The app starts and owns long-running child processes (plugin) and keeps a handle on each. | Backend needs strong process control, pipes and signals on three OSes. |
| Q2 | Interactive sessions need a pseudo-terminal. The plugin puts the terminal in raw mode and reads the terminal size. | A PTY library that works with Windows ConPTY, macOS and Linux. An in-app terminal renderer. |
| Q3 | Tunnels are not interactive. The app must detect "waiting for connections" and failures. | Pipe stdout and stderr, parse a few known lines, no PTY needed. |
| Q4 | The tool holds production credentials. | Credentials stay in the backend. The UI layer cannot reach them. Small, auditable privileged code. |
| Q5 | SSO profiles use `sso-session` and refreshable tokens. | The credential path must refresh like the CLI does. See section 4. |
| Q6 | Cross-platform signed installers, update path later. | Mature bundler, signature verification for updates. |
| Q7 | Open source with contributors who are cloud engineers. | Language familiarity and a low barrier. Weighed against Q4. |
| Q8 | Always-open utility next to IDE, browser, VPN. | Low idle memory and small install size. |
| Q9 | Testable without AWS. | Ports and fakes at the AWS and process boundaries. |

## 3. How Session Manager is driven (the central technical fact)

From the AWS CLI source and the plugin source (both Apache-2.0):

1. The CLI calls `ssm:StartSession` and receives `SessionId`, `StreamUrl`, `TokenValue`.
2. It runs `session-manager-plugin <response> <region> StartSession <profile> <request-json> <endpoint>`. The plugin's entry point documents the argument positions: response, client region, operation name, profile name, the parameters given to the StartSession call, the SSM endpoint.
3. If the first argument starts with `AWS_SSM_START_SESSION_RESPONSE`, the plugin reads the response JSON from the environment variable of that name and unsets it. The CLI uses this to keep the token off the command line.
4. If the plugin is missing, the CLI calls `TerminateSession` so the service does not keep the session waiting.
5. The CLI ignores user-entered signals while the plugin runs, because Ctrl+C belongs to the remote shell.

So an application can do exactly what the CLI does without the CLI: call StartSession through the SDK, then spawn the plugin with the environment variable. The app then knows the `SessionId` before the plugin starts, can call `TerminateSession` itself, and can put the plugin in a PTY it owns.

Caveats. This is the CLI-to-plugin contract, not a documented public API. It has been stable since the plugin's first release (2018 copyright headers, a "legacy argument length" constant) (unverified as a stability claim). Mitigation: spike S1, a nightly contract test against the latest released plugin, and an adapter that is the only code aware of the argument list. If the contract breaks, the fallback is to spawn `aws ssm start-session` in the same PTY (the documented interface), at the cost of reading the session ID from output.

Port forwarding sessions need no PTY, so they run with piped stdio. SSH-over-SSM also runs through a document (`AWS-StartSSHSession`) and is a later feature.

## 4. Credentials and the Rust SDK gap

The SDKs and Tools reference lists support for the IAM Identity Center credential provider per SDK. Go v2, JavaScript v3, Java 2.x, Python (boto3), .NET, C++, Ruby and Swift are "Yes". **Rust is "Partial: legacy non-refreshable configuration only"** (checked 2026-12-03). The legacy configuration has a fixed eight-hour session that does not refresh. Modern `sso-session` profiles refresh in the CLI. The Rust source in `aws-config` contains token-refresh code, so the documentation may be out of date, but the design does not rely on that.

Decision (ADR-0004): resolve credentials by running `aws configure export-credentials --profile <p> --format process` (available since AWS CLI 2.9.0), parse the JSON (`AccessKeyId`, `SecretAccessKey`, `SessionToken`, `Expiration`), keep it in memory with a zeroising wrapper, and refresh before expiry. Benefits: identical resolution to the user's terminal (SSO refresh, `credential_process`, role chains), one code path, no reimplementation of OIDC token handling. Costs: AWS CLI v2 becomes a required dependency, one process spawn per refresh, and `mfa_serial` profiles need a prompt design (backlog B8). The CLI is already needed for `aws sso login` and is a documented prerequisite for the plugin.

Rejected alternative: implement the OIDC device flow in-app with `aws-sdk-ssooidc` and write the CLI-compatible token cache. It duplicates security-sensitive logic the CLI maintains and risks drifting from the cache format.

The plugin also takes a profile name argument. The profile is used by the plugin itself for reconnects (to be confirmed in spike S1), so contexts must be named profiles.

## 5. Candidate evaluation

Ratings: ++ strong, + good, 0 neutral, - weak, -- blocker. Judgements for this application, not in general.

| Criterion | Tauri 2 + Rust + React | Electron + TS + React | Python (PySide6) | Go + Wails 3 | Native per OS | Local server + browser | TUI (Rust or Go) |
|---|---|---|---|---|---|---|---|
| Security (credentials isolated from UI, small privileged code) | ++ | 0 | + | + | + | -- | ++ |
| Performance and resource use | ++ | - | 0 | ++ | ++ | + | ++ |
| Process and PTY control | + | ++ | + | + | + | + | ++ |
| Embedded terminal quality | + | ++ | - | + | 0 | + | n/a |
| AWS SDK fit (Identity Center refresh, SSM, EC2) | 0 | ++ | ++ | ++ | -- | 0 | depends |
| Maintainability and contributor pool | 0 | ++ | + | + | -- | + | + |
| Cross-platform with one codebase | ++ | ++ | + | + | -- | ++ | ++ |
| Packaging, signing, updates | ++ | ++ | - | 0 | + | -- | + |
| Developer experience | + | ++ | + | + | - | + | + |
| UX potential for a desktop tool | ++ | ++ | 0 | + | ++ | 0 | - |
| Long-term sustainability | ++ | ++ | 0 | 0 | 0 | 0 | + |
| Meets "desktop application" | yes | yes | yes | yes | yes | not really | no |

### Notes per candidate

**Tauri 2 + Rust.** The backend is a small compiled program that holds credentials and children, with a declarative permission model for what the webview may call. Small installers and low idle memory are typical (to be measured in S5). The AWS SDK for Rust is GA and covers all MVP services. Weak points: Rust is a higher barrier than TypeScript or Go for the contributor audience (Q7). The Linux webview (WebKitGTK) renders xterm.js less reliably than Chromium (unverified, spike S2). The `portable-pty` crate's last release was 2025-11 (0.9.0), so its maintenance pace needs watching. The SDK's SSO gap is handled by ADR-0004.

**Electron + TypeScript.** Best terminal story (xterm.js and node-pty are the VS Code stack), best SDK coverage (JS v3 supports Identity Center refresh), one language, largest contributor pool. Weak points: Chromium and Node ship inside the app, so footprint and patch cadence are larger. The main process runs npm dependencies with access to credentials and children, so the privileged surface is bigger and supply-chain exposure is real. `node-pty` is a native module per Electron ABI (unverified build friction). Electron is the **fallback** if spikes S1 or S2 fail. NecroAmp's use of Electron is not a reason either way.

**Python and PySide6.** boto3 is the reference SDK and the owner knows the legacy Python code. But no first-class terminal widget exists (a terminal would need QtWebEngine and xterm.js, giving the cost of both worlds), Windows PTY support needs a third-party package, and signed cross-platform packaging (PyInstaller or similar) with runtime dependencies is the area where the legacy project had its most fragile code. The legacy answer was to launch external terminals, which is what ADR-0005 moves away from. Qt licensing (LGPL) adds obligations for bundled distribution (unverified specifics).

**Go + Wails 3.** Attractive: Go is common among SREs, the AWS SDK for Go v2 supports Identity Center refresh, the plugin itself is Go, and the webview model matches Tauri. Wails v3.1.0 is a non-prerelease published 2026-11-01 (GitHub releases; how long the v3 line has been stable was not checked, and v3.2 nightlies are still prereleases), so its track record is short, with a smaller ecosystem than Tauri and, as far as I know, no built-in signed updater or per-window permission model (unverified). Go PTY libraries on Windows are less established than `portable-pty` (unverified). Close second choice. If the owner values contributor familiarity over framework maturity, this is the alternative to pick.

**Native per OS (SwiftUI, WinUI, GTK).** Three codebases and three SDK integrations for a small team. Rejected.

**Local backend plus browser UI.** A localhost HTTP server that holds credentials and spawns processes is reachable by any local process and by browser-based attacks (DNS rebinding, cross-site requests) unless carefully authenticated. No packaging benefit. Rejected for the product. Tauri's IPC is not a network listener.

**TUI (Ratatui or Bubble Tea).** Strong fit for SRE workflows and tiny footprint, but the task asks for a desktop application, and an embedded terminal inside a terminal adds nothing. The Rust core remains reusable for a future CLI (backlog B14).

**Others.** .NET MAUI has no official Linux target and Flutter desktop has no mature terminal widget (both unverified). Not pursued.

### AWS SDK options within the chosen stack

| Option | Verdict |
|---|---|
| AWS SDK for Rust for SSM, EC2, STS | **Chosen.** Typed, async, Apache-2.0, test support via replay and mock clients. |
| Shell out to `aws` for every call | Rejected. JSON parsing, no types, process spawn per call, and stdout contracts across CLI versions. Used only for `sso login` and `export-credentials`. |
| JavaScript SDK in the webview | Rejected. Puts credentials in the least trusted layer. |
| Generated clients or hand-signed requests | Rejected. No benefit. |

## 6. Architecture sketch (for the later architecture step)

- Cargo workspace: `core` (domain, application services, ports as traits), `aws` (SDK adapters), `exec` (PTY and process supervisor, plugin adapter), `app` (Tauri commands, event bridge), `ui` (React). Persistence and audit live in `core` behind traits.
- Boundaries: the UI calls a fixed list of commands (`list_profiles`, `select_context`, `list_fleet`, `open_session`, `open_tunnel`, `stop`, ...) and receives events (terminal data, state changes). No generic "run command" or "read file" command exists.
- Terminal bytes travel backend to UI over a Tauri channel. The UI never sees credentials or the session token.
- Fakes: `FakeAws` and `FakeProcess` implement the same ports for tests and demo mode.
- Hardening: strict CSP, no remote content, no `eval`, Tauri capabilities limited to the app's own commands, `npm ci --ignore-scripts`, `cargo deny` and `cargo audit` in CI, pinned toolchains, SBOM and build provenance on release.

## 7. Validation spikes (must pass before MVP feature work)

| Spike | Question | Fail action |
|---|---|---|
| S1 | Can the backend start the plugin directly with the env-var response inside `portable-pty` on Windows, macOS and Linux, with resize and Ctrl+C passthrough, and does reconnect work with the profile argument? | Fall back to spawning `aws ssm start-session`. If PTY itself fails, reopen ADR-0001 (Electron). |
| S2 | Does xterm.js (WebGL or canvas renderer) stay smooth under a fast log stream in WebView2, WKWebView and WebKitGTK? | Use the DOM renderer. If unusable on Linux, reopen ADR-0001. |
| S3 | Does `aws configure export-credentials` work without a TTY for SSO, role chain and `credential_process` profiles, and what exit codes and stderr distinguish expired SSO? | Add a documented error mapping or reopen ADR-0004. |
| S4 | Does the plugin print a stable "waiting for connections" line for both port-forward documents, and what happens on a busy local port? | Use a probe connect to the local port as the readiness check. |
| S5 | Measure installer size and idle memory against a minimal Electron build. | Informational. A large gap supports the decision, a small gap weakens its main trade-off. |

## 8. Sources

- Session Manager plugin installation and minimum version 1.2.764.0: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html
- `StartSession` API (response fields, `Reason` 1 to 256 characters): https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_StartSession.html
- Plugin source, argument order, environment-variable response, Apache-2.0: https://github.com/aws/session-manager-plugin (`src/sessionmanagerplugin/session/session.go`, `LICENSE`)
- AWS CLI source for plugin invocation and `TerminateSession` on missing plugin: https://github.com/aws/aws-cli/blob/v2/awscli/customizations/sessionmanager.py
- `aws configure export-credentials`: https://docs.aws.amazon.com/cli/latest/reference/configure/export-credentials.html ; introduced in 2.9.0 per https://github.com/aws/aws-cli/blob/v2/CHANGELOG.rst
- IAM Identity Center provider support matrix (Rust: Partial): https://docs.aws.amazon.com/sdkref/latest/guide/feature-sso-credentials.html
- AWS SDK for Rust 1.x General Availability 2023-11-27: https://docs.aws.amazon.com/sdkref/latest/guide/version-support-matrix.html
- Role and `credential_process` support in the Rust SDK: https://docs.aws.amazon.com/sdkref/latest/guide/feature-assume-role-credentials.html , https://docs.aws.amazon.com/sdkref/latest/guide/feature-process-credentials.html
- Tauri updater signature cannot be disabled: https://v2.tauri.app/plugin/updater/ ; Windows code signing: https://v2.tauri.app/distribute/sign/windows/
- Release facts read from crates.io and GitHub on 2026-12-03: tauri 2.13.0, aws-config 1.13.4, aws-sdk-ssm 1.140.0, portable-pty 0.9.0 (MIT), xterm.js 6.0.0, session-manager-plugin 1.2.896.0, Wails v3.1.0.
- Session Manager does not log port forwarding or SSH payloads, and the agent minimums for port forwarding: see `docs/legacy/04-runel-and-connection-analysis.md`.
