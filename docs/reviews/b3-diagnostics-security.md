# B3 node diagnostics: security review

Reviewer: security reviewer agent (not the author). Range: `git diff origin/main...HEAD` (65 files, 12 commits), spec `.kiro/specs/node-diagnostics/`. Test results are taken from the commit messages, not re-run. No AWS call was made and no credential was read.

VERDICT: APPROVED

Blocking findings: none.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule | pass | No change to any `Cargo.toml`, `Cargo.lock` or `ui/package*.json` (empty diff stat). `core` additions (`domain/diagnose.rs`, `NodeEvidence`, `FleetService::diagnose`) use `std` collections and `core` types. SDK field mapping is confined to `crates/aws/src/sdk.rs`. |
| IPC | pass | One new command, `diagnose_node(node_id: String)`: `command_names.rs` (28 to 29), `commands.rs`, `capabilities/default.json` (adds only `allow-diagnose-node`), `ipc_allowlist.rs`. `api.rs` rejects IDs over 20 chars, runs `validate_node_id` (the validator `open_session` uses), and `FleetService::diagnose` validates again and looks the ID up in the loaded fleet. No process, path or AWS operation is reachable. |
| Credentials | pass | `NodeEvidence` holds no secret type and is `#[serde(skip)]` on `Node` (`node.rs:34`), so it never reaches `FleetDto`. No `set_var`, no child process added. |
| Redaction | pass | `DiagnosisDto::from` (`dto.rs`) is the single exit. Sentences come from a closed table. Every AWS-supplied evidence value goes through `bound_evidence`: control characters replaced, then `core::redact`, then a cut at 200 chars. Redaction runs before the cut. `profile_name` (`sdk.rs`) reduces the instance profile ARN to its name, so the account ID is dropped. Canary tests in `crates/app/tests/canary_b3.rs`: access key shape, secret pair, 250-char cut, control characters, and canary absent from DTO, diagnostic log and audit directory. |
| Audit | pass | `diagnose_node` is Inspect class and writes no audit record (`diagnose_commands` asserts it). Audit-first for Access and Execute is untouched: no change in session, tunnel, exec or audit code. |
| Context | pass | `FleetService::diagnose` compares `snap.generation` with `gate.current()`. On mismatch it clears rows and index and returns `NotFound`. Evidence is bound to the generation it was loaded in. No production confirmation is involved (Inspect). |
| Processes | n/a | No process spawning added. |
| IAM | pass | `policies/` has no change. New SDK reads (`last_ping_date_time`, `platform_type`, `iam_instance_profile`, `state_transition_reason`, `launch_time`) are extra fields of the existing `DescribeInstanceInformation` and `DescribeInstances` responses. No new request parameter, operation or action. `diagnose` makes no AWS call (0-call test in core, commit 9c16bbb). Coder ran `policy-matches-code` (11 pass), `check-policies` (4 files ok) and a source scan for `GetConnectionStatus`, `GetServiceSetting`, `DescribeVpcEndpoints` (0 hits). |
| Supply chain | n/a | No dependency, lockfile or install-script change. |
| Hooks and permissions | pass | `.kiro` diff is limited to the three spec files. No hook, agent or steering change. |

## Focus areas

1. **Redaction of the evidence path.** Pass, see the Redaction row. The evidence count is bounded by the closed set of 8 checks.
2. **Wording honesty.** Pass. Every problem sentence in `diagnose.rs` starts with "Consistent with:" (lines 88 to 104). The headline says "Findings consistent with...". No "because", "caused" or "definitely" in `diagnose.rs` or `Diagnosis.tsx`. Status is tri-state plus a note (`Problem`, `Clear`, `Unknown`, `Note`), and an `Unknown` carries a `why_unknown` sentence. The profile check states that Default Host Management Configuration was not checked. The agent check states it covers tunnels only. `not_checked` lists what the app did not look at. "NothingFoundInLoadedData" does not claim reachability.
3. **Allowlist 28 to 29.** Pass. Names list, handler, capability file and test constant agree. No shell, fs, http or opener permission was added.
4. **No new AWS calls, no IAM change.** Pass, see the IAM row.
5. **Unchanged controls.** `crates/app/tauri.conf.json` (CSP, `freezePrototype`) is not in the diff. `ui/src/terminal*` (xterm plugin hook) is not in the diff. `core::redact`, the audit domain, execute mode, plan expiry and the single-attempt send are not in the diff (only test fixtures gained a field in `remote_exec_tests.rs` and `run_tests.rs`). `Diagnosis.tsx` has no `dangerouslySetInnerHTML`, `href` or `window.open`: documentation links are fixed constants shown as text.

## Non-blocking findings (backlog)

- N1. `FleetService::load_session` records `loaded_at = 0`. Only `load` passes a real time. A caller that diagnoses a `load_session` snapshot would show a wrong age. Smallest fix: make `load_session_at` the only public entry. A doc comment already warns.
- N2. `diagnose` clears the held rows on a stale generation, a side effect of a read command. Harmless, since the UI clears on `context_changed`. Smallest fix: leave it, or clear on the context-change path.

## Owner sandbox checklist (unverified AWS items, non-blocking)

`docs/release/b3-checklist.md` lists 5 checks: `StateTransitionReason` content, time until `ConnectionLost`, ping status of a stopped instance still listed by SSM, Windows agent version text and `PlatformType`, and hybrid node fields. None needs a code change if the observation differs. Doc 11 section 10 items 1 to 3 stay open and are not affected by B3.

## Not reviewed

- Test suites were not run. Results are the coder's, from commit messages (core 297 lib tests, `cargo test -p aws`, `diagnose_commands`, `canary_b3`, UI 234 tests, e2e PASS).
- The 30-row message table and property test in `diagnose_tests.rs` (823 lines) were not read line by line. Wording was read in `diagnose.rs`.
- CSS and theme changes, the user guide, troubleshooting text and demo scenario content, beyond checking that no markup injection or link opening is introduced.
- `cargo deny`, `cargo audit`, `npm audit`: not applicable, no dependency change.
