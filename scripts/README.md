# scripts

Cross-platform Node scripts: SBOM, checksums, AWS-endpoint scan, dependency-rule check.

Placeholder. Phase 1 contains no application code.
- `check-policies.mjs`: lints `policies/*.json` (placeholders, no wildcard action, reviewed actions only). `scan-preflight-no-download.mjs`: preflight code names no download or installer.
- `smoke-m4.mjs`: M4 smoke (production gates, preflight, demo mode, denied-action mapping, policy checks, command allowlist, UI component tests and a headless `--self-check` boot of the demo wiring) over fakes. No AWS, no network, no window.
