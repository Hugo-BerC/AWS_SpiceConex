# M5 layer c security review (canary tests)

Scope: `git diff origin/main...HEAD` in `.worktrees/m5`, commit dadd2f2 (layer c) plus the layer b source fix it builds on (d5df785). Evidence from the coder's commit messages and `docs/reviews/m5-smoke.md`. The suites were not re-run, as instructed.

## Verdict: APPROVED (no blocking findings)

## Checklist
| Line | Result | Evidence |
|---|---|---|
| Free-text paths covered | pass | `docs/reviews/m5-canary-paths.md` lists 17 paths: plugin stdout/stderr, SDK errors, AWS names/tags, CLI stderr, sso login output, preflight, remote_host, favourites, reason, audit context, context, settings, warnings, error dialogs, diagnostic log, credentials, UI rendering. The list matches the sources I cross-checked in the diff (DTO constructors, `AuditService::write`, `Api::new`, `read_redacted_lines`). Sinks: log, audit, UI state (DTOs and events), argv (stub logs it), error dialogs. |
| Everything goes through `core::redact` | pass | New code calls `spice_core::redact::redact` in `dto.rs` (context, profile, node name/tags/platform/IP/state/checklist, run remote_host, settings, favourites), `api.rs` (startup warnings), and `audit.rs` (profile, principal, targets, session_id, remote_host). `plugin_output.rs` still ends in `redacted_excerpt`. No second redaction function and no bypass added. |
| No control weakened | pass | The diff only adds to test files. The 51 deleted lines are all in `src` and replace unredacted code with redacted code. No hook, permission, CSP, allowlist or `.kiro` file touched. A mutation test (`canary_mutation.rs`) shows the scan fails when redaction is removed. |
| Code fixes keep text through redact | pass | `read_redacted_lines` (B44) caps a line at 8192 bytes, discards the remainder, trims the trailing partial token, then redacts. It never emits a second piece. Pinned by `regression_b44_secret_straddles_line_split` and a property test. |
| Audit | pass | Redaction at the single write point, before hashing, so the chain stays consistent. Intent-first and fail-closed are untouched. |
| Credentials | pass | `Secret` gained compile-fail doc-tests (no Debug, Serialize or Clone) plus a passing control. A test asserts that no DTO field is secret-typed or token-named. |
| Dependency rule / supply chain | pass | `proptest` is added only as a dev-dependency to core, store and exec. It is justified in `m5-dependencies.md`, MIT or Apache-2.0. Layer b smoke records `cargo deny` clean and `cargo audit` exit 0 (existing chrono warning, B48). Layer c adds no dependencies. No install scripts. |
| IPC, processes, IAM, context | n/a | Not touched by this diff. |
| Recorded results | pass | Layer c smoke passed (`SMOKE M5 layer c passed`), clippy `-D warnings` and rustfmt PASS, 413 Rust tests and the UI suite pass, criteria map checker ok. |

## Non-blocking findings (backlog)
1. Display redaction of identifiers: `ProfileDto.name` and `FavouriteDto.name` are now redacted. If a profile or favourite name contains a secret shape, the UI would send back the redacted text, and the membership check in `select_context` or `delete_favourite` would fail. This fails closed, and the case is vanishingly rare. Accept it, and note it in the backlog.
2. `RunDto.session_id` (a string from AWS) is not redacted in the DTO, though it is redacted in the audit. Add `redact` for consistency. The ID shape is AWS-defined, so the risk is low.
3. A bare secret with no recognisable shape (for example a hostname that is only a secret string) is not detected by `core::redact`. The coder states this limit (B43 context). It matches the security model, which is shape-based.
4. The plugin argv carries the user's own `remote_host` and `reason`. This is by design, and the canary asserts only that credential canaries are absent.

## Not reviewed
Suites were not re-run. The full test bodies (about 1,500 lines in `canary_m5.rs`, `canary_sdk.rs`, `ui/src/canary.test.tsx`) were sampled through the coder's path map rather than read line by line. CI results on the three operating systems were not checked. Layers a, b (except the B44 fix), d and e were not reviewed in depth. Raw terminal bytes are intentionally not a sink (docs/11 section 3).
