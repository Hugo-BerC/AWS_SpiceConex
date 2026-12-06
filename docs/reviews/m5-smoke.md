# M5 smoke output

Run from the root of the M5 worktree. No AWS, no credentials, no network.

## layer a

Command: `node scripts/smoke-m5.mjs --layer a`

Result: exit 0, `SMOKE M5 layer a passed`. Open gap reported by the checker: `demo-mode/1.1` (layer E).

Output (tail of each step, as printed):

```text
== [a] criteria map matches the repository (open gaps are listed)
$ node scripts/check-criteria-map.mjs
criteria map ok: 133 rows, 104 criteria
open gap: demo-mode/1.1 new test (layer E)
PASS (criteria map matches the repository (open gaps are listed))

== [a] criteria map checker tests
$ node --test scripts/check-criteria-map.test.mjs
PASS: accepts a good map and an open gap without --final (20.3275ms)
PASS: rejects a missing test name (5.3846ms)
PASS: rejects a missing test file (5.4114ms)
PASS: rejects a missing criterion id and a row for an unknown id (5.7032ms)
PASS: rejects a row with no status or an unknown status (9.4422ms)
PASS: rejects an unresolved gap in --final only (7.7622ms)
PASS: rejects a covered row that names no test (4.8493ms)
PASS: blocked rows must name an existing checklist and heading (10.589ms)
PASS: out of M5 rows need no test (4.9627ms)
# tests 9
# suites 0
# pass 9
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 156.0791
PASS (criteria map checker tests)

== [a] CI gate list and SAR link tests
$ node --test scripts/ci-gates.test.mjs scripts/policy-docs.test.mjs
PASS: ci_runs_gate: fmt (0.9614ms)
PASS: ci_runs_gate: clippy (0.1166ms)
PASS: ci_runs_gate: tests including the canary tests (0.097ms)
PASS: ci_runs_gate: cargo deny (0.0977ms)
PASS: ci_runs_gate: cargo audit (0.1159ms)
PASS: ci_runs_gate: npm audit (0.1011ms)
PASS: ci_runs_gate: dependency-rule check (0.1077ms)
PASS: ci_runs_gate: aws endpoint scan (0.1249ms)
PASS: ci_matrix_has_three_operating_systems (0.2549ms)
PASS: ci_default_permissions_are_contents_read (0.2618ms)
PASS: section 7 was found and policies name actions (0.8549ms)
PASS: sar_link_for_ec2:DescribeInstances (0.1538ms)
PASS: sar_link_for_ssm:DescribeInstanceInformation (0.0929ms)
PASS: sar_link_for_ssm:ResumeSession (0.1062ms)
PASS: sar_link_for_ssm:StartSession (0.1128ms)
PASS: sar_link_for_ssm:TerminateSession (0.0859ms)
PASS: sar_link_for_ssmmessages:OpenDataChannel (0.0877ms)
# tests 17
# suites 0
# pass 17
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 94.2993
PASS (CI gate list and SAR link tests)

== [a] UI tests added for the map
$ node node_modules/vitest/vitest.mjs run src/m5-criteria.test.tsx
RUN  v5.1.2 C:/Users/hberm/Desktop/AWS_SpiceConex/.worktrees/m5/ui


 Test Files  1 passed (1)
      Tests  2 passed (2)
   Start at  13:03:36
   Duration  1.48s (environment 49%, tests 29%, setup 13%, import 5%, transform 3%, worker 1%)
PASS (UI tests added for the map)

SMOKE M5 layer a passed
```

## layer b
Command: `node scripts/smoke-m5.mjs --layer b`
Result: exit 0, `SMOKE M5 layer b passed`. Also run once: `cargo test --workspace --features core/fakes -- --test-threads=1` (exit 0, no failure) and `cargo audit` (exit 0; only the existing `chrono` unmaintained warning, B48).
Bug found: B44. `prop_secret_straddling_8192_byte_split_is_redacted` failed on the first run (minimal input: key ID cut after 1 character by the 8192 byte limit). `regression_b44_secret_straddles_line_split` failed before the fix and passes after it. Fix: `exec::plugin_output::read_redacted_lines`.
Output (tail of each step, as printed):
```text

== [b] property tests: validators, redaction, state machines, audit chain (core)
$ cargo test -p core --features fakes --test prop_validate --test prop_redact --test prop_state --test prop_audit_chain -- --test-threads=1


running 20 tests
test prop_copy_cli_command_has_no_shell_metacharacters_for_valid_inputs_and_errors_for_others ... ok
test prop_copy_cli_command_quotes_hostile_profiles ... ok
test prop_copy_cli_command_rejects_invalid_node ... ok
test prop_favourite_name_trimmed_1_to_64 ... ok
test prop_node_id_accepts_exactly_the_documented_shapes ... ok
test prop_node_id_matches_reference_for_arbitrary_input ... ok
test prop_node_id_mutations_are_rejected ... ok
test prop_node_id_prefixed_arbitrary_matches_reference ... ok
test prop_node_ids_rejects_any_bad_member ... ok
test prop_node_ids_rejects_more_than_20_or_empty ... ok
test prop_port_zero_and_above_65535_rejected_rest_accepted ... ok
test prop_privileged_port_warning_iff_below_1024 ... ok
test prop_profile_membership_only ... ok
test prop_reason_rejects_control_chars_and_over_256 ... ok
test prop_region_never_panics_on_arbitrary_unicode ... ok
test prop_region_parse_matches_regex_in_docs_10_s6 ... ok
test prop_remote_host_accepts_any_clean_string_up_to_253 ... ok
test prop_remote_host_never_accepts_whitespace_or_control_chars_or_over_253 ... ok
test prop_session_reason_is_prefixed_and_at_most_256_chars ... ok
test prop_tunnel_spec_new_matches_the_validators ... ok

test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.07s
PASS (property tests: validators, redaction, state machines, audit chain (core))

== [b] property tests: audit file sink, tamper and truncation (store)
$ cargo test -p store --test prop_audit_chain -- --test-threads=1
running 11 tests
test documented_limit_full_rewrite_with_anchor_is_not_detected ... ok
test fixed_anchor_one_ahead_after_crash_is_accepted ... ok
test fixed_anchor_two_behind_is_refused ... ok
test prop_deleting_a_middle_record_is_detected_on_open ... ok
test prop_dropping_head_records_is_detected_by_file_sink_verify ... ok
test prop_dropping_the_first_files_is_detected ... ok
test prop_removing_the_last_whole_record_is_detected ... ok
test prop_rotation_boundary_keeps_chain_continuous ... ok
test prop_sealed_file_log_verifies_after_reopen ... ok
test prop_tampering_a_record_is_detected_at_its_index_and_blocks_reopen ... ok
test prop_truncating_tail_is_detected_via_anchor ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.38s
PASS (property tests: audit file sink, tamper and truncation (store))

== [b] property tests: plugin output and B44 regression (exec)
$ cargo test -p exec --test prop_plugin_output -- --test-threads=1
running 9 tests
test prop_classify_line_never_panics ... ok
test prop_lines_without_the_waiting_text_are_other ... ok
test prop_reader_never_panics_and_caps_every_line ... ok
test prop_reader_splits_short_lines_exactly ... ok
test prop_redacted_excerpt_is_at_most_max_chars_and_contains_no_seeded_secret ... ok
test prop_secret_straddling_8192_byte_split_is_redacted ... ok
test prop_value_straddling_8192_byte_split_is_redacted ... ok
test prop_waiting_line_detected_with_arbitrary_prefix_and_suffix_noise_per_documented_form ... ok
test regression_b44_secret_straddles_line_split ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.76s
PASS (property tests: plugin output and B44 regression (exec))

== [b] Secret compile-fail doc-tests
$ cargo test -p core --doc
running 4 tests
test crates\core\src\secret.rs - secret::Secret (line 16) - compile fail ... ok
test crates\core\src\secret.rs - secret::Secret (line 24) - compile fail ... ok
test crates\core\src\secret.rs - secret::Secret (line 32) - compile fail ... ok
test crates\core\src\secret.rs - secret::Secret (line 8) ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
PASS (Secret compile-fail doc-tests)

== [b] dependency rule and core source scan (ADR-0006)
$ node scripts/check-deps.mjs
check-deps: dependency rule and core source scan satisfied
PASS (dependency rule and core source scan (ADR-0006))

== [b] cargo deny
$ cargo deny check
advisories ok, bans ok, licenses ok, sources ok
PASS (cargo deny)

== [b] clippy -D warnings
$ cargo clippy --workspace --all-targets -- -D warnings

PASS (clippy -D warnings)

== [b] rustfmt
$ cargo fmt --all -- --check

PASS (rustfmt)

SMOKE M5 layer b passed
```

## layer c

Command: `node scripts/smoke-m5.mjs --layer c` (2026-12-06). Also run once before the commit: `cargo test --workspace -- --test-threads=1` (all test binaries `ok`, 413 Rust tests passed, 0 failed), `node scripts/check-criteria-map.mjs` (147 rows, 104 criteria, one open gap for layer E: demo-mode/1.1).

Leaks found and fixed in this layer: see `docs/reviews/m5-canary-paths.md`.

```text

== [c] canary: SDK error text (aws)
$ cargo test -p aws --test canary_sdk -- --test-threads=1
running 2 tests
test canary_sdk_error_text_absent_from_every_mapped_error ... ok
test canary_sdk_incomplete_start_response_does_not_echo_the_token ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
PASS (canary: SDK error text (aws))

== [c] canary: app paths, original suite and mutation guard
$ cargo test -p app --test canary --test canary_m5 --test canary_mutation -- --test-threads=1

running 12 tests
test canary_aws_names_and_tags_absent_from_ui_state_log_audit ... ok
test canary_cli_stderr_absent_from_sign_in_and_credential_errors ... ok
test canary_favourite_and_remote_host_and_reason_absent_from_audit_unredacted_free_text ... ok
test canary_plugin_stderr_and_stdout_absent_everywhere ... ok
test canary_preflight_output_absent ... ok
test canary_preflight_probe_text_is_redacted_at_the_source ... ok
test canary_sdk_error_text_absent_from_error_dialog_dto_log_audit ... ok
test canary_ui_dtos_have_no_secret_typed_or_token_named_fields ... ok
test canary_warning_events_redacted ... ok
test regression_audit_remote_host_and_principal_with_key_shape_are_redacted ... ok
test regression_node_dto_redacts_name_tag_key_and_tag_value ... ok
test regression_startup_warning_with_key_shape_is_redacted ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.71s


running 4 tests
test dropping_any_one_rule_makes_the_canary_scan_fail ... ok
test each_rule_protects_its_own_class ... ok
test full_rule_set_leaves_no_canary ... ok
test mutation_each_new_canary_path_detects_a_leak_when_redaction_is_removed ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
PASS (canary: app paths, original suite and mutation guard)

== [c] canary: UI (hostile text is inert, no storage or console copy)
$ node node_modules/vitest/vitest.mjs run src/canary.test.tsx
RUN  v5.1.2 C:/Users/hberm/Desktop/AWS_SpiceConex/.worktrees/m5/ui


 Test Files  1 passed (1)
      Tests  3 passed (3)
   Start at  13:48:16
   Duration  1.89s (environment 59%, setup 16%, tests 15%, import 6%, transform 4%, worker 1%)
PASS (canary: UI (hostile text is inert, no storage or console copy))

== [c] whole UI suite
$ node node_modules/vitest/vitest.mjs run
RUN  v5.1.2 C:/Users/hberm/Desktop/AWS_SpiceConex/.worktrees/m5/ui


 Test Files  6 passed (6)
      Tests  32 passed (32)
   Start at  13:48:19
   Duration  3.72s (environment 53%, tests 27%, setup 13%, import 4%, transform 1%, worker 1%)
PASS (whole UI suite)

== [c] clippy -D warnings
$ cargo clippy --workspace --all-targets -- -D warnings

PASS (clippy -D warnings)

== [c] rustfmt
$ cargo fmt --all -- --check

PASS (rustfmt)

SMOKE M5 layer c passed
```

## layer d-e

Run on Windows 11 (msedge), 2026-12-06, in the worktree of branch `feat/m5-test-depth-e2e`. No AWS call, no credentials, no `~/.aws` or `.env` read. Output lines with non-ASCII characters (checkmarks, box drawing) are shown with `?`. The Linux-only steps (network namespace) run in CI, see the PR.

Also run once by hand: `cd ui; npm run e2e` (same 13 scenarios, all PASS) and, after the run, no `e2e_host`, `cargo`, or Playwright `msedge` process was left (Get-Process and a CIM command-line filter on `remote-debugging-pipe`).

### Layer d

Command: `node scripts/smoke-m5.mjs --layer d`

```text

== [d] UI build (the e2e serves ui/dist)
$ node node_modules/vite/bin/vite.js build
?[36mvite v8.4.1 ?[32mbuilding client environment for production...?[36m?[39m
transforming...
??? 36 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                   0.41 kB ??? gzip:   0.27 kB
dist/assets/index-Bxvg-RZg.css    5.34 kB ??? gzip:   1.57 kB
dist/assets/index-AOlDEUNU.js   574.97 kB ??? gzip: 158.60 kB

?[32m??? built in 211ms?[39m
PASS (UI build (the e2e serves ui/dist))

== [d] e2e host builds
$ cargo build -p app --example e2e_host

PASS (e2e host builds)

== [d] e2e host protocol: closed command list, demo only, events
$ cargo test -p app --test e2e_host_protocol -- --test-threads=1
running 4 tests
test host_answers_known_command ... ok
test host_emits_run_state_changed_after_open_tunnel ... ok
test host_refuses_to_run_without_demo_mode ... ok
test host_rejects_unknown_command_name ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.53s
PASS (e2e host protocol: closed command list, demo only, events)

== [d] demo e2e: 13 scenarios in a real browser against the demo backend (CSP from tauri.conf.json, no foreign request)
$ node tests/e2e/run.mjs
e2e browser=msedge csp=tauri.conf.json host=direct
PASS e2e_demo_banner_visible_on_every_screen (454 ms)
PASS e2e_select_demo_context (165 ms)
PASS e2e_fleet_loads_1000_nodes (776 ms)
PASS e2e_open_session_non_production_and_terminal_shows_scripted_output (312 ms)
PASS e2e_open_tunnel_reaches_ready (254 ms)
PASS e2e_more_than_3_nodes_requires_confirmation_with_count (724 ms)
PASS e2e_hostile_node_name_renders_as_text (997 ms)
PASS e2e_stop_session_and_tunnel_updates_registry (11294 ms)
PASS e2e_quit_dialog_lists_runs_and_stop_all_ends_them (337 ms)
PASS e2e_production_context_requires_typed_last_4_digits (1578 ms)
PASS e2e_no_csp_violation (1 ms)
PASS e2e_no_non_loopback_request (0 ms)
PASS e2e_audit_files_only_under_demo_dir (98 ms)
PASS e2e_no_csp_violation (2 ms)
PASS e2e_no_non_loopback_request (0 ms)
PASS e2e_audit_files_only_under_demo_dir (81 ms)
E2E PASSED
PASS (demo e2e: 13 scenarios in a real browser against the demo backend (CSP from tauri.conf.json, no foreign request))

== [d] B49 probe: same flow under style-src self only
$ node tests/e2e/run.mjs --strict-style
e2e browser=msedge csp=strict style-src host=direct
PASS e2e_select_demo_context (363 ms)
PASS e2e_fleet_loads_1000_nodes (748 ms)
PASS e2e_open_session_non_production_and_terminal_shows_scripted_output (303 ms)
B49 probe: 12 CSP violations under style-src 'self' (directives: style-src-elem); console errors: 12
E2E PASSED
PASS (B49 probe: same flow under style-src self only)

== [d] clippy -D warnings
$ cargo clippy --workspace --all-targets -- -D warnings

PASS (clippy -D warnings)

== [d] rustfmt
$ cargo fmt --all -- --check

PASS (rustfmt)

SMOKE M5 layer d passed
```

### Layer e

Command: `node scripts/smoke-m5.mjs --layer e`

```text

== [e] network harness script tests (argv vector, exit 3 off Linux, empty argv)
$ node --test scripts/run-no-network.test.mjs
usage: run-no-network.mjs <program> [args...]
run-no-network: not supported on win32 (Linux network namespaces only)
run-no-network: not supported on darwin (Linux network namespaces only)
??? no_network_argv_is_passed_through_unchanged (1.3371ms)
??? no_network_refuses_an_empty_argv (1.3543ms)
??? no_network_exits_3_on_non_linux (0.179ms)
??? tests 3
??? suites 0
??? pass 3
??? fail 0
??? cancelled 0
??? skipped 0
??? todo 0
??? duration_ms 85.1518
PASS (network harness script tests (argv vector, exit 3 off Linux, empty argv))

== [e] network harness on this OS (Linux runs the probe in a namespace, others must exit 3)
$ node scripts/smoke-netdeny.mjs
run-no-network: not supported on win32 (Linux network namespaces only)
netdeny: harness correctly reports "not supported" on win32 (exit 3); the namespace proof runs on the Linux CI leg
PASS (network harness on this OS (Linux runs the probe in a namespace, others must exit 3))

== [e] plugin contract against the stub plugin
$ cargo test -p exec --test plugin_contract -- --test-threads=1
running 6 tests
test contract_a_silent_plugin_is_not_reported_waiting ... ok
test contract_argv_is_six_positions_in_the_documented_order ... ok
test contract_child_environment_carries_no_credential_variables ... ok
test contract_china_partition_endpoint ... ok
test contract_early_exit_gives_code_and_redacted_stderr_before_the_exit_event ... ok
test contract_response_travels_only_in_the_environment ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.94s
PASS (plugin contract against the stub plugin)

== [e] plugin adapter unit tests (argv, env allow list)
$ cargo test -p exec --lib -- --test-threads=1
running 9 tests
test plugin::tests::argv_has_no_token_and_env_has_it ... ok
test plugin::tests::china_endpoint_suffix ... ok
test plugin::tests::env_allow_list_drops_credential_variables ... ok
test plugin::tests::override_must_be_an_absolute_file ... ok
test plugin::tests::relative_path_entries_and_cwd_are_skipped ... ok
test plugin_output::tests::classifies_waiting_line ... ok
test plugin_output::tests::excerpt_redacts_and_caps ... ok
test probe::tests::busy_port_is_not_free_and_connectable ... ok
test probe::tests::picked_port_is_free ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.52s
PASS (plugin adapter unit tests (argv, env allow list))

== [e] headless boot of the demo wiring
$ cargo run --quiet -p app -- --self-check
self-check: 18 allowlisted commands
self-check: demo banner state = visible
self-check: context demo 123456789012 us-east-1, fleet 1000 of 1000 nodes
self-check: preflight connect_allowed = true
self-check: no network: demo wiring names no network adapter and no AWS call was made
self-check: ok
PASS (headless boot of the demo wiring)

== [e] criteria map (final)
$ node scripts/check-criteria-map.mjs --final
criteria map ok: 157 rows, 104 criteria (final)
PASS (criteria map (final))

== [e] AWS endpoint scan
$ node scripts/scan-aws-endpoints.mjs
scan-aws-endpoints: no non-allowlisted AWS endpoints
PASS (AWS endpoint scan)

== [e] dependency rule
$ node scripts/check-deps.mjs
check-deps: dependency rule and core source scan satisfied
PASS (dependency rule)

SMOKE M5 layer e passed
```

### Full verification at the same commit

| Command | Exit |
|---|---|
| `cargo fmt --all -- --check` | 0 |
| `cargo clippy --workspace --all-targets -- -D warnings` (inside both smoke layers) | 0 |
| `cargo test --workspace -- --test-threads=1` | 0 |
| `cargo deny check` | 0 |
| `cargo audit` | 0 |
| `node --test "scripts/*.test.mjs"` | 0 |
| `node scripts/check-workflows.mjs` | 0 |
| `git diff --exit-code -- ui/src/generated` | 0 |
| `npm run lint`, `npm run typecheck`, `npm test`, `npm audit --audit-level=high` (in `ui`) | 0 |


## final
Run on Windows (win32) from the root of the M5 worktree, once, in single-run mode, at the commit that precedes the documentation commit of layer F. No AWS, no credentials, no network. Result: every command exited 0. No code changed in layer F, so no fix was needed.

| Command | Exit | Output (key lines) |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | no output |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | `Finished` |
| `cargo test --workspace -- --test-threads=1` | 0 | 423 tests passed, 0 failed (includes proptest suites, canary suites, plugin contract, e2e host protocol, 4 core doc-tests) |
| `node scripts/check-deps.mjs` (ADR-0006) | 0 | `check-deps: dependency rule and core source scan satisfied` |
| `cargo deny check` | 0 | licence `Unicode-DFS-2016` allowance unused (warning only) |
| `cargo audit` | 0 | 526 crates, one allowed warning: `chrono` 0.4.45 unmaintained (B48) |
| `npm ci --ignore-scripts` (in `ui`) | 0 | |
| `npm run lint` (in `ui`) | 0 | |
| `npm run typecheck` (in `ui`) | 0 | |
| `npm test` (in `ui`) | 0 | `Test Files 6 passed (6)`, `Tests 32 passed (32)` |
| `npm audit --audit-level=high` (in `ui`) | 0 | `found 0 vulnerabilities` |
| `node --test scripts/*.test.mjs` (file list expanded) | 0 | `tests 93`, `pass 93`, `fail 0` |
| `node scripts/check-workflows.mjs` | 0 | |
| `node scripts/check-policies.mjs` | 0 | |
| `node scripts/check-criteria-map.mjs --final` | 0 | `criteria map ok: 157 rows, 104 criteria (final)` |
| `node scripts/scan-aws-endpoints.mjs` | 0 | `no non-allowlisted AWS endpoints` |
| `node scripts/scan-preflight-no-download.mjs` | 0 | |
| `node node_modules/vite/bin/vite.js build` (in `ui`) | 0 | built `ui/dist` for the e2e |
| `cargo build -p app --example e2e_host` | 0 | |
| `node tests/e2e/run.mjs` (M5 e2e, msedge, CSP from `tauri.conf.json`) | 0 | 13 scenarios `PASS`, `E2E PASSED`, including `e2e_no_csp_violation`, `e2e_no_non_loopback_request`, `e2e_audit_files_only_under_demo_dir` |
| `node scripts/smoke-netdeny.mjs` | 0 | `harness correctly reports "not supported" on win32 (exit 3)`. The namespace proof runs on the Linux CI leg (B54, B55) |
| `git diff --exit-code -- ui/src/generated` | 0 | no drift (only CRLF notices) |

Background processes: the commands above left no cargo, node or browser process of this run. One orphaned `npx prettier --write src/m5-criteria.test.tsx` node process, started at 13:00 by an earlier layer, was found hanging and was stopped. The Edge windows belong to the user's session and were left alone. No node or cargo process remains.
