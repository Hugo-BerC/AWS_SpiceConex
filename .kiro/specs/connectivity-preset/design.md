# Design: Connectivity check preset (backlog B2)

Status: proposed, 2026-12-09. Authoritative: `docs/adr/0015-fixed-script-presets.md`, `docs/adr/0014-execute-mode-without-typed-confirmation.md`, `.kiro/specs/run-command/design.md`. Requirements: `requirements.md` (IDs below refer to it). Mock: `mock.html`. No code in this file. The script below is a sketch of the algorithm. The final text is written and pinned in phase 2.

## 1. Flow in one paragraph

The user has execute mode on (Run Command, unchanged). In Commands the user picks "Connectivity check", selects Linux nodes, enters 1 to 20 rows of host and port, and presses "Create plan". The backend validates the rows, encodes them as one base64 literal, puts the literal into the fixed script, and creates a normal Run Command plan for `AWS-RunShellScript`. The review screen shows the fixed script, its hash, the decoded rows and the targets. The user presses Execute (one button, no confirmation step, ADR-0014). The existing monitor polls the command. When a node's invocation is finished, the UI asks `get_connectivity_result` for that node. The backend reads the output with `GetCommandInvocation`, parses it into one result per row and returns results plus the raw text.

## 2. Components and crates (ADR-0006 rule unchanged)

| Component | Crate and module | Responsibility |
|---|---|---|
| Domain | `core::domain::connectivity` | `ConnectivityHost`, `ConnectivityPort`, `ConnectivityRows` (constructors validate, criteria 1.x), `encode_rows`, `build_command` (criteria 2.x), `ConnectivityKind`, `ConnectivityResult`, `parse_connectivity_output` (criteria 4.x), preset registry entry (id, script hash) |
| Script | `crates/core/data/connectivity-linux-v1.sh`, loaded with `include_str!` | The fixed text. Reviewed as code. Hash pinned in a test |
| Service | `core::services::RemoteExecService` | One new method `plan_preset(preset, inputs)` that builds the command text and calls the same internal plan routine as `plan_command`. `execute_plan`, monitor and cancel unchanged |
| Ports | none | `AwsApi` is unchanged (criterion 5.7) |
| AWS adapter | none | No change in `crates/aws` |
| IPC | `crates/app` | 2 commands: `plan_connectivity_check`, `get_connectivity_result`. Boundary validation, DTOs, generated TS types. Allowlist count in `docs/10` section 6 goes from the Run Command total to that total plus 2 |
| UI | `ui/src/components/commands/Connectivity*.tsx` | Preset choice, row editor, review additions, results table |
| Demo | `FakeAws` scripted outputs | Criterion 6.6 |
| Policy | none | `policies/run-command-least-privilege.json` unchanged |

No new crate and no new dependency. Base64 uses the `base64` crate if it is already in `Cargo.lock`. If it is not, the encoder is 20 lines of own code with the round-trip property test, and the choice is named in the PR (task 3).

## 3. Input rules (Requirement 1)

- Host: regex `^[A-Za-z0-9_]([A-Za-z0-9_.-]*)$` for names and IPv4 (length 1 to 253), or an IPv6 literal `^[0-9A-Fa-f:.]{2,45}$` with at least two `:`. Non-ASCII names are not accepted. The user enters the punycode form (`xn--...`). Reason: every accepted character is inert in shell, in URLs and in the `/dev/tcp/<host>/<port>` path, so no quoting rule has to be right for safety. Quoting is still done (defence in depth).
- Port: `u16`, 1 to 65535.
- Rows: 1 to 20. The row index is the position and is the only key between script output and rows. The script never prints a host.
- The boundary checks first and the constructor checks again (security rule 6). Neither returns the offending text in an error message beyond the row index and the rule name, so error text carries no user text to logs.

## 4. Encoding and the fixed script (Requirement 2, 3)

Command text = the constant script with one line `DATA='<base64>'`. Base64 has no quote, backslash, `$`, backtick or space, so the literal cannot end the quotes. The builder re-checks the charset before it builds (2.2).

Algorithm of the script (sketch):

1. `export LC_ALL=C`. Read `DATA`. Choose the tool: `nc` if `command -v nc`, else `ncat`, else `devtcp` if `bash`, `timeout` and `/dev/tcp` work (probe: connect to `127.0.0.1` port 1 and see a refusal message, not "No such file"). Missing `base64` also counts as no tool.
2. Print `SCX1|TOOL|<tool>`. If `none`, stop with exit 0.
3. Decode: `printf '%s' "$DATA" | base64 -d`, read lines with `IFS=' ' read -r host port`.
4. For each line, index `i`: re-check `host` against the same two patterns and `port` as 1 to 65535 decimal with bash `[[ =~ ]]`. Failing rows print `SCX1|i|UNKNOWN|bad_row` and start no tool.
5. Run the tool with the host and port as separate quoted words, never inside a string that is parsed again, with a 5 second limit: `nc -z -w 5 -- "$host" "$port"`, `ncat -z -w 5 -- ...` (or the equivalent flags verified in phase 2), `timeout 5 bash -c 'exec 3<>"/dev/tcp/$1/$2"' _ "$host" "$port"`. Tool stderr is captured to a variable, never printed.
6. Classify from the exit status and a closed list of message fragments (criterion 3.4). Print `SCX1|i|<KIND>[|detail]`.
7. Exit 0.

Why a table of fragments and not exit status alone: `nc -z` returns 1 for refused, timed out and unreachable alike on common builds, so exit status cannot separate them. Message texts differ by implementation (OpenBSD `nc`, `nmap-ncat`, traditional `nc`, bash). They are not verified against real nodes here (3.7), so each tool has a short fragment list and everything else is `UNKNOWN` with the exit status as detail. Distinguishing `REFUSED` from `UNREACHABLE` is a best effort of the listed fragments, and the UI never claims more than the label (4.10).

Kinds:
| Kind | Meaning shown to the user |
|---|---|
| `OK` | TCP connect succeeded from the node at that time |
| `TIMEOUT` | No answer within 5 seconds (filtered, dropped or slow) |
| `REFUSED` | The target answered with a reset (host reachable, nothing listening, or a firewall that rejects) |
| `UNREACHABLE` | No route, network unreachable or name did not resolve |
| `NO_RESULT` | The node reported nothing for this row (script did not finish, output cut, invocation failed, or tool missing) |
| `UNKNOWN` | The node reported something the parser or the script could not classify. Raw output is available |

`tool missing` is a node state, not a row kind: rows are `NO_RESULT` and the node shows "tool missing: none of `nc`, `ncat` or `/dev/tcp` (with `timeout` and `base64`) is usable".

## 5. Reuse of Run Command (Requirement 5)

`plan_preset` builds `{document: shell, commands: <script lines>, limits}` and calls the internal routine behind `plan_command`, so these controls apply by construction and are tested through the same helpers (5.3): read-only refusal, execute mode on, plan-time `GetCallerIdentity`, document resolution to a numeric version and hash, platform exclusion, limits and production ceiling, 5 minute single-use plan bound to the generation, target re-resolution and account check at Execute, audit-first, a single `SendCommand`, no retry after an ambiguous outcome, polling and cancel. The only additions are: the `Linux only` exclusion (reason `PresetPlatform`), the preset fields in the display model, and `get_connectivity_result`.

The run record keeps `preset: Option<PresetId>` in memory so `get_connectivity_result` can refuse runs that are not connectivity runs (5.9). The audit schema is unchanged (5.8). Hosts are parameter values and are not stored locally, as for every Run Command parameter.

Effect class: the document is `AWS-RunShellScript`, class `ArbitraryCode` in `document-classes.toml`. The preset does not lower the class. The review says what the fixed script does ("Opens outbound TCP connections from the node to the listed hosts and ports. Writes nothing."), and that the script text is shown in full.

## 6. UI (Requirement 6)

```
Commands
 Execute mode: ON, 12:41 left                                        [ Turn off ]
 ( ) Custom command   (o) Connectivity check

 Nodes     [x] web-01  i-0abc...  Linux  Online
           [x] web-02  i-0def...  Linux  Online
           [ ] win-01  i-0ghi...  Windows  not selectable: preset is Linux only
 Checks    Host [ db.internal.example ]  Port [ 5432 ]  [Remove row]
           Host [ 10.0.4.12           ]  Port [ 443  ]  [Remove row]
           [Add row]   2 of 20 rows
 Limits    Concurrency [5]  Errors [0]  Delivery timeout [600] s
                                                          [ Create plan ]
```

Review (same screen as Run Command, extra block): preset name and version, "Fixed script. It cannot be edited.", the script in a read-only monospace box, its SHA-256, the decoded rows as a table, then the usual context, document, targets, exclusions, limits, cancel text and the single Execute button.

Results (shown inside the monitor when a node finishes): a table with a caption "Connectivity results, reported by the node". Rows are checks, columns are nodes. Each cell is a chip with the kind as text. A node header shows the invocation status verbatim and, when it applies, "tool missing". Below: a collapsed "Raw output" per node, text only. The mock `mock.html` shows form, review and results in Standard (light and dark), Grid and Grid Glow, with the production toggle, using the token values of `ui/src/tokens.css` and `ui/src/themes.css`.

Chip colour mapping uses existing tokens only: `OK` ok, `REFUSED` warn, `TIMEOUT` warn, `UNREACHABLE` bad, `UNKNOWN` neutral, `NO_RESULT` neutral. The text label always carries the meaning.

## 7. Error table additions

| Operation | Failure | Recoverable | Caller receives |
|---|---|---|---|
| Plan connectivity | Invalid host, port, row count | Yes | `Validation` with the row index and rule name |
| Plan connectivity | No Linux target left | Yes | `NoTargets` with reasons including `PresetPlatform` |
| Plan connectivity | Builder charset check fails (internal) | No | `Internal`, nothing sent |
| Result | Run is not a connectivity run, or node not a target | Yes | `Validation` |
| Result | `GetCommandInvocation` AccessDenied | Yes | denied action shown, command ID kept (same as Run Command 4.7) |
| Result | Output not parseable | Yes | rows `NO_RESULT` or `UNKNOWN`, raw text shown |

All other failures are those of Run Command.

## 8. Security notes

- No row text reaches shell code in the app. The app builds one fixed text plus one base64 literal. On the node the decoded text is only read as data by `read -r`, re-validated, and passed as separate arguments.
- The parser input is untrusted: a compromised node can print any line. The closed grammar, the row-count bound and the redaction limit the effect to a wrong label for that node's rows. Results are attested by the node and the UI says so (4.10).
- The script can make a node open connections to attacker-chosen hosts and ports. That is the feature. The same user could run any script with Run Command, so the preset adds no capability. It is limited to 20 rows of 5 seconds each.
- Residual risks accepted by ADR-0014 apply unchanged. Execute mode, the review and the Execute button are the controls. The preset review is shorter to read than a custom script review, because the script is fixed and pinned.
- Nothing is verified against a real node in this phase (3.7). The owner checklist covers it.

## 9. Test plan (every criterion mapped)

Levels: unit (U), property (P), integration with fakes (I), component (C), script (S), e2e (E), checklist (M). Names are the planned test names. Files: `crates/core/src/domain/connectivity_tests.rs` (D), `crates/core/src/services/remote_exec_tests.rs` (R), `crates/app/tests/connectivity_commands.rs` (A), `crates/app/tests/connectivity_script.rs` (X, Linux CI job), `ui/src/components/commands/Connectivity.test.tsx` (V), `scripts/connectivity-mock.test.mjs` (K), `scripts/connectivity-spec.test.mjs` (Q).

| ID | Level | File | Planned test |
|---|---|---|---|
| 1.1 | U | D | `host_accepts_names_ipv4_and_ipv6_examples` |
| 1.2 | U, P | D | `host_rejects_forty_hostile_strings`, `prop_host_accepted_only_if_all_chars_allowed` |
| 1.3 | U, I | D, A | `port_bounds_1_and_65535`, `ipc_rejects_port_0_65536_negative_float_string_null` |
| 1.4 | U, I | D, A | `rows_count_bounds_1_to_20`, `ipc_rejects_0_and_21_rows_with_zero_aws_calls`, `duplicate_rows_keep_index` |
| 1.5 | U | D | `constructor_rejects_hostile_hosts_without_boundary` |
| 1.6 | I | R | `preset_targets_use_the_run_command_validator` |
| 2.1 | P | D | `prop_encode_decode_round_trip_256` |
| 2.2 | U | D | `encoded_charset_and_max_length_6936`, `builder_errors_on_forced_bad_literal` |
| 2.3 | P | D | `command_text_minus_data_line_equals_constant` |
| 2.4 | U, C | D, V | `script_sha256_is_pinned`, `review_shows_version_and_hash` |
| 2.5 | U | D | `script_within_80_lines_8kib_and_run_command_limits_at_max_rows` |
| 2.6 | U | D | `script_has_no_forbidden_tokens_and_only_allowed_redirections` |
| 2.7 | U, P | D | `injection_attempts_rejected_and_inert_in_command_text` |
| 2.8 | S | X | `stub_run_hostile_rows_create_no_file_and_pass_argv_unchanged` |
| 3.1 | S | X | `stub_run_output_matches_protocol_grammar` |
| 3.2 | S | X | `stub_run_without_tools_prints_none_and_connects_zero_times` |
| 3.3 | S | X | `stub_run_uses_5s_limit_and_sleep_gives_timeout` |
| 3.4 | S | X | `classification_fixtures_nc_ncat_devtcp_15_cases` |
| 3.5 | S | X | `stub_run_exit_status_is_zero_for_all_outcomes` |
| 3.6 | S | X | `stub_run_in_read_only_dir_still_prints_all_lines` |
| 3.7 | M | `docs/release/m8-checklist.md` | heading "Connectivity preset: real node tools" |
| 4.1 | U | D | `parser_one_result_per_row_each_kind` |
| 4.2 | U | D | `parser_unknown_kind_is_unknown_and_bad_detail_dropped` |
| 4.3 | U | D | `parser_ignores_bad_index_and_marks_conflict` |
| 4.4 | U | D | `parser_missing_rows_are_no_result_and_empty_output_all_no_result` |
| 4.5 | U | D | `parser_tool_none_gives_tool_missing_and_ignores_forged_ok` |
| 4.6 | I | R | `non_success_invocation_gives_no_result_with_status_verbatim` |
| 4.7 | U | D | `parser_truncated_output_notice_and_no_result_after_cut` |
| 4.8 | I, C | A, V | `canary_in_raw_output_is_redacted`, `raw_output_rendered_as_text_only` |
| 4.9 | P | D | `prop_parser_never_panics_and_returns_row_count` |
| 4.10 | U | D | `result_texts_avoid_forbidden_claims_and_say_reported_by_node` |
| 5.1 | I | R | `plan_sequence_equals_plan_command_sequence` |
| 5.2 | I | A | `plan_connectivity_has_no_script_or_document_parameter` |
| 5.3 | I | R | ten tests `preset_<control>` (`preset_execute_mode_off`, `preset_read_only_plan`, `preset_read_only_execute`, `preset_plan_expired`, `preset_generation_changed`, `preset_second_execute_plan_not_found`, `preset_context_invalidated`, `preset_targets_changed`, `preset_audit_unavailable_sends_zero`, `preset_ambiguous_send_not_retried`) |
| 5.4 | I, C | A, V | `execute_plan_takes_only_plan_id_for_preset`, `preset_review_has_no_confirmation_input_or_dialog` |
| 5.5 | I | R | `preset_excludes_windows_macos_unknown_platform`, `preset_refuses_when_no_linux_target` |
| 5.6 | I | R | `preset_defaults_and_ceiling_and_max_text_accepted` |
| 5.7 | S, U | Q, D | `policy_file_hash_equals_origin_main`, `aws_api_method_list_snapshot` |
| 5.8 | I | A | `canary_host_absent_from_audit_and_diagnostic_log` |
| 5.9 | I | A | `result_command_accepts_only_connectivity_runs_of_this_session` (4 cases) |
| 6.1 | C | V | `preset_form_fields_labels_limits_and_errors` |
| 6.2 | C | V | `review_shows_fixed_script_read_only_and_no_script_field` |
| 6.3 | C | V | `results_table_all_six_kinds_tool_missing_and_raw_output_collapsed` |
| 6.4 | S | K | `mock_has_five_controls_csp_and_no_external_resource` |
| 6.5 | C | V | `results_table_accessibility_caption_scope_live_region` |
| 6.6 | E | `tests/e2e/` | `demo_connectivity_check_three_nodes_mixed_results` |
| 6.7 | S | Q | `user_guide_and_troubleshooting_have_connectivity_entries` plus `node scripts/scan-docs-hygiene.mjs` exit 0 |
| 7.1 | S | Q | `adr_0015_exists_and_adr_0014_links_it` |
| 7.2 | U | D | `preset_registry_entries_have_hash_validators_and_no_free_text` |

The rows are also entered in `docs/reviews/m5-criteria-map.md` section 5 as `new test (layer A)` with `-` for file and names. Task 16 resolves them to real names.

## 10. Open questions for the owner

1. Should the audit record that a plan was a connectivity preset (a `preset` field)? It is not stored in this design, so the audit schema stays unchanged and the hosts are not stored (criterion 5.8). Adding the field is a schema change and needs a short ADR note.
2. IDN hosts must be entered as punycode. Is that acceptable for the first release? The alternative needs a Unicode-to-punycode step in the backend and a dependency.
3. Windows (`Test-NetConnection`) and macOS presets are not planned. They need their own fixed script, hash and parser fixtures under ADR-0015.
