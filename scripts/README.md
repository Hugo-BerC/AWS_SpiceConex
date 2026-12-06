# scripts

Cross-platform Node scripts: SBOM, checksums, AWS-endpoint scan, dependency-rule check.

Placeholder. Phase 1 contains no application code.
- `check-policies.mjs`: lints `policies/*.json` (placeholders, no wildcard action, reviewed actions only). `scan-preflight-no-download.mjs`: preflight code names no download or installer.
- `smoke-m4.mjs`: M4 smoke (production gates, preflight, demo mode, denied-action mapping, policy checks, command allowlist, UI component tests and a headless `--self-check` boot of the demo wiring) over fakes. No AWS, no network, no window.
- `smoke-m5.mjs`: M5 smoke, one layer at a time (`--layer a|b|c|d|e|f|all`). `check-criteria-map.mjs`: checks `docs/reviews/m5-criteria-map.md` against the tests and specs (`--final` fails on open gaps).
