# M7 checklist

Status: implemented on branch, owner items open. Items are added by each M7 feature.

## CI layer (FEAT-001)

- [x] `audit.yml`: `cargo deny check`, `cargo audit`, `npm audit --audit-level=high` on pull requests, pushes to main and a daily schedule.
- [x] `contract-nightly.yml`: plugin contract tests against the stub plugin on Windows, macOS and Linux, nightly and on demand. It runs `scripts/scan-aws-endpoints.mjs` first and uses no AWS credentials.
- [x] `release.yml`: `workflow_dispatch` only, no tag trigger, no publish step. Builds unsigned artifacts, and signed ones only in the `release` environment when the owner adds the secrets.
- [x] `scripts/check-workflows.mjs` enforces SHA pins, `contents: read` at top level, justified job-level write permissions, no publish commands, no `pull_request_target`, and the four required workflow files.
- [x] `scripts/scan-secrets.mjs` runs in `ci.yml`: no PEM headers, access-key shapes or long base64 runs outside documented synthetic seeds.

## Known gap: real plugin contract

The nightly contract run uses the stub plugin only. It does not download the newest released Session Manager plugin, because that needs a download host on the network allowlist and a checksum policy that the owner has not set. Until then, the real plugin stays covered by spike S1/S4 and the owner's manual checklist. Revisit when a download host and checksum source are approved.

## Packaging layer (FEAT-002)
- [x] `release.yml` builds per OS: Windows NSIS (per-user), macOS dmg (arm64 runner), Linux deb, rpm and AppImage. It writes two CycloneDX SBOMs, `THIRD_PARTY_NOTICES` and `SHA256SUMS`, and runs `scripts/check-release-assets.mjs`. Unsigned artifacts are named `*_UNSIGNED` and ship `RELEASE_NOTES_UNSIGNED.txt`. Artifacts stay in the workflow run for 14 days.
- [x] Signing runs only in the `build-signed` job (`environment: release`, started with `sign=true`). The unsigned job reads no secrets.
- [ ] Not built or run on a hosted runner yet: the workflow has never run (it needs a push, and this branch was not pushed by the agent). The first run is the first evidence for macOS and Linux.

## Smoke and evidence layer (FEAT-003)
- [x] `tests/smoke/run.mjs`: verifies `SHA256SUMS` when present, installs to a temp per-user location, checks files, runs `--self-check`, launches the demo window for N seconds, uninstalls, asserts the app files are gone and a sentinel in the user data directory survives. It kills what it started in `finally`. `tests/smoke/run.test.mjs` covers the pure helpers and a seeded failure (non-zero exit). It runs in the `script tests` step of `ci.yml`.
- [x] `release.yml` runs the smoke step after the asset check on each OS (xvfb on Linux). No `package-smoke` job was added to `ci.yml`: a cold release build took about 13 minutes on Windows alone, and no hosted run exists to show the three OSes finish inside 20 minutes. Decide after the first `release.yml` run.
- [x] Windows: real local install, `--self-check`, demo launch, DevTools render check, uninstall. Evidence: `docs/reviews/m7-windows-smoke.md`. Run twice more on the staged `dist-release` directory with checksum verification: PASS.
- [ ] macOS and Linux smoke: not run (no host). Owner step below.
- [x] `docs/16-packaging-distribution.md` section 11: only the Windows Build and Smoke cells are `validated`, each with its evidence. README still claims no supported operating system.

## Gate results (Windows host, 2026-12-08)
| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace -- --test-threads=1` | pass |
| `cargo deny check`, `cargo audit` | pass (one pre-existing allowed audit warning) |
| ui `lint`, `typecheck`, `test` (75 tests), `npm audit --audit-level=high` | pass |
| `node --test "scripts/*.test.mjs" tests/smoke/*.test.mjs` | 149 pass |
| `check-deps`, `scan-aws-endpoints`, `check-workflows`, `scan-docs-hygiene`, `scan-secrets` | pass |
| `cd ui && npm run e2e` | pass |
| `npm run format:check` | not a CI gate. 39 files differ on this Windows checkout (CRLF, untouched files, pre-existing) |

## MVP criteria 14 to 16
| # | Criterion | Status | Evidence or reason |
|---|---|---|---|
| 14 | CI runs unit, component and contract tests on three OSes with no AWS credentials, and a scan fails on non-allowlisted AWS endpoints | Pass by configuration and local gates | `ci.yml` matrix (Windows, macOS, Linux), `scripts/scan-aws-endpoints.mjs` (seeded-violation test), `contract-nightly.yml` (stub plugin). A hosted CI run on this branch is pending the push |
| 15 | Release artifacts are signed, have checksums, and an SBOM is attached | Owner: checksums and SBOM done, signing not | `SHA256SUMS` and two SBOMs are produced and checked (dry run on Windows). Signing needs owner certificates and the `release` environment. Build provenance attestation and a signed `SHA256SUMS` are backlog B67 |
| 16 | Spikes S1 to S4 passed on all three OSes before feature work | Owner | `docs/release/spikes-checklist.md` has every spike item unchecked (real PTY, real plugin, real expired SSO need a sandbox AWS account). No agent may call AWS |

## Release preparation dry run (never publishes)
Same semantics as `.kiro/workflows/release-preparation.workflow.json`, run locally on Windows with the unsigned installer:
- [x] Gates: see the table above. Spikes: not run (criterion 16).
- [x] `node scripts/release-version.mjs` prints `0.0.0`: Cargo, Tauri config and `ui/package.json` agree.
- [x] `cargo about`, `cargo cyclonedx`, `cyclonedx-npm`, `stage-release`, `make-checksums`, `check-release-assets` ran. `SHA256SUMS` listed 5 files and `--verify` passed. The Rust SBOM lists 373 components, including `tauri` and `aws-sdk-ssm`.
- [x] No version bump, no `CHANGELOG.md`, no tag, no `gh release`. Generated `release/out` and `dist-release` were deleted afterwards.
- Verdict for a release candidate: not ready. The artifacts are unsigned and macOS and Linux installers are unbuilt and untested.

## Owner items (nothing below was done by an agent)
1. Create the GitHub environment `release` (Settings, Environments) with the owner as required reviewer, and restrict it to the default branch.
2. Add these secrets to that environment, by name:
   - Windows: `WINDOWS_CERTIFICATE` (base64 of the .pfx), `WINDOWS_CERTIFICATE_PASSWORD`
   - macOS: `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`
   - Linux: `GPG_PRIVATE_KEY`, `GPG_PASSPHRASE`
3. Run the unsigned workflow first: Actions, `release`, Run workflow on `feat/m7-ci-packaging-release` (or main after merge), `sign` off. Record the run id and the per-OS "Installer smoke test" step result in `docs/16-packaging-distribution.md` section 11.
4. Then dispatch `release` with `sign=true`, approve the `release` environment, and check each artifact name has no `_UNSIGNED`.
5. Real install on macOS (dmg, arm64) and Linux (deb or AppImage): follow `docs/19-user-guide.md` section 1, run `--self-check`, open a demo window.
6. First-launch check of a signed build: Windows SmartScreen and macOS Gatekeeper (notarisation). Record what the OS shows.
7. Upgrade check: install a newer version over the previous candidate. Settings, favourites and audit chain (`verify_audit`) survive.
8. Run `docs/release/spikes-checklist.md` on all three OSes (criterion 16).
9. Verify the checksums and, once enabled, the build provenance attestation (backlog B67) before tagging.
10. Tag and publish. Both are owner actions.

Nothing was tagged, released or published by this work. No AWS call was made and no credential was used.
