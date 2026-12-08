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
- Implemented in M7 (`release.yml`): `--locked`, `npm ci --ignore-scripts`, SHA-pinned actions, pinned tool versions, `SOURCE_DATE_EPOCH` from the commit time. Not implemented: `--remap-path-prefix` and pinning runners to a named image (`release.yml` uses `windows-latest`, `macos-latest` and `ubuntu-latest`, like `ci.yml`). Both are in the backlog (B67).
- Goal: two builds of the same commit on the same runner image produce identical binaries before signing. Bit-for-bit reproducibility across machines is a goal, not a promise. A `repro-check` job that builds twice and compares hashes is **not implemented** in M7 (backlog B67); no reproducibility claim is made for a release. Installer-level reproducibility (timestamps inside NSIS, DMG, deb) is not verified and may need extra flags.

## 4. CI/CD

Workflows in `.github/workflows/` (created in M1 and M7, see `17-roadmap.md`):

| Workflow | Trigger | Content |
|---|---|---|
| `ci.yml` | push, pull request | 3-OS matrix: fmt, clippy `-D warnings`, Rust tests, UI lint, typecheck, Vitest, canary suite, dependency-rule check, AWS-endpoint scan, secret scan |
| `audit.yml` | pull request, daily schedule | `cargo deny`, `cargo audit`, `npm audit` |
| `contract-nightly.yml` | schedule | contract tests against the newest released plugin. No AWS |
| `release.yml` | manual `workflow_dispatch` only (no tag trigger) | per OS: build the installer with `crates/app/tauri.release.conf.json`, notices, CycloneDX SBOM, `SHA256SUMS`, asset check, upload as a workflow artifact (14 days). Optional signing in the `build-signed` job (`release` environment). Never tags, releases or publishes |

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
| Checksums | `scripts/make-checksums.mjs <dir>` writes `SHA256SUMS` (sorted, `<sha256>  <name>`) and `--verify <dir>` fails on a changed, missing or extra file |
| SBOM | CycloneDX 1.5 JSON: `cargo-cyclonedx` 0.5.10 (Rust, `sbom-rust.cdx.json`) and `@cyclonedx/cyclonedx-npm` 7.0.1 (production npm, `sbom-npm.cdx.json`). `scripts/check-release-assets.mjs` requires the components `tauri` and `aws-sdk-ssm`. Justification: `docs/reviews/m7-dependencies.md` |
| Dependency audit | `cargo deny` (licences, bans, sources, advisories), `cargo audit`, `npm audit`. Allowed licence list lives in `deny.toml` |
| Notices | `THIRD_PARTY_NOTICES`: `cargo-about` 0.9.3 (`about.toml`, accepted list equal to `deny.toml`, `--fail`) for Rust, `scripts/npm-licenses.mjs` for production npm packages, joined with `LICENSE` by `scripts/make-notices.mjs` (fails on a licence outside the list). Shipped inside the installer (bundle resource) and next to it in the artifact |
| Own licence | MIT `LICENSE` included in every package |
| Provenance | Not implemented in M7 (needs `id-token` and `attestations` write permissions, which `check-workflows.mjs` rejects without a justified exception). Backlog B67 |

## 9. Signing and notarization

External cost and secrets: the owner provides certificates. Agents do not buy or install them (autonomy policy items 2 and 4).

| Platform | Mechanism | What the owner supplies | Status |
|---|---|---|---|
| Windows | Authenticode signature on the installer and binary. Options: an OV or EV code-signing certificate, or a cloud signing service. Tauri guide: https://v2.tauri.app/distribute/sign/windows/ | Certificate or service account as CI secret | Wired, not active: secrets `WINDOWS_CERTIFICATE` (base64 PFX) and `WINDOWS_CERTIFICATE_PASSWORD`; the workflow imports the PFX and passes `certificateThumbprint` through a generated overlay. Unsigned builds trigger SmartScreen warnings (not verified in detail) |
| macOS | Developer ID Application certificate, hardened runtime, notarization with `notarytool`, staple. Tauri guide: https://v2.tauri.app/distribute/sign/macos/ | Apple Developer Program membership (paid), certificate, notarization credentials as CI secrets | Wired, not active: `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` (names from the Tauri guide) |
| Linux | Detached GPG signature over packages and `SHA256SUMS`. Repository signing is out of scope | GPG key as CI secret | Wired, not active: `GPG_PRIVATE_KEY`, `GPG_PASSPHRASE`; detached `.asc` per package. `SHA256SUMS` itself is not signed yet (B67) |

Rules: a platform counts as signed only when all its secrets exist (the `sigcheck` step tests presence and prints no value); otherwise the installer name carries `_UNSIGNED` and `RELEASE_NOTES_UNSIGNED.txt` says it is a development build, not a release candidate. Unsigned artifacts are labelled "unsigned development build" in the release name and never published as a release candidate. Signing secrets exist only in the protected `release` environment. The updater is not enabled in the MVP (B9).

## 10. Upgrade and uninstall

- Upgrade: installing a newer version over an older one keeps `settings.toml`, `favourites.toml`, audit and logs, which live in the OS config and data directories, not the install directory. `schema_version` in settings enables migration. A migration writes a backup copy first.
- Downgrade: not supported. The app refuses to open a settings file with a newer `schema_version` and says so.
- Uninstall: removes the app. User data stays by default. The docs list its location and how to delete it. The audit log is evidence, so it is never deleted silently.
- No auto-update in the MVP. An opt-in "new version available" notice is the only network feature, off by default (`07-mvp.md`).

## 11. Platform validation record

| Platform | Spikes S1 to S4 | Build | Smoke test | Signed | Claimed in README |
|---|---|---|---|---|---|
| Windows x64 | not run (owner) | validated, local unsigned NSIS build, `docs/reviews/m7-windows-smoke.md` | validated, local run of `tests/smoke/run.mjs` plus a DevTools check, `docs/reviews/m7-windows-smoke.md`. CI run: not run | no | no |
| macOS arm64 | not run (owner) | not run (`release.yml` builds it, no run yet) | not run (owner, `docs/release/m7-checklist.md`) | no | no |
| macOS x86_64 | not run (owner) | not run (not built, see below) | not run (owner) | no | no |
| Linux x86_64 | not run (owner) | not run (`release.yml` builds it, no run yet) | not run (owner, `docs/release/m7-checklist.md`) | no | no |

Update this table in the same commit as the evidence. README support statements must match it.
Notes (M7, 2026-12-08): the Windows evidence is one local run on a developer machine, not a clean runner, and the installer is unsigned. A cell turns `validated` for macOS and Linux only after `release.yml` has run the smoke step on that OS (run id in the cell) or the owner has done the manual check. macOS Intel: the `macos-15-intel` runner exists but `release.yml` builds only `macos-latest` (arm64), so macOS x86_64 has no installer yet (backlog B67). The README keeps "no operating system is claimed as supported" until a signed candidate is validated.
