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
