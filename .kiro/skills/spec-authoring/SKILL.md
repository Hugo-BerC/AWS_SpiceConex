---
name: spec-authoring
description: Create or update a Kiro spec (requirements, design, tasks) for a SpiceConex capability with measurable acceptance criteria. Use when planning a feature, splitting work into tasks, or checking that a spec matches docs/07-mvp.md.
---
# Spec authoring
Specs live in `.kiro/specs/<kebab-name>/{requirements.md,design.md,tasks.md}`.
## Procedure
1. Identify the scope IDs (F1 to F10, packaging) from `docs/06-functional-scope.md` and the acceptance criteria numbers from `docs/07-mvp.md`.
2. `requirements.md`: a short introduction, numbered requirements, each with "WHEN <condition> THE SYSTEM SHALL <behaviour>" statements, then acceptance criteria. A criterion is measurable when it names an input, an observable result and a check (test name, count, threshold, exit code). "Fast" or "robust" is not measurable. Copy the number of the MVP criterion it implements.
3. `design.md`: components and crate, UI commands used (from `docs/10-architecture.md` section 6), state machine, error table rows, data written (audit actions), ADRs followed, open questions. No code.
4. `tasks.md`: checkbox list `- [ ] 1. Title`. Each task has: files or crate, requirement IDs (`_Requirements: 1.1, 2.3_`), owner agent, definition of done (the test or command), and dependencies by task number. Tasks are small enough for one commit.
5. Include a final task "map every acceptance criterion to a named test" and a review task for `security-reviewer` when the spec touches credentials, IPC, processes, IAM or audit.
6. Keep skeleton specs honest: a section that needs a spike says "blocked by S1" instead of guessing.
## References
`docs/06-functional-scope.md`, `docs/07-mvp.md`, `docs/10-architecture.md`, https://kiro.dev/docs/specs/
## Validation
- Every requirement has at least one criterion. Every criterion maps to a task and a test.
- No criterion uses an unmeasurable word. No criterion contradicts docs/07.
- `node .kiro/hooks/scripts/validate-kiro-config.mjs --all` passes: three files exist, task checkboxes parse, requirement IDs referenced in tasks exist.