# Next phase: implementation prompts
Status: written 2026-12-03 at the end of the harness step. Each file is a self-contained prompt for one run. Run them in order. Specs are in `.kiro/specs/`, agents in `.kiro/agents/`, workflows in `.kiro/workflows/`.
| # | Prompt | Branch | Workflow or agent | Blocked by |
|---|---|---|---|---|
| 01 | `01-scaffold-and-spikes.md` | `feat/scaffold` | rust-backend, desktop-ui, then `feature-implementation` | Rust toolchain installed (see 07) |
| 02 | `02-context-credentials-fleet.md` | `feat/context-fleet` | `feature-implementation` per spec | 01 |
| 03 | `03-sessions-and-tunnels.md` | `feat/sessions-tunnels` | `feature-implementation` per spec | 02, spikes S1 and S4 |
| 04 | `04-audit-preflight-safety-iam-demo.md` | `feat/safety-and-demo` | `feature-implementation`, `aws-integration` | 02 (audit work can start after 01) |
| 05 | `05-ci-and-release.md` | `chore/ci-release` | `release-preparation` | 01 |
| 06 | `06-hook-and-agent-checks.md` | `chore/harness-checks` | main session | none |
| 07 | `07-owner-actions.md` | n/a | owner | none |
Rules that apply to every prompt: acceptance criteria are those in the spec's `requirements.md`. A task is done only when its check ran and the result is in the commit body. A missing toolchain is a reported blocker, never a claimed pass. Security-relevant work ends with the `security-reviewer` verdict.