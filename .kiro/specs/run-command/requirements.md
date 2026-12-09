# Requirements: Run Command with execute mode (F11, backlog B1, roadmap M8)
Scope: post-MVP feature F11. Behaviour source: `docs/11-aws-auth-and-security-model.md` sections 5 to 8, as changed by `docs/adr/0014-execute-mode-without-typed-confirmation.md` (owner decision D2: no typed text and no separate confirmation dialog). AWS facts: `docs/aws/m8-run-command.md`. Policy: `policies/run-command-least-privilege.json`. UI: `docs/design/run-command-ui.md`. Status: proposed, 2026-12-09. Implementation is blocked until the owner approves this phase.

Scope decisions that bound the requirements (reasons in `design.md` and the ADR):
- Documents: `AWS-RunShellScript` and `AWS-RunPowerShellScript` only, chosen by a fixed key (`shell`, `powershell`), never by a free document name.
- Targets: 1 to 50 explicit instance IDs. No tag targets (`Targets` field) in M8.
- Limits: absolute integers for concurrency and errors, no percentages.
- No output location (S3, CloudWatch), no service role, no notification. Output is read with `GetCommandInvocation`.
- Automation, `ListDocuments`, document browser and custom documents stay in `docs/08-backlog.md`.

## Requirement 1: Execute mode
- WHEN the app starts, a context is selected or changes, or the timer ends THE SYSTEM SHALL keep execute mode off for that context. Enabling it is one explicit user action and is audited.
Acceptance criteria:
**1.1** After app start and after every `select_context` call (3 sequential contexts in one test), `execute_mode_status` returns `off` and a `plan_command` call returns `ExecuteModeOff` with 0 AWS calls (FakeAws call counter).
**1.2** With a FakeClock, the mode is `on` at 899 s and `off` at 900 s in a non-production context, and `on` at 299 s and `off` at 300 s in a production context (4 assertions). The status carries the remaining seconds for the countdown.
**1.3** Enabling writes the audit record `execute_mode_changed` (outcome `success`) before the mode turns on. With a failing audit sink, enabling returns `AuditUnavailable` and the mode stays `off` (test). Disabling and expiry write the same action best effort, and a failing sink raises a warning (test).
**1.4** In a context matching a read-only pattern, `set_execute_mode(on)`, `plan_command`, `execute_plan` and `cancel_command` each return `ReadOnlyContext` with 0 AWS calls (4 tests).
**1.5** `settings.toml` and `favourites.toml` never contain an execute-mode key after enabling (file content test), and a new `Services` instance starts `off` (test).
**1.6** If the mode expires or is switched off while a plan is open, `execute_plan` returns `ExecuteModeOff` with 0 `SendCommand` calls (test). Monitoring of a command already sent continues (1 poll after expiry).

## Requirement 2: Plan
- WHEN the user asks for a plan THE SYSTEM SHALL resolve the document, the targets and the limits in the backend, store an immutable plan, and return a display model.
Acceptance criteria:
**2.1** `plan_command` accepts `document` only as `shell` or `powershell`. A value such as `AWS-RunShellScript`, an empty string or a 129-character string is rejected at the boundary with 0 AWS calls (3 tests). The document names come from the data file `crates/core/data/document-classes.toml`.
**2.2** The plan calls `DescribeDocument` once with `$DEFAULT`, stores the numeric `DocumentVersion`, `Hash` and `HashType`, and every later `SendCommand` request carries that number. No request contains `$LATEST` or `$DEFAULT` (FakeAws request assertion over 10 plans). A document with `Status` other than `Active` or `DocumentType` other than `Command` returns class `Unknown` and no plan (2 tests).
**2.3** Target IDs are validated against `^(i-(\w{8}|\w{17})|mi-\w{17})$`, deduplicated by the backend, and must be present in the loaded fleet of the current generation. 0 IDs and 51 IDs are rejected. 1 and 50 are accepted (4 tests). An ID not in the fleet is rejected with 0 AWS calls.
**2.4** Targets whose ping status is not `Online`, that are not managed, or whose platform is not in the document `PlatformTypes` are placed in `excluded` with a reason code. A plan with 0 remaining targets is refused (4 tests: each reason and the empty result).
**2.5** Parameters: a name that `DescribeDocument` did not list is rejected. The `commands` parameter is required, has 1 to 100 lines and at most 32 KiB in total (design constant, not an AWS limit). 0 lines, 101 lines and 32 KiB plus 1 byte are rejected. A NUL or any control character other than tab, newline and carriage return is rejected (5 tests).
**2.6** Limits: `MaxConcurrency` default `"5"`, `MaxErrors` default `"0"`, `TimeoutSeconds` default 600. Accepted: concurrency 1 to 50 (1 to 10 in a production context), errors 0 to the target count, timeout 30 to 2,592,000, all as integers. A percentage string, 0, 51 (non-production) or 11 (production) concurrency is rejected with the matching error kind (7 tests). There is no override for the production ceiling.
**2.7** The plan `Comment` is `spiceconex:` plus 8 lowercase hex characters (19 characters, test) and the plan id is unique across 1,000 generated plans (test).
**2.8** A plan expires 300 s after creation (FakeClock: valid at 299 s, `PlanExpired` at 300 s), is bound to the context generation (a context change voids it), and is single use (a second `execute_plan` with the same id returns `PlanNotFound`). Total stored plans are capped at 5 per context, and the oldest is dropped at the sixth (test).
**2.9** The display model contains account ID, region, principal ARN, the production flag and matching pattern name, document name, owner, numeric version and hash, platform types, effect class, every parameter name and value in full, exact targets (ID, name, platform, ping status), excluded targets with reasons, limits as absolute numbers, the delivery-timeout text and the cancel text. A serialisation test asserts each field is present and that no secret type is reachable.
**2.10** Effect class: `AWS-RunShellScript` and `AWS-RunPowerShellScript` are `ArbitraryCode`. Any document not in the data file is `Unknown` and cannot be planned in M8. The class is never inferred from the document name (test: a name containing `Read` that is not in the data file is `Unknown`).

**2.11** Plan-time account check: `plan_command` calls `GetCallerIdentity` and compares the account ID with the context before any other AWS call. A different account returns `ContextInvalidated`, creates no plan and makes 0 `DescribeDocument` calls (1 FakeAws test: the recorded calls are exactly `GetCallerIdentity`).
## Requirement 3: Execute, one button, no confirmation step (owner decision D2)
- WHEN the user presses Execute on the plan review screen THE SYSTEM SHALL run the stored plan once. The press is the action. No typed text and no separate dialog exist for any context or target count.
Acceptance criteria:
**3.1** The `execute_plan` command takes exactly one input, `plan_id`. A contract test over the generated types and the command registration asserts that no `typed_text`, `confirmation_token` or `confirm` parameter exists for the Execute class, and a UI test asserts that the review screen has 0 text inputs for confirmation and opens 0 dialogs on Execute.
**3.2** The same single call runs the plan in every cell of this matrix: production and non-production, with 1, 6 and 50 targets (6 FakeAws tests, each with exactly 1 `SendCommand` call and no other prompt).
**3.3** Before `SendCommand`, the backend calls `GetCallerIdentity` and compares the account ID with the context. A different account returns `ContextInvalidated`, voids the plan and sends 0 `SendCommand` calls (test).
**3.4** The backend re-resolves the targets (fleet read for the plan's IDs) and compares the set. A different set, in any direction, returns `TargetsChanged`, voids the plan, sends 0 `SendCommand` calls and the new set is available for a new plan (3 tests: node offline, node removed, node platform changed).
**3.5** The audit record `execute_confirmed` (outcome `intent`) is written before the call. With a failing sink, `execute_plan` returns `AuditUnavailable` and sends 0 `SendCommand` calls (test). The name `execute_confirmed` is kept for schema compatibility. It records the Execute press.
**3.6** `SendCommand` is called exactly once per `execute_plan`, with the write client of 1 attempt. On a network error or timeout from FakeAws, the call count stays 1, the run state is `OutcomeUnknown`, the audit record has outcome `failure` and `error_kind = OutcomeUnknown`, and the UI model offers "search for command" (3 tests).
**3.7** The request sent equals the plan: document name, numeric version, hash, `InstanceIds` (set equality), parameters, `Comment`, limits (a FakeAws request-equality test that compares every field with the stored plan).
**3.8** A stale generation after the call returns drops the result from the UI but still writes the audit outcome with the command ID (test).
**3.9** Double press: 2 concurrent `execute_plan` calls with the same `plan_id` produce 1 `SendCommand` and 1 `PlanNotFound` (test with a barrier).

## Requirement 4: Monitor
- WHEN a command is sent THE SYSTEM SHALL poll its status within fixed limits and show AWS state strings as returned.
Acceptance criteria:
**4.1** With a FakeClock: the first poll is at 3 s after send, later intervals grow 3, 5, 8, 12, 15 s and stay at 15 s, and no two polls of one command are less than 3 s apart (assertions over 20 polls).
**4.2** One poll is one `ListCommands(CommandId)` call plus `ListCommandInvocations` calls with `Details` false and `MaxResults` 50 that follow `NextToken` and stop at 5 pages (FakeAws returns a token forever: call count per poll is 6, 1 + 5). A poll that ends on the first invocation page costs 2 calls. `InvalidCommandId` from `ListCommands` stops the monitor with an error state (3 tests).
**4.3** Classification: the table in `docs/aws/m8-run-command.md` section 7.4 is a test table. Every listed terminal `StatusDetails` is terminal, every listed non-terminal and `Cancelling` and any unknown string is non-terminal (one test, at least 14 rows). Matching ignores spaces and case.
**4.4** The monitor ends when the command `Status` from `ListCommands` and every invocation are terminal. The UI shows "monitoring stopped" and never "timed out" when the user leaves the screen or the app stops polling (UI test). The call counter equals the FakeAws call count including `ListCommands` (test).
**4.5** `GetCommandInvocation` is called only by `get_invocation_output(run_id, node_id)` for a node of a run created in this session, 0 calls during polling (test). `StandardOutputContent` is cut at 24,000 characters and `StandardErrorContent` at 8,000, and a truncation notice is shown when the returned length is at the limit (2 tests).
**4.6** `InvocationDoesNotExist` within 30 s after send maps to the state "not visible yet". After 30 s it maps to an error (2 tests, FakeClock).
**4.7** `AccessDenied` on a read call shows the denied action, keeps the command ID and keeps the other nodes' data (test).
**4.8** A context change stops the polling of every command, clears command data from UI state, does not call `CancelCommand`, and the command IDs stay in the audit file (test).

## Requirement 5: Cancel
- WHEN the user presses Cancel THE SYSTEM SHALL send a cancel request for a command it started and report it as a request.
Acceptance criteria:
**5.1** `cancel_command(run_id, node_ids?)` accepts only a `run_id` created in this session and node IDs that are targets of that command. Any other ID returns `Validation` with 0 AWS calls (3 tests).
**5.2** Cancel sends `CancelCommand` once (1 attempt). The run state becomes `CancelRequested` and stays so until a poll reports a terminal state (test). The UI shows the fixed text "Cancel is a request. AWS gives no guarantee that the command or process stops."
**5.3** Cancel works when execute mode has expired or is off (test), because it reduces impact. It is refused in a read-only context (1.4). Decision recorded in ADR-0014.
**5.4** The audit record `cancel_requested` is written before the call and fails closed (test with a failing sink: 0 `CancelCommand` calls).
**5.5** The app never calls `CancelCommand` by itself: over a test that abandons polling, expires execute mode and switches context, the `CancelCommand` count is 0.
**5.6** An error from `CancelCommand` shows "cancel not confirmed", the state stays as before and monitoring continues (test).

## Requirement 6: Find a command after an ambiguous send
- WHEN the outcome of `SendCommand` is unknown THE SYSTEM SHALL offer a bounded search and never resend by itself.
Acceptance criteria:
**6.1** `find_command(run_id)` is allowed only for a run whose state is `OutcomeUnknown` (the `run_id` is the plan id). It calls `ListCommands` with `InvokedAfter` (send time minus 60 s) and `DocumentName`, `MaxResults` 50, and at most 5 pages. It matches the `Comment` on the client (3 tests: found on page 1, found on page 5, not found after 5 pages = 5 calls).
**6.2** A found command continues as a monitored run and writes `command_sent` with the found ID. A not-found result leaves the audit outcome as `OutcomeUnknown` and shows "not found, which does not prove it was not sent" (2 tests).
**6.3** There is no resend command. A new `plan_command` is required (contract test: the command list has no `resend`).

## Requirement 7: Audit and redaction
- THE SYSTEM SHALL write the audit records of `docs/11` section 6.5 and redact every free-text path.
Acceptance criteria:
**7.1** Actions written: `execute_mode_changed`, `plan_created`, `execute_confirmed`, `command_sent`, `cancel_requested`, `execution_finished` (6 assertions over one full fake flow). `plan_created` holds plan hash, document name and numeric version, target IDs, parameter names and the SHA-256 of the canonical parameters. It holds no parameter value and no script text (assertion on the serialised line).
**7.2** `execution_finished` is written once per command, with the terminal command `Status` and `StatusDetails` strings from `ListCommands` as reported, when the monitor ends in a terminal state (test). It is not written for "monitoring stopped".
**7.3** The audit chain verifies (`verify_audit` returns ok) after the full flow, after an unknown outcome and after a cancel (3 tests).
**7.4** Canary test: seeded fake values shaped as an access key ID, a secret key pair, a session token and a `TokenValue` placed in the script, a parameter value, `StandardOutputContent`, `StandardErrorContent`, `StatusDetails` and an SDK error message are absent from the audit file, the diagnostic log, UI state dumps, error dialogs and process arguments (6 sinks, 7 carriers). Output shown in the output panel passes `core::redact` first.
**7.5** Output text, script text and parameter values are never written to disk by the app (a directory scan test after the full flow finds none of the canary or non-canary script markers).

## Requirement 8: IPC and trust boundary
- THE SYSTEM SHALL add only fixed commands and validate every input at `app` and again in domain constructors (ADR-0007).
Acceptance criteria:
**8.1** The new commands are exactly: `execute_mode_status`, `set_execute_mode`, `plan_command`, `execute_plan`, `poll_command`, `get_invocation_output`, `cancel_command`, `find_command` (8 commands, list compared with the registration in a test). None takes a document name, ARN, program, path or AWS operation name.
**8.2** Validation table (design section 6) is covered by one rejecting test per row, each returning a typed `AppError` with 0 AWS calls.
**8.3** Types are generated into `ui/src/generated/`, and the generation check fails when they differ from the committed files (existing script).
**8.4** `tauri.conf.json` CSP, `freezePrototype` and the capability file differ from `main` only by the 8 new command names (diff test).
**8.5** The `confirm` command and `ConfirmationRequirement` for Access are unchanged (existing tests pass without edit).

## Requirement 9: AWS adapter and policy
- THE SYSTEM SHALL call only the operations in the contract and the policy.
Acceptance criteria:
**9.1** A test parses `policies/run-command-least-privilege.json` and the adapter operation list and asserts set equality of the 6 actions (`ssm:SendCommand`, `ssm:DescribeDocument`, `ssm:ListCommands`, `ssm:ListCommandInvocations`, `ssm:GetCommandInvocation`, `ssm:CancelCommand`).
**9.2** `SendCommand` and `CancelCommand` use the write client with 1 attempt, 20 s operation timeout. Reads use the read client with 3 attempts (config assertions plus a replay test where a retriable error on `SendCommand` produces 1 request).
**9.3** The error table of `docs/aws/m8-run-command.md` section 9 has one adapter test per row (at least 14 rows), each asserting `kind` and `recoverable`.
**9.4** The endpoint scan (`scan-aws-endpoints`) and the secret scan pass with the new fixtures, and fixtures use only synthetic IDs (scan test).
**9.5** An IAM review against the Service Authorization Reference is written to `docs/reviews/m8-iam-review.md` with verdict APPROVED, and `docs/aws/m8-run-command.md` section 11 items stay listed for the owner checklist.

## Requirement 10: UI behaviour, accessibility and themes
- THE SYSTEM SHALL show Run Command in a Commands area with plan, review, monitor and cancel screens, and render all remote text as text.
Acceptance criteria:
**10.1** The Commands area shows the execute-mode state in text (`Off`, `On, 12:41 left`) and never by colour alone. In `off` state the plan form is disabled with the reason shown (UI test).
**10.2** The review screen shows each field of 2.9, a `PRODUCTION` text label and the danger style on a production context, and exactly one Execute button. On first render focus is on the heading, not on Execute, and pressing Enter on load does not execute (UI test, 0 `execute_plan` calls).
**10.3** An output string `<img src=x onerror=alert(1)><script>1</script>` and a hostile node name render as literal text with 0 injected elements (DOM query count 0), in the output panel, node list and error banner (3 tests).
**10.4** Every state change (plan ready, sent, node finished, cancel requested, monitoring stopped) is announced in an `aria-live="polite"` region, and each control has an accessible name (component tests, plus the M6 axe-style checks used by the existing suite with 0 violations on the 4 screens).
**10.5** The 4 screens render in Standard light, Standard dark, Grid and Grid Glow with the existing token contrast test extended to the new classes (`tokens.test.ts`, every pair at least 4.5:1), and at 900 px width without horizontal scroll of the review (e2e screenshot assertions).
**10.6** In demo mode a fake Run Command can be planned, executed, monitored to a terminal state and cancelled with the demo banner visible and 0 network calls (e2e scenario `e2e_run_command_demo`).
**10.7** A first `AccessDenied` on `DescribeDocument` or `SendCommand` shows the denied action in the plan screen and keeps the form editable (1 UI test). No AWS call is made to probe permissions in advance.

## Requirement 11: Existing controls and gates
- THE SYSTEM SHALL keep every control and CI gate of earlier milestones.
Acceptance criteria:
**11.1** The following pass on the final commit: `cargo fmt --check`, `cargo clippy -D warnings`, the ADR-0006 dependency check, `cargo deny`, `cargo audit`, ESLint, Prettier, `tsc`, `vitest`, the e2e suite, docs hygiene, `check-workflows`, `scan-aws-endpoints`, `scan-secrets` (13 commands, exit code 0 each, recorded in the PR).
**11.2** CI is green on Windows, macOS and Linux (checked with `gh`).
**11.3** No new dependency and no new `aws-sdk-ssm` feature is added without a line in the PR naming the reason (PR checklist item, reviewed).
**11.4** The README gains no claim that the feature was tested against a real account. The owner checklist `docs/release/m8-checklist.md` states that the first real run is manual (file exists).

## Mapping to the owner decisions
| Decision | Where it lands |
|---|---|
| D1 start M8 before the MVP release | ADR-0014 section Decision 1 |
| D2 no confirmation in any case | 3.1, 3.2, 10.2 and ADR-0014 |
| Everything else in docs/11 section 6 stays | 1.1 to 1.6, 2.8, 3.3 to 3.6, 5.2, 5.4, 7.1 |
