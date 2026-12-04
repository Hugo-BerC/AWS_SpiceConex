---
name: docs-authoring
description: Write or edit SpiceConex documentation (README, CONTRIBUTING, user guide, design docs, review reports) in the project style. Use when creating or changing any markdown under docs/ or in the repo root.
---
# Documentation authoring
## Procedure
1. Identify the type: design record (`docs/NN-*.md`), ADR, review report, user doc, contributor doc, next-phase prompt.
2. Open the nearest existing document of that type and copy its headings.
3. Write the decision or instruction first, then the reason. Include the number, threshold or file path. Cite a source link for any AWS or Kiro behaviour, or write "not verified".
4. Keep one term per concept: "managed node", "context", "session", "tunnel", "plugin" as in `docs/10`.
5. No internal identifiers, account IDs, personal paths or secrets. Use `123456789012` and `example` values.
6. Update cross-references and the MVP list when scope changes.
7. Commit `docs: <topic>`.
## References
`.kiro/steering/documentation.md`, `docs/05-product-vision.md`.
## Validation
- `node .kiro/hooks/scripts/validate-kiro-config.mjs --docs` reports no broken relative links.
- A reader with no context can find the decision, its reason and its source in under a minute.
- No filler phrases and no unexplained acronyms on first use.