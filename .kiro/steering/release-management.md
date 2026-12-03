---
inclusion: auto
name: release-management
description: Versioning, CI gates, signing, checksums, SBOM and publication rules for SpiceConex releases. Use when preparing a release, editing CI workflows or packaging configuration.
---
# Release management
- Versions follow SemVer, tags `vX.Y.Z`. `CHANGELOG.md` uses Keep a Changelog headings. Pre-1.0 releases may break settings files only with a `schema_version` migration.
- Release gates (all must pass on Windows, macOS and Linux): `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`, dependency-rule check, `cargo deny check`, `cargo audit`, `npm ci --ignore-scripts`, UI lint and tests, canary tests, AWS-endpoint source scan.
- Artifacts: signed installers for the three OSes, SHA-256 checksums, SBOM (CycloneDX or SPDX), build provenance. Signing keys live only in CI secrets. Agents never see them.
- Spikes S1 to S4 (ADR-0001) must have passed on all three OSes before feature work starts and before the first release.
- Agents may prepare a release (version bump, changelog, checklist, dry-run builds). **Publishing a release, creating a tag release, `gh release`, or merging is the owner's step** (autonomous-execution, item 6).
- Auto-update is out of the MVP. The only network call to a version source is an opt-in notice.