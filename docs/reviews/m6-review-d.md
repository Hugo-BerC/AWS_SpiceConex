# M6 layer d review (docs hygiene scan)

Verdict: APPROVED. Read-only review of origin/main...HEAD (commits 40b9c91, fa247c5). Suites not re-run; relied on the recorded results (node --test scripts/*.test.mjs: 97 pass, 4 for the new scan; scan over 104 files: no findings; seeded run exits 1).

Checks
- Script `scripts/scan-docs-hygiene.mjs` covers internal identifiers (user paths, handle, internal hostnames, non-example emails), 12-digit account IDs outside a placeholder set, AKIA/ASIA and 40-char secret shapes, corporate names by SHA-256 hash, and broken relative links (fenced and inline code excluded).
- Seeded-violation test builds each seed at run time in a temp dir and asserts each class fails. It also asserts placeholders pass and the repo docs are clean.
- CI: one added step in the existing build-test job (windows, macos, ubuntu). No existing step changed or removed. The test file is picked up by the existing `node --test "scripts/*.test.mjs"` step.
- Doc fixes in the diff replace an internal-looking host and local paths with placeholders. No test or control weakened.
- pr-body.md exists and matches the diff: no new dependency, no lockfile change, smoke outputs as recorded, checklist items owner-only.

Non-blocking notes
- `docs/legacy/00-hygiene-scan.md` does not name the corporate strings, so `docs-hygiene-names.json` holds an empty hash list and the corporate class is inactive in CI until the owner adds hashes. The PR body and checklist state this. The mechanism is tested via env and hash seeds.
- pr-body.md CI status reads "pending"; it must be filled after the push and `gh` check.
- A header comment in the script contains a literal `\n` (cosmetic).
