# QA: context-and-sign-in

Status: M2, layers a to c. Author: qa-engineer step of the implementation workflow. This is a traceability report, not a security review. Commands: `cargo test --workspace -- --test-threads=1`, `node scripts/smoke-m2.mjs`. Gates are listed in `docs/reviews/m2-pr-body.md`.

| Criterion | Test (crate, file) | Status |
|---|---|---|
| 1.1 identity shown | `context_shows_identity` (core, services/tests.rs), `smoke_context` (app) | Met for the backend |
| 1.1 UI renders all three | `ui_context_bar_renders` | **Not met in M2, layer d** (no UI in M2, backlog B32) |
| 1.2 fleet cleared and stale generation dropped | `stale_generation_dropped` (core) | Met |
| 1.3 region validator, 5 cases | `region_validator_5_cases` (core domain and services, no AWS call on bad input) | Met |
| 1.4 unknown profile rejected by membership | `unknown_profile_rejected` (core), `profile_by_membership` (core domain) | Met |
| 2.1 canary: credentials in no log, audit, UI state, argv, error text | `canary_suite_finds_no_seeded_secret` (app, canary.rs) | Met |
| 2.2 exactly 1 refresh 4 minutes before expiry | `refresh_before_expiry` (core) | Met |
| 2.3 account change invalidates | `account_change_invalidates` (core) | Met |
| 3.1 sign-in then re-resolution without restart | `sign_in_then_resolve` (core), `sign_in_succeeds_and_fails_by_exit_code` (auth) | Met |
| 3.2 cancel kills the child within 2 s | `sign_in_cancel_kills_child` (auth), `sign_in_cancel_reports_cancelled` (core) | Met |
| 3.3 `mfa_serial` profile unsupported with explanation | `mfa_profile_unsupported` (auth adapter and core service) | Met |

## Tasks
Backend tasks 1 to 5 are done. Task 6 (commands) and 7 (UI) are **not done in M2, layer d**. Task 8 is this file. Task 9 (security review) is the reviewer's.

## Notes
- Credentials expire path: `FleetService::load` re-resolves once on `CredentialError` (ADR-0004), because `aws` maps `ExpiredToken` to that kind.
- Manual real-account checks: `docs/release/m2-checklist.md`.
