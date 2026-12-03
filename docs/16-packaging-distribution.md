# Packaging and distribution

Status: proposed, Phase 1. Nothing here has been built or validated yet. No platform is claimed as supported until its row in section 9 is marked validated. Related: `07-mvp.md` (item 11, criteria 11, 14, 15), `09-technology-stack.md`, `.kiro/steering/release-management.md`, spec `.kiro/specs/release-packaging`.

## 1. Targets

| Target | Format | Status |
|---|---|---|
| Windows x64 | NSIS `.exe` or MSI from the Tauri bundler. Choice made in spike S5 | Planned, not validated |
| macOS arm64 | `.dmg` with `.app` | Planned, needs a macOS arm64 runner. Not validated |
| macOS x86_64 (Intel) | `.dmg` | "Where feasible": built only if a runner is available and the spikes pass. Otherwise dropped and documented. Not validated |
| Linux x86_64 | `.deb`, `.rpm`, `.AppImage` | Planned. Webview is WebKitGTK, rendering risk in spike S2. Not validated |
| Windows arm64, Linux arm64 | none | Out of scope for the MVP |

Tauri 2 bundler formats are from https://v2.tauri.app/distribute/ (read for format names only; per-OS prerequisites are checked in spike S5, not verified here).

## 2. Prerequisites: AWS CLI and Session Manager plugin

The app needs the AWS CLI v2 (2.9.0 or later, for `export-credentials`) and the Session Manager plugin (1.2.764.0 or later). Minimum versions are from `07-mvp.md` and `09-technology-stack.md`.

Licences checked on 2026-12-03 against the official repositories:

| Component | Licence | Source |
|---|---|---|
| Session Manager plugin | Apache-2.0 | https://raw.githubusercontent.com/aws/session-manager-plugin/mainline/LICENSE |
| AWS CLI v2 | Apache-2.0 (file header text) | https://raw.githubusercontent.com/aws/aws-cli/v2/LICENSE.txt |

Apache-2.0 permits redistribution with the licence text and notices. The AWS CLI v2 distributable also contains third-party components with their own licences. Their list was not reviewed (not verified). Whether AWS permits redistributing their installer binaries beyond the licence file was not checked (not verified).

**Decision for the MVP: detect and guide, do not bundle** (consistent with `07-mvp.md` and backlog B15).

Reasons:
- Bundling couples the app release cadence to the plugin and CLI. Plugin and CLI security fixes would need an app release.
- The plugin has per-OS installers with their own install steps (https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html). A bundled copy would need its own signing and notarization checks.
- The licences allow it, so this is a maintenance decision, not a legal one. Revisit under B15.

Behaviour:
- Preflight reports missing or too-old components, shows the official install link, and downloads nothing (criterion 11).
- The installer never installs or modifies the CLI or plugin. Installer text states the requirement.
- The plugin is run from an absolute path. Its location and version are shown in preflight.
- If B15 is accepted later: ship it as an optional, separately versioned and checksummed asset with its Apache-2.0 text and NOTICE in `THIRD_PARTY_NOTICES`.

## 3. Reproducible builds

- Pinned toolchains: `rust-toolchain.toml`, Node version in `.node-version`, committed `Cargo.lock` and `ui/package-lock.json`.
- `cargo build --locked`, `npm ci --ignore-scripts`. No network fetch of code at build time other than locked registries.
- GitHub Actions pinned by commit SHA. Runners pinned to a named image version, not `latest`.
- `SOURCE_DATE_EPOCH` set from the release commit time. `--remap-path-prefix` for Rust paths.
- Goal: two builds of the same commit on the same runner image produce identical binaries before signing. Bit-for-bit reproducibility across machines is a goal, not a promise. The CI job `repro-check` builds twice and compares hashes of the unsigned binary, and its result is published per release. Installer-level reproducibility (timestamps inside NSIS, DMG, deb) is not verified and may need extra flags.

## 4. CI/CD

Workflows in `.github/workflows/` (created in M1 and M7, see `17-roadmap.md`):

| Workflow | Trigger | Content |
|---|---|---|
| `ci.yml` | push, pull request | 3-OS matrix: fmt, clippy `-D warnings`, Rust tests, UI lint, typecheck, Vitest, canary suite, dependency-rule check, AWS-endpoint scan, secret scan |
| `audit.yml` | pull request, daily schedule | `cargo deny`, `cargo audit`, `npm audit` |
| `contract-nightly.yml` | schedule | contract tests against the newest released plugin. No AWS |
| `release.yml` | tag `v*` on an owner-approved commit | build, sign, checksum, SBOM, notices, draft GitHub release. Never publishes |

Rules: minimal `permissions:` per job, no secrets on pull requests from forks, signing secrets only in the `release` environment with required reviewer, no AWS credentials anywhere. Agents and CI never merge or publish (autonomy policy item 6).

## 5. Installer validation

Per validated platform, `tests/smoke` runs on a clean runner:
1. Install silently. Check exit code, files, shortcut or app entry.
2. Launch in demo mode, check the window opens and the preflight screen renders.
3. Check the binary reports the expected version.
4. Upgrade from the previous release candidate over the top. Settings and favourites survive. Audit chain still verifies.
5. Uninstall. App files are gone. User data is kept by default and its location is printed.
6. Verify signature and checksum before step 1.

Manual, owner: first launch on a real machine with a real profile (checklist in `docs/next-phase/07-owner-actions.md`).

## 6. CI gates for a release candidate

All of: CI green on the 3-OS matrix, audits clean or each advisory recorded with an owner decision, SBOM generated, checksums generated, notices generated, smoke tests green on every platform being published, `security-reviewer` verdict APPROVED in `docs/reviews/`, spikes S1 to S4 passed for each published OS (criterion 16).

## 7. Versioning and release notes

- Semantic Versioning. `0.x` until the owner declares the MVP stable. Pre-releases as `0.1.0-rc.N`.
- One version source: workspace `Cargo.toml`, copied into `tauri.conf.json` and `ui/package.json` by a script that CI verifies.
- Tags `vX.Y.Z`, created by the owner or on owner approval.
- Release notes from conventional commits, grouped as features, fixes, security. Each release lists: supported platforms (validated only), minimum CLI and plugin versions, known limitations, checksums.
- A `CHANGELOG.md` is generated at the first release, not before.

## 8. Checksums, SBOM, dependency audit, notices

| Item | Tool and output |
|---|---|
| Checksums | `scripts/checksums` writes `SHA256SUMS` over all assets. The signed file or a detached signature is published |
| SBOM | CycloneDX for Rust (`cargo-cyclonedx`) and npm (`@cyclonedx/cyclonedx-npm`), attached to the release. Tool choice and versions are confirmed at M7 (not verified) |
| Dependency audit | `cargo deny` (licences, bans, sources, advisories), `cargo audit`, `npm audit`. Allowed licence list lives in `deny.toml` |
| Notices | `THIRD_PARTY_NOTICES` generated from `cargo about` or equivalent and npm licence data, shipped inside the installer and the repo release assets. Tool confirmed at M7 (not verified) |
| Own licence | MIT `LICENSE` included in every package |
| Provenance | GitHub build provenance attestation where available (not verified for private or free-tier repos) |

## 9. Signing and notarization

External cost and secrets: the owner provides certificates. Agents do not buy or install them (autonomy policy items 2 and 4).

| Platform | Mechanism | What the owner supplies | Status |
|---|---|---|---|
| Windows | Authenticode signature on the installer and binary. Options: an OV or EV code-signing certificate, or a cloud signing service. Tauri guide: https://v2.tauri.app/distribute/sign/windows/ | Certificate or service account as CI secret | Not set up. Unsigned builds trigger SmartScreen warnings (not verified in detail) |
| macOS | Developer ID Application certificate, hardened runtime, notarization with `notarytool`, staple. Tauri guide: https://v2.tauri.app/distribute/sign/macos/ | Apple Developer Program membership (paid), certificate, notarization credentials as CI secrets | Not set up |
| Linux | Detached GPG signature over packages and `SHA256SUMS`. Repository signing is out of scope | GPG key as CI secret | Not set up |

Rules: unsigned artifacts are labelled "unsigned development build" in the release name and never published as a release candidate. Signing secrets exist only in the protected `release` environment. The updater is not enabled in the MVP (B9).

## 10. Upgrade and uninstall

- Upgrade: installing a newer version over an older one keeps `settings.toml`, `favourites.toml`, audit and logs, which live in the OS config and data directories, not the install directory. `schema_version` in settings enables migration. A migration writes a backup copy first.
- Downgrade: not supported. The app refuses to open a settings file with a newer `schema_version` and says so.
- Uninstall: removes the app. User data stays by default. The docs list its location and how to delete it. The audit log is evidence, so it is never deleted silently.
- No auto-update in the MVP. An opt-in "new version available" notice is the only network feature, off by default (`07-mvp.md`).

## 11. Platform validation record

| Platform | Spikes S1 to S4 | Build | Smoke test | Signed | Claimed in README |
|---|---|---|---|---|---|
| Windows x64 | not run | no | no | no | no |
| macOS arm64 | not run | no | no | no | no |
| macOS x86_64 | not run | no | no | no | no |
| Linux x86_64 | not run | no | no | no | no |

Update this table in the same commit as the evidence. README support statements must match it.
