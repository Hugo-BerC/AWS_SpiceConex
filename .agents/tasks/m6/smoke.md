# M6 layer b smoke (2026-12-04)
Command 1: `node .kiro/hooks/scripts/validate-kiro-config.mjs --docs`
Result: exit 1, 2 problems, both in files this change does not touch (docs/15-testing-strategy.md -> `.kiro/steering/testing-standards.md`, docs/17-roadmap.md -> `docs/backlog-nonblocking.md`). None in the new or edited files. Not fixed here (out of scope); to be listed in the backlog.
Command 2: inline PowerShell: extract backticked repo paths from docs/19-user-guide.md, docs/20-troubleshooting.md, CONTRIBUTING.md, SECURITY.md, README.md, docs/release/m6-checklist.md and test each exists (relative to the file, repo root, docs/ or policies/; runtime data files such as settings.toml skipped).
Result: `checked 50 refs, broken 0`.
Command 3: Select-String for 12-digit numbers, AKIA/ASIA, `C:\Users`, personal name in the four new docs. Result: only the placeholder 123456789012.

# M6 layer c smoke (2026-12-04)
Command: PowerShell loop over every https URL in docs/21-preflight-install-guide.md using `Invoke-WebRequest -Method Head` (headers only, nothing downloaded, no AWS API call), plus a check that every backticked .md/.rs path in docs/21, docs/19 and docs/20 exists.
Result: HTTP 200 for all 15 distinct URLs (AWSCLIV2.msi, AWSCLIV2.pkg, v2/install.sh, 7 docs.aws.amazon.com pages, plugin exe, pkg, deb, rpm). `relative refs broken: 0`.
Code: no Rust or UI file changed. The two links in crates/core/src/domain/preflight.rs equal the links in the guide, so rustfmt, clippy and cargo tests were not rerun.
# M6 layer d smoke (2026-12-04)
Command 1: `node --test scripts/scan-docs-hygiene.test.mjs`
Result: 4 tests pass: every violation class (account, key shape for AKIA and secret, internal path/host/email, broken link, corporate name via env and via hash list) fails the scan; documented placeholders, fenced links and example emails pass; the repo docs are clean.
Command 2 (seeded violations through the CLI, temp dir): `node scripts/scan-docs-hygiene.mjs --root <tmp>`
Output: `ACCOUNT: real-looking 12-digit account ID at a.md:1` / `LINK: broken relative link gone.md at a.md:2`, exit 1.
Command 3: `node scripts/scan-docs-hygiene.mjs` on the repo.
First run: 8 findings (a `.internal` hostname example in docs/aws/m3-start-terminate-session.md, a CANARY key seed in docs/reviews/m5-canary-paths.md, a local user path in docs/reviews/m5-smoke.md x3). Fixed in the docs (example host `db.example.com`, path `<repo>`); the CANARY seed is documented fake and is allow-listed by name in the script. Scan rules were not loosened otherwise.
Final: `scan-docs-hygiene: 104 markdown files, no findings`, exit 0.
Command 4: `node --test "scripts/*.test.mjs"`: 97 pass, 0 fail. `node scripts/check-workflows.mjs`: `workflows ok: ci.yml`.
Command 5: `npm test` in ui: 7 files, 42 tests pass.
The corporate-name hash list is empty: the names are not written in any file of this repo, so I could not hash them. Owner action in docs/release/m6-checklist.md.

# M6 full gate run (2026-12-07, branch feat/m6-docs-usability)
| Gate | Command | Result |
|---|---|---|
| rustfmt | `cargo fmt --check` | exit 0 |
| clippy | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 |
| ADR-0006 | `node scripts/check-deps.mjs` | `check-deps: dependency rule and core source scan satisfied` |
| cargo deny | `cargo deny check` | first run FAILED: RUSTSEC-2026-0649 and -0650 in serde_json 1.0.154 (advisories published after the last milestone). Fixed with `cargo update -p serde_json` (1.0.157, Cargo.lock only). Rerun: `advisories ok, bans ok, licenses ok, sources ok` |
| cargo audit | `cargo audit` | after the update exit 0; one allowed warning, RUSTSEC-2026-0543 chrono unmaintained (no fix available, no vulnerability) |
| cargo test | `cargo test --workspace` | exit 0, every `test result` line ok, 0 failed |
| npm ci | `npm ci --ignore-scripts` (ui) | exit 0, 0 vulnerabilities |
| ESLint | `npm run lint` | exit 0 |
| tsc | `npm run typecheck` | exit 0 |
| Prettier | `npm run format:check` | exit 1 locally on 34 files: local checkout has CRLF (`core.autocrlf=true`) and Prettier defaults to LF. `prettier --check --end-of-line crlf .` passes ("All matched files use Prettier code style"). CI (Linux, LF) is the authoritative run. Config and files not changed |
| UI tests | `npm test` | 7 files, 42 tests pass |
| npm audit | `npm audit --audit-level=high` | 0 vulnerabilities |
| docs hygiene | `node scripts/scan-docs-hygiene.mjs` | `105 markdown files, no findings` |
| script tests | `node --test "scripts/*.test.mjs"` | no failures |
Background processes: none left by this run. A stray `app.exe` and `cargo run -p app` started by a mistaken history replay were killed. A node process from 2026-12-06 (pid 16092, `prettier --write src`) predates this run and was not touched.
