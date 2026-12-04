---
inclusion: always
---
# Product: AWS SpiceConex
Desktop operations tool for cloud engineers, system administrators and SRE staff. MIT licensed. Rebuild of the legacy `SSM-SpiceConex-tool`, used as a read-only functional reference.
**MVP in one sentence:** connect and tunnel, in a known context, with an audit trail. Select a profile and region, sign in with IAM Identity Center, see the SSM fleet with honest readiness, open interactive sessions in embedded terminals, open and stop tunnels, with preflight checks, a local audit log, production confirmation, published IAM policies and a demo mode.
The two mandatory legacy areas are "Runel" (interpreted as tunnels, ADR-0003) and connection to AWS instances.
Hard product rules:
- Read-only by default. The MVP changes no AWS state except starting and ending Session Manager sessions.
- Explicit account and region context is visible at all times. Switching context clears data.
- No VPC Flow Logs, performance dashboards, console clones or inventory in the MVP (ADR-0002, `docs/08-backlog.md`).
- Run Command is after the MVP and must use the plan, confirm, execute flow (ADR-0009).
Read before changing scope: #[[file:docs/05-product-vision.md]] #[[file:docs/07-mvp.md]]