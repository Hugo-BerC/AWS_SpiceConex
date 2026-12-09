# Security review: remove typed last-4 production confirmation

Scope: `git diff origin/main...HEAD` in `.worktrees/no-typed-last4`, one commit (`da1bdcb`), 38 files. Spec: `docs/adr/*production-confirmation-without-typed-digits.md` (ADR-0013), task `.agents/tasks/remove-typed-last4-prompt.md`. Implements the owner decision of 2026-12-09. Reviewer did not author the change.

## Checks requested

| Check | Result | Evidence |
|---|---|---|
| Dialog still shows account, region, principal, operation, targets | Pass | `ui/src/components/ConfirmDialog.tsx` lines 30-58 render `account_id`, `region`, `principal_arn`, `operation`, targets from the backend prompt. Only the typed field and its `disabled` gate were removed. PRODUCTION marking (`req.kind === 'production' \|\| matched_pattern`) kept. `docs/11` s5 still lists all fields. |
| Token single-use, expiring, generation-bound | Pass | `session.rs` `confirm` (and the same lines in `tunnel.rs`): expiry check, generation check, `pending.remove(token)` before `launch` are unchanged in the diff. The app boundary still requires a 32-char hex token. |
| Read-only refusal unchanged | Pass | `confirm.rs`: `Refused` is still evaluated first in `for_access`, and `check()` still returns `read_only_context` for it. Test `read_only...` kept (`check()` is Err). |
| Audit-first unchanged | Pass | No change to the launch path or audit calls in `session.rs` / `tunnel.rs` beyond the signature. |
| Non-production >3 nodes confirmation unchanged | Pass | `Button { count }` branch and its test untouched. |
| Post-MVP Execute confirmations untouched | Pass | `docs/11` s6 has no diff. ADR-0013 decision 4 scopes them out. No Execute code exists in the diff. |
| ADR states residual risk | Pass | ADR-0013 Consequences: "sign-in proves identity, not intent", wrong-context reflex click, remaining mitigations, revisit trigger. `docs/11` s5 repeats it. ADR-0009 header marks the partial supersession. |
| `typed_text` removal is sound | Pass | The only readers were the two Access `confirm` paths. A free-text input with no reader is trust-boundary surface, so removal reduces attack surface. The `has_control`/length validation went with it. `git grep typed_text` in `crates` and `ui/src` leaves only a test name. F11 defines its own plan commands (`docs/10` s5). Generated TS types regenerated, `last4` dropped from the DTO. |

## Checklist lines

| Line | Result |
|---|---|
| Dependency rule | n/a, no Cargo.toml or import-edge change. |
| IPC validation, no arbitrary process/path/AWS op | Pass. Command surface shrinks by one parameter. Token validation retained. |
| Credentials | n/a, untouched. |
| Redaction / canary | n/a, no new free-text path (one was removed). |
| Audit | Pass, see above. |
| Context (generation, backend-rendered confirmation) | Pass. Prompt still built from stored `Context`, never from UI input. |
| Processes | n/a, untouched. |
| IAM | n/a, no AWS call or policy change. |
| Supply chain | n/a, no dependency or lockfile change in the diff stat. The coder recorded `cargo deny`, `cargo audit`, `npm audit` ok. |
| Hooks and permissions | Pass. No `.kiro` guard files changed (only specs under `.kiro/specs`). |

## Findings

1. **Non-blocking.** Behavioural weakening, accepted by the owner and documented: a reflex click in a wrong production context is no longer stopped by the dialog. Mitigations remain: Cancel is the first focusable control and receives initial focus (`useDialogFocus` focuses the first control), Escape and Cancel never confirm, danger styling, read-only patterns. No fix needed. Revisit trigger is in the ADR.
2. **Non-blocking.** `ConfirmationRequirementDto` maps `None` and `Refused` to kind `button`. This is unchanged behaviour and cannot be reached for `Refused` (the command fails first). No action.
3. **Non-blocking.** ADR-0013 status is "Proposed, accepted when the PR merges". Consistent with the repo's process. The owner merges.

No blocking findings.

## Not reviewed

- I did not re-run test suites. I relied on the results the coder recorded in the commit body (fmt, clippy, 40 Rust suites, vitest 164/164, e2e, deny, audit, scripts).
- Rendered UI and the e2e run in a browser were not inspected. Focus-on-Cancel is inferred from the DOM order (Cancel precedes Confirm) and `useDialogFocus`.
- Historic dated review reports under `docs/reviews/` keep old text by design and were not checked.
- Generated TS files were read only in the stat, not line by line.

VERDICT: APPROVED
