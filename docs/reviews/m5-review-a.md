# M5 review, layer (a): criteria map

Verdict: APPROVED. No blockers.

Evidence (diff origin/main...HEAD, one commit d13a3b5; recorded results in the commit message and docs/reviews/m5-smoke.md; suites not re-run, one run of `node scripts/check-criteria-map.mjs` as a spot-check):
- Coverage: `check-criteria-map.mjs` builds the expected key set from mvp/1..16 plus every `**N.M**` in .kiro/specs/*/requirements.md (11 specs) and fails on a missing or extra key. Output: 133 rows, 104 criteria. All 16 MVP criteria appear.
- Name existence: for each covered row the checker asserts the file exists and contains each name. Spot-read rows match real files.
- Statuses: one open gap, demo-mode/1.1 (B54 deny harness), assigned to layer E, which is in scope for M5. Manual rows must name an existing checklist and heading (checked). mvp/15 and release-packaging 2.x are marked "out of M5, M7" (release work, not M5 scope).
- No weakening: the diff has 0 deletions. The only modified file is scripts/README.md (+1 line). The new tests (ci-gates, policy-docs, check-criteria-map, m5-criteria.test.tsx) assert real behaviour (exact `run:` lines, 3-OS matrix, default permissions, backend warning rendered as text).
- Smoke: layer a passed with command and output recorded (9 + 17 node tests, 2 vitest tests). No Rust change, so cargo was not needed.

Non-blocking (to docs/08-backlog.md):
1. The checker matches test names by substring in the file, so a name in a comment or string would pass. Match `fn <name>`, `it('<name>'` or `test(`<name>`` instead.
2. Some rows cite name fragments (`sar_link_for_`, `seeded violation:`, `fleet names, tags and platform`). They are real prefixes of generated tests, but they cannot detect removal of a single case.
3. The rows for sessions 3.3 and mvp/6 map "closing the tab equals stop" to a test titled "lists sessions with a stop button and no tab for tunnels". Confirm in a later layer that it asserts the stop on close.
