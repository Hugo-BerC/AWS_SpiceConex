# AWS contract: StartSession and TerminateSession (sessions and tunnels)
Status: proposed, 2026-12-04. Specs: `.kiro/specs/sessions`, `.kiro/specs/tunnels`. Adapter to write (M3 layer b): `crates/aws` (`SdkAws::start_session`, `SdkAws::terminate_session`). Port: `core::ports::AwsApi` (already present, `StartSessionRequest`, `StartedSession`). No AWS call was made and no credential was used. Facts were read on 2026-12-04 through the AWS documentation server. A fact without a source link below is marked **(not verified)**.
Sources: **API-Start** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_StartSession.html . **API-Term** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_TerminateSession.html . **START** https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html . **SAR-SSM** https://docs.aws.amazon.com/service-authorization/latest/reference/list_ssm.html . **SAR-MSG** https://docs.aws.amazon.com/service-authorization/latest/reference/list_ssmmessages.html (prefix `ssmmessages`, served for the `list_amazonmessagegatewayservice` URL named in docs/11). **EX** https://docs.aws.amazon.com/systems-manager/latest/userguide/getting-started-restrict-access-examples.html .

## 1. Operations
| Port method | SDK call | IAM action | Resource types (SAR-SSM) | Condition keys (SAR) | Access level |
|---|---|---|---|---|---|
| `start_session` | `ssm:StartSession` | `ssm:StartSession` | `document`, `instance`, `managed-instance`, `task` (SAR rendering lost the required marker, so which are required is **not verified**; EX always grants instance and document in separate statements) | `aws:ResourceTag/${TagKey}`, `ssm:resourceTag/${TagKey}`, `ssm:AccessRequestId`, `ssm:SessionDocumentAccessCheck` (all four resources), `ssm:DocumentType` and `ssm:DocumentCategories` (document only), `ssm:resourceTag/tag-key` (managed-instance) | Write |
| `terminate_session` | `ssm:TerminateSession` | `ssm:TerminateSession` | `session*` | `ssm:resourceTag/aws:ssmmessages:session-id`, `ssm:resourceTag/aws:ssmmessages:target-id` | Write |
ARN formats (SAR-SSM): `instance` = `arn:${Partition}:ec2:${Region}:${Account}:instance/${InstanceId}`; `managed-instance` = `arn:${Partition}:ssm:${Region}:${Account}:managed-instance/${InstanceId}`; `document` = `arn:${Partition}:ssm:${Region}:${Account}:document/${DocumentName}`; `session` = `arn:${Partition}:ssm:${Region}:${Account}:session/${SessionId}`.
Calls made by the Session Manager plugin, not by the app, with the caller's credentials **(that the plugin uses the profile credentials is not verified, spike S1)**: `ssmmessages:OpenDataChannel` (resource `session*`, same two tag keys, SAR-MSG) and `ssm:ResumeSession` (resource `session*`, SAR-SSM). AWS's own sample policies grant both together with `TerminateSession` (EX, examples 2 to 4). They are in the policy files so a dropped connection can resume, and are marked plugin-called below.

## 2. `StartSession` request (API-Start)
| Field | Type and limit (API-Start) | What SpiceConex sends |
|---|---|---|
| `Target` | string, 1 to 400, required | The node ID, validated before the call with `^(i-\w{8}\|i-\w{17}\|mi-\w{17})$` (docs/10 section 6). Never a name or a tag |
| `DocumentName` | string, `^[a-zA-Z0-9_\-.:/]{3,128}$`, optional. If omitted a shell is launched | Shell: field **omitted**. Tunnel: one of the two constants in section 3. No other name is accepted by the adapter |
| `Parameters` | map string to list of strings. Key 1 to 255, list value length 1 to 65535 | Omitted (not an empty map) for a shell. For a tunnel the map from section 3 with every value as a decimal or text string in a one-element list |
| `Reason` | string, `^.{1,256}$`, optional | `SpiceConex <version>; <user text>` cut to 256 characters, never empty. The text has no control characters (validated upstream, docs/10 section 6). The pattern `.` does not match a line break by itself, so a newline is rejected upstream **(regex dot semantics for newlines not verified)** |
`Reason` appears in the CloudWatch Events event of the session (API-Start). The prefix lets an operator find sessions started by the app.
Response (API-Start): `SessionId` (1 to 96), `StreamUrl`, `TokenValue` (0 to 300). `StreamUrl` and `TokenValue` are secrets. The adapter builds the plugin payload as the JSON object with exactly the keys `SessionId`, `StreamUrl`, `TokenValue`, wraps it in `Secret<String>` (`StartedSession.response`) and returns `session_id` separately. Debug output of `StartedSession` shows only `session_id` (already so in `core::ports`). A response with an empty `SessionId` or a missing `StreamUrl` or `TokenValue` is `Internal`, not recoverable, and the adapter makes no `TerminateSession` call because no valid session ID exists. The response JSON is never logged, never audited, never put in an error. The env variable name and the plugin argument order are not AWS API facts and belong to ADR-0005 and `docs/09` section 3 (from the plugin source, not re-read here).

## 3. Tunnel documents (START)
Both documents are AWS-owned. The adapter takes them only from `TunnelSpec::document()`.
| Document | `Parameters` keys | Meaning (START) | Minimum SSM Agent on the node (START) |
|---|---|---|---|
| `AWS-StartPortForwardingSession` | `portNumber`, `localPortNumber` | `portNumber` is the remote port on the managed node, default 80 if omitted. `localPortNumber` is the local port where traffic starts | 2.3.672.0 |
| `AWS-StartPortForwardingSessionToRemoteHost` | `host`, `portNumber`, `localPortNumber` | `host` is the host name or IP address of the remote host. `portNumber` is the port on that host as the page words it for the remote-host variant (the sentence is cut in the page, so that reading is **not verified**). The remote host need not be managed by Systems Manager. Name resolution and connectivity from the node still apply | 3.1.1374.0 |
Rules for the app:
1. Always send `portNumber` and `localPortNumber` explicitly. Never rely on the default 80.
2. `localPortNumber` is never 0. The app picks an Auto port itself with `PortProbe` and sends the number. What the document does with `0` or an omitted local port is **not verified**, so the app avoids it.
3. All values are strings in a one-element list, for example `{"host":["db.example.com"],"portNumber":["5432"],"localPortNumber":["15432"]}`. Matches `TunnelSpec::start_params` (tests `node_port_document_params`, `remote_host_document_params`).
4. `host` is user input. It is validated (1 to 253 characters, no whitespace or control characters) and is not interpreted by the app. A host that is syntactically valid but unreachable surfaces only as plugin or agent behaviour, not as an API error **(not verified)**.
5. Agent minimums are compared with `PingStatus`-side data from `DescribeInstanceInformation` (`AgentVersion`) in fleet readiness. A node below the minimum gets a warning, not a block, because a lower agent may still be reported without the version string being reliable **(behaviour on an older agent not verified)**.
6. Port forwarding sessions are not logged by Session Manager (START, SSH section, same page). The app audit record is the local evidence. CloudTrail records the `StartSession` call.

## 4. `TerminateSession` (API-Term)
Request: `SessionId`, string 1 to 96, required. The adapter checks length and that the value is the ID returned by the app's own `StartSession` (registry membership, done by the service) before calling. Response: `SessionId`. Documented error: `InternalServerError` (500) plus the common errors. Semantics: ends the session permanently and closes the data connection, and a terminated session cannot be resumed. What the call returns for an unknown or already ended session is **not verified**, so the service treats any error as "terminate not confirmed" (docs/10 section 7).

## 5. Single attempt, timeouts, client
- Both calls use a **separate SDK client** from the M2 read client. Retry: `RetryConfig::standard().with_max_attempts(1)` (equivalent to `RetryConfig::disabled()`; the constructor name is **not verified** and is settled at compile time). Reads keep 3 attempts.
- Timeouts as the read client: operation 20 s, attempt 10 s, connect 5 s. `StartSession` needs no longer budget because the remaining work happens in the plugin.
- No retry at any layer: not in the SDK, not in the adapter, not in the service. A credential refresh retry (ADR-0004) applies only to **resolving** credentials before the call. It never re-sends `StartSession` or `TerminateSession` after the call was dispatched.
- Ambiguous outcome for `StartSession` (timeout, dispatch error after send): a session may exist on AWS with no known ID. The adapter returns `Network`. The service audits `failure` with `error_kind=Network` and tells the user that a session may remain open and can be found through the `Reason` prefix in CloudTrail or the Session Manager console. `ssm:DescribeSessions` would find it, but it is not in the M3 policy (Optional in docs/11 section 7.2).
- Context scope: the client is built from the `Scope` credentials and region, as in `describe_*`. The service checks the context generation after the call returns and calls `TerminateSession` if stale (spec sessions 1.4). That check lives in the service, not in the adapter.

## 6. Error mapping to `AppError`
Reuses `crates/aws/src/errors.rs::map_sdk_error`. The adapter adds the operation's IAM action for `AccessDenied` (`action=ssm:StartSession` or `action=ssm:TerminateSession`). Error code strings are from API-Start, API-Term and SDK conventions, and are exercised with recorded or synthetic responses only. All text goes through `core::redact` in the `AppError` constructors.
| Condition | Source | `ErrorKind` | `user_message` (fixed) | `recoverable` | Notes |
|---|---|---|---|---|---|
| `TargetNotConnected` (400) | API-Start. Also returned for a node in another account or Region | `Validation` | "The node is not connected to Session Manager" | yes | `detail_redacted` starts with `code=TargetNotConnected`. No new `ErrorKind` is proposed, the UI shows the message and the fleet readiness cause |
| `InvalidDocument` (400) | API-Start | `Unsupported` | "The session document is not available in this account or Region" | yes | Both tunnel documents are AWS-owned, so this means a partition or Region without them, or an IAM-hidden document **(which of these is not verified)** |
| `AccessDenied`, `AccessDeniedException`, `UnauthorizedOperation` | common errors, EX ("`AccessDeniedException`" on resume or end) | `AccessDenied` | "Access denied" | yes | `action=<ssm:StartSession or ssm:TerminateSession>`, then the redacted service message. The message may name the resource ARN. The service shows it so the user sees the missing tag or document statement |
| `ExpiredToken`, `ExpiredTokenException`, `InvalidClientTokenId`, `UnrecognizedClientException` | SDK conventions | `CredentialError` | as M2 | yes | Service refreshes credentials once **before** a new user-initiated attempt. `StartSession` is not re-sent automatically |
| `Throttling`, `ThrottlingException`, `RequestLimitExceeded`, `TooManyRequestsException` | SDK conventions | `Throttled` | "Request throttled" | yes | After one attempt only. No hidden retry |
| `InternalServerError` (500) | API-Start, API-Term | `Internal` | "AWS reported an internal error" | yes | For `TerminateSession` the service reports "terminate not confirmed" and still kills the local process |
| Dispatch failure, timeout, response error | SDK | `Network` | "Network error" | yes | Ambiguous outcome rule in section 5 |
| Response without usable `SessionId`, `StreamUrl` or `TokenValue` | API-Start shape | `Internal` | "Unexpected response from AWS" | no | No `TerminateSession` possible |
| Any other service error | | `Internal` | "AWS returned an error" | yes | Redacted service message in `detail_redacted` |
Not mapped here, produced elsewhere: `PortBusy`, `LaunchFailed` (spawn failure, then service calls `TerminateSession`), `AuditUnavailable`, `ReadOnlyContext`, `ConfirmationInvalid`, `ContextInvalidated`.
Canary rule: a test feeds a synthetic error whose message contains an access-key-shaped string, a `TokenValue`-shaped string and `StreamUrl` and asserts none is in `user_message` or `detail_redacted`. Another asserts that `format!("{:?}", StartedSession)` has none of them.

## 7. Policy files and set equality
| Action | Called by | Contract section | `sessions-least-privilege.json` | `tunnels-least-privilege.json` | `mvp-least-privilege.json` |
|---|---|---|---|---|---|
| `ssm:StartSession` | app (SDK) | 2 | yes | yes | yes |
| `ssm:TerminateSession` | app (SDK) | 4 | yes | yes | yes |
| `ssm:ResumeSession` | plugin | 1 | yes | yes | yes |
| `ssmmessages:OpenDataChannel` | plugin | 1 | yes | yes | yes |
Set equality, checked on 2026-12-04 by parsing the files: the actions of each new file are exactly {`ssm:StartSession`, `ssm:TerminateSession`, `ssm:ResumeSession`, `ssmmessages:OpenDataChannel`}, which is the app-called set (2) plus the plugin-called set (2). The union of both new files with the two fleet actions of `ReadFleet` (`ssm:DescribeInstanceInformation`, `ec2:DescribeInstances`) equals the action set of `mvp-least-privilege.json` (empty difference). The app-called set of the code equals the SDK methods `start_session` and `terminate_session` in `crates/aws` once layer b adds them.
Differences from `mvp-least-privilege.json` and docs/11 section 9:
| Item | MVP baseline | New files | Reason |
|---|---|---|---|
| Fleet read | `ReadFleet` included | not included | Each capability file lists only its own actions. Attach `mvp-least-privilege.json`, or these two plus the fleet statement |
| Shell and tunnel documents | one statement lists the shell document and both tunnel documents | split: shell document only in sessions, two tunnel documents only in tunnels | A principal with only the tunnels file cannot start a shell, because the shell goes through the shell document (that omitting the document ARN denies a default shell is **not verified**, docs/11 section 10 item 3) |
| Session resource ARN | `arn:aws:ssm:*:*:session/*` (as AWS's samples) | `arn:aws:ssm:REGION:ACCOUNT_ID:session/*` | Tightening. SAR gives the same ARN shape, so it is valid. It has not been tested against a real session, so it goes on the owner's sandbox checklist. If the sandbox test fails, revert to `*:*` as in EX |
| Tunnel document ARNs | `arn:aws:ssm:*:*:document/AWS-...` | same | Follows the pattern AWS documents for `AWS-StartSSHSession` (docs/11 section 9). Whether the account segment of an AWS-owned document is empty in the request is **not verified**, and that IAM `*` also matches an empty segment is assumed |
The tag condition is the customer's choice (`ssm:resourceTag/TAG_KEY`). SAR lists `ssm:resourceTag/${TagKey}` for `instance` and both `${TagKey}` and `tag-key` for `managed-instance`, so one key works for both resources. `ssm:AccessRequestId` (new in SAR since docs/11 was written) and `ssm:SessionDocumentAccessCheck` are not used. The latter would enforce that the caller may read the default Session Manager preferences document (SAR description). It is optional hardening, **not verified** for effect with the plugin, and left out of M3.
Not in scope and not granted: `ssm:SendCommand` (QS shows it in some variants, docs/11 section 10 item 1, still unverified), `kms:GenerateDataKey` (only if the account's Session Manager preferences use KMS), `ssm:DescribeSessions`, `ssm:GetConnectionStatus`.
JSON validity: both files parse with `ConvertFrom-Json`. Not done: IAM Access Analyzer `ValidatePolicy` and a sandbox run (need credentials). Both stay on the manual checklist (MVP criterion 13).

## 8. Hand-offs (not done by this agent)
1. rust-backend: add `start_session` and `terminate_session` to `crates/aws/src/sdk.rs` with the no-retry client, and extend `ACTIONS_USED` and `OPERATIONS` for them.
2. rust-backend or quality: `scripts/policy-matches-code.test.mjs` currently asserts that no session call exists in `crates/aws`, and compares only `ReadFleet`. Change it to read the new files: derived actions of `start_session` and `terminate_session` must equal the app-called set, and each new policy file must contain the app-called set plus the plugin-called set (section 7). I did not edit `scripts/` (outside my paths).
3. security-reviewer: review the two new policy files (policy changes go to review).
4. Owner manual checklist (`docs/release/`): sandbox test of both policies including the narrowed session ARN, `TargetNotConnected` text, whether `TerminateSession` on an ended session errors, and the real plugin readiness line (S4).

## 9. Not verified (open)
1. Which StartSession resource types SAR marks as required (rendering lost the marker).
2. `RetryConfig::disabled()` versus `standard().with_max_attempts(1)` naming in the pinned SDK.
3. Meaning of an omitted or zero `localPortNumber`, and the exact `portNumber` wording for the remote-host document.
4. Behaviour of an unreachable `host` and of an agent below the minimum version.
5. `TerminateSession` on an unknown or already ended session.
6. Whether the plugin uses the profile credentials for `ResumeSession` and `OpenDataChannel` (S1), and whether `OpenDataChannel` needs the session ARN narrowed to Region and account.
7. Empty account segment of AWS-owned document ARNs, and behaviour when the shell document ARN is missing from the policy.
8. How `.` in the `Reason` pattern treats newlines.
9. Error code strings for throttling and expired tokens (SDK convention, not on the API pages).
10. The plugin argument order and env variable name (docs/09 section 3, from plugin source).
