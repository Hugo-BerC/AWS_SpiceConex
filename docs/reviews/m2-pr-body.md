# M2 pull request body (draft)

Milestone 2: context, credentials, fleet, audit and redaction. Base `main`. Branch `feat/m2-context-credentials-fleet`. No push or merge was done by the author.

## Criteria per spec
Details with test names: `docs/reviews/context-and-sign-in-qa.md`, `fleet-view-qa.md`, `audit-and-redaction-qa.md`.

| Spec | Met | Not met in M2 |
|---|---|---|
| context-and-sign-in | 1.2, 1.3, 1.4, 2.1, 2.2, 2.3, 3.1, 3.2, 3.3, and 1.1 for the backend | 1.1 UI part (`ui_context_bar_renders`), tasks 6 and 7: layer d, B32 |
| fleet-view | 1.1 to 1.4, 2.1 and 2.2 (data), 3.1 and 3.2 (functions) | 3.3 hostile-name UI test, UI parts of 2.1, 3.1, 3.2, task 5: layer d, B32 |
| audit-and-redaction | 1.1 to 1.4, 2.1, 2.3, 3.1 to 3.3, 2.2 on Windows | 2.2 on Linux and macOS is confirmed by CI after the push |

M2 done-when list (`docs/17-roadmap.md`): MVP criteria 1 to 4 and 12 with fakes: met. `core::redact` and canary suite run in `cargo test --workspace` on the CI matrix. Audit chain verifies and fails closed: met. 1,000-node pagination and AccessDenied to Unknown: met. IAM policy: `ReadFleet` equals the calls (`scripts/policy-matches-code.test.mjs`); the contract is `docs/aws/fleet-view-contract.md`.

## Gate (Windows, local)
`cargo fmt --all -- --check` ok. `cargo clippy --workspace --all-targets -- -D warnings` ok. `cargo test --workspace -- --test-threads=1` ok (core 55 with fakes, auth 13, aws 10, store 13, app 1 + canary 2 + mutation 3 + smoke 3). `node --test "scripts/*.test.mjs"` 44 pass. `node scripts/check-deps.mjs` ok. `node scripts/scan-aws-endpoints.mjs` ok. `cargo deny check`: advisories, bans, licenses, sources ok. `cargo audit`: no vulnerabilities.

## Smoke output
Command: `node scripts/smoke-m2.mjs` (exit 0). Summary of all layers:

~~~
PASS (layer-a: core domain, redact, fakes)
PASS (layer-a: dependency rule and core source scan)
PASS (layer-a: aws endpoint scan)
PASS (layer-b: auth adapter with stub aws)
PASS (layer-b: aws adapter with recorded responses (1000 nodes, retry, access denied))
PASS (layer-b: store audit chain, settings, diagnostic rotation)
PASS (layer-b: policy equals code)
PASS (layer-b: dependency rule (adapters do not depend on each other))
PASS (layer-b: aws endpoint scan)
PASS (layer-c: services with fakes (context, fleet 1000 nodes, audit fail-closed))
PASS (layer-c: canary suite and redaction mutation check)
PASS (layer-c: smoke flows: context, fleet, audit)
PASS (layer-c: dependency rule and core source scan)
PASS (layer-c: aws endpoint scan)
SMOKE M2: layer-a, layer-b, layer-c passed
~~~

Layer c in full (`node scripts/smoke-m2.mjs layer-c`):

~~~
== layer-c: services with fakes (context, fleet 1000 nodes, audit fail-closed)
$ cargo test -p core --features fakes services -- --test-threads=1
test services::tests::fleet_paginates_1000 ... ok
test services::tests::mfa_profile_unsupported ... ok
test services::tests::refresh_before_expiry ... ok
test services::tests::region_validator_5_cases ... ok
test services::tests::sign_in_cancel_reports_cancelled ... ok
test services::tests::sign_in_then_resolve ... ok
test services::tests::ssm_access_denied_degrades_unknown ... ok
test services::tests::stale_generation_dropped ... ok
test services::tests::unknown_profile_rejected ... ok
test services::tests::unmanaged_and_hybrid_rows ... ok

test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.03s
PASS (layer-c: services with fakes (context, fleet 1000 nodes, audit fail-closed))

== layer-c: canary suite and redaction mutation check
$ cargo test -p app --test canary --test canary_mutation -- --test-threads=1
test canary_sees_secret_in_argv_of_the_stub_when_present ... ok
test canary_suite_finds_no_seeded_secret ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.24s


running 3 tests
test dropping_any_one_rule_makes_the_canary_scan_fail ... ok
test each_rule_protects_its_own_class ... ok
test full_rule_set_leaves_no_canary ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
PASS (layer-c: canary suite and redaction mutation check)

== layer-c: smoke flows: context, fleet, audit
$ cargo test -p app --test smoke_m2 -- --nocapture --test-threads=1
test smoke_context ... expired SSO -> SignInRequired
context: account=123456789012 arn=arn:aws:sts::123456789012:assumed-role/Dev/alice region=us-east-1 production=true generation=Generation(2)
region us-east -> Validation
profile nope -> Validation
audit chain verifies after context flow
ok
test smoke_fleet ... fleet: rows=1000 ssm_calls=20 ec2_calls=1 warnings=0
context change cleared the fleet
denied: readiness=Unknown banner=Access denied for ssm:DescribeInstanceInformation. Readiness may be incomplete.
ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.45s
PASS (layer-c: smoke flows: context, fleet, audit)

== layer-c: dependency rule and core source scan
$ C:\Program Files\nodejs\node.exe scripts/check-deps.mjs
check-deps: dependency rule and core source scan satisfied
PASS (layer-c: dependency rule and core source scan)

== layer-c: aws endpoint scan
$ C:\Program Files\nodejs\node.exe scripts/scan-aws-endpoints.mjs
scan-aws-endpoints: no non-allowlisted AWS endpoints
PASS (layer-c: aws endpoint scan)

SMOKE M2: layer-a, layer-b, layer-c passed
~~~

## Dependencies added in M2 (licences checked by `cargo deny check`)
- core: `serde`, `serde_json` (audit records and UI display types), `sha2` (audit hash chain), `time` (RFC 3339 timestamps, `Clock`), `tokio-util` without default features (`CancellationToken` in port signatures), `zeroize` (`Secret<T>`). Dev: `tokio` (`rt`, `macros`) for async service tests.
- auth: `tokio` (process, time, io-util, rt, macros, fs: child processes with timeout and `kill_on_drop`), `tokio-util`, `serde_json` (export-credentials JSON), `time` (parse `Expiration`).
- aws: `aws-sdk-sts`, `aws-sdk-ssm`, `aws-sdk-ec2` (typed read calls, ADR-0001), `aws-types`, `aws-credential-types`, `aws-smithy-types`, `aws-smithy-async`, `aws-smithy-runtime-api` (config, static credentials, retry and timeout, sleep, shared HTTP client type), `tokio`. SDK crates use `default-features = false` plus `default-https-client` and `rt-tokio`: the default set pulled legacy rustls 0.21, hyper 0.14 and h2 0.3 with 7 RUSTSEC advisories. Dev: `aws-smithy-http-client` `test-util` (`StaticReplayClient`), `http`.
- store: `toml` (settings), `serde`, `serde_json` (records), `time` (log timestamps).
- app (dev only): `core` with feature `fakes`, `tokio` (`rt`), `tokio-util`, `serde_json`, `time`: canary and smoke tests.

## Deviations and notes for the reviewer
1. No SDK client cache per `(profile, region, generation)`: `SdkAws` builds a client per call from the scope credentials (fresher credentials, cost negligible).
2. ADR-0004 refresh retry on an authorization error lives in `FleetService::load` (one re-resolve on `CredentialError`), not in `auth`.
3. Unknown SSM `PingStatus` maps to `Inactive`, never Ready.
4. `describe_instances` with no IDs lists the region (same IAM action). This finds unmanaged instances and builds the `Unknown` rows when SSM is denied (B31).
5. Settings: unknown keys make the file corrupt (renamed `.bad`).
6. Security review and `docs/reviews/fleet-view-aws-review.md` are for the reviewer step (B33).
7. Backlog: B25 resolved, B26 and B27 still open with reasons, B30 to B33 added.

## CI
Pushed and checked by the later `submit-pr` and `ci-check` steps (`gh run list` and `gh run watch`). Real-account checks: `docs/release/m2-checklist.md`.