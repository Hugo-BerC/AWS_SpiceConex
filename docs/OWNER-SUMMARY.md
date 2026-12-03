# Owner summary

Status: Phase 1 (discovery and foundation). Details are in `docs/05` to `docs/17` and `docs/adr/`. No application code exists. No AWS call was made and no credential was used.

**Approval needed:** you must approve scope and architecture before any bulk implementation starts. Until then only the spikes (M1) are allowed, and those need the Rust toolchain installed by you.

## Recommended product

AWS SpiceConex gets an engineer onto an instance, or through it to a private port, in the right account and region, with the least privilege and an audit trail. It is not a console clone, inventory tool or credential manager.

## MVP

Select a profile and region. Sign in with IAM Identity Center. See the SSM fleet with honest readiness. Open shells in embedded terminals. Open and stop tunnels. Preflight checks, local hash-chained audit log, production confirmation, published least-privilege IAM policy, demo mode, signed installers with checksums and SBOM. The only AWS state it changes is starting and ending Session Manager sessions (`docs/07-mvp.md`).

Verdicts on legacy modules (`docs/legacy/03-module-verdicts.md`): improve Terminal and Tunneling, improve Command after the MVP behind an execute mode, remove VPC Flow Logs (ADR-0002), Performance, Certificates, Route 53, CloudFront, Architecture and DR Dashboard, defer GlobalInventory.

## Stack and trade-offs

Tauri 2, Rust workspace, React and TypeScript, xterm.js, portable-pty, AWS SDK for Rust, credentials from the AWS CLI (ADR-0001, 0004, 0005).

| Gain | Cost |
|---|---|
| Credentials stay in a small Rust backend, away from the UI | Rust is a higher bar for contributors than TypeScript or Go |
| Small installer and low memory (to be measured, spike S5) | Linux WebKitGTK may render the terminal worse than Chromium (spike S2) |
| Same credential resolution as the user's terminal | AWS CLI v2 is a required dependency. The Rust SDK lacks full Identity Center refresh, so the CLI is used instead |
| Plugin run in a PTY the app owns, so sessions are tracked and stoppable | Relies on the CLI-to-plugin argument contract, which is not a public API. Fallback is `aws ssm start-session` |

Fallback if spikes fail: Electron. Close alternative: Go with Wails 3.

## Prerequisites and packaging

AWS CLI and Session Manager plugin are detected, not bundled. Both are Apache-2.0 (checked against the official repositories), so bundling is legally possible but adds update coupling. Windows x64, macOS arm64, macOS Intel (if feasible) and Linux are targets only. None is validated, so none is claimed (`docs/16-packaging-distribution.md`).

## Key risks

1. Session Manager plugin contract and PTY behaviour on Windows are unproven until spike S1.
2. Expired-SSO detection from CLI exit codes is unproven until spike S3.
3. Signing needs your certificates and, on macOS, a paid Apple Developer membership.
4. "Runel" is interpreted as tunnels. If wrong, scope changes.
5. Several IAM details are marked "not verified" in `docs/11` section 10 and need a sandbox test.
6. Reproducible installers are a goal, not a promise.

## Open questions

1. Does "Runel" mean tunnels (ADR-0003) or Run Command? If Run Command, `docs/11` section 6 moves into the MVP.
2. Were the key-shaped and account-ID-shaped strings in `docs/legacy/00-hygiene-scan.md` ever live? Rotate if so.
3. Do you accept the employer identifiers in the public legacy history?
4. Approve ADR-0001 to 0010, or list changes.
5. Provide code-signing certificates when M7 starts (external cost). Install the Rust toolchain for M1.
6. Is macOS Intel worth a CI runner?
7. Bundle the plugin later (B15) or keep detect-and-guide?

## Next step

After your approval, run `docs/next-phase/01-scaffold-and-spikes.md`. Roadmap and exit criteria: `docs/17-roadmap.md`.

## Install scripts and instance profile

Per-OS prerequisite and instance-profile scripts are kept as a design, written fresh and render-only (docs/18-install-scripts-and-node-profile.md). Question: render only, or also apply?

## Scope focus: cloudOps (assumption)

The owner asked to focus on cloudOps for now. The term appears nowhere in the legacy repo or these docs, and no answer was given to the clarifying question. Working interpretation: day-to-day cloud operations on SSM nodes, which is the current MVP (connect, tunnel, fleet readiness, audit) plus Run Command as the first release after it. Decision (autonomy policy, reversible): Run Command is scheduled as roadmap M8, directly after the MVP. No MVP item is added or removed. Automation, document browser, multi-account and inventory stay in the backlog. Runel stays unresolved (Tunneling or Run Command). Non-operations modules (inventory, multi-account views, networking analysis) stay deferred or removed as in ADR-0002, ADR-0003 and docs/08-backlog.md. If cloudOps means something wider, for example pulling Run Command and Automation into the MVP, say so and docs/07-mvp.md, the specs and ADR-0003 change together.
