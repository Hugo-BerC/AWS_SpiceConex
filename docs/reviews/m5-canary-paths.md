# M5 layer c: free-text paths and their canary tests

Status: layer c, 2026-12-06. Method: the paths were found by reading the code under `crates/*/src` for every place that holds text from AWS, a child process, a file or the user and sends it to a sink. Seeded shapes in every test: access key ID (`AKIACANARY0000000001`), secret key, session token, `TokenValue`, `StreamUrl` and a 49-character base64 run, each in the JSON and the `Key=value` form tools print. No real credential, no AWS call, no network.

Sinks scanned: diagnostic log files, audit files, UI state (every DTO and event payload, serialised and `Debug`-printed), argv of spawned children (the stub plugin logs its argv) and error dialogs (`AppErrorDto`, including `denied_action`).

Not a sink here: raw terminal bytes of an interactive session. They are the remote shell's own stream, shown by xterm.js, never parsed and never logged (docs/11 section 3).

## Paths and covering tests

| # | Free-text path | Where it enters | Control | Test |
|---|---|---|---|---|
| 1 | Plugin stdout and stderr lines (tunnel `Failed` detail, session early exit) | `exec::plugin_output::read_redacted_lines` | redact before the line is kept, cap 8192 bytes with a window (B44) | `canary_plugin_stderr_and_stdout_absent_everywhere` (stub `exit_early` with `STUB_STDERR_CANARY` and `STUB_STDOUT_CANARY`); B44 property and `regression_b44_secret_straddles_line_split` |
| 2 | SDK error text, `AccessDenied` action and resource, throttling, 5xx, unparseable body, request IDs | `aws::errors::map_sdk_error`, `map_session_error`, `denied` | `AppError::new` redacts both message fields | `canary_sdk_error_text_absent_from_every_mapped_error` (14 cases over SSM, EC2, STS, StartSession, TerminateSession, JSON and XML bodies), `canary_sdk_incomplete_start_response_does_not_echo_the_token`, `canary_sdk_error_text_absent_from_error_dialog_dto_log_audit` (through the command layer into the dialog DTO) |
| 3 | AWS names and tags: EC2 `Name`, tag keys and values, `computer_name`, platform, agent version, IP | `NodeDto::from` (fleet rows) | **leak found, fixed**: `redact` on every text field of the DTO | `canary_aws_names_and_tags_absent_from_ui_state_log_audit`, `regression_node_dto_redacts_name_tag_key_and_tag_value`, UI `canary_hostile_fleet_text_renders_as_text` |
| 4 | `aws configure export-credentials` stderr (generic, expired SSO), malformed stdout, bad expiry | `auth::export::map_failure`, `parse_credentials` | stderr goes through `AppError`; stdout is never echoed | `canary_cli_stderr_absent_from_sign_in_and_credential_errors` |
| 5 | `aws sso login` output | `auth::export::sign_in` | stdout and stderr are discarded (`Stdio::null`) | same test (failing login with canaries on argv) |
| 6 | Preflight: `--version` text of the CLI and plugin, finding messages, versions | `exec::tool_probe::run_version`, `PreflightService`, `FindingDto` | redact the probe output, only the parsed dotted number is shown | `canary_preflight_output_absent` (parsable, unparsable and cap-straddling text), `canary_preflight_probe_text_is_redacted_at_the_source` |
| 7 | Tunnel `remote_host` | `AuditRequest.remote_host`, `RunDto`, `FavouriteDto`, plugin request JSON | **leak found, fixed**: audit write redacts `remote_host`; DTOs redact | `canary_favourite_and_remote_host_and_reason_absent_from_audit_unredacted_free_text`, `regression_audit_remote_host_and_principal_with_key_shape_are_redacted` |
| 8 | Favourite names | `FavouriteDto` (file `favourites.toml` is the user's own data, not a log) | DTO redacts | same test as 7 |
| 9 | Session `reason` | `StartSessionRequest.reason` (sent to AWS on purpose) | never written to audit, log or UI | same test as 7 (reason is asserted to reach the fake AWS and nothing else) |
| 10 | Audit context text: profile, principal ARN, targets, session ID | `AuditService::write` | **hardened**: every string in the record is redacted at the single write point | `regression_audit_remote_host_and_principal_with_key_shape_are_redacted` |
| 11 | Context text: profile name, principal ARN, matched pattern | `ContextDto::new` | **hardened**: redacted | `canary_warning_events_redacted`, mutation test below |
| 12 | Settings patterns and tool paths | `SettingsDto::new` | **hardened**: redacted for display | `canary_warning_events_redacted` |
| 13 | `warning` events: startup warnings, settings warnings, session and tunnel warnings | `Api::new`, `Api::warn`, services | **leak found, fixed**: startup warnings were emitted raw; now redacted in `Api::new` | `canary_warning_events_redacted`, `regression_startup_warning_with_key_shape_is_redacted` |
| 14 | Error dialogs: `user_message`, `detail_redacted`, `denied_action` | `AppErrorDto` | `AppError` constructors redact | paths 2 and 4 tests, `canary_sdk_error_text_absent_from_error_dialog_dto_log_audit` |
| 15 | Diagnostic log lines | `store::DiagnosticLog::log` | redact on write, single line | every test above writes error details through it; original `canary_suite_finds_no_seeded_secret` |
| 16 | Credentials and `StartSession` response | `Secret<T>`, `Credentials`, `StartedSession` | no `Debug`, no `Serialize`; env var, not argv | `start_session_token_canary_absent_everywhere` (M2/M3), `canary_ui_dtos_have_no_secret_typed_or_token_named_fields` (no secret-typed or token-named DTO field, generated TypeScript included), `Secret` compile-fail doc-tests |
| 17 | UI rendering of all of the above | `ui/src` | React text nodes only, no `dangerouslySetInnerHTML`; nothing written to storage or console | `canary_hostile_fleet_text_renders_as_text`, `canary_error_dialog_text_is_not_html`, `canary_ui_state_holds_no_token_fields` |

## Can the canaries fail?

`mutation_each_new_canary_path_detects_a_leak_when_redaction_is_removed` (`crates/app/tests/canary_mutation.rs`) builds each DTO type that carries free text with raw seeded text, as it would look without redaction, and requires the scan to flag it. The leaks found in this layer failed their canary test before the fix (observed: node names and tags, audit `remote_host`, startup warnings, settings echoes), and each is now a fixed `regression_*` test.

## Leaks found and fixed

| Leak | Sink | Fix |
|---|---|---|
| EC2 names, tag keys and values, `computer_name`, platform, agent version and IP in `NodeDto` were passed to the UI unchanged | UI state | `redact` in `NodeDto::from` |
| `remote_host` of a tunnel (any non-whitespace string up to 253 characters) was written unredacted to the audit file | audit file | `AuditService::write` redacts every string field; DTOs redact too |
| Startup warnings given to `Api::new` were emitted unredacted in `warning` events | UI event | `Api::new` redacts them |
| Settings patterns and tool paths, context profile and principal ARN, favourite names were echoed unredacted | UI state | `redact` in the DTO constructors |

## Accepted behaviour, stated

- The plugin argv carries the user's own `remote_host` and `reason` in its request JSON because the plugin needs them. The canary asserts the credential canaries are absent from argv; the user-typed key shape is allowed there.
- A bare secret with no shape (for example a hostname that is only `canary-secret-access-key-0001`) cannot be recognised by `core::redact`, which works on shapes and key names (B43 over-redacts, never under-redacts shapes). The tests seed shapes, as the security model specifies.
- The preflight probe keeps the first 2048 bytes. A secret cut by that cap leaves only a fragment, and the test seeds one straddling the cap and finds no complete canary. Only the parsed version number reaches the UI.
- Plugin contract tests with the stub (argv order, allow-listed environment) stay in layer E as the user's brief assigns them. The stub gained `STUB_STDOUT_CANARY` for this layer.