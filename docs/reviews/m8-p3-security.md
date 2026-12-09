# M8 phase 3 security review: AWS adapter

VERDICT: APPROVED

Reviewer: security reviewer agent (independent of the author). Range: `origin/main...HEAD` at `1ba3e33` in `.worktrees/m8`. Scope: `crates/aws/src/run_command.rs`, `sdk.rs`, `errors.rs`, `crates/aws/tests/run_command.rs`, `policies/run-command-least-privilege.json`, the policy tests in `scripts/`. No AWS call and no credential was used.

## Checklist

| Check | Result | Evidence |
|---|---|---|
| `SendCommand` is a single attempt | Pass | `do_send_command` builds its client with `sdk_config_with_attempts(scope, 1)` (`RetryConfig::standard().with_max_attempts(1)`). Test `send_command_is_never_retried` asserts `replay.actual_requests().count() == 1` after a server error. `CancelCommand` also uses 1 attempt (`cancel_sends_the_command_id_with_or_without_nodes_and_never_retries`). Reads use 3 attempts (`reads_retry_up_to_three_attempts`). |
| Ambiguous outcome is not retried upward | Pass | In `RemoteExecService`, `send_command` is called once (`remote_exec.rs` around line 410). `Network` and `Internal` errors become `OutcomeUnknown` with an audit outcome of failure. No loop around the call. |
| Intent is audited before the call (fail closed) | Pass | `record_intent(ExecuteConfirmed)` runs before `send_command` and returns early on error. |
| Document version is numeric at send | Pass | `is_numeric_version` rejects `$LATEST` and `$DEFAULT`. `DescribeDocument` resolves `$DEFAULT` to a number at plan time only. |
| Input validated in the adapter | Pass | Document name, version, 1 to 50 unique node IDs, comment 1 to 100, limits grammar, timeout 30 to 2,592,000, hash and hash type pairing, command ID. Test `send_command_refuses_bad_input_before_any_call`. |
| No SDK body logging | Pass | `crates/aws` has no `tracing` or `log` use and enables no body-logging feature. `store::diagnostic::sdk_filter` fixes release builds at `warn` and honours `RUST_LOG` in debug builds only (unchanged by this diff). The new `time` dev-dependency is test-only. |
| SDK error text is redacted | Pass | `map_run_error` builds the detail from `DisplayErrorContext` and passes it to `AppError::new`, which redacts in the constructor (`errors.rs` header). Unmapped codes fall to `map_sdk_error`. Test `error_text_with_a_key_canary_is_redacted` seeds an access-key-ID-shaped canary (AKIA plus 16 characters) and checks `detail_redacted` and `user_message`. Output text (stdout, stderr, status) is redacted and cut in the service (`remote_exec.rs` lines 639 to 642). |
| No real endpoints or credentials in tests | Pass | Tests use `StaticReplayClient` and `ASIAEXAMPLE0000TEST`. `node scripts/scan-aws-endpoints.mjs`: "no non-allowlisted AWS endpoints". `cargo test -p aws --test run_command`: 19 passed. |
| Only designed calls exist | Pass | `run_command.rs` makes exactly six calls: SendCommand, DescribeDocument, ListCommands, ListCommandInvocations, GetCommandInvocation, CancelCommand. `scripts/policy-matches-code.test.mjs` fails on any other call and on `sdk.rs` calling a Run Command operation. No `ServiceRoleArn`, S3 or CloudWatch output, notification config or `Targets` is sent. |
| Policy equals code | Pass | `node scripts/policy-matches-code.test.mjs`: 11 of 11 pass. Derived calls, `RUN_COMMAND_ACTIONS` and the policy actions are the same six actions (0 extra, 0 missing). |
| Policy matches the Service Authorization Reference | Pass | Checked against list_awssystemsmanager.html. `SendCommand` lists `document` (required), `instance` and `managed-instance` with `ssm:resourceTag/${TagKey}`. The policy scopes instances by tag and documents by ARN in separate statements, the AWS sample pattern. `DescribeDocument` is scoped to the two document ARNs. `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation` and `CancelCommand` have no resource types in the SAR, so `*` is correct. `bucket` is not granted because no output bucket is used. `iam:PassRole` (listed as a dependent action of `SendCommand`) is not granted because no service role is sent. No `ssm:*` and no Automation actions. |

## Decisions recorded, not blocking

- D2 (no typed or separate confirmation for Execute, ADR-0014) is an accepted owner decision. Residual risk: one click on the plan screen runs arbitrary commands as root or SYSTEM on the listed nodes, including in production. The remaining controls (execution mode, read-only refusal, plan expiry, target re-resolution, fail-closed audit, single attempt) are present in the reviewed code paths.

## Non-blocking findings (backlog)

| # | Finding | Disposition |
|---|---|---|
| 1 | The document ARNs use an empty account segment (`arn:aws:ssm:REGION::document/AWS-RunShellScript`). The MVP policies use `arn:aws:ssm:*:*:document/AWS-...`. Which form IAM evaluates for AWS-owned documents is not verified (docs/11 section 10, item 2). | Owner sandbox check in the M8 checklist. If it fails, the symptom is AccessDenied on `SendCommand` or `DescribeDocument`. |
| 2 | `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation` and `CancelCommand` are account-wide in IAM, so the holder can read output of, or cancel, commands from other principals. The SAR offers no narrower resource. | Already accepted in the contract (section 2). Mention in the user guide. |
| 3 | `InvalidInstanceId` on `SendCommand` is mapped to a validation error (recoverable). It is a definite service rejection, so no ambiguity. | None. |
| 4 | Adapter uses a 10 s per-attempt and 20 s operation timeout for `SendCommand`. A timeout after the request left the machine is reported as `Network`, which the service turns into `OutcomeUnknown` and "search for command". This is the designed path. | None. |

## Not reviewed

Phases 4 and 5 (IPC, UI, docs). The full workspace test run, `cargo deny`, `cargo audit`, clippy and CI on three OSes (the author's gate). Real-account behaviour of the policy (owner checklist). Contents of the `core` phase 2 code beyond the calls into this adapter (covered by `m8-p2-security.md`).
