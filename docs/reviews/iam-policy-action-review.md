# IAM policy action review (M4, layer c)

Status: reviewed 2026-12-04 by the implementation agent. Independent review is part of the M4 security review. Scope: `policies/mvp-least-privilege.json`, `policies/sessions-least-privilege.json`, `policies/tunnels-least-privilege.json`. No AWS call was made. Access Analyzer `ValidatePolicy` and the sandbox run are owner items in `docs/release/m4-checklist.md`.

## Method

1. Code calls come from `crates/aws/src/sdk.rs` (`ACTIONS_USED` and the five `client.<operation>()` calls, asserted by `scripts/policy-matches-code.test.mjs`).
2. Each IAM action, its resource types and condition keys were read on 2026-12-04 in the Service Authorization Reference (SAR) through the AWS documentation tools:
   - SSM: https://docs.aws.amazon.com/service-authorization/latest/reference/list_ssm.html (requested as `list_awssystemsmanager.html`, served as `list_ssm.html`)
   - EC2: https://docs.aws.amazon.com/service-authorization/latest/reference/list_ec2.html
   - Message Gateway Service (`ssmmessages`): https://docs.aws.amazon.com/service-authorization/latest/reference/list_ssmmessages.html
   - STS: `sts:GetCallerIdentity` needs no permission (STS API reference, recorded in docs/11 section 10).
3. `scripts/check-policies.mjs` lints each file (valid JSON, placeholders only, no wildcard action, `iam:PassRole` only with `iam:PassedToService`, only reviewed actions, `Resource: "*"` only where the SAR lists no resource type). `node --test scripts/*.test.mjs` seeds each violation.

## SAR facts read

| Action | SAR access level | SAR resource types (`*` = required) | SAR condition keys used here |
|---|---|---|---|
| `ssm:DescribeInstanceInformation` | Read | none listed | none |
| `ec2:DescribeInstances` | List | none listed | `ec2:Region` (not used) |
| `ssm:StartSession` | Write | `document`, `instance`, `managed-instance`, `task` | `ssm:resourceTag/${TagKey}` on instance and managed-instance. Also listed, not used: `aws:ResourceTag/${TagKey}`, `ssm:AccessRequestId`, `ssm:SessionDocumentAccessCheck`, `ssm:DocumentType`, `ssm:DocumentCategories` |
| `ssm:TerminateSession` | Write | `session*` | `ssm:resourceTag/aws:ssmmessages:session-id`, `ssm:resourceTag/aws:ssmmessages:target-id` |
| `ssm:ResumeSession` | Write | `session*` | same two keys |
| `ssmmessages:OpenDataChannel` | Write | `session*` | same two keys |

| `ssm:SendCommand` | Write | `document*`, `instance`, `managed-instance`, `bucket` (which of the last three are required is not verified, contract `docs/aws/m8-run-command.md` section 1) | `ssm:resourceTag/${TagKey}` on instance and managed-instance |
| `ssm:DescribeDocument` | Read | `document*` | none used |
| `ssm:ListCommands` | List | none listed | none |
| `ssm:ListCommandInvocations` | List | none listed | none |
| `ssm:GetCommandInvocation` | Read | none listed | none |
| `ssm:CancelCommand` | Write | none listed | none |

The six Run Command rows were recorded in the M8 contract on 2026-12-09 from the SAR. Independent re-check is part of the M8 IAM review (`docs/reviews/m8-iam-review.md`, task 2).

Resource ARN formats (instance, managed-instance, document, session) are those recorded and verified in `docs/11` section 7 on 2026-12-03. They were not read again today.

## Per file

Counts: "extra" is a policy action that no code path or plugin path needs. "missing" is a code call or plugin-side need with no action.

### `policies/mvp-least-privilege.json`

| Statement | Action | SAR resource type match | Code or plugin use | Result |
|---|---|---|---|---|
| ReadFleet | `ssm:DescribeInstanceInformation` | none listed, so `*` is the only form | `describe_instance_information` | ok |
| ReadFleet | `ec2:DescribeInstances` | none listed, so `*` | `describe_instances` | ok |
| StartSessionOnTaggedNodes | `ssm:StartSession` | `instance`, `managed-instance` ARNs with `ssm:resourceTag/TAG_KEY` | `start_session` | ok |
| StartSessionDocuments | `ssm:StartSession` | `document` ARNs, no tag condition (separate statement, as the SAR condition table requires) | `start_session` with the shell and two port-forwarding documents | ok |
| OwnSessionsOnly | `ssm:TerminateSession` | `session` | `terminate_session` | ok |
| OwnSessionsOnly | `ssm:ResumeSession` | `session` | plugin side (reconnect) | ok, plugin side |
| OwnSessionsOnly | `ssmmessages:OpenDataChannel` | `session` | plugin side (data channel) | ok, plugin side |

Extra: 0. Missing: 0. `sts:GetCallerIdentity` needs no action.

### `policies/sessions-least-privilege.json`

Actions: `ssm:StartSession` (instance and managed-instance with tag; document `SSM-SessionManagerRunShell`), `ssm:TerminateSession`, `ssm:ResumeSession`, `ssmmessages:OpenDataChannel` (session). Used by the shell session path of `SessionService`. Extra: 0. Missing: 0. Fleet reads are in the MVP file, so the union with `ReadFleet` equals the MVP action set (asserted by `policy-matches-code.test.mjs`).

### `policies/tunnels-least-privilege.json`

Actions: `ssm:StartSession` (instance and managed-instance with tag; documents `AWS-StartPortForwardingSession` and `AWS-StartPortForwardingSessionToRemoteHost`), plus the same three session-resource actions. Used by `TunnelService`. Extra: 0. Missing: 0.

### `policies/run-command-least-privilege.json` (M8, proposed)
| Statement | Action | SAR resource type match | Planned code use | Result |
|---|---|---|---|---|
| SendCommandToTaggedNodes | `ssm:SendCommand` | `instance`, `managed-instance` ARNs with `ssm:resourceTag/TAG_KEY` | `send_command` | ok |
| SendCommandDocuments | `ssm:SendCommand` | `document` ARNs, separate statement | `send_command` | ok |
| ReadDocumentsForPlan | `ssm:DescribeDocument` | `document` ARNs | `describe_document` | ok |
| MonitorAndCancelCommands | `ssm:ListCommands` | none listed, so `*` | `list_commands` | ok |
| MonitorAndCancelCommands | `ssm:ListCommandInvocations` | none listed, so `*` | `list_command_invocations` | ok |
| MonitorAndCancelCommands | `ssm:GetCommandInvocation` | none listed, so `*` | `get_command_invocation` | ok |
| MonitorAndCancelCommands | `ssm:CancelCommand` | none listed, so `*` | `cancel_command` | ok |
Six actions, 0 extra, 0 missing against the contract. The adapter does not exist yet (M8 phase 3), so the policy-equals-code test is a phase 3 task. The last statement is account-wide in IAM (accepted residual risk, contract section 2).

## Union check

| Set | Actions |
|---|---|
| Derived from `crates/aws/src/sdk.rs` | `ssm:DescribeInstanceInformation`, `ec2:DescribeInstances`, `ssm:StartSession`, `ssm:TerminateSession` |
| Plugin side (explicit allow list in the test) | `ssm:ResumeSession`, `ssmmessages:OpenDataChannel` |
| MVP policy | the six above: 0 extra, 0 missing |
| Sessions policy + tunnels policy + ReadFleet | equal to the MVP policy |

## Findings

| # | Finding | Class | Disposition |
|---|---|---|---|
| 1 | The MVP policy scopes `OwnSessionsOnly` to `arn:aws:ssm:*:*:session/*` (any region and account). The per-capability files use `REGION` and `ACCOUNT_ID`. The tag condition `ssm:resourceTag/aws:ssmmessages:session-id = ${aws:userid}` already limits it to the caller's sessions. | Non-blocking | Backlog: align the MVP file with the per-capability files. No action is added or removed. |
| 2 | Whether the account segment of an AWS-owned document ARN is empty in the request context is unverified (docs/11 section 10, item 2). The files follow the AWS sample pattern `arn:aws:ssm:*:*:document/AWS-...`. | Unverified | Owner sandbox check in the M4 checklist. |
| 3 | Behaviour when `SSM-SessionManagerRunShell` does not exist in the account and the policy omits it is unverified (docs/11 section 10, item 3). The statement is kept. | Unverified | Owner sandbox check. |
| 4 | Why the AWS quick-start policies include `ssm:SendCommand` for the CLI path is unverified (docs/11 section 10, item 1). The code never calls it and the policies omit it. | Unverified | Owner sandbox check. |
| 5 | `kms:GenerateDataKey` is needed only when the account's Session Manager preferences use KMS. It is not in any file. | Documented | docs/11 section 9 note. |
| 6 | The SAR lists `ssm:SessionDocumentAccessCheck` for `StartSession`. Not used, because the files scope documents by ARN. | Informational | None. |

Verdict of the implementation review: every action in the three files is in the SAR, matches a code call or a plugin-side need, and no file has an extra or a missing action. Findings 2 to 4 stay open until the owner's sandbox run.
