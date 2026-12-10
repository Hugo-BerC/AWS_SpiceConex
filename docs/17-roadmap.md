# Implementation roadmap

Status: proposed, Phase 1. No dates. Each milestone is done only when all its criteria are met and evidenced in a commit message or `docs/reviews/`. Scope is `07-mvp.md`. Specs are in `.kiro/specs/`. Follow-up prompts are in `docs/next-phase/`. Bulk implementation starts only after the owner approves scope and architecture (`OWNER-SUMMARY.md`).

## M0. Discovery and foundation (this phase)

Done when:
- Docs 05 to 17, ADR-0001 to 0010 and `OWNER-SUMMARY.md` exist and agree with each other.
- Repository directory foundation, `.gitignore` and README exist. LICENSE unchanged.
- `.kiro/` configuration committed and validated by the harness validator.
- `security-reviewer` verdict APPROVED in `docs/reviews/`.
- Owner has approved scope and architecture, or listed changes.

## M1. Scaffold and spikes (spec `stack-spikes-and-scaffold`, prompt 01)

Done when:
- Cargo workspace with six crates, Tauri shell, Vite UI that builds on Windows, macOS and Linux in CI.
- Dependency-rule check, `clippy -D warnings`, `cargo deny`, `cargo audit`, `npm ci --ignore-scripts` and `npm audit` pass in CI.
- Spikes S1 to S4 pass per OS, or the fallback in `09-technology-stack.md` section 7 is adopted and an ADR records it. S5 measurements recorded.
- Rust toolchain installed by the owner (`next-phase/07-owner-actions.md`). S3 and S4 need the owner's real profile.
- Result: go or revisit ADR-0001.

## M2. Core: context, credentials, fleet, audit, redaction (specs `context-and-sign-in`, `fleet-view`, `audit-and-redaction`, prompt 02)

Done when:
- MVP criteria 1 to 4 and 12 pass with fakes.
- `core::redact` and the canary suite run on all three OSes.
- Audit chain verifies and fails closed.
- Pagination of 1,000 nodes tested. AccessDenied degrades to `Unknown`.
- Status (layers a to c): backend criteria met with fakes, evidence in `docs/reviews/*-qa.md` and `docs/reviews/m2-pr-body.md`. UI and Tauri parts of the three specs move to M3/M4 (backlog B32). Real-account checks: `docs/release/m2-checklist.md`.

## M3. Sessions and tunnels (specs `sessions`, `tunnels`, prompt 03)

Done when:
- Criteria 5 to 10 pass (stub plugin and fakes).
- Token is in the environment, never argv (test).
- Real-plugin manual checklist run once by the owner on at least one OS.
- Tunnel parity cases from `15-testing-strategy.md` pass.

## M4. Safety, preflight, IAM, demo (specs `production-safety`, `preflight`, `iam-policies-and-denied-actions`, `demo-mode`, prompt 04)

Done when:
- Criteria 7, 11, 13 pass. Each policy file reviewed against the Service Authorization Reference.
- Demo mode runs with no network and a visible banner.
- UI component tests cover production banner, context clearing and hostile text.
- Status (layers a to d, 2026-12-04): met with fakes, the stub plugin and demo mode. Evidence: `docs/reviews/production-safety-qa.md`, `preflight-qa.md`, `iam-policies-qa.md`, `demo-mode-qa.md`, `docs/reviews/m4-dependencies.md`. Open for the owner: `docs/release/m4-checklist.md` (real plugin and S4, Windows ACL, Access Analyzer and sandbox, real window and CSP). Backlog B40 and B41 resolved, B35, B38, B42 to B46 stay open.

## M5. Test depth and end-to-end

Done when:
- Property-based tests exist for validators, redaction, state machines and audit chain.
- Demo-mode e2e runs in CI on three OSes.
- Every acceptance criterion maps to a named test.
- Real-account checklist executed by the owner with the published policy. Results recorded.

## M6. Documentation and usability

Done when:
- User guide, CONTRIBUTING, SECURITY and a troubleshooting page exist and contain no internal identifiers.
- Preflight install guidance verified on each platform.
- Accessibility check of the context bar and confirmation dialogs (colour is never the only signal).

## M7. CI, packaging and release candidate (spec `release-packaging`, prompt 05)
Status (2026-12-08): implemented on branch `feat/m7-ci-packaging-release`, not merged. CI layer, build-only `release.yml` with SBOM, notices, checksums and optional signing, and the smoke script exist. Windows installer smoke passed locally. macOS and Linux installers, signing, and criteria 15 and 16 are owner items (`release/m7-checklist.md`). Nothing was tagged, released or published.

Done when:
- `ci.yml`, `audit.yml`, `contract-nightly.yml`, `release.yml` exist, parse and lint. Scans fail on seeded violations.
- Installer for each platform to be published passes `tests/smoke` and has its row in `16-packaging-distribution.md` section 11 set to validated.
- SBOM, checksums and notices attached. Signing configured by the owner, or the release is labelled unsigned and not published as a candidate.
- Criteria 14 to 16 pass. Verdict APPROVED. Tagging and publishing are owner actions.

## M8. Run Command (scheduled directly after the MVP, cloudOps focus)

B1 Run Command with execute mode is the first release after M7, per the cloudOps focus (`OWNER-SUMMARY.md`). It keeps plan, confirm, execute (ADR-0009, `11-aws-auth-and-security-model.md` section 6). Automation, document browser, multi-account and inventory stay in the backlog. Then B2 and B3 (both done, see the backlog). Each starts with its own spec, ADR update and security review. Gate for each is in the backlog table.
Status (2026-12-09): implemented on branch `feat/m8-run-command`, PR open, not merged. The owner waived the "MVP shipped" gate (D1) and chose no typed or separate confirmation (D2), both in `adr/0014-execute-mode-without-typed-confirmation.md`. Scope: `AWS-RunShellScript` and `AWS-RunPowerShellScript`, 1 to 50 explicit nodes, execute mode off at start and time-limited, plan review with one Execute button, single-attempt send, monitor, cancel, search after an unknown outcome, six audit actions. Spec `.kiro/specs/run-command/`, criteria map `reviews/m5-criteria-map.md` section 4, AWS contract `aws/m8-run-command.md`, policy `policies/run-command-least-privilege.json`. Everything was tested against fakes and replayed HTTP. No real AWS account was used. Open owner items: `release/m8-checklist.md`.
Done when:
- All acceptance criteria of the spec map to a passing test, or to a named owner step (criteria map).
- Policy equals the SDK calls (`scripts/policy-matches-code.test.mjs`) and was reviewed against the Service Authorization Reference.
- Security verdict APPROVED with the ADR-0014 residual risk recorded as an accepted owner decision.
- The owner ran `release/m8-checklist.md` in a sandbox account. Until then, Run Command is not claimed as tested against AWS.

## Backlog for non-blocking items

Non-blocking review findings go to `08-backlog.md`, which is also the product backlog. Open technical items:

| Item | Source | Target milestone |
|---|---|---|
| Choose TypeScript type generator (`ts-rs` or `specta`) | `10-architecture.md` section 12 | M1 |
| Windows file ACL approach for owner-only files | `15-testing-strategy.md` | M2 |
| Choose e2e driver | `15-testing-strategy.md` | M1 spikes |
| Confirm SBOM and notices tools | `16-packaging-distribution.md` | M7 (done: `cargo-cyclonedx` 0.5.10, `@cyclonedx/cyclonedx-npm` 7.0.1, `cargo-about` 0.9.3, `docs/reviews/m7-dependencies.md`) |
| Review AWS CLI v2 third-party licences before any bundling | `16-packaging-distribution.md` | only if B15 starts |
| Installer-level reproducibility flags | `16-packaging-distribution.md` | M7 (partly done: `SOURCE_DATE_EPOCH` set in `release.yml`; byte-identical check, runner pinning and path remapping moved to B67) |
| Terminal prefix-key policy | `10-architecture.md` | M3 |
| macOS Intel runner availability | `16-packaging-distribution.md` | M7 (done: `macos-15-intel` exists, not built yet, B67) |
