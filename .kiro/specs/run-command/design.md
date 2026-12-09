# Design: Run Command with execute mode (F11, B1, M8)
Status: proposed, 2026-12-09. Authoritative: `docs/10-architecture.md`, `docs/11-aws-auth-and-security-model.md` section 6 as amended by `docs/adr/0014-execute-mode-without-typed-confirmation.md`. AWS contract: `docs/aws/m8-run-command.md`. UI: `docs/design/run-command-ui.md`. Requirements: `requirements.md` (IDs below refer to it). No code in this file.

## 1. Flow in one paragraph
The user turns execute mode on for the current context (off at start, 15 minutes, 5 in production). The user picks a document key, targets from the loaded fleet, the script and limits. The backend resolves the document and targets, stores an immutable plan (5 minutes, one use) and returns a display model. The review screen shows everything. The user presses Execute once. The backend checks mode, read-only, plan age, generation, account (STS), re-resolves targets, writes the audit intent, sends one `SendCommand`, and starts polling. The user can open a node's output, cancel, or leave. Nothing is retried after an ambiguous send.

## 2. Components and crates (ADR-0006 rule unchanged)
| Component | Crate and module | Responsibility |
|---|---|---|
| Domain types | `core::domain::remote_exec` | `Plan`, `PlanId`, `PlanTarget`, `ExcludedTarget`, `ExecLimits`, `DocumentClass` (`ArbitraryCode`, `Unknown`; `ReadOnly` and `Mutating` exist in the type, no data row uses them in M8), `DocumentKey` (`Shell`, `PowerShell`), `RunState`, `InvocationState`, `ExecuteMode` (`Off`, `On{until}`), validators and constructors |
| Document class data | `crates/core/data/document-classes.toml` loaded by `include_str!` | Reviewed allow-list as data: key, document name, class, platform family. Two rows in M8. A test pins the row count and names |
| Service | `core::services::RemoteExecService` | Execute mode, plan store, execute, monitor state, cancel, find. Only writer of run state |
| Ports | `core::ports::AwsApi` gets 6 methods (contract section 1): `describe_document`, `send_command`, `list_commands`, `list_command_invocations`, `get_command_invocation`, `cancel_command`. `FakeAws` implements them | Same trait, no new trait (a second implementation exists: fake) |
| AWS adapter | `crates/aws` | SDK calls, pagination, write client with 1 attempt, error mapping (contract section 9) |
| IPC | `crates/app` | 8 commands (section 6), boundary validation, DTOs with generated TS types, event `command_state_changed` |
| UI | `ui/src/components/commands/` | Execute-mode bar, plan form, review, monitor, output panel, cancel |
| Policy | `policies/run-command-least-privilege.json` | 6 actions, equality test (9.1) |
| Docs | `docs/19-user-guide.md`, `docs/20-troubleshooting.md`, `docs/release/m8-checklist.md` | Phase 5 |

Audit and redaction reuse `crates/store` and `core::redact`. No new crate and no new dependency are planned. A new `aws-sdk-ssm` operation set needs no extra Cargo feature (operations are part of the crate). To be confirmed in task 7 and named in the PR if wrong.

## 3. State machines
Execute mode (per context, in memory): `Off -> On{until} -> Off`. Transitions: user on (audit first), user off, timer end (FakeClock-testable `Clock` port), context change, app start. Never persisted (1.5).

Plan: `Created -> Executed | Expired | Voided(reason) | Dropped`. Reasons: `TargetsChanged`, `ContextInvalidated`, `GenerationChanged`, `ModeOff`. A plan leaves `Created` once.

Run (one per executed plan, key `run_id` = plan id):
`Sending -> Sent(command_id) -> Monitoring -> Finished(terminal_status)`. Side states: `Sending -> OutcomeUnknown -> (Found -> Monitoring | NotFound)`, `Sent|Monitoring -> CancelRequested -> Finished`, `Monitoring -> MonitoringStopped` (user left or context changed). `MonitoringStopped` is not a terminal AWS state and the UI says so.

Invocation (per node): `Pending | InProgress | Delayed | NotVisibleYet | Success | Failed | Cancelled | TimedOut | DeliveryTimedOut | Undeliverable | Terminated | Other(string)`. Classification is by the data table of contract section 7.4. Unknown strings are `Other` and non-terminal.

Transitions are driven only by service code reacting to AWS results and the `Clock`. The UI cannot set a state.

## 4. Plan and execute algorithms (order matters)
`plan_command(...)`: (1) read-only check, then execute mode on (`ReadOnlyContext`, `ExecuteModeOff`). (2) `GetCallerIdentity`; account differs from the context: `ContextInvalidated`, no plan, no further AWS call (2.11, docs/11 section 6.1 item 3). (3) Validate inputs and targets against the loaded fleet. (4) `DescribeDocument` once. (5) Store the immutable plan and return the display model.

`execute_plan(plan_id)`:
`execute_plan(plan_id)`:
1. Look up the plan. Missing, used or expired: `PlanNotFound` or `PlanExpired`. Remove it from the store now (single use, 3.9).
2. Context generation equals the plan's, else `GenerationChanged` (2.8).
3. Context is not read-only, else `ReadOnlyContext` (1.4). Execute mode is on, else `ExecuteModeOff` (1.6).
4. `GetCallerIdentity` account equals the context account, else `ContextInvalidated` (3.3).
5. Re-resolve targets: read fleet rows for the plan's IDs (`DescribeInstanceInformation` with the ID list, `DescribeInstances` for platform, same pagination rules as the fleet view). Compare set and platform and ping status with the plan. Any difference: `TargetsChanged` (3.4). The new set is returned in the error detail so the UI can offer a new plan.
6. Write audit `execute_confirmed` intent. Failure: `AuditUnavailable` (3.5).
7. `SendCommand` once with the write client (3.6, 3.7). Success: audit `command_sent` (outcome `success`, command ID), run `Sent`. `AppError` of kind `Network` or an `Internal` with no command ID: audit `command_sent` outcome `failure`, `error_kind = OutcomeUnknown`, run `OutcomeUnknown`. Other errors: outcome `failure` with the mapped kind.
8. Start the poll schedule (3 s). One poll is `ListCommands(CommandId)` plus up to 5 `ListCommandInvocations` pages (at most 6 calls, all counted, 4.2). The command `Status` and `StatusDetails` from `ListCommands` feed the `execution_finished` audit status (7.2). Check generation again when the call returns (3.8).

Steps 3 to 6 use the plan's stored values and never read the UI input again. The only inputs of the command are the plan id.

## 5. Design decisions and why
| Topic | Decision | Reason |
|---|---|---|
| Confirmation | None beyond the plan review and the Execute press (owner D2). ADR-0014 states the residual risk | Owner decision. Compensations: mode off by default, timer, full review, read-only refusal, ceilings, audit-first, IAM tag scope |
| Tag targets | Not in M8, explicit IDs, max 50 | Exact set is known and re-checked. `Targets` lets AWS choose the set at send time and IAM evaluation for it is not verified (contract section 3) |
| Documents | `shell`, `powershell` keys only | Smallest set of class `ArbitraryCode`. The policy lists exactly these ARNs. Adding a document is data plus a policy statement plus a review |
| Percentages | Not offered | AWS rounding is not verified (contract section 3). Absolute numbers can be shown exactly |
| Production ceiling | Concurrency above 10 is refused in production. No override | The override was a typed `UNLIMITED` string. D2 removes typed text, so the safer side stays |
| Parameter size | 32 KiB of script, 100 lines | Keeps the review screen readable. AWS document limit is 64 KB (contract section 4). Design constant |
| Cancel and mode | Cancel allowed after mode expiry, refused in read-only | Cancel reduces impact. Blocking it when the timer ends would leave a user unable to stop their own command. Only for commands created in this session (5.1) |
| Cancel audit | Fail closed (intent first), as ADR-0009 Execute class | Cancel of a remote command is not the local `stop` exception, because the exception covers ending a local session. Open question 1 |
| Context change | Stops polling, does not cancel, clears UI data | A command already sent keeps running on AWS. Auto-cancel would be an unrequested Execute call (5.5) |
| Output | `GetCommandInvocation` on demand, 24,000 and 8,000 character limits shown | Contract section 7.3. No S3 or CloudWatch output in M8 |
| Audit action name | `execute_confirmed` kept | Listed in docs/10 section 8. It now records the Execute press. Renaming would change the schema for no gain |
| Outcome unknown | `outcome = failure`, `error_kind = OutcomeUnknown` | ADR-0010 outcome set has no `unknown`. Adding a value is a schema change, avoided |
| Execute-mode audit action | New action `execute_mode_changed` | docs/11 section 6.1 requires an audit record when mode is turned on. docs/10 section 8 list gains the name (phase 5 doc task) |

## 6. UI contract (new commands)
All added to the fixed list of `docs/10` section 6 (which said "four new commands"; the final design has eight, the table of docs/10 is updated in task 12). Class: Inspect unless stated. Validation happens in `app` and again in domain constructors.
| Command | Inputs and validation | Returns | Class |
|---|---|---|---|
| `execute_mode_status` | none | `off` or `on` with seconds left | Inspect |
| `set_execute_mode` | `on`: bool | status. Read-only context: `ReadOnlyContext`. Audit first when turning on | Execute |
| `plan_command` | `document`: `shell` or `powershell`. `node_ids`: 1 to 50, ID regex, in the loaded fleet. `commands`: 1 to 100 lines, at most 32 KiB, no control characters except tab, LF, CR. `max_concurrency`: integer 1 to 50 (1 to 10 in production), default 5. `max_errors`: integer 0 to target count, default 0. `timeout_seconds`: integer 30 to 2,592,000, default 600 | `PlanDto` display model or error | Inspect (reads only) but needs mode on |
| `execute_plan` | `plan_id`: UUID text. Nothing else | `run_id` | Execute |
| `poll_command` | `run_id` of a known run | `RunDto`: command status strings and counters (from `ListCommands`), per-node rows (from `ListCommandInvocations`), call counter, next poll seconds | Inspect |
| `get_invocation_output` | `run_id`, `node_id` that is a target of the run | text (cut, redacted), truncation flags | Inspect |
| `cancel_command` | `run_id`, `node_ids` optional 1 to 50, targets of the run | `RunDto` with `CancelRequested` | Execute |
| `find_command` | `run_id` whose state is `OutcomeUnknown` | `RunDto` (found or not found) | Inspect |

Events: `command_state_changed(run_id, state)`, `execute_mode_changed(status)`. Payloads hold display data only.
No command takes a document name, ARN, program, path or AWS operation (8.1). `poll_command` is pull-based (the UI timer asks, the service enforces the 3 s floor), so the UI cannot raise the call rate.

## 7. Error rows (add to docs/10 section 7)
| Operation | Failure | Recoverable | Caller receives | Log |
|---|---|---|---|---|
| Set mode | read-only context | No | `ReadOnlyContext` | info |
| Set mode | audit write fails | Yes | `AuditUnavailable`, mode stays off | error |
| Plan | mode off or expired | Yes | `ExecuteModeOff` | info |
| Plan | document not Active or not `Command`, or unknown key | No | `Unsupported` | warn |
| Plan | no target left after exclusions | Yes | `Validation` with excluded reasons | info |
| Plan | account differs from context (STS) | No for that context | `ContextInvalidated`, no plan | warn, audit |
| Plan | `DescribeDocument` AccessDenied | Yes | `AccessDenied{action}` | warn |
| Monitor | `ListCommands` `InvalidCommandId` | No | monitor error state | warn |
| Execute | plan missing, used, expired | Yes (new plan) | `PlanNotFound`, `PlanExpired` | info |
| Execute | targets or account changed | Yes (new plan) | `TargetsChanged`, `ContextInvalidated` | warn, audit |
| Execute | audit intent fails | No (fail closed) | `AuditUnavailable`, nothing sent | error |
| Execute | `SendCommand` AccessDenied or validation error | Yes | mapped error with denied action, audit `failure` | warn |
| Execute | network, timeout, internal without ID | Yes | `OutcomeUnknown`, offer `find_command`, no retry | error, audit |
| Monitor | throttling | Yes | `Throttled`, interval widens, shown | warn |
| Monitor | `InvalidNextToken` | Yes | restart from first page | debug |
| Cancel | AWS error | Yes | "cancel not confirmed", state unchanged | warn, audit |
| Cancel | audit intent fails | No | `AuditUnavailable`, nothing sent | error |

New `ErrorKind` values: `ExecuteModeOff`, `PlanNotFound`, `PlanExpired`, `TargetsChanged`, `OutcomeUnknown`. `ReadOnlyContext`, `AuditUnavailable`, `ContextInvalidated` exist.

## 8. Data written
| File | Content |
|---|---|
| audit JSONL | `execute_mode_changed`, `plan_created`, `execute_confirmed`, `command_sent`, `cancel_requested`, `execution_finished` with the fields of requirement 7.1. Never script text, parameter values, output |
| diagnostic log | redacted events, no output text |
| settings | nothing new. Mode is never persisted |
| memory | plan store (max 5, 5 minutes), run registry with display data only |

## 9. ADRs followed and changed
ADR-0004 (credentials unchanged), ADR-0006 (no new edge), ADR-0007 (fixed commands), ADR-0008 (generation binding), ADR-0009 (Execute class, supplemented), ADR-0010 (audit chain, no schema change), ADR-0013 (Access confirmation unchanged). New: ADR-0014 (execute mode without typed confirmation, B1 gate waived).

## 10. Threats specific to this feature
| Threat | Control |
|---|---|
| Wrong account or region, reflex click | Account, region, principal and PRODUCTION on the review screen, STS re-check at execute, mode timer, Execute not focused on load. Residual risk accepted in ADR-0014 |
| UI shows a different request than the one sent | Plan is immutable in the backend. `execute_plan` takes only the id. Request-equality test (3.7) |
| Hostile output or node names | Text-only rendering, redaction, CSP unchanged (10.3) |
| Replay or double press | Single-use plan (3.9) |
| Target set drift | Re-resolution before send (3.4) |
| Duplicate execution after a network error | Single attempt, no resend command (3.6, 6.3) |
| Over-broad IAM | Tag-scoped nodes, two document ARNs, list and cancel actions cannot be scoped (contract section 2, residual risk for the security review) |
| Secrets in scripts | Script text and output never stored. Redaction on display. The review screen warns that scripts are sent to AWS and appear in CloudTrail request data (CloudTrail content for the request is not verified) |

## 11. Open questions
1. Cancel audit: fail closed (chosen) or best effort like `stop`. Owner may choose best effort. Cost of change: one condition and one test.
2. `AWS-RunShellScript` and `AWS-RunPowerShellScript` step names and execution-timeout parameter (contract section 11, item 4). Output reads omit `PluginName` for these two documents. Verified in the owner sandbox run, not before.
3. Whether the review screen needs a "scripts are visible in CloudTrail" line. Included as a fixed note until item 10 of contract section 11 is checked.
4. Blocked by nothing in S1 to S4. All real-account behaviour is in `docs/release/m8-checklist.md` (phase 5).
