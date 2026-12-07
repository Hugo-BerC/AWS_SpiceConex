# M6 PR notes

## Documents
README.md (edited), CONTRIBUTING.md, SECURITY.md, docs/19-user-guide.md, docs/20-troubleshooting.md, docs/21-preflight-install-guide.md, docs/release/m6-checklist.md, docs/reviews/m6-accessibility.md and the M6 review and gate reports in docs/reviews/. Layer d adds scripts/scan-docs-hygiene.mjs, its test, scripts/docs-hygiene-names.json and a CI step.

## Accessibility audit (docs/reviews/m6-accessibility.md)
ConfirmDialog and QuitDialog now move focus in, trap Tab and Shift+Tab, cancel on Escape (never confirm) and return focus to the opener. A focus-visible outline was added. PRODUCTION, read-only and demo banners and the context bar already carry text and roles, so colour is not the only signal. Contrast was computed by hand (all above 4.5:1), not measured. Real windows, screen readers and rendered contrast are unverified and on the owner checklist.

## Smoke outputs (full text in .agents/tasks/m6/smoke.md)
- Layer a: `npm test` in ui, 7 files and 42 tests pass (re-run in layer d).
- Layer b: docs validator exit 1 on 2 older broken references in docs/15 and docs/17 (not from this PR); reference check 50 refs, 0 broken.
- Layer c: HEAD requests to 15 official URLs all HTTP 200, nothing downloaded; 0 broken relative refs.
- Layer d: `node --test "scripts/*.test.mjs"` 97 pass; `node scripts/scan-docs-hygiene.mjs` -> `scan-docs-hygiene: 104 markdown files, no findings`; seeded violation run exits 1 with ACCOUNT and LINK findings. Eight real findings were fixed in docs (see smoke.md).

- Full gate run (2026-12-07, details in smoke.md): fmt, clippy, ADR-0006, deny, audit, cargo test, npm ci, ESLint, tsc, UI tests (42), npm audit, docs hygiene (105 files) all pass. cargo deny failed on new serde_json advisories RUSTSEC-2026-0649/0650 and was fixed by updating Cargo.lock to serde_json 1.0.157. Prettier fails locally only because of CRLF checkout (passes with `--end-of-line crlf`; CI on LF decides). cargo audit keeps one allowed warning (chrono unmaintained).

## docs/release/m6-checklist.md
All items open, owner-only: accessibility in real windows and screen readers, per-platform install and preflight, sign-in and tunnels in a sandbox account, demo mode, Windows icacls, uninstall, private vulnerability reporting, and the corporate-name hash list for the hygiene scan. No agent ran them.

## New dependencies
None added. Cargo.lock bumps serde_json 1.0.154 to 1.0.157 (security advisories); ui/package.json unchanged. The scan uses Node built-ins. The axe dependency was not added; explicit assertions are used instead.

## Known limit
The corporate-name check is inactive until the owner adds hashes (the names are not in this repo). The other classes are active.

## CI status
CI: pending, to be filled after push (build-test on windows, macos, ubuntu).

