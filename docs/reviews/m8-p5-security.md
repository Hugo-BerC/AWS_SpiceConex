# M8 final security review: whole branch (Run Command)
VERDICT: APPROVED
Scope: `git -C .worktrees/m8 diff origin/main...HEAD` (105 files, branch `feat/m8-run-command`, head `cf795fb`). Reviewer is not the author. Phases 1 to 4 had their own APPROVED reviews (`m8-p1` re-review, `m8-p2`, `m8-p3`, `m8-p4`); this review re-checks the whole branch and phase 5 docs.

D2 (no typed text, no separate dialog, one Execute button) is an accepted owner decision, not a finding. Residual risk: a signed-in user with execute mode on who presses Execute on the wrong account, region or node set runs arbitrary code as root or SYSTEM on up to 50 nodes with no further check.

## D2 residual risk is stated
| Place | Evidence |
|---|---|
| ADR-0014 | "Residual risk, accepted by the owner" paragraph: wrong account, region or nodes, no undo, cancel is a request. Supersedes the docs/11 s6.3 table and states reviewers record it as accepted, not blocking. |
| `docs/11` s6.3 | Superseded banner pointing to ADR-0014; the old table is kept as a record. |
| `docs/19-user-guide.md` s14 | Step 5 "no typed text and no second dialog, in production or not"; "Limits of the safety net" says the only human check is reading the review and one click. |
| `docs/release/m8-checklist.md` | Line 43 states there is no typed or separate confirmation (D2, ADR-0014) and points to the revisit triggers; Execute item expects one press, no dialog. |
| `docs/07`, `docs/17`, `docs/10` | Notes on D2 and the accepted residual risk. |

## Controls not weakened (evidence)
| Control | Result | Evidence |
|---|---|---|
| IPC allowlist, capabilities | pass | 8 new commands added to `command_names.rs`, `shell.rs`, `capabilities/default.json`; `ipc_allowlist.rs` checks all four. Capability adds only `allow-*` entries for those. `execute_plan` takes only a plan id; no resend, no free document, program, path or operation. |
| CSP, freezePrototype, hooks, agents, CI, deny.toml, lockfile of ui | pass | `tauri.conf.json`, `ui/index.html`, `.kiro/**`, `.github/**`, `deny.toml`, `ui/package*.json` are not in the diff (`git diff --stat` empty for them). Only `Cargo.lock` +1 line (aws crate feature, see below). |
| Removed lines in existing files | pass | Removed lines are list-length bumps (18 to 26 names), moved imports, and the policy test that said `send_command` is never called, replaced by a check that only the reviewed adapter calls it. No test was deleted or loosened to pass. |
| Read-only default, execute mode | pass | Mode off at start and after context change, per context, expiring (15 min, 5 in production); read-only context refuses mode, plan, execute and cancel (p4 review, test `a_read_only_context_refuses_...`). |
| Single attempt send, no retry | pass | `crates/aws/src/run_command.rs:197-198` builds the client with `sdk_config_with_attempts(scope, 1)` for `SendCommand`; cancel also uses 1 attempt. Reads use the 3-attempt config. Ambiguous result is `OutcomeUnknown` with search by `Comment` marker. |
| Plan expiry, re-resolution, account re-check | pass | Plan single use, 5 min; targets re-resolved before send and a changed set voids the plan (core tests, 14 `remote_exec` unit tests pass). |
| Audit-first | pass | `execute_confirmed` intent written with `?` before `send_command`; outcome after. Six new audit actions. |
| Redaction, text-only rendering | pass | DTO strings redacted again; canary test covers script, output, files; no `innerHTML` or links in `ui/src/components/commands`. |
| Policy equals code, least privilege | pass | `policies/run-command-least-privilege.json`: `SendCommand` split into tagged nodes and the two AWS document ARNs only; `DescribeDocument` on those two; monitor and cancel on `*` (SAR lists no resource type, and the guide and checklist say so). No `iam:PassRole`, no `ssm:*`, no Automation. `check-policies` ok (4 files); `check-policies.test` and `policy-matches-code.test`: 24 pass, 0 fail. |
| No AWS call or credentials | pass | All tests use fakes or replayed HTTP; `scan-aws-endpoints`: no non-allowlisted endpoints; `scan-secrets`: no findings. |
| Supply chain | pass | `cargo deny check`: advisories, bans, licenses, sources ok. Only a feature on the existing `aws-sdk-ssm` dependency changed (Cargo.lock +1). |

Executed here: `cargo test -p core remote_exec` (14 passed), `cargo test -p aws --test run_command` (19 passed), `node --test` on the two policy test files (24 passed), `node scripts/check-policies.mjs`, `scan-aws-endpoints`, `scan-secrets`, `cargo deny check`.

## Findings (non-blocking, for `docs/08-backlog.md`)
1. `docs/08-backlog.md` line 40 (B1 description) still says "Production-marked contexts require typed confirmation". It contradicts ADR-0014. Smallest fix: append "superseded by ADR-0014" to that line.
2. The p4 non-blocking findings (document hash not pattern-checked, backend-built texts not redacted, cancel refused in read-only context) remain open and are tracked as B73.
3. Cancel and monitor IAM actions are account-wide (no resource scoping in SAR). Documented in the guide and checklist; accepted limitation.

## Not reviewed
`cargo audit` and `npm audit` (not run here), full vitest, clippy and the e2e run, real-window smoke screenshots, CI results on the three operating systems, accessibility beyond the existing tests, and anything on a real AWS account (owner checklist). Policy validity against IAM Access Analyzer or a sandbox is an owner checklist item.
