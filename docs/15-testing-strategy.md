# Testing strategy

Status: proposed, Phase 1. Standards: `.kiro/steering/testing.md`. Architecture and test levels: `10-architecture.md` section 9. Acceptance criteria: `07-mvp.md`. CI runs no AWS calls and holds no AWS credentials.

## 1. Principles

- Test where the risk is: credentials, context, targets, confirmation, process lifecycle. UI polish gets less.
- Everything runs offline against fakes (`FakeAws`, `FakeProcess`, `FakeCredentials`, `MemoryAudit`, fake `Clock`) or recorded responses.
- A real AWS account is used only for a documented manual checklist run by the owner.
- Each defect fixed gets a regression test at the lowest level that reproduces it.

## 2. Levels

| Level | Scope | Tooling | Runs |
|---|---|---|---|
| Unit | `core` domain, validators, state machines, redaction, confirmation rules | `cargo test`, no I/O | every push |
| Service with fakes | services against fake ports | `cargo test` | every push |
| Mocked AWS integration | `aws` crate against SDK replay or mocked HTTP client with recorded SSM, EC2, STS responses, including errors | `cargo test`, fixtures in `fixtures/` | every push |
| Adapter | `auth` against recorded CLI output (success, expired SSO, malformed). `store` on temp dirs with partial-write simulation | `cargo test` | every push |
| Property-based | only where input space is large: validators (node IDs, regions, ports, hosts), redaction, audit hash chain, pagination joins | `proptest` (new dev dependency, justify in the PR) | every push, fixed case count and seed on failure logged |
| Contract | plugin adapter against a stub plugin that records argv and env. Nightly run against the newest released plugin | `tests/contract` | push (stub), nightly (real plugin, no AWS) |
| Security regression | canary secrets and negative tests (section 4) | `tests/canary` | every push, all OSes |
| UI component | React components with mocked IPC, text-only rendering of hostile strings, production banner, context clearing | Vitest, Testing Library | every push |
| End-to-end | demo-mode build driven through the UI | Tauri WebDriver or Playwright against the built shell (tool choice in spike S1/S2, not verified) | PR, 3 OSes once the shell exists |
| Packaged smoke | install, launch in demo mode, preflight screen shows, uninstall | scripts in `tests/smoke` | release candidate, per validated OS |
| Manual real-account | checklist, sandbox account, MVP policy | owner | before each release |

## 3. Focus areas and required cases

**Auth and credentials** (`auth`, ADR-0004)
- Expired SSO maps to `SignInRequired`. Timeout, missing CLI, invalid JSON and `mfa_serial` map to `CredentialError`.
- Refresh happens under 5 minutes to expiry, retried once on authorization error. Fake clock.
- `export-credentials` child gets a cleaned environment (allow-list asserted).
- Cancelling sign-in kills the child. Output of `aws sso login` is never parsed.

**Account and region isolation** (ADR-0008)
- Context switch cancels in-flight reads, clears fleet and selection, and drops late results (stale generation).
- `StartSession` result arriving after a switch triggers `TerminateSession` and no spawn.
- Account change on refresh invalidates the context.
- Region is required and matches the validator. No environment-variable default.
- Property: for any interleaving of switch and load events, no row from generation N is visible in generation N+1.

**Target selection**
- Node IDs validated by regex and must be in the loaded fleet. More than 20 IDs rejected.
- More than 3 nodes or a production context requires confirmation naming account, region and targets. Production is answered by a button press, with no typed text (`11-aws-auth-and-security-model.md` section 5, ADR-0013). Escape and Cancel never confirm; a token works once and expires.
- Read-only context refuses Access operations.
- Post-MVP Run Command: plan expiry, target re-resolve, voided plan on drift, confirmation strength table.

**Execution safeguards**
- Audit intent is written before `StartSession`. Audit write failure means nothing starts (fail closed).
- Zero AWS write calls other than `StartSession` and `TerminateSession`: a test over the `AwsApi` port surface and the SDK adapter's call list.
- Stub plugin test: the session token is in the environment variable, not argv.
- Command surface test: the Tauri command list equals the allowlist in `10-architecture.md` section 6. No generic run, read-file or arbitrary-AWS command.

**Session and tunnel lifecycle**
- State machines accept only the transitions in `10-architecture.md` section 4. Property test over event sequences.
- Spawn failure after `StartSession` calls `TerminateSession`. Both failing yields the "may still be open" warning.
- Tunnel: busy port and port 0 rejected before any AWS call. `Ready` only after the plugin line and a local probe. Early exit gives `Failed` with redacted stderr and an audit record. 30 s timeout terminates the session.
- Stop calls `TerminateSession`, then kills the process after 5 s. Quit lists runs and offers stop-all.
- Terminal flood: bounded buffer applies backpressure, memory stays flat.

**Pagination and throttling**
- Stubbed 1,000-node paginated response for SSM and EC2, with batched EC2 lookups of at most 100 IDs.
- Throttling error retried up to 3 attempts for reads, 1 attempt for `StartSession`. After exhaustion the caller gets `Throttled`.
- AccessDenied on `DescribeInstanceInformation` gives `Unknown` readiness with actions enabled. AccessDenied on `DescribeInstances` gives rows without EC2 detail.

**Credential protection**
- Canary secrets (access key ID shape, secret, session token, `TokenValue`, `StreamUrl`) seeded through every free-text path. Asserted absent from diagnostic log, audit file, UI state, process argv, error dialogs and crash output. Runs on all three OSes.
- Each new free-text path adds a canary test (security rule 5).
- `Secret<T>` has no `Debug` or `Serialize`: compile-fail test (`trybuild`, justify in the PR).
- Audit hash chain: tamper and truncation detected by `verify_audit`.

**Runel parity (tunnels)**
- "Runel" is interpreted as tunnels (ADR-0003). Parity cases come from `docs/legacy/04-runel-and-connection-analysis.md`: node-port and remote-host modes, free-port pick, favourites, stop. If the owner says Runel means Run Command, this section is replaced by the Run Command plan tests above.
- Parity tests assert behaviour, not legacy code or strings. Fixtures are synthetic.

**Connection parity (sessions)**
- Fleet readiness tri-state, unmanaged EC2 hint, `mi-` nodes, search and tag filter, copy-CLI-command output, reason prefix `SpiceConex <version>; ` truncated to 256 characters.

## 4. Security regression suite

Runs on every push. A failure blocks merge.

1. Canary test (above).
2. Argv test: no secret-shaped value in any spawned process argument.
3. IPC allowlist test and CSP presence test on `tauri.conf.json`.
4. Dependency rule check and `cargo deny`, `cargo audit`, `npm audit` (scheduled as well, advisories appear without a push).
5. Source scan: any AWS endpoint string in tests outside an allowlist fails the build (`07-mvp.md` criterion 14).
6. Hostile-text test: instance names, tags and error text containing HTML, escape sequences and control characters render as inert text.
7. Policy test: each file in `policies/` parses and its actions match the capability's call list.

## 5. Cross-platform

| Concern | Approach |
|---|---|
| Matrix | Windows, macOS, Linux runners run unit, adapter, contract, canary and UI tests. Platform support is claimed only for OS and architecture combinations that pass this matrix and the spikes (`16-packaging-distribution.md`) |
| PTY | Spike S1 on each OS before feature work. Tests with a real PTY use a harmless local program, not the plugin |
| Paths and quoting | Argument vectors only. Test names with spaces and non-ASCII characters in profile and user paths |
| Webview | Spike S2 covers WebView2, WKWebView and WebKitGTK rendering of xterm.js. Component tests run in jsdom and do not prove rendering |
| Line endings and file permissions | `store` tests check owner-only creation on Unix and the Windows ACL approach chosen in M1 |

## 6. Coverage and gates

- No global percentage target. Required: every item in `07-mvp.md` acceptance criteria maps to at least one named test. A traceability table lives in `.kiro/specs/*/tasks.md`.
- `core` line coverage is reported (`cargo llvm-cov`), with a soft floor of 85%. Adapters and UI are not given a number.
- CI gates: format, `clippy -D warnings`, tests, canary, dependency rule, audits, endpoint scan. Details in `16-packaging-distribution.md` section 6.
- Flaky tests are fixed or removed within one milestone. Retrying to green is not allowed.

## 7. Not tested in CI, and why

Real AWS behaviour, the real plugin's runtime, Identity Center login, and signing and notarization with production certificates. These need credentials, an account or paid secrets. They are covered by the manual checklist and spikes S1, S3 and S4.
