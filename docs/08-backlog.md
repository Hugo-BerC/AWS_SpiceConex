# Future backlog

Status: proposed, 2026-12-03. These are opportunities to evaluate, not commitments. Each item is judged on the criteria in the task: operational usefulness, frequency, AWS-native alternative, UX, complexity, maintenance, API use, AWS cost, security and enterprise fit.

Verdicts: **NEXT** (plan after MVP), **LATER** (worth doing if the gate is met), **EVALUATE** (needs user evidence first), **REJECT** (does not justify itself).

## Summary

| ID | Item | Verdict | Gate |
|---|---|---|---|
| B1 | Run Command with execute mode | NEXT (first after MVP, roadmap M8) | MVP shipped (waived by the owner on 2026-12-09, ADR-0014: no release published yet). Execute-mode design accepted (spec in .kiro/specs/run-command/, owner approval pending). |
| B2 | Connectivity preset (TCP check from a node) | NEXT | B1 shipped. |
| B3 | "Why is this node not reachable" diagnostics | NEXT | MVP fleet view shipped. |
| B4 | Multi-region and multi-profile fleet | LATER | Single-context performance proven. |
| B5 | Session history from `DescribeSessions` | LATER | Small, read-only. |
| B6 | SSH over SSM helper, RDP tunnel preset | LATER | User demand. |
| B7 | Add-profile wizard for IAM Identity Center | LATER | Backup and dry-run design. |
| B8 | MFA-prompt profiles | LATER | Prompt UI design. |
| B9 | Signed auto-update | LATER | Signing pipeline proven in MVP. |
| B10 | Fleet CSV export | LATER | Reuse formula-safe CSV idea. |
| B11 | Automation runbook execution | EVALUATE | B1 usage shows demand for runbooks. |
| B12 | Resource-group and tag targets for Run Command | EVALUATE | Part of B1 design review. |
| B13 | Reachability Analyzer action | EVALUATE | B3 shows network-path gaps. Per-run charge. |
| B14 | Headless CLI on the same core | EVALUATE | Core API stable. |
| B15 | Bundle Session Manager plugin | EVALUATE | Plugin licence and update policy review. |
| B16 | SSM document browser as a view | REJECT | Only inline in B1. |
| B17 | SSM Inventory explorer, coverage reports | REJECT | Console and Resource Data Sync cover it. |
| B18 | Organizations hierarchy, policy inspection and comparison | REJECT | |
| B19 | Compliance, readiness reviews, operational reports | REJECT | |
| B20 | Route, security group, VPC endpoint, Transit Gateway inspection | REJECT | |
| B21 | Flow Logs analysis | REJECT | ADR-0002. |
| B22 | Ad hoc AssumeRole entry in the UI | REJECT | Profiles only. |
| B23 | Telemetry | REJECT | |

## NEXT

### B1 Run Command with execute mode
Value: fleet-wide one-off diagnostics from the same context as sessions. Frequency: weekly for many teams. Native alternative: console Run Command and CLI. The value is context continuity and safety, not new capability.
Design constraints, all from the legacy analysis (E1 to E7):
- Execute mode is a visible per-context switch that expires (for example 15 minutes) and is off by default. Production-marked contexts require typed confirmation.
- Targets: explicit instance IDs (the `SendCommand` limit is 50 IDs) or tags (`Targets`, up to 5 keys), with a resolved-target preview before sending. Verify the limits against the current API reference when implementing.
- One `SendCommand` per operation. Never resend after an ambiguous result. Refresh credentials and keep the command ID.
- Poll with `ListCommandInvocations` for the command. Distinguish local tracking timeout from remote status. Never auto-cancel.
- Output: the API returns only the first 24,000 stdout and 8,000 stderr characters. Offer CloudWatch Logs or S3 output for long output.
- Documents: `AWS-RunShellScript` and `AWS-RunPowerShellScript` presets, other documents only through a parameter form generated from the document schema.
- Audit: record command ID, document, targets, a hash of the command text, outcome. Store the command text locally only if the user opts in.
Risk: arbitrary code as root on production nodes. Mitigation is the mode switch plus IAM: the app cannot grant more than the user's policy allows, and the published policy keeps `ssm:SendCommand` separate.

### B2 Connectivity preset
Value: answers "can this host really reach X:port", including host firewall and DNS. Reachability Analyzer cannot answer this because it analyses configuration between AWS resources, not the OS. Implement as a B1 preset: rows validated, data passed as one encoded parameter to a fixed script, parsed results (OK, TIMEOUT, REFUSED, UNREACHABLE, NO_RESULT, UNKNOWN). Linux first. Report a missing `nc`, `ncat` or `/dev/tcp` instead of guessing.

### B3 "Why is this node not reachable" diagnostics
Value: this is the actual pain at connect time (legacy showed "NOT MANAGED" and stopped). Read-only checklist for a selected node, each line with evidence and a link:
- Instance state and platform (`DescribeInstances`).
- Instance profile attached (`IamInstanceProfile` in the same response).
- Whether Default Host Management Configuration is enabled, which lets Systems Manager manage EC2 instances without a manually created instance profile (AWS docs). Read through `ssm:GetServiceSetting`; verify the setting ID against the API reference when implementing.
- Presence of VPC interface endpoints for `ssm`, `ssmmessages` and `ec2messages` in the instance's VPC (`DescribeVpcEndpoints`), because the node needs outbound 443 to the three endpoints.
- SSM Agent version against the minimums.
Not included: guessing at NAT, route tables or security group egress. Where evidence is missing the line says "cannot determine". This is a short, honest list, not a network analyzer.

## LATER

### B4 Multi-region and multi-profile fleet
Real need for estates spread over regions or accounts. Reads are free, but many Regions times many accounts risks throttling and long waits. Design: a "context set" of named profile and region pairs, bounded concurrency, per-context progress and partial results with failures shown. Regions: user-chosen, not auto-discovered, in the first version. Multi-account here means several profiles, which is how Identity Center and role chains already work. It does not need Organizations.

### B5 Session history
`DescribeSessions` returns active, connected and disconnected sessions, and terminated sessions from the past 30 days (API reference). Useful for "who connected to this node" and for cleaning up stray sessions. Small, read-only, one call.

### B6 SSH over SSM helper and RDP preset
SSH needs a `ProxyCommand` entry using `AWS-StartSSHSession` (documented). The app would show a copyable snippet and never write `~/.ssh/config` unless asked. RDP is a tunnel to port 3389 plus launching the OS RDP client against localhost. Both are conveniences over the MVP tunnel. EC2 Instance Connect Endpoint is an alternative AWS path for private instances without SSM, but it is a different mechanism and out of scope.

### B7 Add-profile wizard
Replaces the legacy key-paste bootstrap. The CLI already does `aws configure sso`. A wizard is only worth it if it lists accounts and roles from the Identity Center portal and writes profile blocks with a backup and a diff preview. Never accepts access keys.

### B8 MFA-prompt profiles
Profiles with `mfa_serial` prompt for a code, which cannot work without a terminal. A small in-app prompt feeding the CLI is possible. Low priority because Identity Center covers most enterprise setups.

### B9 Auto-update
Signed updates only, verified against a public key shipped in the app, no execution of fetched source. Needs the signing pipeline from the MVP release process.

### B10 Fleet CSV export
Reuse the legacy idea: neutralise cells that start with `=`, `+`, `-`, `@`, tab or CR.

## EVALUATE

### B11 Automation runbooks
Automation can run across accounts, Regions and OUs from a central account (AWS docs), which makes it powerful and dangerous. The console already offers it with the approval and rate-control UI. Do not build until B1 usage shows people want runbooks in this app, and only with the same execute-mode controls.

### B12 Resource groups and tag targets
Tag targets are in the B1 design. Resource-group targeting adds an API surface and few teams rely on it. Decide during the B1 design review.

### B13 Reachability Analyzer action
Hop-by-hop path analysis between two AWS resources, naming the blocking security group, network ACL or route. It bills per analysis run, so it must be explicit with a cost note. Only worth it if B3 users keep hitting "endpoint exists but path blocked" cases. Never a default or background action.

### B14 Headless CLI
The Rust core could expose a thin CLI (`spiceconex tunnel up <name>`) sharing favourites, audit log and context rules. Useful for scripts and remote shells. Adds a second shipped artifact, so only when the core API has settled.

### B15 Bundle the plugin
Apache-2.0 allows redistribution. The cost is owning version currency. AWS states a minimum version and plans to drop support for older ones, so a stale bundle would break users. Detect and guide in MVP. Revisit if installation friction shows up in feedback.

## REJECT (with reasons)

| ID | Item | Why it does not justify itself |
|---|---|---|
| B16 | SSM document browser as a standalone view | Console and CLI list documents. Needed only as an inline picker inside B1. |
| B17 | SSM Inventory explorer and coverage reports | Fleet Manager, Inventory and Resource Data Sync already exist. Heavy API use and a large UI for occasional work. A node detail panel in the fleet view may show a few inventory fields later, without a separate product area. |
| B18 | Organizations hierarchy visualisation, policy inspection and comparison | Needs management-account or delegated-admin read access, which is the opposite of least privilege for a connect tool. The Organizations console, IAM Access Analyzer and policy simulators cover it. |
| B19 | Compliance, operational readiness reviews, reports | Config, Security Hub, Audit Manager and Well-Architected tooling do this with their own data and evidence. Any in-app version would be partial and stale. |
| B20 | Route, security group, VPC endpoint, Transit Gateway inspection | Console pages and Reachability Analyzer or Network Access Analyzer answer these with AWS-side analysis. A desktop re-implementation risks wrong answers that look authoritative. B3 covers the one place where it matters. |
| B21 | Flow Logs analysis | See `docs/adr/0002-remove-vpc-flow-logs.md`. |
| B22 | Ad hoc AssumeRole entry in the UI | Pasting role ARNs and session names invites mistakes and bypasses the profile configuration reviewed by the user's organisation. `role_arn` and `source_profile` profiles already work through the CLI. |
| B23 | Telemetry | Trust model for a tool that holds production credentials. Use opt-in diagnostic bundles instead. |

| B24 | S1 Ctrl+C assertion is weak | The spike accepts either outcome (child killed by ConPTY, or byte delivered). Tighten once the real plugin is tested on all three OSes. |
| B25 | check-deps covers only part of ADR-0006 | Resolved in M2: `scripts/check-deps.mjs` also scans `crates/core/src` for `tokio::process`, `std::fs`, `std::process`, `aws_sdk_` and `tauri` (its test injects a violation). |
| B26 | CI toolchain pin unverified on runners | The `rust-toolchain.toml` pin 1.100.1 has not been installed on macOS or Linux runners. Confirm on the first CI run. Still open in M2. |
| B27 | deny.toml is lenient | Duplicate crate versions only warn. M2 added the AWS SDK dependencies and `cargo deny check` stays clean (duplicate `syn` warns), so tightening waits until the dependency set settles after M3. Still open. |
| B28 | Stale FEAT-003 note on shell:true | Fixed in 425e2d5. The task note is outdated. |
| B29 | S2 throughput variance | One Windows msedge run (7.75 MB/s). Record several runs and the webkit result from CI. Out of M2 scope (UI). |
| B30 | ContextService refresh is not single-flight | Two concurrent callers of `session()` near expiry can both refresh. Harmless (same generation, last write wins) but wasteful. Add a guard when commands are wired in M3/M4. |
| B31 | Fleet load lists the whole region | `FleetService` calls `DescribeInstances` with no IDs once (all instances, paged inside the adapter) to find unmanaged instances and to build `Unknown` rows when SSM is denied, then fetches IDs missing from that listing in batches of 100. Very large regions may need a server-side filter. Same IAM action. |
| B32 | Layer d items of the M2 specs | Context tasks 6 and 7 (commands, context bar, `ui_context_bar_renders`) and fleet task 5 (table, search UI, hostile-name rendering 3.3) move to M3/M4 with the first Tauri commands. |
| B33 | Security review of M2 | Spec tasks "Security review" (context 9, fleet 7, audit 6) and `docs/reviews/fleet-view-aws-review.md` are written by the reviewer step, not by the author. |
| B34 | Owner-only files not enforced | Settings, audit and diagnostic files use default modes. Set 0700/0600 (user-only ACL on Windows) before M3 writes to real directories. docs/11 s3. Found in M2 review. **Resolved on Unix in M3 layer B** (`crates/store/src/fsutil.rs`: 0700 dirs, 0600 files for settings, favourites, audit, audit head and diagnostic log, tested). Windows residual: B41. |
| B35 | Secret residue in memory | `export-credentials` JSON `Value`, stdout buffer and the SDK credential copy are not zeroised. Use `Zeroizing` buffers where possible and document the limit. **Partly resolved in M3**: the new plugin response is a `Secret`/`Zeroizing` and the spawn copy is wiped; the `auth` and `aws` credential copies and the `CommandBuilder` env copy in `portable-pty` remain. |
| B36 | Audit chain tail truncation | Removing the tail or whole files is undetected, and `open` does not verify the chain. Add a head anchor and verify at start. **Resolved in M3 layer B**: `FileAuditSink::open` verifies the chain and an `audit.head` anchor (tests `truncated_tail_detected_at_open`, `deleted_files_detected_at_open`, `tampered_chain_fails_open`). Limit: an attacker who edits records and the anchor together is not detected, it is evidence for the user, not tamper-proof. |
| B37 | `compute_hash` swallows encoding errors | `unwrap_or_default()` on JSON encoding. Return a `Result`. **Resolved in M3 layer A** (`dbc5461`). |
| B38 | Redaction edge cases | Access key ID glued to alphanumerics is not matched. `AppError` fields are `pub` and `user_message` is not redacted. Add a canary and private fields. **Partly resolved in M3 layer A** (`dbc5461`): glued key rule, `AppError::new` redacts `user_message`. The `pub` fields stay. |
| B39 | Broken B26 row in this file | Resolved: stray continuation line removed. |
| B41 | Windows owner-only ACL | std cannot set an ACL and store forbids unsafe, so on Windows settings, audit and log files inherit the ACL of the per-user data directory. Verify with icacls (owner check in the M3 checklist) and decide between a small windows-acl dependency and an ADR exception. Residual of B34. **Resolved in M4 by ADR-0011** (exception, no dependency): data under %LOCALAPPDATA%, warning when the data directory is elsewhere (added with the resolver in M4 layer c), owner icacls check in docs/release/m4-checklist.md. |

- Session Manager prerequisites, start a session, plugin install: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html , https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html
- SSH over Session Manager `ProxyCommand`: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-getting-started-enable-ssh-connections.html
- `DescribeSessions`: https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_DescribeSessions.html
- Default Host Management Configuration: https://docs.aws.amazon.com/systems-manager/latest/userguide/fleet-manager-default-host-management-configuration.html
- Automation across accounts and Regions: https://docs.aws.amazon.com/systems-manager/latest/userguide/running-automations-multiple-accounts-regions.html
- EC2 Instance Connect Endpoint: https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/connect-using-eice.html
- `SendCommand` limits and output limits, as cited in `docs/legacy/04-runel-and-connection-analysis.md`.
- Not re-verified in this step: `ListCommandInvocations` behaviour, `GetServiceSetting` setting ID, CloudWatch and Reachability Analyzer pricing.
| B40 | Tauri shell, session and tunnel commands, terminal UI | **Resolved in M4 layer d.** Tauri 2 shell in `crates/app` (`commands.rs` thin wrappers, `api.rs` logic, `shell.rs`, `build.rs` app manifest, `capabilities/default.json`, `tauri.conf.json` CSP), 18 allowlisted commands, `ts-rs` types in `ui/src/generated`, UI screens with xterm.js tabs, quit dialog, 27 UI component tests, `tests/ipc_allowlist.rs`. Not run against a real window or real plugin: `docs/release/m4-checklist.md`. |
| B42 | Audit hash input changed in M3 | `AuditEntry` gained `local_port` and `remote_host`, serialised as null, so the hash input differs. Audit files written by M2 fail `verify_audit` after upgrade. Acceptable before release (B34 meant no real directory was written). Mention in release notes if a pre-release build is ever distributed. M3 review A. |
| B43 | Redaction over-redacts key-shaped words | The AKIA/ASIA rule no longer needs a non-alphanumeric boundary, so a word containing the prefix and 16 uppercase alphanumerics is redacted. Deliberate fail-safe. Revisit only if it hides useful text. M3 review A. M5 layer B pins it with `fixed_b43_word_with_akia_prefix_is_redacted`. |
| B44 | Piped plugin lines over 8192 bytes are split before redaction | A secret straddling the split could escape the patterns. Output is plugin stdout and stderr only, so risk is low. Redact over a rolling window or cap line length first. M3 review B. **Resolved in M5 layer B**: `exec::plugin_output::read_redacted_lines` now keeps the first 8192 bytes of an over-long line (minus its trailing partial token), discards the rest of that line and never emits a second line. Property test `prop_secret_straddling_8192_byte_split_is_redacted` found it, fixed case `regression_b44_secret_straddles_line_split`. |
| B45 | Bounded terminal test measures in-flight bytes, not process memory | `flood_with_a_slow_consumer_stays_bounded` (100 MiB) asserts the event queue high-water mark, not RSS growth under 50 MB (sessions 3.1). Add an RSS measurement or reword the spec. M3 validation. |
| B46 | `validate_remote_host` checks length and characters only | No hostname grammar check, as docs/10 section 6 specifies. Decide whether to tighten. M3 review A. M5 layer B pins the current grammar with `prop_remote_host_accepts_any_clean_string_up_to_253`; tightening would be a deliberate change to that test. |
| B47 | MVP policy `OwnSessionsOnly` scope | `policies/mvp-least-privilege.json` uses `session/*` in any region and account. The per-capability files use `REGION` and `ACCOUNT_ID`. The session-id tag condition already limits it to the caller. Align the MVP file. No action added or removed. M4 policy review, finding 1. |
| B48 | `chrono` unmaintained in the lockfile (RUSTSEC-2026-0543) | Reaches the lockfile through `serde_with` (Tauri line), not compiled on Windows. `cargo audit` exits 0 with an allowed warning. No fixed version. Revisit on a Tauri update. M4 dependencies. |
| B49 | `style-src` allows `unsafe-inline` | xterm.js creates `<style>` elements at run time. Scripts stay `self` only. Revisit when xterm.js supports a nonce, or test the strict value in the real WebViews (owner checklist, CSP console check). `docs/reviews/m4-dependencies.md`. **M5 status: partial.** The demo e2e loads the built UI under the CSP read from `tauri.conf.json` and fails on any `securitypolicyviolation` or console error (`e2e_no_csp_violation`): none with `unsafe-inline`. The probe `node tests/e2e/run.mjs --strict-style` (`style-src 'self'` only, msedge) recorded 12 `style-src-elem` violations from xterm.js style elements while the session still showed output, so `unsafe-inline` stays. Open: the check in the real WebViews (WebKit, WebKitGTK) is on the owner checklist. |
| B50 | Terminal output pacing in the Tauri shell | The poll loop drains at most 256 chunks per 100 ms tick per session and emits one event per chunk with base64 data. The exec buffer is bounded (M3), but the webview event queue is not. Measure with a fast stream in the real window (S2) and move to a Tauri `Channel` with a bounded queue if needed. **M5 status: deferred.** Needs a real window and a fast stream (S2, owner checklist). The e2e host runs no real plugin, so it cannot measure it. |
| B51 | Pattern, device-code and tool-path settings apply after restart | `ContextService` takes its patterns at construction. `set_settings` saves and shows a warning. Add a runtime update if restart proves annoying. **M5 status: deferred.** Changes behaviour, not test depth. Unchanged. |
| B52 | `stop` doubles as sign-in cancel, `stop_all` has a `quit` flag | The command list is closed, so cancelling a pending `aws sso login` uses `stop("sign-in")` and the quit dialog uses `stop_all(quit = true)`. Both are tested. Replace by dedicated commands only through an ADR that changes the list. **M5 status: deferred.** Needs an ADR that changes the closed command list. The e2e uses `stop` and `stop_all(quit = true)` as they are (`e2e_quit_dialog_lists_runs_and_stop_all_ends_them`). |
| B53 | UI bundle is one 575 kB chunk | Vite warns above 500 kB (xterm.js is most of it). Split with dynamic import of the terminal if start-up time matters. **M5 status: deferred.** Start-up time is not a M5 criterion. The e2e loads the bundle in about 0.2 s on the dev machine. |
| B54 | Demo has no OS-level network capture test | demo-mode 1.1 is proven by types, a source scan and a run over fakes. Add a deny harness (for example a sandboxed network namespace on the Linux CI leg) if a stronger proof is wanted. **M5 status: done on Linux, partial overall.** `scripts/run-no-network.mjs` runs the demo host and `app --self-check` in a new network namespace (`sudo -n unshare --net`) on the Linux CI leg. `scripts/netdeny-probe.mjs` proves the namespace has no external interface and that a connect fails with `ENETUNREACH`. Browser traffic is checked on all three OSes (`e2e_no_non_loopback_request`). The OS-level connection monitor on Windows and macOS stays on the owner checklist (`m4-checklist.md`, Demo mode). |
| B55 | Follow-ups from the M5 e2e | (1) The e2e does not drive the Tauri window, its CSP injection or the capability ACLs: add a real-window run when a WebDriver for macOS exists (ADR-0012 revisit trigger). (2) Stopping a run waits for the fake plugin's 5 s kill grace, so the stop scenario takes about 11 s. A test clock would shorten it. (3) The Linux leg needs passwordless `sudo` for `unshare`, which GitHub-hosted Ubuntu runners have. A self-hosted runner without it fails that step by design. (4) The "choose e2e driver" item is closed by ADR-0012. |
| B56 | Criteria map checker is substring based | `scripts/check-criteria-map.mjs` accepts a test name found anywhere in the file. Require a declaration form (`fn name`, `it('name'`, `test(`name``)). Rows that cite fragments (`sar_link_for_`, `seeded violation:`, generated fleet names) should list full names so removing one generated case is detected. Closing the tab equals stop (mvp/6, sessions 3.3) maps to the Terminals test whose stop button is the tab action. M5 review A. |
| B57 | Redacted identifiers in the UI | Layer C redacts profile, favourite, principal and node text before the UI. A profile or favourite name with a secret shape comes back redacted and fails the membership check (fails closed). A 40 or more character base64-like run, such as a long role session name in a principal ARN, displays redacted. Add a test that a typical long SSO principal ARN is not mangled, and decide whether to accept the display change. `RunDto.session_id` is not redacted in the DTO (it is in the audit): add `redact` for consistency. A bare secret with no recognisable shape is not detected, by design (shape-based redaction). M5 reviews C and D (F4). |
| B58 | M5 CI follow-ups | (1) The Linux namespace legs are unproven in CI: `sudo` may reset `PATH` through `secure_path`, so `run-no-network.mjs node ...` may not find `node`. Smallest fix is to resolve the program to an absolute path before wrapping. Do not weaken the step if it fails. (2) `ci.yml` has no trailing newline. (3) In `--strict-style` mode `tests/e2e/run.mjs` resets `failed = false`, so that probe cannot fail. Keep it out of CI. M5 review D (F1, F3, F5). |

| B59 | Broken references in docs/15 and docs/17 | Found by `validate-kiro-config --docs` in M6 layer b (first recorded as B-M6-1). **Resolved in M6**: docs/15 points to `.kiro/steering/testing.md`, docs/17 names `08-backlog.md` as the place for non-blocking findings. |
| B60 | Real window shows a blank page | **Resolved on Windows; macOS and Linux windows are pending the owner (`docs/release/b60-checklist.md`).** Cause: `freezePrototype: true` freezes `Object.prototype`, and @xterm/xterm 6.0.0 has a compiled namespace that assigns `ns.toString = fn` on a plain object, which throws in strict mode. Fix: a Vite plugin in `ui/vite.config.ts` rewrites that one assignment to `Object.defineProperty` (an own property, allowed under a frozen prototype). It fails the build if the xterm code no longer has exactly one such assignment. `freezePrototype`, CSP, capabilities and the IPC allowlist are unchanged, so ADR-0013 was not needed. The rest of the start path was checked by running the whole demo e2e (13 scenarios, including the terminal) under a frozen prototype, and by the real Windows window: no other failure. Regression: `npm run e2e` injects `Object.freeze(Object.prototype)` when `tauri.conf.json` has `freezePrototype: true`, in CI on three OSes. It fails on the previous code with the original TypeError. |
| B61 | Desktop run needs a build step that is not documented | **Resolved.** `CONTRIBUTING.md` documents `npm run build` in `ui/`, then `cargo build -p app --features tauri/custom-protocol`. No script was added. |
| B62 | Dialog follow-ups from M6 layer a | (1) The dialog key listener is on `document`; scope it to the topmost dialog if two can mount at once. (2) The page behind a dialog is not set `inert`; only `aria-modal` hides it. M6 gate A (LOW). |
| B63 | SECURITY.md follow-ups from M6 layer b | (1) "Never requests elevated rights" holds only until an installer manifest exists; re-check in M7. M7 result (2026-12-08): the NSIS installer uses `installMode: currentUser` and was installed, run and uninstalled from a non-administrator shell with no elevation prompt (`reviews/m7-windows-smoke.md`), so the statement holds for Windows. macOS dmg and Linux packages are untested (owner checklist). (2) Optional map from each "never" statement to the test that proves it. M6 gate B, G-B2 and G-B3 (LOW). |
| B64 | Sessions terminal loses its output on tab switch | Leaving the Sessions screen unmounts TerminalView, which disposes the xterm instance; returning shows an empty terminal although the run is still Active. Found while capturing the UI design screenshots. Left unfixed in the UI redesign PR. Fix idea: keep terminals mounted (hidden) or replay a bounded buffer from 	erminalBus. |
| B65 | In-app Light / Dark / System theme setting | The redesign follows the OS theme only. Themes (Standard, Grid, Grid Glow) are now selectable in Settings and stored in `localStorage` (`spiceconex.theme`, closed list, no backend change, docs/design/ui-themes.md section 3). A Light / Dark override inside Standard is still open and would still need a decision on where to store it. |
| B66 | Flaky e2e: `e2e_demo_banner_visible_on_every_screen` on Windows CI | **Fixed, cause found in a CI trace.** Cause: on a cold hosted Windows runner the Edge renderer main thread blocks inside layout while Windows resolves the UI font families for the first time (`FontDataService::MatchFamilyName`). While it is blocked, timers, animation frames and React renders do not run, so a locator in the first scenario cannot resolve. Evidence: a Chrome performance trace of a slow start (probe run 48144199299, job 17, environment start 10263 ms, banner scenario 10299 ms) shows one 12986 ms `Layout` task on `CrRendererMain` (trace 7264 to 20250 ms) containing `MatchFamilyName` calls of 1441, 1613, 2306 and 792 ms. A sampler in another run (48134146990, job 39) shows `evaluate` calls that wait for a timer or an animation frame getting no answer from 1174 to 10177 ms, while a utility-world locator answered at 3927 ms. The failures were PR #10 run 47871362162 attempt 1 (`locator.click` 30 s on the Fleet rail button) and main run 48016437625 (banner `waitFor` 15 s). The named font stacks arrived with PR #10 (`ui/src/tokens.css`); before it the UI used `system-ui` and `ui-monospace`. Not the cause: a dropped exposed-function call (every probe run showed all three start-up calls answered within 60 ms) and a second main-frame document (always one). Fix: `warmFonts` in `tests/e2e/run.mjs` lays out every font family and weight read from the built CSS in a throwaway page before the first environment starts, inside that environment's existing 30 s start-up budget, so the first-use cost is paid there and not inside a scenario. Measured on 40 cold Windows jobs after the fix (run 48150618621): banner scenario 280 to 460 ms in 40 of 40, against 10299 ms (run 48144199299) and 6400 ms (run 48134146990) before. The warm-up itself took 1.4 to 12.5 s (4 of 40 above 5 s), so a cold runner is still slow once, now before any scenario clock runs. No timeout was raised and no scenario was skipped, retried or weakened. Also kept: an environment is ready only when the Screens navigation is visible and `list_profiles`, `get_settings` and `preflight` have been answered, and every run prints its start-up phases and call times. A failed scenario prints the call timeline, host events, console errors and a DOM probe and saves a Playwright trace (no sources), uploaded by CI on failure with a SHA-pinned `upload-artifact`, 7-day retention and unchanged `contents: read`. Open, not blocking: after the warm-up one job (probe 13) still needed 8.6 s for the first page render, inside the budget; the real Tauri window (WebView2) is not covered by this harness. |
| B67 | Release pipeline gaps left by M7 | (1) No `repro-check` job: installer-level reproducibility (NSIS, DMG, deb timestamps) is unverified and no claim is made. (2) Runners are `*-latest`, not a pinned image, and `--remap-path-prefix` is not set. (3) No build provenance attestation (needs `id-token`/`attestations` write, which `check-workflows.mjs` rejects without a justified exception). (4) `SHA256SUMS` is not signed, only the Linux packages get detached signatures. (5) macOS is arm64 only (`macos-latest`). An Intel x64 build can use `macos-15-intel` (listed in the runner-images README, read 2026-12-08); not added because no owner request or tester exists. Revisit when Intel users appear or before a release candidate. (6) The `msi` bundle is not built (WiX not provisioned); NSIS per-user is the Windows installer. (7) `icon.icns` is not generated; the macOS bundle path is untested (no macOS host). |
| B68 | M7 security review follow-ups | From `docs/reviews/m7-security-review.md` (NB-1 to NB-9, all non-blocking). Do (1) to (3) before the first signed run. (1) NB-1: drop `rust-cache` and the npm cache from `build-signed`, where signing secrets reach build scripts. (2) NB-2: install tauri-cli with `cargo install --version 2.13.0 --locked`, or check a recorded SHA-256, in the signed job instead of the binstall fallback. (3) NB-3: `check-workflows.mjs` rule that fails on `secrets.` outside a job with `environment:`, with a seeded test. (4) NB-4: keep the owner step that restricts the `release` environment to the default branch mandatory. (5) NB-5: optional HTTPS timestamp URL. (6) NB-6: already covered, `release/out/` is ignored (`git check-ignore` confirms). (7) NB-7: stale `release.yml` skeleton line in `docs/release/m7-checklist.md`, fixed in this commit. (8) NB-8: verify the produced signature (`Get-AuthenticodeSignature`, `codesign --verify`) once certificates exist. (9) NB-9: CRLF noise in the working tree, do not stage. |
| B69 | Theme test tidy-ups (quality review) | (1) `ui/src/themes.test.tsx` test production confirmation: focus trap, Escape and focus return only asserts the Open button is enabled: rename it or add the focus-trap assertion (Escape and focus return are covered per theme by the e2e). (2) `tests/e2e/scenarios.mjs` has `},  async e2e_more_than_3_nodes...` on one line: reformat. (3) Security review note: `style-src 'unsafe-inline'` stays (pre-existing, React inline styles). |
| B70 | Theme polish left out of the themes PR | (1) Grid buttons are square, not cut-corner: `clip-path` would clip the neon glow, so a cut corner needs a drop-shadow wrapper. (2) The woff fallbacks of Chakra Petch ship next to the woff2 files (6 files, about 70 KB): a Vite plugin or a custom `@font-face` for woff2 only would remove 40 KB. (3) Fleet columns are not capped at 1920 px (the inspector already narrows the table). (4) The 900 px layout and Preflight, Settings in each theme have no screenshots. (5) The inspector follows the last clicked or first selected row, with no keyboard-only way to focus a row without selecting it. |
