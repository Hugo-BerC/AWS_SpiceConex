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

## Product areas and status (reorganised 2026-12-11, ADR-0016)

Milestones M0 to M8 stay as written above. From M9 the roadmap is organised by product area. Every module in every area shows the always-visible context bar, clears its data on a context change, renders AWS text as text, and has fake data in demo mode.

| Area | Modules | Status |
|---|---|---|
| Connect | Context and sign-in (M2), Sessions and Tunnels (M3), SSH and RDP presets (B6) | Done, except B6: in PR #21 (not merged) |
| Fleet and diagnostics | Fleet (M2), "why not reachable" diagnostics (B3), network-side checks (B3b) | Done, B3b later |
| Remote execution | Run Command (M8), Connectivity check (B2), Automation runbooks (B11, ADR-0018) | M8 and B2 done, owner checklists open; Automation M20 |
| Platform | Safety, preflight, demo (M4), CI and packaging (M7), profile discovery fix (merged, PR #20) | Done |
| Performance | Disk performance analysis (B79) | M9, M14 |
| Databases | RDS and Aurora (B81) | M10 |
| Storage | EFS and FSx (B80) | M11 |
| Network and DNS | Route 53 zones and records, Profiles and Resolver rules (B82) | M12 |
| Containers | ECS, EKS (B83) | M13 |
| Inventory | AWS Config aggregator, advanced query (B84, ADR-0017) | M15 |

## M9. Navigation by area and Disk performance, phase 1 (B78, B79)

Why first: the owner uses it, phase 1 needs no AWS call and no new SDK crate, and it forces the area navigation that every later module reuses.
Done when:
- The left rail groups screens by area, and the existing screens keep their behaviour.
- A shared read-only list and detail layout exists (table, search, empty, error and denied states), used by the Fleet screen's pattern.
- Done 2026-12-11 (owner-redefined): Fleet shows the disks of the selected instance, the app creates and deletes the `SpiceConex-<instance-id>` CloudWatch dashboard, and imports the downloaded CSV with the legacy formula (baseline, P95, P99, +10% ceiling, microbursts) and suggested volume settings. A unit test fixes each number on a small file.
- Demo mode ships a sample CSV. Evaluation: `evaluations/disk-performance.md`.
- Open for the owner: check on a real CloudWatch CSV that the header and timestamps are read (the importer is tolerant and falls back to column positions).

## M10. Databases: RDS and Aurora (B81)
Done 2026-12-12 (builds on M9 navigation, PR #23).

Done when: instances and clusters list with the properties in `evaluations/databases-rds-aurora.md`, pagination handled, detail panel, prefilled tunnel link, demo data, unit and component tests.

## M11. Storage: EFS and FSx (B80)
Done 2026-12-12 (builds on M9 navigation and the M10 pattern).

Done when: both lists with detail, demo data, unit and component tests (`evaluations/storage-efs-fsx.md`).

## M12. Route 53 (B82)
Done 2026-12-12 (Network area: hosted zones and records, Profiles, Resolver rules and endpoints).

Done when: part A (private zones and records) first, then part B (Profiles and Resolver rules). Each part has demo data and tests (`evaluations/route53.md`).

## M13. Containers: ECS, then EKS (B83)
Done 2026-12-14 (Containers area: ECS clusters, services and task health, EKS clusters, node groups, Fargate profiles and add-ons).

Done when: ECS clusters, services and tasks with health, then EKS clusters and node groups. Demo data and tests (`evaluations/containers-ecs-eks.md`).

## M15. Inventory: AWS Config aggregator (B84, ADR-0017)

Done 2026-12-14 (Inventory area). Its own context for the aggregator account, aggregator and resource type chosen from what Config has discovered, optional account and region, advanced query built by the backend and paged by 100 with a row limit, column picker, CSV export and a configuration item viewer. Demo data: two aggregators, six resource types, 330 EC2 instances in three accounts.

## M20. Automation runbooks (B11, ADR-0018)
Done 2026-12-14 against fakes (Remote execution area, beside Commands). Automation documents by owner with search, a parameter form built from the document schema, the assumed role shown, a review with one Execute button under the shared execute mode, StartAutomationExecution with Mode Auto and one client token per plan, a step timeline with outputs, recent executions with filters, and cancel. Demo data: four runbooks and four executions.
Done when: plan, review, execute, monitor and cancel work in demo mode, with core, adapter and component tests. Open for the owner: run one runbook on a real account (macOS).

## M14. Disk performance, phase 2 (B79)

Superseded by M9: volumes are listed and the dashboard is created in M9. A direct `GetMetricData` fetch stays an option.

Order rationale: M9 has the highest value and no dependency on new AWS access. M10 to M13 reuse the M9 layout and differ only in adapter and fields, so they are ordered by expected daily use (databases and DNS before containers) and can be swapped without rework. M14 needs the EC2 volume listing and a CloudWatch crate, so it comes last.

Testing for M9 to M14: normal unit tests for pure logic and component tests per screen. No extra verification campaign. The owner tests against a real account and reports failures.

## M21. Fleet instance detail, performance, patch baseline, CloudFront and ACM, collapsible sidebar
Done 2026-12-15 against fakes (PR `feat/fleet-detail-perf`, one commit per item). Instance detail in Fleet (summary, AMI, storage, security, network, monitoring), the Performance tab (disk dashboard with preview and Compute Optimizer recommendations, `aws-sdk-computeoptimizer`), `AWS-RunPatchBaseline` in Run Command (ADR-0014 amendment), CloudFront distributions and ACM certificates in Network (`aws-sdk-cloudfront`, `aws-sdk-acm`), collapsible sidebar groups saved in the settings, and the Name tag next to instance IDs in Run Command, the patch flow and Automation pickers. Open for the owner: run each screen on a real account (macOS).## Backlog for non-blocking items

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
