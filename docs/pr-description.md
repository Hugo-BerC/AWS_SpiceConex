# Pull request description

## Title

docs: Phase 1 discovery, architecture and Kiro harness for AWS SpiceConex

## Body

### What this PR is

Documentation and project foundation only. No application code exists. No AWS call was made and no credential was used. Do not merge before the owner approves scope and architecture (see "Decisions needed").

### Contents

- `docs/legacy/`: assessment of the legacy `SSM-SpiceConex-tool`: hygiene scan, inventory, module verdicts, VPC Flow Logs evaluation, analysis of "Runel" and instance connection. The legacy repository was only read. No legacy code, artwork or history is copied.
- `docs/05` to `docs/17`: product vision, functional scope, MVP and acceptance criteria, backlog, technology stack, architecture, AWS auth and security model, repository structure, testing strategy, packaging, roadmap.
- `docs/adr/0001` to `0010`: stack, removal of VPC Flow Logs, MVP boundary, credentials via AWS CLI, session launch and terminal, crate layout, trust boundary, explicit context, operation classes, audit and redaction.
- `policies/mvp-least-privilege.json`: draft MVP IAM policy, checked against the Service Authorization Reference by reading, not by Access Analyzer or a sandbox.
- `.kiro/`: steering, hooks, 13 skills, 7 agents, 11 spec skeletons, 6 workflows. `docs/next-phase/` holds the follow-up prompts.
- Repository foundation: directory skeleton (`crates/`, `ui/`), `.gitignore` additions, README, `docs/OWNER-SUMMARY.md`.

### Recommendation in brief

- Product: get an engineer onto an SSM node, or through it to a private port, in the right account and region, with least privilege and an audit trail.
- MVP: profile and region context, IAM Identity Center sign-in, SSM fleet with tri-state readiness, embedded terminal sessions, tunnels, preflight, local hash-chained audit, production confirmation, IAM policy, demo mode, signed installers.
- Stack: Tauri 2, Rust workspace, React and TypeScript, xterm.js, portable-pty, AWS SDK for Rust, credentials from the AWS CLI. Fallback: Electron.
- Removed: VPC Flow Logs, Performance, Certificates, Route 53, CloudFront, Architecture, DR Dashboard. Deferred: GlobalInventory. Run Command comes after the MVP behind plan and confirm.

### Review

`.agents/tasks/phase1/review.md` (local, untracked): approved, no blockers. Non-blocking items:

- Stop hook trigger is unverified (`docs/14`).
- Agent permission enforcement and `guard-shell` on a real blocked call are not yet exercised.
- IAM policy not validated with Access Analyzer or a sandbox.
- Owner questions below remain open.

### Decisions needed from the owner

1. Approve scope and architecture (ADR-0001 to 0010), or list changes.
2. Does "Runel" mean tunnels (ADR-0003) or Run Command? If Run Command, `docs/11` section 6 moves into the MVP.
3. Were the key-shaped and account-ID-shaped strings in `docs/legacy/00-hygiene-scan.md` ever live?
4. Accept the employer identifiers in the public legacy history?
5. Provide code-signing certificates when packaging starts (external cost).

### Not in this PR

Implementation, spikes S1 to S5, CI workflows, installers. Next step after approval: `docs/next-phase/01-scaffold-and-spikes.md`.
