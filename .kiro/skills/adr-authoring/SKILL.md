---
name: adr-authoring
description: Write or supersede an architecture decision record for SpiceConex. Use when a change alters a crate boundary, the UI command contract, an operation class, the stack, or a security control.
---
# ADR authoring
## When an ADR is required
A change to: crate dependency rule (ADR-0006), UI command list or trust boundary (ADR-0007), context rules (ADR-0008), operation classes (ADR-0009), audit or redaction (ADR-0010), credentials (ADR-0004), session launch (ADR-0005), or the stack (ADR-0001). Pure implementation detail does not need one.
## Procedure
1. Read the existing ADRs in `docs/adr/` and `docs/10-architecture.md`. List the ones the change touches.
2. Number: next free `NNNN` (four digits). File `docs/adr/NNNN-kebab-title.md`.
3. Use the same headings as ADR-0006: `Status`, `Date`, `Context`, `Options`, `Decision`, `Consequences`. Status is `Proposed` until the owner or a merged PR accepts it.
4. Context states the forcing requirement and facts with sources. Mark unverified facts "not verified".
5. Options: at least two real alternatives including "do nothing". Compare on the dimensions that matter (security, simplicity, reversibility, test cost).
6. Decision: one choice, imperative sentences. Add revisit triggers when the choice depends on an unproven fact.
7. Consequences: costs first. Name affected specs under `.kiro/specs/` and update them in the same commit.
8. To change an accepted ADR, write a new one and set the old Status to `Superseded by NNNN`. Do not rewrite history.
9. Commit `docs(adr): NNNN <title>`.
## References
`docs/adr/0001` to `0010`, `docs/10-architecture.md` section 12 (deferred decisions).
## Validation
- File name and heading numbers match. All referenced ADRs and docs exist (`node .kiro/hooks/scripts/validate-kiro-config.mjs --docs` checks relative links).
- Every option has a stated downside. The decision names at least one cost.
- Affected specs and `docs/07-mvp.md` agree with the decision.