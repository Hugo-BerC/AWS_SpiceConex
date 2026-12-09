# M8 phase 1 security review (Run Command spec, ADR-0014, AWS contract, policy, mock)

VERDICT: APPROVED

- Reviewer: security reviewer agent (did not author the change). Round 2 of 2 (round 1 was CHANGES_REQUESTED).
- Range: `origin/main...HEAD` in `.worktrees/m8`, branch `feat/m8-run-command`, commits `3797608` and `042085a` (15 files, docs, policy and mock only, no code).
- Method: read the diff against `docs/11` sections 5 to 8, ADR-0009, ADR-0013 and the owner brief. Checked the policy against the Service Authorization Reference (SAR-SSM, fetched 2026-12-09, SendCommand entry). No AWS call, no credential.

## Blocking finding (1)

**B1. Account and credential re-verification at plan time is missing.** `docs/11` section 6.1 item 3 requires "credentials are valid and the account matches the context (re-verified at plan time and at execute time)". The spec covers execute time only (requirement 3.3, design section 4 step 4). Requirement 2 and the `plan_command` row of design section 6 have no `GetCallerIdentity` check, and design section 7 has no plan-time `ContextInvalidated` row. This control is not part of D2, so it is not waived.
Smallest fix: add to requirement 2 an acceptance criterion "`plan_command` calls `GetCallerIdentity` and compares the account with the context. A different account returns `ContextInvalidated` and creates no plan (1 FakeAws test, 0 `DescribeDocument` calls)". Add the step to design section 4 or a "Plan algorithm" paragraph, and the row to design section 7. Add a task to `tasks.md`. No user-visible behaviour change beyond the existing `ContextInvalidated` text.

## Accepted owner decision (not blocking)

**A1. D2, no confirmation step in any case (ADR-0014).** Residual risk: a signed-in user with execute mode on who presses Execute in the wrong account, Region or node set runs arbitrary code as root or SYSTEM on up to 50 nodes with no further human check, in production or not. The ADR states this risk, lists the compensating controls and revisit triggers. Recorded as accepted by the owner (2026-12-09). The review confirms the spec keeps the other section 6 controls that D2 does not touch (see the checklist).

## Non-blocking findings (backlog)

- **N1. Command identifiers are inconsistent in the spec.** Design section 6 uses `run_id` (equal to the plan id) for `poll_command`, `get_invocation_output`, `cancel_command`, `find_command`. Requirements 4.5, 5.1 and 6.1 say `command_id` or `plan_id`. The control "cancel and output only for commands created in this session" (5.1) is safest when the UI sends only the app-issued `run_id`, never an AWS command ID. Make requirements match the design table in the same edit as B1.
- **N2. Target tags missing from the review model.** `docs/11` section 6.2 lists "name, platform, ping status, tags" for targets. Requirement 2.9 and the mock omit tags. Add tags (rendered as text) or record the omission in ADR-0014.
- **N3. Ambiguous limit text.** The mock line "Stops sending to more nodes after 0 errors beyond the first failure" is hard to read. `docs/11` wording is "stops sending to further nodes after the Nth error". Use that text so the absolute meaning of `MaxErrors` is clear (AWS semantics of `MaxErrors` 0 are from the API page, not re-verified here).
- **N4. ADR-0013 not edited.** ADR-0014 says it "replaces point 4 of the Decision of ADR-0013", but ADR-0013 has no status note pointing to ADR-0014 (the diff touches ADR-0009 only). Add a one-line status note.
- **N5. Policy: monitor and cancel actions apply account-wide.** Accepted in the contract and ADR: `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation`, `CancelCommand` have no resource type in SAR, so `Resource: "*"` is the only correct form. Consequence worth stating in the user guide and the owner checklist: a principal with this policy can read the output of, and cancel, commands sent by others in the account and Region. The app limits itself to IDs it created (N1), IAM does not. A permission-boundary or SCP is the customer-side mitigation.
- **N6. Script text reaches CloudTrail.** The review screen carries a fixed note (mock line 54). CloudTrail content for the request is not verified (contract section 11 item 10). Keep the note until the owner checklist confirms.
- **N7. `execute_mode_changed` is a new audit action name.** Design section 5 records it and defers the `docs/10` section 8 list update to phase 5. Fine for the spec, make sure the audit action enum test is updated in phase 2.

## IAM review of `policies/run-command-least-privilege.json` against SAR

Source: https://docs.aws.amazon.com/service-authorization/latest/reference/list_awssystemsmanager.html (read 2026-12-09).

| Statement | Result | Evidence |
|---|---|---|
| `SendCommandToTaggedNodes` | OK | SAR `SendCommand` resource types: `instance` (`aws:ResourceTag/${TagKey}`, `ssm:resourceTag/${TagKey}`) and `managed-instance` (same plus `ssm:resourceTag/tag-key`). ARNs `arn:aws:ec2:REGION:ACCOUNT_ID:instance/*` and `arn:aws:ssm:REGION:ACCOUNT_ID:managed-instance/*` match the SAR formats quoted in the contract. Tag condition scopes both. Hybrid `mi-` nodes use `ssm:resourceTag/tag-key` in SAR as a second key, the `${TagKey}` form is also listed for them, so the policy is valid. |
| `SendCommandDocuments` | OK | SAR `SendCommand` lists `document` as a required resource. Separate statement because the tag key is absent on the document, same pattern as the M3 policy. Only two ARNs (`AWS-RunShellScript`, `AWS-RunPowerShellScript`), matching the app data file. Empty account segment follows the AWS Run Command sample (contract section 1). Not verified on a real account: listed in the owner checklist. |
| `ReadDocumentsForPlan` | OK | `DescribeDocument` and `GetDocument` have resource type `document` (contract section 1 from SAR). Scoped to the same two ARNs, nothing broader. |
| `MonitorAndCancelCommands` | OK, with N5 | SAR lists no resource type for `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation`, `CancelCommand`. `"*"` is required. |

Checks:
- Actions: 7 in the policy (`SendCommand`, `DescribeDocument`, `GetDocument`, `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation`, `CancelCommand`). Same 7 as `docs/aws/m8-run-command.md` section 2 and as the operations in design section 2. Difference both ways is empty. No wildcard action, no `ssm:*`.
- Nothing broader than the calls: no `iam:PassRole` (M8 never sends `ServiceRoleArn`, SAR lists it as a dependent action; the contract marks "only evaluated when a role is passed" as not verified, to be confirmed in the sandbox run), no `bucket` (no S3 output sent), no `SendCommand` on other documents, no Automation, no `ListDocuments`.
- `GetDocument` is in the policy and the contract, but design section 2 and requirement 2 only call `DescribeDocument` in the plan flow. `GetDocument` is only needed for custom documents, which M8 does not allow (contract section 4 item 4). If phase 3 does not call it, remove it from the policy and the equality set to keep least privilege. Treat as a phase 3 gate, not a blocker now (the contract lists it as a port method).
- Fleet re-resolution uses `ssm:DescribeInstanceInformation` and `ec2:DescribeInstances` from the MVP policy. The run-command file correctly does not repeat them. The user guide must say both files are needed.
- JSON parses (checked by reading, structure and `Version` are valid). IAM Access Analyzer validation needs credentials and is an owner checklist item.

## Checklist against `docs/11` section 6 (D2 applied)

| Control | Evidence | Result |
|---|---|---|
| 6.1 execution mode off at start, per context, auto-expire 15 min (5 production), audited on enable | requirements 1.1 to 1.3, design section 3 | OK |
| 6.1 read-only context refuses | requirement 1.4 (4 commands) | OK |
| 6.1 account re-verified at plan and execute time | 3.3 only | **B1** |
| 6.2 review content: account, role, region, document owner, numeric version, hash, parameters, full script, targets, exclusions, effect, limits, timeout text, output notice, cancel text | requirement 2.9, mock lines 39 to 54 | OK except target tags (N2) |
| 6.3 defaults: concurrency 5, errors 0, timeout 600, Comment marker, explicit IDs 1 to 50 | requirements 2.3, 2.6, 2.7 | OK |
| 6.3 production ceiling 10, no override | 2.6 and ADR-0014 decision 4 (typed override removed, ceiling kept) | OK |
| 6.3 confirmation strength | superseded by D2 | Accepted (A1) |
| 6.3 plan expiry 5 min, single use, re-resolution before send, changed set voids | 2.8, 3.4, 3.9 | OK |
| 6.4 effect classes from an allow-list as data, unknown treated as destructive, no guessing from names | 2.10, design section 2 | OK |
| 6.5 audit intent before call, fail closed | 3.5, 5.4 | OK |
| 6.5 single attempt, ambiguous outcome never retried, search by Comment | 3.6, 6.1 to 6.3 | OK |
| 6.5 no automatic cancel, "monitoring stopped" not "timed out" | 4.4, 5.5 | OK |
| 6.5 polling floor 3 s, call counter, output limits shown | 4.1, 4.2, 4.5 | OK |
| 6.5 audit records and no script or parameter values stored | 7.1, 7.5 | OK |
| Redaction and canary for every free-text path (script, parameters, output, StatusDetails, SDK errors) | 7.4 | OK |
| Fixed IPC list, no arbitrary document, program, path or operation, boundary validation | 8.1, 8.2, design section 6 | OK |
| No control weakened (CSP, freezePrototype, allowlist, capabilities) | 8.4, 8.5 | OK |
| Text-only rendering of AWS and node text | 10.3 | OK |
| Mock is static HTML under `docs/design/`, not shipped in the app. Its inline script and permissive CSP do not affect the app CSP | `mock.html` | n/a, OK |
| Docs consistency (docs/08, 10, 11, ADR-0009 edits) | diff | OK, see N4 |

## Not reviewed

- Any code, tests or generated types (none exist in this phase).
- The tasks file beyond a grep, the PNG mocks (opened as files only by name, not inspected pixel by pixel), `docs/design/run-command-ui.md` accessibility and contrast claims.
- Real AWS behaviour: all "not verified" items in `docs/aws/m8-run-command.md` section 11 stay open for the sandbox checklist. API field limits were taken from the contract, not re-fetched, except the SAR SendCommand entry.
- IAM Access Analyzer validation of the policy (needs credentials).

## Re-review scope

After B1 (and ideally N1) are fixed: only the requirements, design, tasks edits for plan-time verification. No re-review of the rest.

## Round 2 (re-review of fixes, commit `6a0af77`)

- **B1 closed.** Requirement 2.11 adds the plan-time `GetCallerIdentity` account check before any other AWS call, with `ContextInvalidated` and no plan. Design section 4 and section 7 carry the step and the failure row. Task 5 covers it. Execute-time check (3.3) is unchanged.
- **Policy re-checked.** `policies/run-command-least-privilege.json` now has 6 actions (`SendCommand`, `DescribeDocument`, `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation`, `CancelCommand`). `ssm:GetDocument` was removed, which matches the contract (section 4 item 4: not called in M8). Resources and conditions are unchanged from round 1: tag-scoped instance and managed-instance ARNs, two AWS document ARNs, `*` only for the four actions with no SAR resource type. Nothing broader than the calls in `docs/aws/m8-run-command.md`. The round 1 table row for `ReadDocumentsForPlan` and the `GetDocument` remark are superseded by this change.
- **Other fixes seen.** N1 (`run_id` in requirements 4.5, 5.1, 6.1), N4 (ADR-0013 note), and the remaining non-blocking items went to `docs/08-backlog.md` B71. Not re-verified in depth: the polling change (one poll = `ListCommands` plus `ListCommandInvocations` pages, at most 6 calls) is a design detail with no new permission.
- Re-review scope covered only the fix commit and affected paths. Open non-blocking items N2, N3, N5, N6, N7 remain in the backlog. The accepted owner decision A1 (D2) is unchanged.