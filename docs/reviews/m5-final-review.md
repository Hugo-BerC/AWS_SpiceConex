# Final security review: M5 (whole diff)

Range: `git diff origin/main...HEAD` in `.worktrees/m5` (5 commits, 58 files, d13a3b5 to 1b21017). Method: static read of the diff, the per-layer reviews (`docs/reviews/m5-review-a..d.md`), commit messages and `docs/reviews/m5-smoke.md`. No suite was re-run. No AWS call, no credential read.

Verdict: **APPROVED**. No blocking finding.

## Done criteria

| Criterion | Result | Evidence |
|---|---|---|
| Property tests: validators, redaction, state machines, audit chain | pass | `core/tests/prop_validate.rs`, `prop_redact.rs`, `prop_state.rs`, `prop_audit_chain.rs`; `store/tests/prop_audit_chain.rs` (tamper, deletion, reorder, forged insert, tail truncation via anchor); `exec/tests/prop_plugin_output.rs`. Smoke layer b exit 0. A property found B44 (secret straddling the 8192-byte line split), fixed in `read_redacted_lines` and pinned by `regression_b44_secret_straddles_line_split`. |
| Demo e2e in CI on three OSes | pass (static) | `ci.yml` runs `cargo build -p app --example e2e_host` and `npm run e2e` in the 3-OS matrix (asserted by `ci-gates.test.mjs`). Linux-only legs run the namespace proof and the e2e without network. Local Windows run: 13 scenarios, `E2E PASSED`. ADR-0012 records the driver. CI results after push not checked by me. |
| Every acceptance criterion maps to a named test | pass | `m5-criteria-map.md`: 157 rows over 104 criteria. `check-criteria-map.mjs --final` passes: covered rows name tests that exist, no open gap. The rest are `blocked by manual checklist` or `out of M5, M7`. |
| `docs/release/m5-checklist.md` ready | pass | Sections 0 to 6, the three published policies (A, B, C) with Access Analyzer step, results template and extra-actions table. States that no agent ran any step. |
| No control weakened | pass | No diff in `.kiro/`, `tauri.conf.json`, capabilities, `deny.toml`, `policies/`, IPC allowlist test. Production changes are additive redaction (DTOs, `Api::new`, `AuditService::write` before hashing) and the B44 fix. A commented-out `args[5]` assertion was restored. `canary_mutation.rs` shows the canary scan fails when a rule is dropped. CI keeps `contents: read`, SHA pins, `--ignore-scripts`. |
| No secrets or real account IDs | pass | Added lines hold only `123456789012` and synthetic shapes. The e2e host gets an explicit environment without `AWS_*`; a contract test asserts the child does not inherit them. |
| No background process left | pass | Process listing at 15:28 shows no `e2e_host`, `node`, `cargo`, `app` or stub process. Remaining `msedge` and `msedgewebview2` belong to the user's browser and the IDE. |

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule (ADR-0006) | pass | Only `proptest` in dev-dependencies of core, store, exec. `e2e_host` is an `app` example. `check-deps` is in CI. |
| Supply chain | pass | `proptest` MIT or Apache-2.0, dev-only, justified in `m5-dependencies.md`. `cargo deny` clean, `cargo audit` only the known B48 warning, as recorded. No new npm dependency. |
| IPC closed list | pass | Host accepts only `COMMAND_NAMES`. Shim forwards only invoke and event listen. |
| Demo only, no network | pass | Host refuses to start outside demo mode. Browser leg rejects non-loopback requests. Linux legs add `unshare --net`. Windows and macOS are not OS-denied (B55, owner check in checklist section 5). |
| Process spawning | pass | Argument vectors, `shell:false`. Only privileged command: `sudo -n unshare --net ... setpriv`, which reduces access. |
| Token in env, not argv | pass | `contract_argv_is_six_positions_in_the_documented_order`, `contract_response_travels_only_in_the_environment`. |
| Redaction and canaries | pass | `m5-canary-paths.md` lists 17 paths across log, audit, UI state, argv, error dialogs. |
| Audit | pass | Redaction precedes hashing. Intent-first and fail-closed unchanged. |
| IAM | n/a | No AWS call, no `policies/` change. |

## Non-blocking findings (backlog)

1. Linux namespace legs unproven in CI. `sudo` may reset `PATH`, so `run-no-network.mjs node ...` could fail to find `node`. Fix: resolve the program to an absolute path before wrapping. Do not weaken the step.
2. Network denial is Linux only (B55). Accepted.
3. DTO redaction side effects: a 40-or-more-character base64-like run (long role session name) displays redacted, and a redacted profile or favourite name fails the membership check (fails closed). User-visible, so the owner should accept it. Add a test that a typical long SSO principal ARN is not mangled.
4. `RunDto.session_id` is not redacted in the DTO, although the audit copy is.
5. `check-criteria-map.mjs --final` is not a named CI step. Only its unit test runs. Add it so a stale map fails CI.
6. `ci.yml` has no trailing newline.
7. `--strict-style` in `tests/e2e/run.mjs` resets `failed`. Keep it out of CI.
8. B44 cost: bytes past 8192 in one piped line are dropped. Accepted.

## Not reviewed

- CI results on the three operating systems after the push, including the Linux namespace legs. The PR must show them green before merge.
- Real Tauri window, plugin, AWS and WebViews (owner checklist).
- Full bodies of `canary_m5.rs`, `canary_sdk.rs`, `ui/src/canary.test.tsx` (sampled via the path map).
- Suite behaviour (not re-run, by instruction).

## Delivery note

The requested paths `.agents/tasks/m5/review-final.md` and `gate-final.json` are blocked for this agent (permission profile allows `docs/reviews/**` only). This report and `docs/reviews/m5-final-verdict.json` are the equivalent. An authorised agent must copy the verdict to `gate-final.json`.
