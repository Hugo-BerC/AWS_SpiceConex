# Architecture

Status: proposed, 2026-12-03. Stack is fixed by ADR-0001 (Tauri 2, Rust, React and TypeScript, xterm.js, portable-pty, AWS SDK for Rust, AWS CLI as credential source). Decisions: ADR-0006 to ADR-0010. Security controls: `11-aws-auth-and-security-model.md`. Scope: MVP in `07-mvp.md`. Items for later releases are marked (post-MVP) and only get their interfaces defined now.

## 1. Overview

SpiceConex is one desktop process pair: a privileged Rust backend and an unprivileged webview UI. The backend resolves credentials through the AWS CLI, calls AWS Systems Manager and EC2 with the AWS SDK for Rust, and runs the Session Manager plugin as a child process, either in a pseudo-terminal (interactive sessions) or with piped stdio (tunnels). The UI sends intent through a fixed list of commands and receives display data and events. The backend is a Cargo workspace of five crates with one dependency rule: adapters depend on `core`, `core` depends on no adapter, and only the Tauri shell sees both. There is no server, no database and no network listener.

## 2. Module map

| Required boundary | Where it lives | Owns | Depends on |
|---|---|---|---|
| Presentation | `ui/` (React, TypeScript strict, Vite) | Views, state for display, xterm.js rendering, form input | Backend commands and events only |
| IPC and composition | `crates/app` (Tauri) | Command handlers, input validation at the boundary, event bridge, wiring real or fake adapters (demo mode) | `core` and all adapters |
| Application services | `crates/core/services` | `ContextService`, `FleetService`, `SessionService`, `TunnelService`, `PreflightService`, `AuditService`; post-MVP `RemoteExecService` | `core::domain`, `core::ports` |
| Domain | `crates/core/domain` | `Context`, `Node`, `Readiness`, `SessionRecord`, `TunnelSpec`, `Plan`, `ConfirmationRequirement`, validators, production and read-only matching, state machines | nothing |
| Ports | `crates/core/ports` | Traits: `AwsApi`, `CredentialSource`, `ProcessHost`, `SettingsStore`, `AuditSink`, `Clock`, `PortProbe` | `core::domain` |
| AWS integrations | `crates/aws` | `AwsApi` over `aws-sdk-ssm`, `aws-sdk-ec2`, `aws-sdk-sts`; pagination, retry config, error mapping to `AppError` | `core` |
| Authentication and session management | `crates/auth` | `CredentialSource` using `aws configure export-credentials`, profile discovery, `aws sso login` runner, expiry and refresh, `Secret` wrappers with zeroise on drop | `core` |
| Execution management (local processes) | `crates/exec` | `ProcessHost`: spawn with argv and cleaned environment, PTY, piped stdio, kill, exit watch, plugin argument adapter, plugin output parser | `core` |
| Persistence | `crates/store` (`settings`) | Settings and favourites as TOML, atomic writes, schema version | `core` |
| Logging and auditing | `crates/store` (`audit`, `diagnostic`) plus `core::redact` | Hash-chained JSONL audit, rotating diagnostic log, the single redaction function | `core` |

"Execution management" has two meanings here. Local process execution (plugin, CLI helpers) is `exec`. Remote execution (Run Command, Automation) is `RemoteExecService` in `core`, which calls `AwsApi` and follows the plan and confirm flow of ADR-0009. It is post-MVP.

Dependency rule, checked in CI: `ui -> app -> {core, aws, auth, exec, store}`; `aws|auth|exec|store -> core`; no edge between adapters; `core` has no dependency on `tokio::process`, `aws-sdk-*`, `tauri` or `std::fs`.

## 3. Technology decisions inside the stack

- Async runtime: `tokio`. SDK clients are built per `Context` and cached by `(profile, region, generation)`. A cached client is dropped on context change.
- SDK retry: standard retry mode, maximum 3 attempts, for read calls. `StartSession` and, later, `SendCommand` use 1 attempt. Reads and writes use different client configurations.
- Secrets: `Secret<T>` from the `secrecy` crate semantics (implemented in `core` if the crate does not fit): no `Debug` output, no `Serialize`, zeroise on drop.
- Serialisation to the UI: `serde` structs in `app`, generated TypeScript types (`ts-rs` or `specta`, chosen at implementation, either satisfies this design) so the command contract cannot drift.
- Error type: one `AppError { kind, user_message, detail_redacted, recoverable }` in `core`. Adapters map SDK and OS errors into it.
- Time: `Clock` port, so expiry and timeouts are testable.

## 4. Context and state

The `Context` object and its rules are in ADR-0008. `ContextService` is the only writer. It holds the current `Context`, a `generation` counter and a cancellation token for in-flight reads. Services receive `&Context` as an argument. The session and tunnel registries live in their services, keyed by an app-generated `run_id`, and each entry stores its own `Context` snapshot.

Registry entry states:
- Session: `Starting -> Active -> Ending -> Ended`, or `Starting -> Failed`.
- Tunnel: `Starting -> Ready -> Ending -> Ended`, or `Starting -> Failed`.
- Transitions are driven only by service code that reacts to the `ProcessHost` event stream and to `TerminateSession` results. The UI cannot set a state.

## 5. Key flows

**Select context.** UI sends `select_context(profile, region)`. `ContextService` validates, cancels in-flight reads, increments generation, calls `CredentialSource::resolve(profile)`, then `AwsApi::caller_identity`. On success it builds the `Context`, evaluates production and read-only patterns, writes an audit record `context_selected`, and emits `context_changed`. The UI clears all fleet data on that event. If resolution fails with "SSO expired", the UI gets `kind = SignInRequired` and offers `sign_in(profile)`.

**Load fleet.** `FleetService::load(&Context)` pages `DescribeInstanceInformation`, then `DescribeInstances` in batches of at most 100 IDs (limit chosen by us; the EC2 API accepts filters and instance ID lists, the batch size is a design constant to keep request size small). It joins by ID, adds unmanaged running EC2 instances, computes `Readiness` and returns rows with a call counter. If SSM read is denied the rows carry `Readiness::Unknown`. Results with a stale generation are discarded.

**Open session.** `open_session(node_ids, reason?)` -> `SessionService` checks class gates (ADR-0009): read-only context refused, production or more than 3 nodes returns `ConfirmationRequired{requirement}`. The UI then calls `confirm(token)` after an explicit button press (no typed text, ADR-0013). The service writes the audit `session_start_intent` (fail closed), calls `AwsApi::start_session` (no `DocumentName` for the default shell, so Session Manager uses its default shell document; reason passed if present), then `ProcessHost::spawn_plugin_pty`. The response goes to the plugin through an environment variable and is dropped from memory after the spawn. If spawn fails, the service calls `terminate_session` at once and records `failed`. Terminal bytes flow `exec -> app -> UI` over a Tauri channel with a bounded buffer. The PTY reader blocks when the buffer is full, so a flood slows the remote shell instead of using memory.

**Open tunnel.** `open_tunnel(spec)` where `spec` is `{node_id, mode: Port | RemoteHost, remote_host?, remote_port, local_port | Auto}`. Validation, the same gates as sessions, `PortProbe::is_free(127.0.0.1, port)` before any AWS call, audit intent, `start_session` with the port-forwarding document and parameters, spawn the plugin with piped stdio. `Ready` when the plugin's "waiting for connections" line arrives (spike S4) and a connect probe to the local port succeeds. `Failed` on early exit, with the redacted stderr.

**Stop and quit.** `stop(run_id)` calls `TerminateSession` first, then kills the local process if it has not exited within 5 s. On quit, `app` lists the registry. The user picks stop-all or cancel. On crash, the plugin ends when its PTY or pipes close. A server-side session may remain until the service closes it (not verified, see doc 11 section 10).

**Run Command (post-MVP).** Plan, review, execute, monitor, cancel, as in doc 11 section 6 and ADR-0014 (no typed or separate confirmation; the spec lists eight commands, not four). All of it is `RemoteExecService`, a plan store with a 5-minute expiry, and four new commands.

## 6. UI contract

The only backend entry points (MVP). Input validation is enforced in `app` before calling a service and again in the domain constructors.

| Command | Inputs and validation | Returns | Class |
|---|---|---|---|
| `list_profiles` | none | profile names and kind (sso, role, static, process, mfa-unsupported), plus how discovery went: the config path read, its state (read, not found, unreadable, no path), and the skipped sections with a fixed reason text each. No config values (fix/profile-discovery) | Inspect |
| `select_context` | `profile`: must be in the discovered list (membership, not regex). `region`: `^[a-z]{2}(-[a-z]+)+-[0-9]$`, required, default from profile | `Context` (display fields) | Inspect |
| `sign_in` | `profile` in list; `device_code` bool | progress events, result | Access to identity provider |
| `load_fleet` | `refresh` bool | rows, call count | Inspect |
| `open_session` | `node_ids` 1 to 20 entries, each `^(i-\w{8}\|i-\w{17}\|mi-\w{17})$` and present in the loaded fleet; `reason` optional, 1 to 256 chars, no control characters | `run_id`s or `ConfirmationRequired` | Access |
| `open_tunnel` | `mode`; `node_id` as above; `remote_host` required for RemoteHost: hostname or IP literal, 1 to 253 chars, no whitespace or control characters; `remote_port` 1 to 65535; `local_port` 1 to 65535 or Auto, port 0 refused, below 1024 warns | `run_id` or `ConfirmationRequired` | Access |
| `confirm` | `confirmation_token` from the previous result (32 hex characters, single use, 5-minute expiry, bound to the context generation). No typed text (ADR-0013) | `run_id`s | Access |
| `stop`, `stop_all` | `run_id` must exist in registry | ok | Access |
| `terminal_input`, `terminal_resize` | `run_id` of an Active session; input at most 64 KiB per call; rows and cols 1 to 1000 | ok | Access |
| `list_favourites`, `save_favourite`, `delete_favourite` | name 1 to 64 chars, trimmed; spec as `open_tunnel`; at most 200 favourites | list or ok | Local |
| `preflight` | none | CLI version, plugin version, findings | Inspect |
| `get_settings`, `set_settings` | known keys only; unknown keys rejected | settings | Local |
| `verify_audit` | none | chain status | Local |
| `plan_connectivity_check` | `node_ids` as `plan_command`; `rows` 1 to 20 of `host` (ASCII name, IPv4 or IPv6 literal, 1 to 253 chars) and `port` (`u16`, 1 to 65535); the Run Command limits. No script, document or parameter field (ADR-0015) | the plan review model with the preset id, script hash and decoded rows | Inspect (plan only; the send is `execute_plan`) |
| `inventory_select_context` | `profile` and `region` as `select_context`; resolves the separate inventory context (ADR-0017) | `Context` (display fields) | Inspect |
| `inventory_list_aggregators`, `inventory_counts` | `aggregator` `[A-Za-z0-9_-]{1,256}`; `group_by` one of `resource_type`, `account_id`, `aws_region`; optional `resource_type` `AWS::<Service>::<Type>` and `account_id` 12 digits | aggregators, or counts per group | Inspect |
| `inventory_run`, `inventory_more`, `inventory_view`, `inventory_activate` (switch to an earlier listing, one per result tab, no AWS call) | aggregator, resource type, optional account and region as above, row limit 100 to 20000, at most 30 fields `configuration.<key>[.<key>]`. No SQL: the backend builds the query. `inventory_view` makes no AWS call | loaded rows with projected columns, the query text, call count | Inspect |
| `open_tunnel_in_browser` | `run_id` of a Ready tunnel in the registry. The backend builds `http://localhost:<local port>/` and starts the OS opener (`/usr/bin/open`, `/usr/bin/xdg-open`, `rundll32 url.dll,FileProtocolHandler`) with an argument vector and a cleaned environment. No URL comes from the UI | ok | Local |
| `inventory_get_item` | `index` of a loaded row (u32) | the configuration item as redacted JSON text | Inspect |
| `get_connectivity_result` | `run_id` of a connectivity run of this session, `node_id` a target of it | one result per row (OK, TIMEOUT, REFUSED, UNREACHABLE, NO_RESULT, UNKNOWN), the node status, the raw output as redacted text | Inspect (one `GetCommandInvocation`) |
| `get_diagnostics` | `profile`: 1 to 128 chars, no control characters | AWS CLI path and version, `aws configure list` for the profile (values masked), exit code and redacted stderr of the last list-profiles and sso login runs | Local |
| `read_log` | `after`: last `seq` seen | redacted in-memory log entries newer than `after` (Log panel, Ctrl+K or Cmd+K) | Local |
| `get_diagnostics` | `profile`: 1 to 128 chars, no control characters | AWS CLI path and version, `aws configure list` for the profile (values masked), exit code and redacted stderr of the last list-profiles and sso login runs | Local |
| `read_log` | `after`: last `seq` seen | redacted in-memory log entries newer than `after` (Log panel, Ctrl+K or Cmd+K) | Local |
| `profile_region` | `profile`: 1 to 128 chars, no control characters | the profile's `region` (`aws configure get`), or none | Local |
| `config_discover` | form fields of Create config file, validated as in ADR-0019; `manual_accounts` optional, at most 100 KiB | account count; writes the Organizations account profile first when needed, then `aws sso login` and `ListAccounts` | Local write of the AWS config file (ADR-0019), Inspect |
| `config_preview` | the same form; `include_inactive` bool | rows with name, account and diff mark, the target file | Local (reads only) |
| `config_write` | `names` 1 to 1000 profile names of the last preview | written names, backup path | Local write of the AWS config file (ADR-0019) |
| `config_cancel` | none | whether a sign-in or listing was cancelled | Local |
| `automation_list_documents` | `owner` `amazon`, `self` or `shared`; `search` 0 to 128 chars, no control characters; `next_token` opaque, at most 4096 chars | runbook names, owner, version, the name to call with (ARN when shared) | Inspect |
| `automation_describe_document` | `name` 3 to 256 chars of `[A-Za-z0-9_.:/-]`; `version` `$DEFAULT`, `$LATEST` or a number | description and the parameter schema (type, default, allowed values and pattern) | Inspect |
| `command_list_documents` | as `automation_list_documents` | Run Command documents (`DocumentType` Command) of one owner, read to the last page (ADR-0014 amendment 2) | Inspect |
| `command_describe_document` | as `automation_describe_document` | description, platforms and the parameter schema of one Command document | Inspect |
| `plan_document` | `document` and `version` as above; `node_ids` as `plan_command`; at most 50 parameters of name 1 to 128 chars and text up to 16 KiB; the Run Command limits | the plan review model (version resolved to a number) | Inspect (plan only; the send is `execute_plan`) |
| `preview_volume_dashboard` | `volume_ids` 1 to 20 EBS volume IDs; optional `label` (instance ID or `selection`, `all`, `attached`, `unattached`, `gp2`, `problems`) with `part` 1 to 99 | dashboard name, console link and widget titles; writes nothing | Inspect |
| `automation_plan` | `document` and `version` as above; at most 50 `parameters` of name and text, each at most 16 KiB; values checked against the schema in the domain (ADR-0018). Execute mode on, context not read-only | the review model with the numeric version, every value, the assumed role and the client token | Execute (plan only) |
| `automation_execute` | `plan_id` of a stored plan (UUID, single use, 5-minute expiry). No other input (ADR-0014) | execution ID, or outcome unknown | Execute |
| `automation_poll` | `execution_id` (UUID) | status, steps and outputs as redacted text, on the backend's schedule | Inspect |
| `automation_list_executions` | `status` from the API's list or none; `document_prefix` letters, digits, `_-.`; `problems_only`; `next_token` | recent executions | Inspect |
| `automation_stop` | `execution_id` of an execution opened in this session; context not read-only | the execution with "cancel requested" | Execute |

Events to the UI: `context_changed`, `fleet_loaded`, `run_state_changed`, `terminal_data` (channel), `signin_progress`, `warning`. Event payloads contain no secret type by construction.

There is no command that runs an arbitrary process, reads or writes an arbitrary path, or calls an arbitrary AWS operation.

## 7. Error handling

Failures per operation. "Caller" is the UI. All user messages are redacted. Levels refer to the diagnostic log.

| Operation | Failure | Recoverable | Caller receives | Log |
|---|---|---|---|---|
| Preflight | `aws` or plugin missing, or version below minimum | Yes (user installs) | `PreflightFinding` with install link; connect actions disabled | info |
| Resolve credentials | CLI exits non-zero, output matches expired or missing SSO token | Yes | `SignInRequired` | info |
| Resolve credentials | timeout (30 s), CLI not found, invalid JSON, `mfa_serial` profile | Yes, after the user fixes setup | `CredentialError` with redacted detail | warn |
| Sign in | child exits non-zero, user cancels | Yes | `SignInFailed` or `Cancelled` | info |
| Caller identity | access denied cannot occur (API needs no permission); network error | Yes | `Network` with retry | warn |
| Caller identity | account differs from context after refresh | No for that context | `ContextInvalidated`, context cleared | error, audit |
| Load fleet | `DescribeInstanceInformation` AccessDenied | Yes (degrade) | rows with `Unknown`, banner with denied action | info |
| Load fleet | `DescribeInstances` AccessDenied | Yes (degrade) | rows without EC2 detail, banner | info |
| Load fleet | throttling after 3 attempts, timeout | Yes | `Throttled` or `Network` with retry | warn |
| Load fleet | stale generation | n/a | result silently dropped | debug |
| Open session | `StartSession` AccessDenied | Yes | `AccessDenied{action, resource}` from the service message, redacted | warn, audit `failure` |
| Open session | target not connected, invalid target | Yes | service error text, redacted | warn, audit |
| Open session | audit intent write fails | No (fail closed) | `AuditUnavailable`, nothing started | error |
| Open session | plugin spawn fails after `StartSession` succeeded | Yes | `LaunchFailed`; `TerminateSession` called at once | error, audit |
| Open session | `TerminateSession` also fails | No | warning "session %id may still be open on AWS" | error, audit |
| Tunnel | local port busy or port 0 | Yes | `PortBusy`, before any AWS call | info |
| Tunnel | plugin exits before Ready | Yes | `Failed` with redacted stderr | warn, audit |
| Tunnel | not Ready within 30 s | Yes | state `Failed(timeout)`; the service terminates the session | warn, audit |
| Stop | `TerminateSession` error | Partly | process is still killed, UI shows "terminate not confirmed" | warn, audit |
| Settings write | disk error | Yes | `StoreError`, previous file untouched (atomic write) | error |
| Settings read | corrupt TOML | Yes | defaults loaded, corrupt file renamed `*.bad` | warn |
| Audit verify | broken chain | n/a | position of first bad record | error |

Never retried: `StartSession`, `TerminateSession` (reported, user decides). Credential refresh is retried once on an authorization error (ADR-0004).

## 8. Persistence and logging

Locations come from the OS config and data directories through the `directories` crate semantics (resolved at runtime, never hard-coded).

| File | Format | Content | Write |
|---|---|---|---|
| `settings.toml` | TOML, `schema_version` | production and read-only patterns, device-code flag, plugin path override, refresh timer, update notice flag | atomic replace |
| `favourites.toml` | TOML | named tunnel specs per profile and region. No credentials, no host secrets | atomic replace |
| `audit/audit-YYYYMMDD-N.jsonl` | JSON Lines, hash chain | see below | append, flush and fsync per record |
| `logs/diagnostic.log` | text, levelled | redacted events | size-rotated, 5 files of 5 MiB |

Audit record fields: `seq`, `prev_hash`, `hash`, `ts` (UTC, RFC 3339), `app_version`, `context` (profile, account_id, region, principal_arn), `action`, `class`, `targets`, `session_id` or `command_id`, `local_port`, `remote_host` (tunnels only), `outcome` (`intent`, `success`, `failure`, `cancelled`), `error_kind`. Never stored: credentials, tokens, terminal data, command text, parameter values. Actions: `context_selected`, `sign_in`, `session_start`, `session_end`, `tunnel_start`, `tunnel_ready`, `tunnel_end`, `terminate`, `settings_changed`, `audit_verify`. Post-MVP adds `plan_created`, `execute_confirmed`, `command_sent`, `cancel_requested`, `execution_finished`. Records of a fixed-script preset also carry the constant preset id in the `exec` block (`preset`, for example `connectivity-linux-v1`), never a host or any user text. Records of a custom command have no such field, so older records keep their hash (owner decision, B2 phase 1).

The audit and diagnostic writers accept structs with allow-listed fields. Free-text fields (error detail, stderr excerpts) pass through `core::redact` first. Rules of redaction are in doc 11 section 8.

## 9. Testability

| Test level | What | How |
|---|---|---|
| Unit (`core`) | Context rules, production and read-only matching, validators, state machines, plan expiry, confirmation requirements, redaction | Pure Rust. No I/O. Fake `Clock`. |
| Unit with fakes | Services against `FakeAws`, `FakeProcess`, `FakeCredentials`, `MemoryAudit` | Includes: stale generation dropped, fail-closed audit, terminate on spawn failure, pagination of 1,000 nodes |
| Adapter tests | `aws`: SDK replay or mocked HTTP client with recorded responses. `auth`: recorded CLI outputs (expired SSO, success, malformed). `store`: temp dirs, crash-simulated partial writes | No network. No credentials |
| Contract tests | `exec` plugin adapter and output parser against a stub plugin binary that records argv and env; nightly run against the newest released plugin on the three OSes | Verifies the token is in the environment, not in argv |
| Integration | App shell with demo-mode composition; UI component tests with mocked IPC | No AWS |
| Canary tests | Seeded fake access key, secret, session token, `TokenValue` must not appear in logs, audit, UI state, argv, error dialogs | Run on every platform in CI |
| Manual | Real-account checklist against a sandbox account with the MVP policy | Documented, not in CI |

Hard to unit test, covered by spikes S1 to S4: real PTY behaviour on three OSes, the plugin's actual output lines, and `export-credentials` without a TTY.

## 10. Edge cases

- Context switch while `StartSession` is in flight: the result is checked against the generation. If stale, the service calls `TerminateSession` and does not spawn.
- Credentials expire while a session is Active: the running plugin is unaffected until it needs to reconnect. Reconnect failure ends the session with `Ended(reconnect_failed)`. The app does not feed refreshed credentials to a running plugin (not verified how the plugin re-authenticates, spike S1).
- Port free at probe time, taken before the plugin binds: the plugin fails, the tunnel is `Failed`. The probe is advisory.
- Two tunnels to the same local port: the second is refused by the registry check before the OS probe.
- Hybrid `mi-` nodes have no EC2 record: shown with managed-node fields only.
- Fleet with more than 1,000 nodes: paged, rendered with list virtualisation, search runs over the in-memory list.
- Profile file changes while running: profiles are re-read when the picker opens. The selected context keeps its resolved identity until credentials refresh.
- Terminal resize before the PTY is ready: resize is queued and applied on first output.
- Windows: arguments are passed as argument vectors through `CreateProcess` quoting by the standard library. No `cmd.exe` or PowerShell string construction anywhere.
- Quitting during `Starting` states: those runs are terminated as part of stop-all.
- Demo mode: composition with `FakeAws` and `FakeProcess`. A visible banner and no network calls. Audit goes to a separate demo directory.

## 11. Repository layout

```
Cargo.toml                 workspace
crates/core/{domain,ports,services,redact}
crates/aws  crates/auth  crates/exec  crates/store
crates/app                 Tauri shell, tauri.conf.json, capabilities
ui/                        React app
docs/                      this folder
policies/                  IAM policy JSON, one file per capability (from doc 11)
```

## 12. Decisions deferred, with owner

| Item | Why deferred |
|---|---|
| TypeScript type generator (`ts-rs` or `specta`) | Either satisfies the contract. Pick the one that builds with the pinned toolchain. |
| Terminal prefix-key policy | UI design item (ADR-0005). |
| Remote audit forwarding | Backlog. Needs an owner-defined sink. |
| Multi-context sets (F14) | After the single-context MVP. |
