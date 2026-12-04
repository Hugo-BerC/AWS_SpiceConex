# QA: audit-and-redaction

Status: M2, layers a to c. Author: qa-engineer step of the implementation workflow. This is a traceability report, not a security review. Commands: `cargo test --workspace -- --test-threads=1`, `node scripts/smoke-m2.mjs`. Gates are listed in `docs/reviews/m2-pr-body.md`.

| Criterion | Test (crate, file) | Status |
|---|---|---|
| 1.1 record fields and `verify_audit` OK for 1,000 | `audit_verifies_1000` (store), `chain_verifies` and `record_schema_is_allow_listed` (core), `smoke_audit` (app) | Met |
| 1.2 altering record 500 reports 500 | `tamper_record_500_reports_500` (store), `chain_detects_tamper_position` (core), `smoke_audit` (file edit, reports `Err(500)`) | Met |
| 1.3 write failure is `AuditUnavailable` | `audit_write_failure_is_audit_unavailable` (store), `audit_intent_fails_closed` (core: sign-in and context selection do not proceed) | Met. The failure uses a parent path that is a file, not a read-only directory (not reliable on Windows) |
| 1.4 fsync per record, crash after 10 leaves 10 valid | `crash_after_10_leaves_10_valid` (store) | Met |
| 2.1 one test per redaction class | `redact::tests` in core: `access_key_id_akia_and_asia`, `secret_access_key_json_and_kv`, `session_token_value`, `token_value`, `stream_url`, `start_session_response_env`, `authorization_header`, `base64_run_40_or_more` | Met |
| 2.2 canary across log, audit, UI state, argv, errors on 3 OSes | `canary_suite_finds_no_seeded_secret` (app). CI matrix runs `cargo test --workspace` on Windows, macOS, Linux | Met locally (Windows). Linux and macOS: confirmed by the CI check step after the push |
| 2.3 removing one rule fails the canary | `dropping_any_one_rule_makes_the_canary_scan_fail`, `each_rule_protects_its_own_class` (app, canary_mutation.rs) | Met. Mutation result: removing `access_key_id` leaks the access key ID, removing `secret_key_value` leaks the secret, session token and token value, removing `authorization` leaks the header token, removing `base64_run` leaks the long run. The scan found a leak in 4 of 4 mutations |
| 3.1 rotation keeps 5 files of at most 5 MiB | `rotation_keeps_5_files_5mib` (store, small limits) | Met |
| 3.2 release ignores `RUST_LOG` for SDK crates, no bodies | `release_ignores_rust_log` (store) | Met |
| 3.3 audit records hold no terminal data, command text or parameter values | `record_schema_is_allow_listed` (core: exact key set), `AuditEntry` has no free-text field | Met |

## Tasks
Tasks 1 to 5 are done. Task 6 (security review) is the reviewer's.

## Notes
- The canary flows use the real `auth` adapter with the stub `aws` (argv logged through `STUB_ARGV_LOG`), the real `store` audit and diagnostic files, `FakeAws` and the fleet service. The flow that makes the stub print canaries passes that text through the stub's own argv, so its argv log is not scanned (comment in canary.rs).
- Redaction is applied by `AppError` constructors, by `DiagnosticLog::log` and by the auth adapter before text reaches an error.
