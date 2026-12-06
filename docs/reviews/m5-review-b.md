# M5 layer b review (property tests)

Scope: `git diff origin/main...HEAD` in `.worktrees/m5`, commit d5df785 (layer b). Evidence read from the commit message and `docs/reviews/m5-smoke.md`. No suite was re-run.

## Coverage against the brief

| Area | Where | Invariants asserted |
|---|---|---|
| Validators | `core/tests/prop_validate.rs` (20) | Node ID shape against a reference function, mutation rejection, 1 to 20 node limit, port 0 and over 65535 refused, privileged-port warning iff below 1024, remote host rules, reason and favourite name limits, region against the docs/10 regex, profile membership only, copy-CLI quoting |
| `core::redact` | `prop_redact.rs` (13) | Seeded key IDs, key-value, JSON, base64 and Authorization secrets are removed. Idempotent, never panics, unchanged without secret shapes, bounded growth, every rule needed. B43 pinned |
| Session and tunnel state machines | `prop_state.rs` (8) | Every state and event pair against a reference model, terminal states never left, invalid events rejected with state kept, Failed absorbing, stale generation rows never visible |
| Audit chain | `core/prop_audit_chain.rs` (8), `store/prop_audit_chain.rs` (11) | Sealed chain verifies. Single-field tamper is found at its index. Rehash-tamper, middle deletion, head deletion, reorder and forged insert are detected. File sink: rotation continuity, reopen, dropped head files, tail truncation through the anchor, last record removal, anchor one ahead accepted, two behind refused. The full-rewrite limit is pinned as a documented test, not hidden |
| Plugin output | `exec/prop_plugin_output.rs` (9) | Readiness classification, excerpt cap and redaction, line splitting, B44 properties and fixed regression |

The properties check behaviour, not only "does not panic". Truncation and tamper detection are both covered, including the limit the design already documents.

## Defect found and fixed

B44 (secret straddling the 8192-byte piped line split) was reproduced by a property, fixed in `exec::plugin_output::read_redacted_lines` (keep the first 8192 bytes minus the trailing partial token, discard the rest of the line), and pinned by `regression_b44_secret_straddles_line_split`. The fix removes the host reader loop's duplicate and does not weaken a control. `host.rs` now uses the shared function, so the production path is the tested path. Cost: bytes past 8192 in one line are dropped, which is acceptable for plugin stdout and stderr and recorded in the backlog.

## Dependencies

`proptest` 1 as a dev-dependency of core, store and exec only. Justification, licence (MIT or Apache-2.0), alternatives and transitive crates are in `docs/reviews/m5-dependencies.md`. `cargo deny` and `cargo audit` are reported clean (the existing chrono warning is B48). `check-deps` passed. `Secret<T>` compile_fail doc-tests avoid adding `trybuild`, with a passing control example.

## Nothing weakened

No existing test or control was removed or loosened. Production code changes are limited to the B44 fix and doc comments. The `props!` macro is a workaround for the `core` crate name shadowing `::core`, with case counts fixed in code and persistence off.

## Verification evidence

Smoke layer b exit 0, with core 20+13+8+8, store 11, exec 9 and 4 doc-tests. Workspace `cargo test --features core/fakes` exit 0, clippy `-D warnings`, fmt, deny and audit recorded. Criteria map checker ok.

## Verdict

APPROVED. No blockers.
