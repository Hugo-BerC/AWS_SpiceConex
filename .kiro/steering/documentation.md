---
inclusion: fileMatch
fileMatchPattern: ["docs/**/*.md", "README.md", "CONTRIBUTING.md", "CHANGELOG.md"]
---
# Documentation standards
- Plain, direct prose. State the decision, the number and the source. No filler, no hype.
- Numbered files in `docs/` are the design record (`05` to `13`). `docs/adr/NNNN-title.md` holds decisions (status, context, options, decision, consequences). `docs/legacy/` is the assessment of the old app. `docs/reviews/` holds review reports. `docs/next-phase/` holds follow-up prompts.
- A decision that changes an earlier one supersedes it with a new ADR. Do not silently edit an accepted ADR.
- Every claim about AWS or Kiro behaviour carries a source link or says "not verified".
- Keep the docs consistent: the MVP list in `docs/07-mvp.md` and the specs in `.kiro/specs/` must agree. A change to one updates the other in the same commit.
- Public docs (README, CONTRIBUTING, user guide) contain no internal identifiers, account IDs or personal paths.