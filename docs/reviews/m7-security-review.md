# M7 security review (round 2 of 2, final)

Scope: `git diff origin/main...HEAD` on `feat/m7-ci-packaging-release` (14 commits, 42 files), against `.agents/tasks/m7-prompt.md`. Reviewer is not the author. Recorded results in the commit messages were read, no suite was re-run. No AWS call, no credential.

Verdict: **APPROVED**. No blocking finding. Non-blocking items are listed below for `docs/08-backlog.md`.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule (ADR-0006) | n/a | The diff touches no `crates/*/src` and no crate `Cargo.toml` (only `crates/app/tauri.release.conf.json`). |
| IPC, capabilities, CSP, freezePrototype | pass | `crates/app/tauri.conf.json` and capability files are not in the diff. `tauri.release.conf.json` is a bundle-only overlay (publisher, resources, `nsis.installMode: currentUser`). It sets no `security`, `app` or `capabilities` key. |
| Credentials | pass | `release.yml` `build` job: every signing variable is the literal `''`, so it reads no secret. `build-signed` reads secrets in `sigcheck` (presence test, no echo), the Windows import step, the Linux GPG step, and the build step (Apple values only when `signed == 'true'`). No `set_var` or app code changed. |
| Redaction | n/a | No new free-text path to log, audit or UI. `scripts/scan-secrets.mjs` adds PEM, key-ID and 100+ char base64 detection with seeded-violation tests (`scan-secrets.test.mjs`) and runs in `ci.yml`. |
| Audit | n/a | No audit code changed. |
| Context | n/a | No context code changed. |
| Processes | pass | `tests/smoke/run.mjs` uses `spawn`/`spawnSync` with argv arrays and no shell. Installer path comes from argv or a directory listing filtered by extension and `_<version>_`. Windows install uses `/S /D=<temp>` (per-user, no elevation). Uninstall runs in-process (`_?=`). Everything started is killed in `finally` (`taskkill /T` on Windows, process group kill elsewhere), install dir and temp dir are removed, and a sentinel proves user data is untouched. The only fixed PowerShell call reads `VersionInfo` with the path passed through an env var, not interpolated. |
| IAM | n/a | `policies/` not touched. No AWS call is added. |
| Supply chain | pass with notes | See below. |
| Hooks and permissions | pass | `.kiro/` is not in the diff. Existing `ci.yml` jobs unchanged apart from two added steps (smoke tests glob, secret scan). |

## Workflows and permissions

| File | Trigger | Permissions | Secrets |
|---|---|---|---|
| `ci.yml` | unchanged plus 2 steps | `contents: read` | none |
| `audit.yml` | PR, push main, daily cron | `contents: read` | none |
| `contract-nightly.yml` | cron, dispatch | `contents: read` | none |
| `release.yml` | `workflow_dispatch` only (input `sign`, default false) | top level `contents: read`, no job-level write | `build-signed` only, inside `environment: release` |

- All `uses:` are pinned to 40-character SHAs with a version comment. `check-workflows.mjs` enforces this and its new rules (top-level `contents: read` only, justified job-level write, no `gh release`, `action-gh-release`, `npm/cargo publish`, `docker push`, no `pull_request_target`, no push or tag trigger in `release.yml`, four required files). Seeded tests are in `check-workflows.test.mjs`.
- No `${{ inputs.* }}` or other untrusted context value is interpolated into a `run:` script. `inputs.sign` is only used in `if:`. Step outputs go through `env:`.
- `actions/checkout` uses `persist-credentials: false`. No artifact upload includes `.git` or the signing overlay (`$RUNNER_TEMP`).
- No publish step exists: `upload-artifact` only, 14 days retention. A tag push cannot start `release.yml`.

## Signing wiring

- Unsigned path labels artifacts `release-unsigned-<OS>`, `*_UNSIGNED` file names and `RELEASE_NOTES_UNSIGNED.txt` (`stage-release.mjs`, `check-release-assets.mjs`). Signed state comes from the presence test, and a partial secret set falls back to unsigned naming (commit 3dce101).
- Windows: PFX is decoded to `$RUNNER_TEMP`, imported to the user store, deleted, and only the thumbprint goes into the overlay config. Linux: key and passphrase are piped through stdin, not argv. macOS: Tauri reads `APPLE_*` from the environment of the build step only.
- Secret names match the owner checklist (`docs/release/m7-checklist.md` owner items 1 and 2).

## Packaging, SBOM, checksums, notices

- NSIS `installMode: currentUser`, so the installer needs no admin rights (smoke evidence in `docs/reviews/m7-windows-smoke.md`).
- CycloneDX 1.5 SBOMs for Rust and npm, `THIRD_PARTY_NOTICES` from `cargo-about --locked --fail` with `about.toml` equal to the `deny.toml` licence allow-list (plus `Zlib`, `CC0-1.0`, `MPL-2.0`, `Unicode-*`; verify these equal `deny.toml` when next touched), `SHA256SUMS` written and verified by `make-checksums.mjs` (flags changed, missing and extra files), `check-release-assets.mjs` gates the set. Each has a test with seeded violations.
- Smoke verifies `SHA256SUMS` before install.
- `SOURCE_DATE_EPOCH` is written to `GITHUB_ENV` from `git log`, not from user input.

## New dependencies and actions

- `@cyclonedx/cyclonedx-npm` 7.0.1, exact, devDependency, Apache-2.0, never in the shipped app, `npx --no-install` after `npm ci --ignore-scripts`. `npm audit --audit-level=high`: 0 per commit f5a7be8.
- `cargo-cyclonedx` 0.5.10, `cargo-about` 0.9.3, `tauri-cli` 2.13.0: pinned versions through `taiki-e/install-action` (SHA pinned). Justified in `docs/reviews/m7-dependencies.md`.
- `actions/upload-artifact` v7.0.2 pinned by SHA.
- `cargo deny check` and `cargo audit` pass per commit messages (one pre-existing allowed warning). The audit workflow repeats them daily.

## Non-blocking findings (add to `docs/08-backlog.md`)

1. **NB-1 Cache in the signing job.** `Swatinem/rust-cache` and the npm cache run in `build-signed`, where Apple secrets reach `cargo tauri build` (all build scripts and proc macros). A poisoned cache would execute with those secrets. Smallest fix: drop `rust-cache` and `cache: npm` from `build-signed`.
2. **NB-2 tauri-cli through binstall fallback.** The prebuilt binary is fetched at build time with only a version pin, and in `build-signed` on macOS it runs with `APPLE_*` in its environment. Smallest fix: `cargo install tauri-cli --version 2.13.0 --locked` in the signed job, or check a recorded SHA-256.
3. **NB-3 Secrets confinement not enforced by a scan.** `check-workflows.mjs` does not fail on `secrets.` outside a job with `environment:`. Smallest fix: add that rule with a seeded test. (Today the only matches are in `build-signed`.)
4. **NB-4 Environment branch restriction is owner-side.** A dispatch from any branch with `sign=true` still needs the `release` environment, and the checklist tells the owner to restrict it to the default branch. Keep that step mandatory.
5. **NB-5 Timestamp URL is `http://`.** `timestamp.digicert.com` over HTTP is the usual Authenticode practice (the signature is what is trusted), but HTTPS is accepted by the server too. Optional change.
6. **NB-6 `release/out/THIRD_PARTY_NOTICES` is not git-ignored** (only `rust-notices.txt` is). Add `release/out/` to `.gitignore` to avoid committing a generated file.
7. **NB-7 Stale checklist line.** `m7-checklist.md` still says `release.yml` is a "build-only skeleton ... real build steps come with FEAT-002" in the CI layer section.
8. **NB-8 Signed label is by credential presence**, not by verifying the produced signature. Add `Get-AuthenticodeSignature` or `codesign --verify` to the signed job when the owner provides certificates (B67 covers provenance and signed checksums).
9. **NB-9 Working tree noise.** The worktree shows unstaged LF to CRLF changes in `crates/app/Cargo.toml` and `ui/src/generated/*.ts` (line endings only, not in the diff range). Do not stage them.

## Not reviewed

- Real behaviour on hosted runners: `release.yml` has not run (the checklist states this). macOS and Linux install and smoke branches were not executed by the author and not by this review.
- Content of the generated SBOM and notices (only the generating scripts, tests and recorded dry-run results).
- Whether `npm ci`-installed `@cyclonedx/cyclonedx-npm` transitive dependencies were individually examined (relied on `npm audit` result and the lockfile diff size, 213 lines).
- Full text of `docs/16`, `docs/19`, `CONTRIBUTING.md`, `release/README.md` (checked for claims about signing and install only through the checklist and commit messages).
- The `about.toml` list against `deny.toml` line by line.
- Cargo and e2e gate results (taken from commit messages, not re-run).

## Round 2
The security-fix step reported nothing to fix. Since round 1 (HEAD 9f5f920) the only commit after the reviewed range is the round 1 report itself, so no code, workflow or policy changed. The round 1 checklist results stand. Verdict stays **APPROVED**, no blocker.

Backlog: NB-1 to NB-9 are not yet in docs/08-backlog.md. This agent can write only docs/reviews/**, so they are left in this report for the author's agent to copy (hand-off). NB-1 to NB-3 are the ones worth doing before the first signed run.
