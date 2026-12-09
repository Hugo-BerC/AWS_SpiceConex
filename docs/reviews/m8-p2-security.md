# M8 phase 2 security review (core, fakes, audit, redaction)

VERDICT: APPROVED

Scope: `git diff origin/main...HEAD` in `.worktrees/m8`, branch `feat/m8-run-command`. Reviewed `crates/core/src/services/remote_exec.rs`, `domain/remote_exec.rs`, `domain/audit.rs`, `services/audit.rs`, `error.rs`, `ports.rs`, `fakes/aws.rs`, `data/document-classes.toml`, `crates/aws/src/sdk.rs` (stubs), `policies/run-command-least-privilege.json`, `scripts/check-policies.mjs`, and `remote_exec_tests.rs`. ADRs: 0009, 0013, 0014.

Verification run (read-only): `cargo test -p core --features fakes --lib`: 215 passed, 0 failed. The service tests in `remote_exec_tests.rs` compile only with the `fakes` feature, so a plain `cargo test -p core` skips them.

## Checks requested in the brief

| Control | Result | Evidence |
|---|---|---|
| Execute mode off by default | pass | `State::default()` has `mode: None` (`remote_exec.rs` `new`). Tests `a_new_service_starts_off`, `mode_is_off_at_start_and_after_every_context_switch`. Mode is never persisted. |
| Off after context switch | pass | `sync()` drops the mode when `m.context.generation` differs from the current one and writes an audit record `context_changed`. `plan_command`, `execute_plan` and `set_execute_mode` all call `sync()` first. `require_mode` re-checks the generation. |
| Expiry | pass | `mode_ttl`: 900 s, 300 s in production. Checked in `sync()` and in `mode_status_for` (`now < until`), so an expired mode cannot pass even if `sync` has not run. Test `mode_expires_at_900_and_300_seconds`. |
| Read-only refusal | pass | `set_execute_mode(on)`, `plan_command`, `execute_plan` (before the plan is looked up and again after the generation check) and `cancel_command` refuse with `read_only_context`. Test `read_only_context_refuses_every_execute_operation`. |
| Plan expiry | pass | `PLAN_TTL` 5 min, `is_expired` checked in `execute_plan`. The plan is removed from the store before any check, so it is single use. A plan from an older generation is dropped. Store capped at 5. Test `plan_expires_is_single_use_bound_to_context_and_capped`, `double_press_sends_once`. |
| Target re-resolution | pass | `check_targets` reloads the fleet and compares the set of runnable `(id, platform)` pairs. It also includes excluded nodes that came online. A difference gives `TargetsChanged` and nothing is sent. The account is re-verified through STS in both plan and execute. Tests `changed_target_set_voids_the_plan`, `an_excluded_node_that_comes_online_also_voids_the_plan`, `account_change_before_send_voids_the_plan`. |
| Single attempt, ambiguous outcome | pass | One `send_command` call, no retry loop. `Network` or `Internal` errors become `OutcomeUnknown`. The request is built from the stored plan only (`send_request`), with numeric document version and hash, explicit `InstanceIds`, no `Targets`, no output location. Tests `network_error_is_one_attempt_and_outcome_unknown`, `request_sent_equals_the_stored_plan`. |
| Fail-closed audit | pass | `set_execute_mode(on)`: audit write error aborts and the mode is not set. `plan_command`: `PlanCreated` write error aborts before the plan is stored. `execute_plan`: `record_intent(ExecuteConfirmed)` error aborts before `send_command`. `cancel_command`: intent failure aborts before `cancel_command`. Outcome writes after the call are best effort and surface a warning, which is the same rule as sessions (the action has already happened). Tests `enabling_is_audited_first_and_fails_closed`, `audit_intent_fails_closed`, `cancel_validates_targets_and_fails_closed`, `stale_generation_after_send_still_audits_the_command_id`. |
| Audit allow-list | pass | `ExecAudit` holds plan hash, document name and version, parameter names, parameters SHA-256, status strings and mode. No script text, values or output. `redact_exec` redacts the free-text members. `targets` and `session_id` are redacted in `AuditService`. |
| Canary coverage of free-text paths | pass, with N1 | `canary_secrets_reach_no_sink` seeds an access key ID, secret key and session token in the script, command status details, stdout, stderr and an SDK error message. It asserts absence from the plan view, run view, output view, the cancel error (all three fields), the whole audit sink and the warnings. It also asserts the request sent still carries the real script text (the action is not altered by display redaction). `RunView` status and node text, `NodeRow` names and `AppError` details are redacted in code. |
| Dependency rule (ADR-0006) | pass | No `Cargo.toml` or lockfile change. `core` adds no import of `aws-sdk-*`, `tokio::process`, `tauri` or `std::fs`. The document class table is embedded data. |
| Allow-list and no arbitrary operation | pass | `DocumentKey::parse` accepts only `shell` or `powershell`. The class comes from `document-classes.toml` (two reviewed rows, row count asserted by test), never from a name. Unknown class cannot be planned. |
| Real AWS backend | pass | `SdkAws` run-command methods return `unsupported` until phase 3, so nothing reaches AWS. |
| IAM policy against code | pass for phase 2 | Actions in the file: `SendCommand`, `DescribeDocument`, `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation`, `CancelCommand`. These are exactly the six `AwsApi` operations added in `ports.rs`. No wildcard action. Instance statement carries the tag condition and the document statement is separate, as in docs/11 section 9. `check-policies.mjs` adds the actions to the reviewed set and the no-resource-type set. Policy against the SAR is the separate IAM review (`iam-policy-action-review.md`). |
| Hooks, permissions, `.kiro` guards | pass | Only `.kiro/specs/run-command/*` added. No hook, agent or permission file changed. |
| Credentials, processes, IPC | n/a | Phase 2 adds no credential type, process spawn or Tauri command. Review these in phase 4. |
| Supply chain | n/a | No dependency change in this diff. `cargo deny`, `cargo audit` and `npm audit` were not run here. |

## Accepted owner decision (not blocking)

D2: no confirmation step of any kind for Execute, in production or not, for any target count. The Execute press on the plan review screen is the action. Residual risk: one click runs an arbitrary script as root or SYSTEM on up to 50 nodes, including in a production account, with no typed check against a wrong-account or wrong-target mistake. The remaining controls limit the exposure: execute mode (off at start and after a context switch, 5 minutes in production), read-only refusal, 5-minute single-use plans, target re-resolution, production concurrency ceiling of 10 with no override, and fail-closed audit. Recorded in ADR-0014. This is accepted, not a finding.

## Findings (all non-blocking, for the backlog)

- **N1 (low)** `RunView.command_id` and the `find_command` path are not in the canary test. `command_id` only passes a length check (36) and is shown and audited as returned (the audit side is redacted). Fix: validate the shape (hex and hyphens) in `execute_plan` and `find_command`, and add a canary on a `ListCommands` item in the find test.
- **N2 (low)** Turning the mode off, expiry and `context_changed` audit records are best effort (warning only). Acceptable because they reduce privilege and the "on" record is fail closed. Say so in the user guide.
- **N3 (info)** `cancel_command` works with execute mode off, by design (cancel reduces impact). It still needs a non-read-only context and writes a fail-closed intent. Keep this documented in the spec.
- **N4 (info)** The `fakes` feature gates the service tests. CI must run `cargo test --workspace --all-features` or the equivalent, or these tests are silently skipped. Confirm in phase 3 that the CI job covers it.
- **N5 (phase 3 reminder)** The SDK adapter must build `send_command` with retries off (one attempt), map the `Network` and `Internal` kinds exactly as the service assumes (a timeout must arrive as one of those kinds, not `Validation`), and redact SDK error text.

## Not reviewed

The AWS adapter behaviour (phase 3), the IPC commands and capability file, UI rendering, CSP, the real-window smoke, the SAR check of the policy, `cargo deny`, `cargo audit`, `npm audit`, and the docs and design mocks beyond their consistency with ADR-0014.
