# AWS authentication and security model

Status: proposed, 2026-12-03. Decisions: ADR-0004, 0005, 0007, 0008, 0009, 0010. Architecture: `10-architecture.md`. AWS facts were read from the official pages cited in section 7 on 2026-12-03. Where a fact was not confirmed, it is marked **(not verified)** and listed in section 10. No AWS call was made and no credential was used to produce this document.

## 1. Security goals and main threats

| Threat | Control (section) |
|---|---|
| Acting in the wrong account, role or region | Explicit `Context`, identity verified before use, backend renders the confirmation (4, 5) |
| Credential theft from the app | Credentials from the AWS CLI, in memory only, never in the UI, logs, argv or files (2, 3, 8) |
| Compromised UI content (hostile instance names, tags, error text, terminal output) | UI untrusted, fixed command list, text-only rendering, CSP (3) |
| Accidental or malicious impact on many nodes | Operation classes, read-only default, plan and confirm, concurrency and error limits (5, 6) |
| Over-broad IAM | Published least-privilege policies, tag-scoped and owner-scoped (7, 9) |
| No evidence of what happened | Local hash-chained audit plus CloudTrail correlation (8) |
| Secret leakage through logs and errors | Allow-listed fields, one redaction function, canary tests (8) |
| Supply chain and binary substitution | Pinned deps, `cargo deny`, no install scripts, absolute plugin path, signed releases (3) |

Out of the threat model: an attacker who already controls the user's operating system account or the machine's memory. The app reduces exposure (short-lived credentials, zeroising) but does not claim protection against that attacker.

## 2. Authentication and credentials

Rules, with ADR-0004 as the mechanism:

1. **Existing mechanisms only.** The user selects an AWS CLI named profile. Supported: IAM Identity Center (`sso-session`), role profiles (`role_arn` with `source_profile` or credential source), `credential_process`, and static-key profiles already in the user's files. Env-var credentials without a profile are not supported in the MVP.
2. **Temporary credentials preferred.** The app resolves credentials with `aws configure export-credentials --profile <p> --format process`. For static-key profiles it shows a warning "long-lived keys" in the context bar. Documentation recommends Identity Center.
3. **No embedded credentials, no key entry.** The app has no field to type or paste keys. It never writes `~/.aws/credentials`. It writes `~/.aws/config` (or the file `AWS_CONFIG_FILE` names) only in **Create config file**, an explicit user action (ADR-0019): it copies the file to a `.spiceconex-backup-<UTC timestamp>` backup first, then writes inline IAM Identity Center profiles only through `aws configure set` with argument vectors, never by editing the file, and never deletes a profile. The Organizations account is reached by `aws sso login` and `export-credentials` like any profile; no access key is typed, read from the environment or stored. It does not read the CLI's SSO token cache.
4. **AssumeRole is configuration, not a feature.** Role chaining happens in the profile and is executed by the CLI. The app shows the resulting principal ARN. There is no free-form "enter a role ARN" dialog (rejected in ADR-0003). The base principal needs `sts:AssumeRole` on the target role through its own policies (section 7).
5. **In memory, zeroised.** `AccessKeyId`, `SecretAccessKey`, `SessionToken` live in a `Secret` type held by `auth`. Refresh when under 5 minutes remain. Dropped on context change and on exit. Not serialised, not printed.
6. **Child process hygiene (CLI helpers).** Argument vectors only, 30 s timeout for `export-credentials`, no TTY, cleared environment with an allow-list (`PATH`, home directory variable, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`, `AWS_CA_BUNDLE`, proxy variables, and the Windows system variables the CLI needs). The CLI's stdout is read through a pipe and never written to a file. Its stderr is redacted before use. `--debug` is never passed.
7. **The app's own environment stays clean.** The backend never calls `set_var` for `AWS_*` credentials, so children cannot inherit them by accident.
8. **Sign-in.** `aws sso login --profile <p>` runs as a child. Its output is not parsed. Cancel kills it. Optional `--use-device-code`.
9. **Identity verification.** After resolution the app calls `sts:GetCallerIdentity` (no IAM permission required, section 7). Account ID and principal ARN come from this response, not from the profile file.
10. **Plugin child.** Gets the `StartSession` response in an environment variable (the token is not in argv), plus the minimal allow-listed variables. It is started from an absolute path (setting, else resolved from `PATH` excluding the current directory). The path and version are shown in preflight. Whether the plugin needs the profile's credentials to resume a dropped connection is **(not verified)**, spike S1.

## 3. Trust boundaries and hardening

- **UI is untrusted** (ADR-0007). Fixed command list, backend validation, no credential or token type reaches serialisable code, text-only rendering of AWS-supplied strings, strict CSP, no remote content, no shell, filesystem or HTTP plugin for the webview.
- **Processes.** Spawned only by `exec` from a closed set of programs: `aws`, the plugin. Never `cmd.exe`, `powershell`, `sh -c`, or any string concatenated command line.
- **Least privilege at runtime.** The app runs as the user. It requests no elevation. Local ports below 1024 produce a warning, not an elevation request.
- **Files.** Settings, audit and logs are owner-only. The app reads AWS config files and does not modify them.
- **Dependencies and releases.** `cargo deny` and `cargo audit` in CI, `npm ci --ignore-scripts`, pinned toolchains, signed installers, checksums, SBOM and provenance (from `07-mvp.md`). No telemetry. No code download at runtime.
- **Terminal output** is untrusted data. It is never parsed for decisions and never logged. A remote shell can emit escape sequences, so xterm.js is configured with its link and clipboard-write features disabled by default, enabled only by explicit setting **(xterm.js option names not verified)**.

## 4. Context and account safety

> Owner decision (2026-12-16): the principal ARN is no longer shown permanently in the context bar. Profile, account and region stay always visible. The principal is the hover text of the account value, is shown in Help > Diagnostics with a copy button, and stays in every confirmation dialog.

- One `Context` object (ADR-0008): profile, region, partition, account ID, principal ARN, generation, production flag, read-only flag.
- The context bar is always visible and shows the full account ID (copyable). Production contexts get a persistent coloured banner and a text label "PRODUCTION" (colour is never the only signal).
- Every action takes the context by value. A switch cancels in-flight reads, clears fleet data and selection, and discards late results.
- Region is required, validated, and displayed in every dialog. No implicit default region from environment variables when the profile has none: the user must choose.
- Production and read-only markers come from user patterns on profile name and account ID, stored in `settings.toml`. No pattern is built in. An empty pattern list shows a one-time notice that nothing is marked production.
- Account change on credential refresh invalidates the context (ADR-0008).

## 5. Operation classes, read-only default, production safeguards

Classes and gates are defined in ADR-0009. Summary of how they apply:

| Class | MVP operations | Gate | Audit |
|---|---|---|---|
| Inspect | `GetCallerIdentity`, `DescribeInstanceInformation`, `DescribeInstances` | none | context change only |
| Access | `StartSession` (shell, port forwarding), `TerminateSession` | user action; confirmation if production or more than 3 nodes; refused if read-only context | intent before call (fail closed), outcome after |
| Execute (post-MVP) | `SendCommand`, `StartAutomationExecution`, `CancelCommand`, `StopAutomationExecution` | execution mode, plan, typed confirmation | as above, plus plan hash |

Read-only default: the MVP contains no Execute operation. Access operations are explicit user actions on named targets. A `read_only` context pattern disables Access and Execute entirely.

Production confirmation for Access (MVP): a dialog rendered from the backend `Context`. It shows account ID, account-pattern name that matched, principal ARN, region, targets (name and ID), operation (shell session or tunnel with ports), and, for a tunnel, the remote host. It shows PRODUCTION in text, starts with focus on Cancel, and opens nothing until the user presses Confirm. Escape and Cancel never confirm. No typed text is asked for (ADR-0013, which replaced the typed last 4 digits of the account ID on 2026-12-09). Sign-in proves who the user is, not that they meant this account or region: that residual risk is accepted in ADR-0013. Non-production contexts with more than 3 nodes use a button-only confirmation naming the count.

Session reason: sent as `Reason` (1 to 256 characters per the `StartSession` API). The app prefixes `SpiceConex <version>; ` so the call is recognisable in CloudTrail, then the user's text, truncated to 256. CloudTrail records session API calls made through the SDK (section 7).

Shell sessions are arbitrary command execution on the node. They are treated as Access, not Inspect, and the documentation says so. Session Manager can log shell sessions to S3 or CloudWatch Logs by account preference, but not port forwarding or SSH sessions (verified, section 7). The app audit log records tunnels because nothing else on AWS does beyond CloudTrail.

## 6. Impactful operations: confirmation design (post-MVP: Run Command F11, Automation)

> **Automation (M20):** ADR-0018 applies the ADR-0014 flow to Automation: one Execute button, no typed text, the shared execute mode, a repeat with the same `ClientToken` only after a network error, Mode Auto only, no `TargetLocations`. The Automation rows below stand except where ADR-0018 decision 5 names them.

Applies to `SendCommand`, `StartAutomationExecution`, `CancelCommand`, `StopAutomationExecution`. The flow is plan, confirm, execute, monitor, cancel (ADR-0009). The backend holds the request. The UI gets a display model and can only return a `plan_id` plus a confirmation.

### 6.1 Preconditions

1. The context is not read-only.
2. **Execution mode** is on for this context. It is off at every app start and after any context change. It auto-expires after 15 minutes (5 in production) and shows a countdown. Turning it on writes an audit record.
3. Credentials are valid and the account matches the context (re-verified at plan time and at execute time).

### 6.2 What the confirmation screen must show

All values come from the stored plan.

| Item | Content | Source |
|---|---|---|
| Account | Full account ID, and the matching marker name | `Context` |
| Role | Principal ARN of the caller. For Automation, also the role the runbook will assume if the runbook declares one (shown in red if it differs from the caller) | `GetCallerIdentity`; runbook parameters |
| Region | Region code | `Context` |
| Document | Name, owner (AWS or account), resolved **numeric** version, and content hash. `$LATEST` and `$DEFAULT` are resolved to a number at plan time and the number is sent, so the previewed document is the executed document | `DescribeDocument` or `GetDocument` |
| Parameters | Every name and value, in full. Long values are shown in a scrollable box, never truncated silently | user input |
| Command text | For `AWS-RunShellScript` and `AWS-RunPowerShellScript`, the full script in a monospace box | user input |
| Exact targets | Instance IDs with name, platform, ping status, tags. The count is stated twice (heading and button) | resolved |
| Target preview | The resolved set before sending, with the excluded ones and why (not managed, offline, platform mismatch). Targets given as tags are resolved to IDs now and sent as `InstanceIds`, so preview and execution match | `DescribeInstanceInformation` |
| Expected effect | Class badge (section 6.4), the document's own description, and a plain sentence: "Runs arbitrary commands as root or SYSTEM on N nodes" or "Runs runbook X, which can <description from document>" | document metadata |
| Concurrency and error thresholds | `MaxConcurrency` and `MaxErrors`, shown as the absolute numbers they imply, with the rule "stops sending to further nodes after the Nth error" | plan |
| Timeout | `TimeoutSeconds` labelled "delivery timeout: the command does not start if not delivered within this time" (as the API defines it) | plan |
| Output | Where output goes (API returns a limited prefix, S3 or CloudWatch if configured) and a notice if neither is set | plan |
| Cancel path | Text: "Cancel is a request. AWS gives no guarantee that the command or process stops." | fixed text |

### 6.3 Limits and defaults

| Setting | Default | Rule |
|---|---|---|
| Targets | explicit IDs, at most 50 per request (API maximum for `InstanceIds`) | More than 50 or tag-based: the plan uses `Targets` (tag key and values, at most 5 targets entries), cannot guarantee the exact set at send time, and shows "set resolved by AWS when sent; may differ from preview". Requires the stronger confirmation below |
| `MaxConcurrency` | 5 | API default is 50. Production ceiling 10 unless the user types `UNLIMITED`. Percentages allowed and shown as computed numbers |
| `MaxErrors` | 0 (stop after the first error beyond 0, which is the API default) | User may raise. Never defaults to 100% |
| `TimeoutSeconds` | 600 | API range 30 to 2,592,000 |
| `Comment` | `spiceconex:<8-char plan id>` | API maximum 100 characters. Used to find the command after an ambiguous failure |
| Automation `Mode` | `Auto` only | `Interactive` refused in the first release |
| Automation `TargetLocations` | not used | Multi-account and multi-region automation is not offered |
| Automation `ClientToken` | new UUID per plan | The API defines it as an idempotency token. A retry after a network failure reuses it |

> **Superseded by ADR-0014 (owner decision D2, 2026-12-09).** The confirmation-strength table below is no longer in force: the Execute class has no typed text and no separate dialog. The plan review screen with one Execute button replaces it. Overrides that needed typed text (concurrency above the production ceiling, tag-resolved sets, more than 50 targets) are not offered in M8. The table is kept as a record.

Confirmation strength (superseded by ADR-0014, see the note above):

| Situation | Required |
|---|---|
| Non-production, at most 5 targets, document class `ArbitraryCode` | Review screen and a button labelled with action and count |
| Non-production, more than 5 targets, or class `Mutating` or `Unknown` | Type the number of targets |
| Production context | Type the full 12-digit account ID |
| Tag-resolved set, more than 50 targets, or concurrency above ceiling | Type the account ID and the word `EXECUTE` |

Plans expire after 5 minutes. The backend re-resolves targets just before sending. If the set differs from the plan, the plan is voided and the user is shown a new one.

### 6.4 Destructive and unknown effects

Effect class of a document, used for warning text and confirmation strength:

| Class | Definition | Warning |
|---|---|---|
| `ReadOnly` | Document is in a maintained allow-list shipped with the app and reviewed in code review | Informational badge |
| `ArbitraryCode` | `AWS-RunShellScript`, `AWS-RunPowerShellScript` and custom documents whose steps run user-supplied commands | "Can change or delete anything on the node" |
| `Mutating` | Documents the allow-list marks as changing state | Red banner naming the change |
| `Unknown` (default) | Anything not classified | Treated like `Mutating`: "Effect cannot be determined. Treat as destructive." |

The app does not guess from document names. The allow-list is data in the repository and changes with review. Known limitation: AWS-owned document contents and behaviour can change, so the classification is advisory and the content hash and version are shown so the user can inspect what runs.

### 6.5 Execution, monitoring, cancellation

- **Execute.** The audit record `execute_confirmed` is written first (fail closed). Then one API call. `SendCommand` uses a single attempt. On a network error or timeout the outcome is **ambiguous**: the app does not retry. It reports "outcome unknown" and offers "search for command" using the `Comment` marker through `ListCommands`. Automation retries once with the same `ClientToken`.
- **Monitor.** Command: poll `ListCommandInvocations` by `CommandId` (one call for all targets, `Details` false; 1 to 50 results per page per the API), 3 seconds growing to 15 seconds, never faster than one call per 3 seconds per command. Per-node output is fetched with `GetCommandInvocation` only when the user opens a node. Automation: `GetAutomationExecution` and, for steps, `DescribeAutomationStepExecutions` **(parameters and statuses not verified)**. Status strings from AWS are displayed verbatim. Which statuses are terminal is read from the API reference at implementation **(not verified)**. A displayed call counter shows API use.
- **Local timeout is not a remote timeout.** If the app stops polling, the UI says "monitoring stopped", never "command timed out". The app never cancels automatically.
- **Output limits.** `GetCommandInvocation` returns only the first 24,000 characters of stdout (verified). The UI shows a truncation notice and, if S3 or CloudWatch output was configured, the link or location. Output text is not stored in the audit log.
- **Cancel.** `CancelCommand` with `CommandId` and optional `InstanceIds` (verified request shape). The UI state is "cancel requested" until AWS reports a terminal state. Text states there is no guarantee. Automation: `StopAutomationExecution` with `Type` `Cancel` (the API default). `Complete` is not offered **(semantics not verified)**.
- **Audit.** `plan_created` (plan hash, document, version, target IDs, parameter names, SHA-256 of canonical parameters), `execute_confirmed`, `command_sent` (command or execution ID), `cancel_requested`, `execution_finished` (terminal status as reported). Parameter values and script text are not stored locally. They are in the request, which CloudTrail records as an API call (what CloudTrail stores for request parameters of these calls is **(not verified)**).

## 7. AWS capabilities and IAM actions

Source key for the table: **SAR-SSM** = https://docs.aws.amazon.com/service-authorization/latest/reference/list_awssystemsmanager.html ; **SAR-EC2** = https://docs.aws.amazon.com/service-authorization/latest/reference/list_amazonec2.html ; **SAR-STS** = https://docs.aws.amazon.com/service-authorization/latest/reference/list_awssecuritytokenservice.html ; **SAR-MSG** = https://docs.aws.amazon.com/service-authorization/latest/reference/list_amazonmessagegatewayservice.html (service prefix `ssmmessages`) ; **API-x** = `https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_x.html` ; **QS** = https://docs.aws.amazon.com/systems-manager/latest/userguide/getting-started-restrict-access-quickstart.html ; **EX** = https://docs.aws.amazon.com/systems-manager/latest/userguide/getting-started-restrict-access-examples.html ; **SSH** = https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-getting-started-enable-ssh-connections.html ; **START** = https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html.

Resource ARN formats are those listed in SAR-SSM, SAR-EC2 and SAR-MSG. `ssm:resourceTag/<key>` is the SAR condition key for tag-based scoping (SAR-SSM, listed under `StartSession` for `instance` and `managed-instance`).

### 7.1 MVP

| Capability | API called | IAM action | Resource (SAR) | Useful condition keys (SAR) | Needed because | Sources |
|---|---|---|---|---|---|---|
| Verify identity | `sts:GetCallerIdentity` | `sts:GetCallerIdentity`. **No permission required**, and it cannot be denied by IAM policy | n/a | n/a | Context account, ARN | API reference https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html ; SAR-STS |
| Fleet (managed nodes) | `ssm:DescribeInstanceInformation` | `ssm:DescribeInstanceInformation` | none listed, so `*` | none | Node list, ping status, agent version, `mi-` nodes | SAR-SSM; QS (EC2-console variant lists it with `Resource: *`) |
| Fleet (EC2 details) | `ec2:DescribeInstances` | `ec2:DescribeInstances` | none listed, so `*` | none | Name, state, IP, tags, unmanaged instances | SAR-EC2; QS (Session Manager variant lists it with `Resource: *`) |
| Start shell session | `ssm:StartSession` | `ssm:StartSession` | `arn:aws:ec2:<region>:<acct>:instance/<id>` or `arn:aws:ssm:<region>:<acct>:managed-instance/<mi-id>`, and the document `arn:aws:ssm:<region>:<acct>:document/SSM-SessionManagerRunShell` | `ssm:resourceTag/<TagKey>`, `aws:ResourceTag/<TagKey>`, `ssm:SessionDocumentAccessCheck` (document) | Interactive session | SAR-SSM; QS; EX (examples 2 and 3); API-StartSession |
| Port forwarding | `ssm:StartSession` with `DocumentName` and `Parameters` | `ssm:StartSession` | instance or managed-instance as above, and documents `arn:aws:ssm:*:*:document/AWS-StartPortForwardingSession` and `.../AWS-StartPortForwardingSessionToRemoteHost` | as above | Tunnels | SAR-SSM; START (document names and parameters); SSH (shows the same `arn:aws:ssm:*:*:document/<AWS-document>` ARN pattern for `AWS-StartSSHSession`) |
| Data channel | plugin opens WebSocket | `ssmmessages:OpenDataChannel` | `arn:aws:ssm:<region>:<acct>:session/<session-id>` | `ssm:resourceTag/aws:ssmmessages:session-id`, `ssm:resourceTag/aws:ssmmessages:target-id` | Session traffic | SAR-MSG; QS; EX |
| Resume session | plugin reconnects | `ssm:ResumeSession` | session ARN | same two tag keys | Reconnect after a dropped connection | QS; EX; SAR-SSM (listed as a Write action) |
| Terminate session | `ssm:TerminateSession` | `ssm:TerminateSession` | session ARN | `ssm:resourceTag/aws:ssmmessages:session-id` (value `${aws:userid}` to limit to own sessions), `...:target-id` | Stop control | SAR-SSM; QS; EX (examples 3 and 4); API-TerminateSession |
| Session data encryption (only if account preference uses a KMS key) | n/a | `kms:GenerateDataKey` | the key ARN | n/a | Required by the AWS sample policies when KMS encryption is enabled | QS |

Per-capability detail for sessions and tunnels (request fields, documents, error mapping, set equality): `docs/aws/m3-start-terminate-session.md`. Policy files: `policies/sessions-least-privilege.json` and `policies/tunnels-least-privilege.json`. Read on 2026-12-04: SAR also lists `task` and `ssm:AccessRequestId` for `StartSession`; agent minimums are 2.3.672.0 (port forwarding) and 3.1.1374.0 (remote host).

Notes verified in the sources:
- Document and instance resources must be in separate statements when a tag condition is used, because the tag key is not present for the document resource (pattern in EX examples 2 and 3).
- Session ID prefix and `aws:userid`: for role sessions (including Identity Center) the prefix is the role session name. The tag `aws:ssmmessages:session-id` holds the caller's user ID and matches `${aws:userid}` (EX, Example 4).
- QS shows `ssm:SendCommand` in the EC2-console and CLI variants. The MVP does not call `SendCommand`, so the MVP policy omits it. Whether the CLI path needs it is not explained in the page **(not verified; confirm in the sandbox test)**.

### 7.2 Optional or post-MVP

| Capability | IAM action | Resource (SAR) | Conditions (SAR) | Status | Sources |
|---|---|---|---|---|---|
| Connection status (F13 diagnostics) | `ssm:GetConnectionStatus` | `instance`, `managed-instance` | `aws:ResourceTag/<k>`, `ssm:resourceTag/<k>` | Post-MVP | SAR-SSM; QS |
| Own-session listing, orphan cleanup | `ssm:DescribeSessions` | none listed, so `*` | none | Optional | SAR-SSM; QS |
| Node properties (alternative fleet source) | `ssm:DescribeInstanceProperties` | none listed | none | Not used | SAR-SSM; QS |
| Run Command send | `ssm:SendCommand` | `document` (required), `instance`, `managed-instance`, `bucket` (S3 output) | `ssm:DocumentType`, `ssm:DocumentCategories`, `ssm:resourceTag/<k>`, `aws:ResourceTag/<k>` | F11 | SAR-SSM; API-SendCommand |
| Run Command cancel | `ssm:CancelCommand` | none listed | none | F11 | SAR-SSM; API-CancelCommand |
| Run Command list and status | `ssm:ListCommands`, `ssm:ListCommandInvocations` | none listed | none | F11 | SAR-SSM; API-ListCommandInvocations |
| Run Command output | `ssm:GetCommandInvocation` | none listed | none | F11 | SAR-SSM; API-GetCommandInvocation |
| Document discovery | `ssm:ListDocuments`, `ssm:DescribeDocument`, `ssm:GetDocument`, `ssm:ListDocumentVersions` | `document` for the last three (`ssm:ListDocuments` none listed) | `ssm:DocumentType`, `ssm:DocumentCategories`, tags | F11 | SAR-SSM; EX (Example 1 shows `ssm:GetDocument` and `ssm:ListDocuments` scoped to a document ARN) |
| Automation start | `ssm:StartAutomationExecution` (plus `ssm:AddTagsToResource` when tags are sent, as SAR lists it as a dependent action) | `automation-definition`, `automation-execution` (required), `document` (required) | `ssm:DocumentVersion`, `ssm:DocumentType`, `aws:RequestTag/<k>`, `aws:TagKeys`, `ssm:resourceTag/tag-key` | After F11 | SAR-SSM; API-StartAutomationExecution |
| Automation status | `ssm:GetAutomationExecution`, `ssm:DescribeAutomationExecutions`, `ssm:DescribeAutomationStepExecutions` | `automation-execution` for `GetAutomationExecution` and `DescribeAutomationStepExecutions`; none listed for `DescribeAutomationExecutions` | `aws:ResourceTag/<k>`, `ssm:resourceTag/tag-key` | After F11 | SAR-SSM |
| Automation stop | `ssm:StopAutomationExecution` | `automation-execution` | `aws:ResourceTag/<k>` | After F11 | SAR-SSM; API-StopAutomationExecution |
| Pass a role to Automation | `iam:PassRole` with condition `iam:PassedToService = ssm.amazonaws.com` (SAR-SSM lists it as a dependent action of `StartAutomationExecution` and `SendCommand`) | the role ARN | `iam:PassedToService` | After F11 | SAR-SSM |

### 7.3 Not governed by the app's policy

| Item | Who needs what | Note |
|---|---|---|
| Role chaining | The base principal needs `sts:AssumeRole` on the target role, and the role's trust policy must allow it | Action exists in SAR-STS. Configured by the user in the profile, performed by the AWS CLI |
| IAM Identity Center credentials | Performed by the AWS CLI against the Identity Center portal using the user's sign-in | Which IAM or portal permissions apply is **(not verified)**. Identity Center permission sets are what carry the policy in section 9 |
| Node side | The managed node needs its instance profile, SSM Agent and outbound HTTPS to `ssm`, `ssmmessages` and `ec2messages` endpoints | Prerequisites in `docs/legacy/04-runel-and-connection-analysis.md`, from https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-prerequisites.html |

## 8. Logging, audit and redaction

Records, fields and files are in `10-architecture.md` section 8 and ADR-0010. Security rules:

1. **Never logged anywhere:** `AccessKeyId`, `SecretAccessKey`, `SessionToken`, `TokenValue`, `StreamUrl`, the `StartSession` response JSON, the environment of any child, terminal bytes, command text, parameter values, SSO tokens.
2. **Allow-listed fields.** Sinks accept typed structs, not arbitrary maps or format strings with raw values.
3. **One redaction function** (`core::redact`) for every free-text value. It replaces: access key ID shapes (`AKIA`/`ASIA` prefix followed by 16 uppercase alphanumerics), JSON or key-value pairs whose key is in the secret-key list (`SecretAccessKey`, `SessionToken`, `TokenValue`, `StreamUrl`, `aws_secret_access_key`, `aws_session_token`, `AWS_SSM_START_SESSION_RESPONSE`), long base64-like runs of 40 or more characters, and `Authorization` header values. Applied to stderr excerpts and SDK error text.
4. **SDK logging.** The tracing filter for SDK crates is fixed at `warn` in release builds and request or response body logging is never enabled. `RUST_LOG` is honoured only in debug builds.
5. **Canary tests** seed fake secrets of each shape and assert absence from log files, audit files, UI state, argv, and error dialogs, on all three OSes (acceptance criterion 12 in `07-mvp.md`).
6. **Audit** is fail-closed for Access and Execute (intent before call), hash-chained, owner-only, rotated by size. Its limits are stated in the UI help: it is evidence for the user and reviewers, not a tamper-proof record. CloudTrail is the authoritative AWS-side record. It captures session API calls made through the SDK (verified, https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-auditing.html).
7. **Single instance and degraded start (polish PR, from a real incident).** Two processes appending to one chain (a debug build and an installed build at the same time) break it, and a broken chain used to stop the app at start. Now: (a) an exclusive advisory lock file instance.lock in the data directory (std::fs::File::try_lock, no plugin, no new dependency) is held for the life of the process, and a second launch prints SpiceConex is already running for this user on stderr and exits. The audit sink holds its own lock udit.lock next to the audit folder, so even another process that skipped the first lock cannot append. (b) A log that fails its integrity check (broken chain, head older than the anchor, corrupt record) no longer blocks the start. The sink is *degraded*: every append and read fails closed with the redacted reason, so every Access and Execute action (sessions, tunnels, Run Command, Automation, dashboard and config writes) is refused at its intent record. Selecting a context only reads, so it proceeds and the read-only screens keep working. The UI shows a persistent banner Audit log unavailable: <reason> that cannot be dismissed, with the action **Archive audit log and start a new one**. After a confirmation that names the folder, the audit folder is renamed to udit.broken-<UTC time> (never deleted), a new chain starts whose first record is `audit_reset` (targets: the archived folder name and the redacted reason), and Access is enabled again. Writes during normal operation stay fail closed. A busy lock is not a degraded state: it is an error at start, because renaming a folder another process uses would damage its chain.
8. **Correlation.** `StartSession.Reason` carries the SpiceConex prefix. Audit records contain the session ID returned by AWS, which is the same ID shown in CloudTrail and the Session Manager console.
9. **Support bundles.** "Copy diagnostics" collects version, OS, preflight results and the redacted diagnostic log. It excludes the audit log unless the user adds it.

## 9. Least-privilege sample IAM policy for the MVP

File: `policies/mvp-least-privilege.json` (identical to the JSON below). Replace `REGION`, `ACCOUNT_ID`, `TAG_KEY` and `TAG_VALUE`. Attach to the role or Identity Center permission set the engineer uses. The tag key is chosen by the customer (for example one that marks nodes engineers may enter). It is not an AWS-defined key.

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Sid": "ReadFleet",
      "Effect": "Allow",
      "Action": [
        "ssm:DescribeInstanceInformation",
        "ec2:DescribeInstances"
      ],
      "Resource": "*"
    },
    {
      "Sid": "StartSessionOnTaggedNodes",
      "Effect": "Allow",
      "Action": "ssm:StartSession",
      "Resource": [
        "arn:aws:ec2:REGION:ACCOUNT_ID:instance/*",
        "arn:aws:ssm:REGION:ACCOUNT_ID:managed-instance/*"
      ],
      "Condition": {
        "StringLike": {
          "ssm:resourceTag/TAG_KEY": "TAG_VALUE"
        }
      }
    },
    {
      "Sid": "StartSessionDocuments",
      "Effect": "Allow",
      "Action": "ssm:StartSession",
      "Resource": [
        "arn:aws:ssm:REGION:ACCOUNT_ID:document/SSM-SessionManagerRunShell",
        "arn:aws:ssm:*:*:document/AWS-StartPortForwardingSession",
        "arn:aws:ssm:*:*:document/AWS-StartPortForwardingSessionToRemoteHost"
      ]
    },
    {
      "Sid": "OwnSessionsOnly",
      "Effect": "Allow",
      "Action": [
        "ssm:TerminateSession",
        "ssm:ResumeSession",
        "ssmmessages:OpenDataChannel"
      ],
      "Resource": "arn:aws:ssm:*:*:session/*",
      "Condition": {
        "StringEquals": {
          "ssm:resourceTag/aws:ssmmessages:session-id": "${aws:userid}"
        }
      }
    }
  ]
}
```

Design notes:
- No `ssm:SendCommand`, no Automation, no `iam:PassRole`, no wildcard `ssm:*`. The MVP cannot run documents other than the session documents listed.
- To allow shells only, drop the two port-forwarding document ARNs. To allow tunnels only, drop `SSM-SessionManagerRunShell`.
- To limit to named nodes instead of tags, list the instance ARNs and remove the condition (EX, Example 2).
- Add `kms:GenerateDataKey` on the key ARN only if the account's Session Manager preferences use KMS encryption (QS).
- The document statement uses `arn:aws:ssm:*:*:document/AWS-...` for AWS-owned documents, matching the pattern AWS documents for `AWS-StartSSHSession` (SSH). Whether the account segment of an AWS-owned document ARN is empty in the request context is **(not verified)**. The wildcard pattern follows AWS's own sample.
- SSM-SessionManagerRunShell is the default session preferences document name in the AWS samples (QS). If the account has no such document and uses the default shell, the app's default `StartSession` still names no document. Whether a policy that omits this ARN fails in that case is **(not verified)**. Include the statement.
- Validation done here: JSON syntax only (local parser). Not done: IAM Access Analyzer `ValidatePolicy` or a sandbox test (needs credentials). Both are release checklist items (acceptance criterion 13).
- A guard for read-only roles can be a separate permission-set policy with `Deny` on `ssm:StartSession`. Explicit deny wins over any allow.

Per-capability policy files (`policies/*.json`) are generated from the same table when F11 is built. Each one is reviewed against SAR and the API reference. This is the check behind MVP acceptance criterion 13.

## 10. Verification log

Read on 2026-12-03 from the official pages in section 7. "Verified" means the statement appears on that page.

| Fact | Status | Source |
|---|---|---|
| IAM action names in tables 7.1 and 7.2 exist with the listed resource types and condition keys | Verified | SAR-SSM, SAR-EC2, SAR-STS, SAR-MSG |
| `GetCallerIdentity` requires no permissions | Verified | STS API reference |
| Session ARN `arn:${Partition}:ssm:${Region}:${Account}:session/${SessionId}`; session tag keys `aws:ssmmessages:session-id` and `...:target-id` | Verified | SAR-MSG, SAR-SSM, EX |
| `ssmmessages:OpenDataChannel`, `ssm:ResumeSession`, `ssm:TerminateSession` are used together in AWS's own sample policies | Verified | QS, EX |
| Session ID prefix is the role session name for role sessions including Identity Center; `${aws:userid}` matches the session-id tag | Verified | EX |
| Document and instance resources in separate statements when tag conditions are used | Verified as the AWS sample pattern | EX |
| `StartSession` parameters `Target`, `DocumentName`, `Parameters`, `Reason`; default is a shell when no document is given | Verified | API-StartSession |
| Port-forwarding document names and parameters (`portNumber`, `localPortNumber`, `host`) | Verified | START |
| Port-forward and SSH sessions cannot be logged by Session Manager | Verified | https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-logging.html |
| CloudTrail captures session API calls via console, CLI and SDK | Verified | auditing page above |
| `SendCommand`: `InstanceIds` max 50, `Targets` max 5, `MaxConcurrency` default 50, `MaxErrors` default 0, `TimeoutSeconds` 30 to 2,592,000 and meaning, `Comment` max 100, `DocumentVersion` accepts `$LATEST`, `$DEFAULT` or a number, optional `DocumentHash`, S3 and CloudWatch output options | Verified | API-SendCommand |
| `CancelCommand` takes `CommandId` and optional `InstanceIds`; no guarantee of termination | Verified | API-CancelCommand |
| `ListCommandInvocations`: `CommandId`, `Details`, `MaxResults` 1 to 50, pagination token | Verified | API-ListCommandInvocations |
| `GetCommandInvocation` returns only the first 24,000 characters of stdout | Verified | API-GetCommandInvocation |
| `StartAutomationExecution`: `ClientToken` idempotency (UUID), `MaxConcurrency` default 10, `MaxErrors`, `Mode` `Auto` or `Interactive` (default `Auto`), `TargetLocations` up to 100, at most 5 tags | Verified | API-StartAutomationExecution |
| `StopAutomationExecution` `Type` is `Cancel` or `Complete`, default `Cancel` | Verified | API-StopAutomationExecution |
| `iam:PassRole` with `iam:PassedToService = ssm.amazonaws.com` is listed as a dependent action for `StartAutomationExecution` and `SendCommand` | Verified | SAR-SSM |

Not verified (carry into the sandbox test and the implementation reviews):

1. Why the QS policies for the CLI and the EC2 console include `ssm:SendCommand`, and whether a CLI or plugin StartSession path needs it.
2. Whether the account segment of AWS-owned document ARNs is empty in the request, and whether the wildcard `arn:aws:ssm:*:*:document/AWS-...` pattern is the best form (it follows AWS's `AWS-StartSSHSession` sample).
3. Behaviour when `SSM-SessionManagerRunShell` does not exist in the account and the policy lacks its ARN.
4. Whether the Session Manager plugin needs the profile credentials to resume a dropped connection (spike S1), and what happens to a session on AWS after the plugin is killed without `TerminateSession` (idle timeout behaviour).
5. Which Run Command and Automation status strings are terminal, `DescribeAutomationStepExecutions` and `GetAutomationExecution` parameters, `ListCommands` filter keys, and the stderr truncation limit (the legacy analysis reports 8,000 characters).
6. What CloudTrail stores for the request parameters of `SendCommand` and `StartAutomationExecution`.
7. The permissions involved in IAM Identity Center credential retrieval by the CLI, and the AWS CLI exit codes and messages for an expired SSO token (spike S3).
8. `aws sts` and SDK behaviour that is not security-relevant here was not checked. xterm.js option names for disabling link and clipboard features, Tauri 2 capability and CSP syntax, and the exact `portable-pty` behaviour on Windows were not checked (non-AWS items).
9. Owner items carried from earlier steps: the meaning of "Runel" (if it is Run Command, section 6 moves into the MVP), and whether the key-shaped strings in `docs/legacy/00-hygiene-scan.md` are synthetic.
