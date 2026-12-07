# scripts

Cross-platform Node scripts: SBOM, checksums, AWS-endpoint scan, dependency-rule check.

Placeholder. Phase 1 contains no application code.
- `check-policies.mjs`: lints `policies/*.json` (placeholders, no wildcard action, reviewed actions only). `scan-preflight-no-download.mjs`: preflight code names no download or installer.
- `smoke-m4.mjs`: M4 smoke (production gates, preflight, demo mode, denied-action mapping, policy checks, command allowlist, UI component tests and a headless `--self-check` boot of the demo wiring) over fakes. No AWS, no network, no window.
- `smoke-m5.mjs`: M5 smoke, one layer at a time (`--layer a|b|c|d|e|f|all`). `check-criteria-map.mjs`: checks `docs/reviews/m5-criteria-map.md` against the tests and specs (`--final` fails on open gaps).
- `run-no-network.mjs` (B54): runs a program in a new Linux network namespace (`sudo -n unshare --net`), exit 3 on other OSes. `netdeny-probe.mjs`: run inside it, proves no external interface and `ENETUNREACH`. `smoke-netdeny.mjs`: smoke for both. The e2e driver lives in `tests/e2e/` (ADR-0012).
- `scan-docs-hygiene.mjs` (M6): fails on real-looking account IDs and key shapes, local paths and internal hostnames, emails outside example domains, hashed corporate names (`docs-hygiene-names.json`, plain text only via env or a git-ignored local file) and broken relative links. Test with seeded violations: `scan-docs-hygiene.test.mjs`.
