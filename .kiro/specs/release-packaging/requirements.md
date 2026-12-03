# Requirements: Signed installers, checksums, SBOM and CI gates

Scope: MVP item 11; criteria 14, 15. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: CI

- THE SYSTEM SHALL run the gates on Windows, macOS and Linux with no AWS credentials.

Acceptance criteria:

**1.1** CI matrix has 3 OS jobs and each runs fmt, clippy, tests, canary tests, `cargo deny`, `cargo audit`, `npm audit`, dependency-rule check (workflow lint lists all 8).

**1.2** A source scan fails the build when a test uses a non-allowlisted AWS endpoint (seeded violation test).

**1.3** Every `uses:` is pinned to a commit SHA and workflow `permissions` default to contents read (script check).

## Requirement 2: Artifacts

- THE SYSTEM SHALL produce signed installers with checksums and an SBOM.

Acceptance criteria:

**2.1** Dry-run build produces installers for 3 OSes plus `SHA256SUMS` that verify with a script.

**2.2** An SBOM (CycloneDX or SPDX) lists the `tauri` and `aws-sdk-ssm` crates.

**2.3** Signing keys are referenced only as CI secret names. A secret scan of the repo finds 0 matches.

**2.4** The release checklist in `docs/release/` names every gate with its result. Publishing is left to the owner.

