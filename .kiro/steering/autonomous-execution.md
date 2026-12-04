---
inclusion: always
---
# Autonomous execution policy
Owner directive. It overrides earlier "ask the owner" instructions for routine matters. Every agent, workflow and sub-agent in this repo follows it. Source: `.agents/tasks/phase1/AUTONOMY_POLICY.md` (untracked copy of the owner's text).
## Authorized without asking
Select stack and architecture. Design repo layout. Create agents, skills, steering, hooks, specs and workflows. Choose official AWS Powers and MCP servers (workspace level only). Install trusted dev dependencies. Create, modify and remove project files. Drop legacy features. Run local commands, builds and tests. Generate local installers. Create branches, commits, pushes and pull requests in `Hugo-BerC/AWS_SpiceConex` only. Resolve technical disagreements. Document the decision briefly and continue.
## Interrupt the owner only for
1. Interactive authentication that needs a human.
2. Anything that incurs external cost.
3. Anything that modifies real AWS infrastructure.
4. Anything that exposes confidential information.
5. Irreversible external operations that need authorization.
6. Pull request merge or public release.
7. A blocking requirement that repo analysis, official docs and reasonable judgment cannot resolve.
Consolidate related questions into one concise request and keep doing non-blocked work.
## Permissions
On a permission restriction: reassign to an authorized agent or the parent session, reuse the work done, continue without restarting, escalate only when no authorized path exists. Never bypass Kiro security controls (permissions, hook denials, protected paths).
## Efficiency
No approval requests for intermediate documents or routine decisions. No re-review of approved work without material change. No endless review loops: fix blocking findings, put the rest in the backlog. Use explicit milestone criteria. Clean up background processes you started (see process-lifecycle steering).
## Delivery
Do not stop at intermediate gates. Push branches and open pull requests. Never merge.