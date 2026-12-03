---
name: security-review-checklist
description: Perform an independent security review of a SpiceConex diff or spec and write a report with a verdict. Use for any change touching credentials, IPC, process spawning, IAM policy, audit, dependencies or packaging.
---
# Independent security review
The reviewer did not write the change. Read-only on source. Output is `docs/reviews/<name>-review.md` and a verdict JSON.
## Procedure
1. Scope: `git diff <base>...HEAD` and the spec. List touched crates and the ADRs they implement.
2. Checklist (mark pass, fail or n/a, with file and line evidence):
   - Dependency rule intact (`core` imports, `Cargo.toml`).
   - IPC: commands validated at the boundary, no arbitrary process, path or AWS operation, capability file matches the contract.
   - Credentials: types non-printable and non-serialisable, no `set_var` of `AWS_*`, env allow-list for children, token in env not argv.
   - Redaction: every new free-text path covered by a canary test.
   - Audit: intent before call, fail closed, only allow-listed fields.
   - Context: generation check after await, stale results dropped, production confirmation rendered by the backend.
   - Processes: argument vectors, no shell string building, children owned and stopped.
   - IAM: policy equals code calls exactly, no wildcard actions, tag conditions correct.
   - Supply chain: new dependencies justified, licence compatible with MIT, `cargo deny`, `cargo audit`, `npm audit` results, no install scripts.
   - Hooks and permissions: no weakening of `.kiro` guards.
3. Classify findings: blocking (breaks a rule above) or non-blocking (backlog). Give the smallest fix, not a redesign. Flag any fix that changes user-visible behaviour for the owner.
4. Verdict: `APPROVED` only when no blocking finding remains. Write `docs/reviews/<name>-verdict.json` as `{"verdict":"APPROVED"|"CHANGES_REQUESTED","findings":[{"id","severity","file","summary"}]}` with blockers only.
## References
`docs/11-aws-auth-and-security-model.md`, ADR-0004 to ADR-0010, `.kiro/steering/security.md`.
## Validation
- Every checklist line has evidence or an n/a reason. The verdict file parses as JSON.
- The report states what was not reviewed.
- A re-review covers only the fixes and the paths they affect.