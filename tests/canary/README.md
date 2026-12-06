# tests/canary
Seeded-secret regression tests across log, audit, UI state, argv and error dialogs. The tests live next to the code they exercise; this is the index. The full list of free-text paths and the test for each is `docs/reviews/m5-canary-paths.md`.

| Test file | Covers | Sinks |
|---|---|---|
| `crates/app/tests/canary.rs` | M2 and M3: credentials, `StartSession` token, CLI stderr | diagnostic log, audit, UI state, argv, error text |
| `crates/app/tests/canary_m5.rs` | plugin text, command-layer errors, AWS names and tags, CLI stderr and stdout, preflight, remote host, reason, favourites, warnings, `regression_*` for fixed leaks | all five |
| `crates/app/tests/canary_mutation.rs` | each redaction rule is needed; each new path's scan can fail | scan itself |
| `crates/aws/tests/canary_sdk.rs` | SDK error text through every mapped error | error fields, `Debug`, `Display`, JSON |
| `ui/src/canary.test.tsx` | hostile text renders as text; no storage or console copy; no token fields in UI state | DOM, storage, console |

Run: `cargo test -p aws --test canary_sdk -p app --test canary --test canary_m5 --test canary_mutation -- --test-threads=1` and `cd ui; npm test`. Or `node scripts/smoke-m5.mjs --layer c`.