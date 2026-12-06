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
