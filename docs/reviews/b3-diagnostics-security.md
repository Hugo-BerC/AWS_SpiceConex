# B3 node diagnostics: security review

Reviewer: security reviewer agent (not the author). Range: `git diff origin/main...HEAD` (64 files, 10 commits), spec `.kiro/specs/node-diagnostics/`. Test results were taken from the commit messages, not re-run.

VERDICT: APPROVED

Blocking findings: none.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule | pass | No `Cargo.toml`, `Cargo.lock` or `package.json` change in the diff. `core` additions (`domain/diagnose.rs`, `NodeEvidence`, `FleetService::diagnose`) use only `std` collections and `core` types. `aws` maps SDK fields in `crates/aws/src/sdk.rs` only. |
| IPC | pass | One new command, `diagnose_node(node_id: String)`. Registered in `command_names.rs` (28 to 29), `shell.rs`, `commands.rs`, `capabilities/default.json` (`allow-diagnose-node` only) and `ipc_allowlist.rs` (`EXPECTED` 29). The handler checks length (max 20 chars), then `validate_node_id` (same validator as `open_session`), then looks up the ID in the loaded fleet of the current generation. No process, path or AWS operation is reachable. |
| Credentials | pass | `NodeEvidence` holds no `Secret` or token type. It is `#[serde(skip)]` on `Node`, so it never reaches `FleetDto`, disk or the UI. No `set_var`, no child process added. |
| Redaction | pass | `DiagnosisDto::from` is the single exit. Sentences come from a closed table. Every AWS-supplied evidence value (state reason, profile name, agent version, platform) goes through `bound_evidence`: control characters replaced, then `core::redact`, then cut at 200 chars. Redaction runs before the cut, so a secret cannot be split past the filter. The instance profile ARN is reduced to its name in `profile_name`, so the account ID is dropped. Canary tests: `crates/app/tests/canary_b3.rs` (4 redaction tests plus canary absent from DTO, diagnostic log and audit dir) per commit a6609bf. |
| Audit | pass (n/a for new writes) | `diagnose_node` is Inspect class, writes no audit record, and `diagnose_commands` asserts no audit and no AWS call. Audit-first for Access and Execute is untouched (no change in session, tunnel or exec services). |
| Context | pass | `FleetService::diagnose` compares `snap.generation` to `gate.current()`. On mismatch it clears the evidence and returns `NotFound`. Evidence of an older generation is not kept. Read-only and production contexts are covered by tests. Production confirmation is not involved (Inspect). |
| Processes | n/a | No process spawning added. |
| IAM | pass | `policies/` has no change in the diff. The new SDK mappings read extra fields of the existing `DescribeInstanceInformation` and `DescribeInstances` responses (`last_ping_date_time`, `platform_type`, `iam_instance_profile`, `state_transition_reason`, `launch_time`). No new request parameter, operation or action. `diagnose` makes zero AWS calls (0-call test in core). Coder ran `policy-matches-code` (11 pass) and `check-policies` (4 files ok), and a source scan for `GetConnectionStatus`, `GetServiceSetting` and `DescribeVpcEndpoints` found 0 hits. |
| Supply chain | n/a | No dependency, lockfile or install-script change. `cargo deny`, `cargo audit` and `npm audit` are not affected. |
| Hooks and permissions | pass | The `.kiro` diff is limited to the three spec files. No hook, permission or steering change. |

## Requested focus areas

1. **Redaction of the evidence path.** Pass, see the Redaction row. One gap that is not blocking: the 200-char limit applies to values, not to the count of evidence items. The count is bounded by the closed set of checks (8), so this is fine.
2. **Wording honesty.** Pass. Messages in `diagnose.rs` use "Consistent with:" for every problem, never "because" or "cause". Tri-state is explicit (`Problem`, `Clear`, `Unknown`, `Note`), each `Unknown` has a `why_unknown` sentence, `Inactive` ping is `Unknown` ("AWS marks this status as deprecated"), and an unparsable agent version is `Unknown`, never `Problem`. The profile check says Default Host Management Configuration was not checked. Headline "NothingFoundInLoadedData" states "This does not mean the node is reachable". `not_checked` lists security groups, routes, endpoints, DNS, role contents, DHMC and start permission. `StartPermissionUnknown` says the app does not read IAM. The agent check states it covers tunnels only.
3. **Allowlist 28 to 29.** Pass. Five places agree (names list, handler registration, handler function, capability file, test constant). The capability file adds exactly `allow-diagnose-node`. No shell, fs, http or opener permission was added.
4. **No new AWS calls, no IAM change.** Pass, see the IAM row.
5. **Unchanged controls.**
   - CSP, `freezePrototype`, window settings: `crates/app/tauri.conf.json` is not in the diff, and `ipc_allowlist.rs` (which asserts them) only had the count changed.
   - xterm plugin hook, `ui/src/terminal*`: not in the diff.
   - Redaction function, audit store, execute mode, plan expiry and single-attempt send: no change to `core::redact`, the audit, exec or remote-exec service logic (only test fixtures in `remote_exec_tests.rs`, `run_tests.rs` gained a field).
   - UI rendering: `Diagnosis.tsx` renders text only. Documentation links are shown as copyable `<code>` text, never opened by the app. The four link URLs are fixed constants in `diagnose.rs` (docs.aws.amazon.com).

## Non-blocking findings (backlog)

- N1. `FleetService::load_session` records `loaded_at = 0`. Only `load` (the production path) passes a real time. A caller that used `load_session` for a snapshot that is later diagnosed would show a wrong age. Smallest fix: make `load_session_at` the only public entry or document it (a doc comment already warns).
- N2. `diagnose` on a stale generation clears the held rows as a side effect of a read command. It is harmless (the UI clears on `context_changed` anyway) but surprising. Smallest fix: leave as is or move the clear to the context change path.

## Owner sandbox checklist (unverified AWS items, non-blocking)

Already in `docs/release/b3-checklist.md` (5 checks). They cover `StateTransitionReason` content, the time until `ConnectionLost`, the ping status of a stopped instance still listed by SSM, the Windows agent version text and `PlatformType`, and hybrid node fields. None needs a code change if the observation differs from the expectation. Carried from doc 11 section 10, still open and not affected by B3: items 1 to 3 (`SendCommand` in the quickstart policy, AWS-owned document ARN form, missing `SSM-SessionManagerRunShell`).

## Not reviewed

- The test suites were not run. Results are the coder's, from commit messages (core 297 lib tests, `cargo test -p aws`, `diagnose_commands`, `canary_b3`, UI 234 tests, e2e all PASS).
- The 30-row message table and the property test contents in `diagnose_tests.rs` (823 lines) were not read line by line. Message wording was read from `diagnose.rs`.
- Visual and CSS changes (`styles.css`, `themes.css`, `themes.test.tsx`), the user guide, troubleshooting and demo-mode scenario content, beyond a check that no markup injection or link opening is introduced.
- `cargo deny`, `cargo audit`, `npm audit`: not applicable, no dependency change.
- No AWS call was made and no credential was read.
