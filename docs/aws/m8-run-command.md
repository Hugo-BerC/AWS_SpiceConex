# AWS contract: Run Command (SendCommand, monitor, cancel, document read)
Status: proposed, 2026-12-09. Spec: `.kiro/specs/run-command` (written in the same phase). Adapter to write (M8 phase 3): `crates/aws` (new `AwsApi` methods behind a port in `core::ports`). Policy: `policies/run-command-least-privilege.json`. Design source: `docs/11-aws-auth-and-security-model.md` sections 5, 6 and 7.2. Confirmation strength is superseded by the M8 ADR (owner decision D2: no typed text and no separate dialog). That ADR does not change any AWS call below. No AWS call was made and no credential was used. Facts were read on 2026-12-09 from the pages below. A fact without a source is marked **(not verified)**.

Sources: **API-Send** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_SendCommand.html . **API-List** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_ListCommands.html . **API-ListInv** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_ListCommandInvocations.html . **API-GetInv** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_GetCommandInvocation.html . **API-Cancel** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_CancelCommand.html . **API-Desc** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_DescribeDocument.html . **API-GetDoc** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_GetDocument.html . **API-Cmd** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_Command.html . **API-Filter** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_CommandFilter.html . **SAR-SSM** https://docs.aws.amazon.com/service-authorization/latest/reference/list_awssystemsmanager.html . **RC-IAM** https://docs.aws.amazon.com/systems-manager/latest/userguide/run-command-setting-up.html (AWS sample policies for Run Command).

## 1. Operations and IAM actions
| Port method (proposed) | SDK call | IAM action | Resource types (SAR-SSM) | Condition keys (SAR-SSM) | Access level |
|---|---|---|---|---|---|
| `describe_document` | `ssm:DescribeDocument` | `ssm:DescribeDocument` | `document*` | `aws:ResourceTag/${TagKey}`, `ssm:DocumentCategories`, `ssm:DocumentType`, `ssm:resourceTag/${TagKey}` | Read |
| `get_document` | `ssm:GetDocument` | `ssm:GetDocument` | `document*` | same four | Read |
| `send_command` | `ssm:SendCommand` | `ssm:SendCommand` | `document*`, `instance`, `managed-instance`, `bucket` (the `*` markers for the last three were rendered inconsistently, so which are required is **not verified**. RC-IAM grants instance by tag and document in separate statements) | `document`: `aws:ResourceTag/${TagKey}`, `ssm:DocumentCategories`, `ssm:DocumentType`, `ssm:resourceTag/${TagKey}`. `instance`: `aws:ResourceTag/${TagKey}`, `ssm:resourceTag/${TagKey}`. `managed-instance`: those two plus `ssm:resourceTag/tag-key`. `bucket`: `aws:ResourceTag/${TagKey}`, `ssm:resourceTag/${TagKey}` | Write |
| `list_commands` | `ssm:ListCommands` | `ssm:ListCommands` | none listed | none | List |
| `list_command_invocations` | `ssm:ListCommandInvocations` | `ssm:ListCommandInvocations` | none listed | none | List |
| `get_command_invocation` | `ssm:GetCommandInvocation` | `ssm:GetCommandInvocation` | none listed | none | Read |
| `cancel_command` | `ssm:CancelCommand` | `ssm:CancelCommand` | none listed | none | Write |

ARN formats (SAR-SSM): `instance` = `arn:${Partition}:ec2:${Region}:${Account}:instance/${InstanceId}`. `managed-instance` = `arn:${Partition}:ssm:${Region}:${Account}:managed-instance/${InstanceId}`. `document` = `arn:${Partition}:ssm:${Region}:${Account}:document/${DocumentName}`. `bucket` = `arn:${Partition}:s3:::${BucketName}`. For AWS-owned documents the AWS sample uses an empty account segment: `arn:aws:ssm:<region>::document/AWS-*` (RC-IAM). The policy file uses that form.

SAR also lists `iam:PassRole` (condition `iam:PassedToService` = `ssm.amazonaws.com`) as a dependent action of `SendCommand`. It applies to a service role. M8 never sends `ServiceRoleArn` or `NotificationConfig` (section 3), so the policy omits it. That `iam:PassRole` is only evaluated when a role is passed is **not verified**.

Calls the policy does not cover and the app does not make in M8: `ssm:UpdateInstanceInformation` (appears in RC-IAM sample statements, but it is an agent-side action, not called by the app, **not verified** for who calls it), `ssm:ListDocuments`, `ssm:ListDocumentVersions`, S3 or CloudWatch output actions, Automation actions.

Fleet reads used to resolve and re-resolve targets (`ssm:DescribeInstanceInformation`, `ec2:DescribeInstances`) are in the fleet policy (`policies/mvp-least-privilege.json`), not repeated here.

## 2. Set equality, contract and policy
Contract actions: `ssm:SendCommand`, `ssm:DescribeDocument`, `ssm:GetDocument`, `ssm:ListCommands`, `ssm:ListCommandInvocations`, `ssm:GetCommandInvocation`, `ssm:CancelCommand` (7).
Policy actions (union of all `Action` values in `policies/run-command-least-privilege.json`): the same 7. Difference both ways is empty. Policy to code equality is re-checked in phase 3 by a test that parses the policy and compares it with the adapter's operation list (`docs/11` section 9, acceptance criterion 13 of `07-mvp.md`).

Statements in the policy file:
| Sid | Actions | Resource | Why |
|---|---|---|---|
| `SendCommandToTaggedNodes` | `ssm:SendCommand` | instance and managed-instance ARNs, condition `ssm:resourceTag/TAG_KEY` | Limits which nodes can run commands. Tag key is the customer's choice, as in the M3 policies |
| `SendCommandDocuments` | `ssm:SendCommand` | `AWS-RunShellScript`, `AWS-RunPowerShellScript` | Separate from nodes because the tag key does not exist on the document resource (same pattern as EX in docs/11). Only the two arbitrary-code documents of docs/11 section 6.4 are enabled. Adding an allow-listed document means adding its ARN here and in the app data file |
| `ReadDocumentsForPlan` | `ssm:DescribeDocument`, `ssm:GetDocument` | same two documents | Plan needs the resolved version, hash, platform types and parameters (section 4) |
| `MonitorAndCancelCommands` | `ssm:ListCommands`, `ssm:ListCommandInvocations`, `ssm:GetCommandInvocation`, `ssm:CancelCommand` | `*` | SAR lists no resource type for these four, so they cannot be scoped by ARN or tag |

Residual risk of the last row, to be recorded by the security review: `ssm:CancelCommand` and the three read actions apply to any command in the account and Region, including commands sent by other principals. The app only passes command IDs it created or found through its own `Comment` marker (section 5), but IAM does not enforce that.

## 3. `SendCommand` request (API-Send)
| Field | Limit (API-Send) | What SpiceConex sends |
|---|---|---|
| `DocumentName` | required, pattern `^[a-zA-Z0-9_\-.:/]{3,128}$` | One of the document names in the app data file (allow-list plus the two arbitrary-code documents). Never user free text. No ARN of a shared document in M8 |
| `DocumentVersion` | `$LATEST`, `$DEFAULT` or `^[1-9][0-9]*$` | The **numeric** version resolved by `DescribeDocument` at plan time. Never `$LATEST` or `$DEFAULT`, so the previewed document is the executed one |
| `DocumentHash`, `DocumentHashType` | hash max 256 chars. Type `Sha256` or `Sha1` (Sha1 deprecated) | `Hash` and `HashType` from `DescribeDocument` when `HashType` is `Sha256`. What the service does when the hash does not match is **not verified** (the page does not document it, and lists no specific error). Treated as a defence in depth, not as the control. The control is the numeric version |
| `InstanceIds` | up to 50, pattern `(^i-(\w{8}\|\w{17})$)\|(^mi-\w{17}$)` | Explicit IDs from the re-resolved target set, 1 to 50, validated with the same pattern as docs/10 section 6 |
| `Targets` | up to 5 tag entries | **Not sent in M8.** docs/11 section 6.3 describes a tag-resolved path above 50 targets. This contract recommends the spec limit M8 to 50 explicit IDs, because with `Targets` the set is chosen by AWS at send time, and how IAM evaluates node ARNs for tag targets is **not verified**. The spec decides, see open item 2 |
| `Parameters` | map of string to list of strings, no limit stated | Built from the document's own parameter list returned by `DescribeDocument` (names and types). Names not in that list are rejected before the call (API-Send says only parameters defined in the document are accepted) |
| `Comment` | max 100 | `spiceconex:<8-char plan id>` (docs/11 section 6.3). Used for "search for command" (section 6) |
| `MaxConcurrency` | string, 1 to 7 chars, `^([1-9][0-9]*\|[1-9][0-9]%\|[1-9]%\|100%)$`, default 50 | Default `"5"`. Production ceiling 10 stays a design rule in core (docs/11 section 6.3). Percentages are allowed by the API. How AWS rounds a percentage to a node count is **not verified**, so the UI shows the number only for absolute values |
| `MaxErrors` | string, 1 to 7 chars, `^([1-9][0-9]*\|[0]\|[1-9][0-9]%\|[0-9]%\|100%)$`, default 0 | Default `"0"` |
| `TimeoutSeconds` | 30 to 2,592,000. "If this time is reached and the command hasn't already started running, it won't run" | Default 600. This is a delivery timeout, not an execution timeout. The document's own execution timeout parameter name and default are **not verified** (read from `DescribeDocument` parameters at plan time) |
| `OutputS3BucketName`, `OutputS3KeyPrefix`, `CloudWatchOutputConfig` | optional | Not sent. Output is read through `GetCommandInvocation` (section 7). The UI states that full output is not kept when it exceeds the limits |
| `ServiceRoleArn`, `NotificationConfig`, `AlarmConfiguration`, `OutputS3Region` (deprecated, ignored) | optional | Not sent |

There is no idempotency token in `SendCommand` (none in the request syntax of API-Send). A resend can run the command twice.

Response (API-Send): `Command` with `CommandId` (36 chars), `Status`, `StatusDetails`, `RequestedDateTime`, `ExpiresAfter`, `TargetCount`, counters, `Comment`, `DocumentName`, `DocumentVersion`, `InstanceIds`, `Targets`. The documented example response shows `Status` `Pending`, `TargetCount` 0, an empty `InstanceIds` array and the IDs under `Targets` with `Key` `InstanceIds`. The adapter must therefore not rely on `InstanceIds` or `TargetCount` in this first response. It takes the target list from the plan. A response without a 36-character `CommandId` is `Internal`, not recoverable, and is audited as outcome unknown.

## 4. Document reads for the plan (API-Desc, API-GetDoc)
`DescribeDocument` request: `Name` (required, same pattern as above), `DocumentVersion` (`$LATEST`, `$DEFAULT` or a number), `VersionName` (not sent). Response fields used (API-Desc): `Name`, `DocumentVersion` (numeric string, resolved), `Hash`, `HashType`, `DocumentType`, `Owner`, `Description`, `PlatformTypes`, `Parameters` (`Name`, `Type`, `Description`, `DefaultValue`), `Status`, `SchemaVersion`, `DocumentFormat`.
Rules:
1. The plan sends `DocumentVersion` `$DEFAULT` once to `DescribeDocument`, takes the numeric `DocumentVersion` from the response and uses that number everywhere after. Which of `$DEFAULT` and `$LATEST` the app uses is a spec choice. `$DEFAULT` is recommended because `$LATEST` may be an unreviewed version **(recommendation, not an AWS fact)**.
2. The document must have `DocumentType` `Command` and `Status` `Active`. Valid values of both are listed in API-GetDoc. Anything else is refused by core (class `Unknown`).
3. Platform check: `PlatformTypes` is compared with the platform of each target from `DescribeInstanceInformation`. Mismatches go to the excluded list. `SendCommand` also fails with `UnsupportedPlatformType` for the whole call (API-Send), so the pre-check avoids it. The exact strings in `PlatformTypes` are shown by the sample as `Windows` and `Linux`. Other values (for example macOS) are **not verified**.
4. `GetDocument` is called for the content shown in the plan review (document class `ArbitraryCode` documents show their script parameter, not the document body, so content is needed only for custom documents or for the content hash display). Request: `Name`, `DocumentVersion` numeric, `DocumentFormat` `JSON` (API default). Response `Content` is untrusted text: rendered as text only and cut for display. A maximum document size of 64 KB is stated by the `MaxDocumentSizeExceeded` error of API-Send. Whether `GetDocument` returns the hash is not stated, so the hash comes from `DescribeDocument`.
5. Two reads, one after the other, can return a different version if someone publishes between them. The adapter always passes the numeric version to `GetDocument` and `SendCommand`, so this cannot change what is sent. A version that no longer exists returns `InvalidDocumentVersion` (API-Desc, API-GetDoc).
6. Both calls use the read client (3 attempts). They are not write calls.

## 5. Single attempt, clients, timeouts
- `SendCommand` and `CancelCommand` use a **separate write client**, the one built for `StartSession` in M3 (`docs/aws/m3-start-terminate-session.md` section 5): standard retry with 1 attempt, operation 20 s, attempt 10 s, connect 5 s. No retry at any layer, including credential refresh after dispatch.
- The read calls (`DescribeDocument`, `GetDocument`, `ListCommands`, `ListCommandInvocations`, `GetCommandInvocation`) use the M2 read client: standard retry, 3 attempts.
- `CancelCommand` is single attempt because a repeated cancel is harmless but the app reports the first result rather than hiding an error. Whether a repeat is harmless is **not verified**.
- Ambiguous outcome for `SendCommand` (timeout, dispatch error after the request left): the command may exist with no known ID. The adapter returns `Network` (the service records the audit outcome as unknown). The service does **not** retry and offers "search for command" (section 6).
- The context generation is checked after any call returns. A stale result is dropped. A stale `SendCommand` result still gets its audit record (the command exists).

## 6. Search for command after an ambiguous send
`ListCommands` has no filter on `Comment`. Valid filter keys are `InvokedAfter`, `InvokedBefore`, `Status`, `ExecutionStage`, `DocumentName` (API-Filter, `ExecutionStage` only for `ListCommands`). So:
1. Call `ListCommands` with `Filters` = `InvokedAfter` (the plan send time minus 60 s of clock skew, format `2024-07-07T00:00:00Z` as in API-Filter) and `DocumentName` (the plan's document), `MaxResults` 50.
2. Page with `NextToken` up to 5 pages (250 commands). Compare each returned `Comment` with the plan's marker `spiceconex:<plan id>` on the client. A match gives the `CommandId`. No match after the cap is reported as "not found", not as "not sent".
3. Sort order of results is **not verified**. The 5-page cap and the time filter bound the cost.
4. The account's clock skew with the local clock is **not verified**, hence the 60 s margin.
5. A found command is monitored like any other. A command not found stays "outcome unknown" in the audit log. The user decides whether to resend. A resend creates a new plan.
Filters accept 1 to 5 items. Do not send a managed-node `InstanceId` together with `Status` `Pending` (API-List, API-Filter note: it errors by design).

## 7. Monitoring (API-ListInv, API-GetInv, API-List, API-Cmd)
### 7.1 Command level: `ListCommands`
Request: `CommandId` (fixed length 36), `MaxResults` 1 to 50, `NextToken`. Used with `CommandId` set to read the command `Status`, `StatusDetails`, `TargetCount`, `CompletedCount`, `ErrorCount`, `DeliveryTimedOutCount`. Errors: `InvalidCommandId`, `InvalidFilterKey`, `InvalidInstanceId`, `InvalidNextToken`, `InternalServerError` (API-List).
### 7.2 Node level: `ListCommandInvocations`
Request: `CommandId`, `Details` (default false), `Filters` (1 to 5), `InstanceId`, `MaxResults` 1 to 50, `NextToken`.
- Poll with `CommandId`, `Details` false, `MaxResults` 50, follow `NextToken` until absent, cap 5 pages per poll. With at most 50 targets this is normally one page. Whether an empty page can carry a token is **not verified**, so the page cap applies.
- `Details` true returns plugin output and is not used for polling. It is used once, when the user opens a node, only to read the `CommandPlugins[].Name` list (API-GetInv says to use it to find `PluginName`). The output text in that response is cut by the same rules as section 7.3 and rendered as text.
- Rate: first poll 3 s after send, then 3 s growing to 15 s, never faster than one call per 3 s per command (docs/11 section 6.5). The service API rate limits (transactions per second) for these calls are **not verified**. A throttling error widens the interval to the next step and is shown, never hidden.
- Stop polling when the command `Status` is terminal (section 7.4) and every invocation is terminal, or when the user leaves the screen. Stopping the poll is reported as "monitoring stopped", not as a timeout (docs/11 section 6.5). A displayed counter shows the number of calls.
### 7.3 Output: `GetCommandInvocation`
Request: `CommandId` (36, required), `InstanceId` (required, node ID pattern), `PluginName` (min length 4, optional).
- Omit `PluginName` when the document has one step. If the document has more than one step, API-GetInv says it is required, and it is the **step name**, not `aws:RunShellScript`. The step name of `AWS-RunShellScript` and `AWS-RunPowerShellScript` is **not verified**, hence the app omits it for those two documents and reads the names through section 7.2 for any other document.
- `StandardOutputContent`: first 24,000 characters. Empty if the command has not finished or if `Status` is neither Success nor Failed (API-GetInv text says "Succeeded", which is not a `Status` value, so the exact rule is **not verified**). `StandardErrorContent`: first 8,000 characters, empty while running. `StandardOutputUrl` and `StandardErrorUrl` are empty unless an S3 bucket was set, which M8 never does. This resolves item 5 of docs/11 section 10 for the stderr limit (8,000, verified).
- Also returned: `ResponseCode` (-1 means not started or not received), `ExecutionStartDateTime`, `ExecutionEndDateTime` (empty if not started), `ExecutionElapsedTime`, `Status`, `StatusDetails`, `PluginName`.
- Only called when the user opens a node. Not called for every node on every poll.
- The API follows an eventual consistency model (API-GetInv). Right after `SendCommand`, `InvocationDoesNotExist` may therefore be returned for a node that exists. The adapter maps it to a transient state "not visible yet" for the first 30 s after send and to an error after that. The 30 s is a design constant, the actual propagation time is **not verified**.
- Output is untrusted text from the node. It passes `core::redact` before display and is never written to the audit or diagnostic log (docs/11 section 8, rule 1).
### 7.4 Statuses (API-Cmd, API-GetInv, API-Filter)
`Status` values (API-Cmd, command level): `Pending`, `InProgress`, `Success`, `Cancelled`, `Failed`, `TimedOut`, `Cancelling`. `GetCommandInvocation` `Status` (API-GetInv): `Pending`, `InProgress`, `Delayed`, `Success`, `Cancelled`, `TimedOut`, `Failed`, `Cancelling`. `ListCommandInvocations` filter values add `AccessDenied`, `DeliveryTimedOut`, `ExecutionTimedOut`, `Undeliverable`, `InvalidPlatform`, `Terminated` (API-Filter), and `ListCommands` filter values add `Incomplete`, `NoInstancesInTag`, `LimitExceeded` (API-Filter). Which of these appear in a returned `Status` field rather than only in `StatusDetails` is **not verified**. The app therefore classifies on both `Status` and `StatusDetails`, displays them verbatim, and treats any unknown string as non-terminal.

Terminal states stated by the API reference ("This is a terminal state"):
- Command `StatusDetails`: Success, Delivery Timed Out, Execution Timed Out, Failed, Incomplete, Cancelled, Rate Exceeded.
- Invocation `StatusDetails`: Success, Delivery Timed Out, Execution Timed Out, Failed, Cancelled, Undeliverable, Terminated.
- Non-terminal: Pending, In Progress, Delayed (invocation, and for the command "the system retries again").
`Cancelling` is listed as a `Status` value but the pages do not say whether it is terminal. It is treated as non-terminal. This resolves most of item 5 in docs/11 section 10. `StatusDetails` strings are shown in the API with spaces (for example "Delivery Timed Out") and in the filter list without (`DeliveryTimedOut`), so the matcher compares after removing spaces, case-insensitively **(exact strings returned on the wire not verified)**.

Counters (API-Cmd): `CompletedCount` counts invocations in a terminal state (Success, Failed, Execution Timed Out, Delivery Timed Out, Cancelled, Terminated, Undeliverable). `ErrorCount` counts Failed or Execution Timed Out. Delivery timeouts do not count against `MaxErrors` (API-GetInv). Undeliverable invocations do not count against `MaxErrors` either (API-GetInv). The UI shows the counters as returned.

## 8. `CancelCommand` (API-Cancel)
Request: `CommandId` (36, required), `InstanceIds` (optional, up to 50, node ID pattern; if omitted, "canceled on every node on which it was requested"). M8 sends `CommandId` only for "cancel all" and the explicit list for "cancel selected nodes". Response: HTTP 200 with an empty body. Errors: `DuplicateInstanceId`, `InvalidCommandId`, `InvalidInstanceId`, `InternalServerError`.
"There is no guarantee that the command will be terminated and the underlying process stopped" (API-Cancel). The UI state is "cancel requested" until `ListCommands` or `ListCommandInvocations` reports a terminal state. The text is fixed: "Cancel is a request. AWS gives no guarantee that the command or process stops." The app never cancels automatically (docs/11 section 6.5). Behaviour when the command is already finished is **not verified**: any error is shown as "cancel not confirmed" and monitoring continues.

## 9. Error mapping to `AppError`
Reuses `crates/aws/src/errors.rs::map_sdk_error` and the M3 table (`docs/aws/m3-start-terminate-session.md` section 6) for access, credential, throttling, network and internal errors. The adapter adds the IAM action for `AccessDenied` (`action=ssm:SendCommand`, `ssm:CancelCommand`, and so on). Error code names are from the API pages above. All text goes through `core::redact` in the `AppError` constructors. A missing permission on a read degrades per docs/10 section 7 (monitoring shows "denied action" and keeps the command ID).
| API error (source) | `ErrorKind` | `user_message` (fixed) | `recoverable` | Notes |
|---|---|---|---|---|
| `InvalidDocument` (API-Send, API-Desc, API-GetDoc) | `Unsupported` | "The document is not available in this account or Region" | yes | Also returned for a document not shared with the account |
| `InvalidDocumentVersion` (same) | `Validation` | "The document version no longer exists" | yes | Plan is voided, the user builds a new one |
| `InvalidInstanceId` (API-Send and others) | `Validation` | "A target is not a valid managed node" | yes | Causes listed by AWS: no permission, agent not running, agent not registered, node state. Adapter does not guess which |
| `InvalidParameters` (API-Send) | `Validation` | "Parameters do not match the document" | yes | Should not occur after the pre-check, kept for drift |
| `UnsupportedPlatformType` (API-Send) | `Validation` | "The document does not support the platform of a target" | yes | Should not occur after the platform pre-check |
| `MaxDocumentSizeExceeded` (API-Send) | `Validation` | "The document is too large (64 KB limit)" | yes | |
| `DuplicateInstanceId` (API-Send, API-Cancel) | `Validation` | "A target was listed twice" | yes | Core deduplicates, kept for drift |
| `InvalidNotificationConfig`, `InvalidOutputFolder`, `InvalidRole` (API-Send) | `Internal` | "Unexpected request error" | no | Fields not sent in M8, so this means a bug |
| `InvalidCommandId`, `InvalidFilterKey`, `InvalidNextToken` (API-List, API-ListInv, API-GetInv, API-Cancel) | `Validation` for the ID, `Internal` for filter key and token | "Unknown command ID" or "Unexpected request error" | yes for ID | `InvalidNextToken`: restart the poll from the first page |
| `InvocationDoesNotExist` (API-GetInv) | `Validation` | "No invocation for this node yet" | yes | Transient window of 7.3 |
| `InvalidPluginName` (API-GetInv) | `Validation` | "Unknown step name" | yes | Re-read plugin names (7.2) |
| `InternalServerError` (all) | `Internal` | "AWS reported an internal error" | yes | For `SendCommand`: ambiguous outcome rule of section 5 |
| `AccessDeniedException` and aliases | `AccessDenied` | "Access denied" | yes | Message may name the missing action or resource. Shown redacted |
| Throttling aliases | `Throttled` | "Request throttled" | yes | No hidden retry for write calls. Reads keep the standard retry |
| Dispatch failure, timeout | `Network` | "Network error" | yes | Ambiguous outcome for writes |
Not produced by the adapter: `ReadOnlyContext`, `ExecuteModeOff`, `PlanExpired`, `TargetsChanged`, `AuditUnavailable`, `ContextInvalidated`. They come from core and `app` (docs/11 section 6).

## 10. Fixtures
Phase 3 records fixtures under `crates/aws/tests/fixtures/` from the sample bodies on the API pages, with synthetic IDs only (`i-` plus 17 hex digits of a fixed pattern, an `mi-` ID, command ID in UUID form, account `123456789012`). Needed: `SendCommand` success, `SendCommand` `InvalidInstanceId`, `ListCommandInvocations` page with `NextToken`, `GetCommandInvocation` Success and Failed, `CancelCommand` empty body, `DescribeDocument` with numeric version and `Sha256`, `InvocationDoesNotExist`. The sample bodies in the API pages contain placeholder values only. No fixture is written in this phase.

## 11. Not verified, carried forward
1. What the service does when `DocumentHash` does not match (error code, or ignored).
2. Whether the spec drops `Targets` (tag targets) from M8. How IAM evaluates tag-resolved targets is not stated.
3. Whether `iam:PassRole` is evaluated when no `ServiceRoleArn` is sent. The account segment of AWS-owned document ARNs is empty in the AWS sample for `SendCommand` (RC-IAM). The same form for `DescribeDocument` and `GetDocument` is assumed from the SAR resource type and is **not verified**. The owner's sandbox checklist includes a plan against `AWS-RunShellScript` with this policy.
4. Step names for `AWS-RunShellScript` and `AWS-RunPowerShellScript` (for `PluginName`), and each document's execution-timeout parameter.
5. `PlatformTypes` values other than `Windows` and `Linux`.
6. Exact `Status` and `StatusDetails` strings on the wire, whether `Cancelling` is terminal, the stdout rule when `Status` is not Success or Failed.
7. Rounding of percentage `MaxConcurrency` and `MaxErrors`.
8. Sort order of `ListCommands`, whether an empty page can carry a token, clock skew handling, API rate limits for the polling calls.
9. Propagation time for `InvocationDoesNotExist`, and the result of `CancelCommand` on a finished command or a repeated cancel.
10. What CloudTrail records for the `SendCommand` request parameters (carried from docs/11 section 10, item 6).
