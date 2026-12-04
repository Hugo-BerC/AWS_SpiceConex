---
name: release-and-ci-pipeline
description: Define and maintain cross-platform CI, signing, checksums, SBOM and release preparation for SpiceConex. Use when editing .github/workflows, deny.toml, packaging config or preparing a release candidate.
---
# CI and release pipeline
## Procedure
### CI design
- Matrix: `windows-latest`, `macos-latest`, `ubuntu-latest`. Pinned toolchain (`rust-toolchain.toml`, Node version file). Pin actions to full commit SHAs and set minimal `permissions:` (contents read).
- Jobs: format and lint, unit and component tests, contract tests, canary tests, dependency checks (`cargo deny check`, `cargo audit`, `npm audit --omit=dev`), dependency-rule script, AWS-endpoint source scan, `npm ci --ignore-scripts`.
- No AWS credentials in CI and no network calls to AWS. Secrets exist only in the release job and only for signing.
- Nightly: contract test against the newest released Session Manager plugin on the three OSes.
### Release preparation (agents stop before publishing)
1. Confirm spikes S1 to S4 passed and gates are green on the release commit.
2. Bump the version (Cargo workspace, `tauri.conf.json`, `ui/package.json`) in one commit. Update `CHANGELOG.md`.
3. Run a dry-run bundle build per OS in CI (artifact only, no publish).
4. Produce `SHA256SUMS`, an SBOM (CycloneDX or SPDX for Rust and npm) and a provenance attestation. Verify signatures on the artifacts.
5. Write `docs/release/vX.Y.Z-checklist.md` with the manual real-account checklist, known limitations, and the exact commands for the owner to publish.
6. Do not run `gh release`, publish tags or merge. Publishing is the owner's step.
## References
`.kiro/steering/release-management.md`, `docs/07-mvp.md` criteria 14 to 16, https://v2.tauri.app/distribute/sign/windows/
## Validation
- Workflow YAML parses. Every `uses:` is pinned. No `pull_request_target` that checks out untrusted code.
- Checksums verify with a script. The SBOM lists the Tauri and AWS SDK crates.
- The checklist file exists and names every gate with its result.