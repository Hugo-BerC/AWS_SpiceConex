# ADR-0003: MVP boundary

- Status: Proposed. Owner sign-off requested.
- Date: 2026-12-03
- Details: `docs/07-mvp.md`, `docs/06-functional-scope.md`

## Context

Only two functional areas are mandatory: Runel and connection to AWS instances. "Runel" is absent from the legacy repository. The working interpretation is Tunneling (SSM port forwarding), described in `docs/legacy/04-runel-and-connection-analysis.md`. Run Command and Connectivity are the next-closest legacy features. The first release must prove the product's core and carry no feature that does not justify itself.

## Options

| Option | Content | Assessment |
|---|---|---|
| 1. Minimal | Context, fleet, sessions, tunnels. | Fast, but without audit, preflight and production safety it repeats the legacy gaps (no registry, no honest state). |
| 2. Core plus safety (recommended) | Option 1 plus preflight, audit log, production marker, IAM policies, demo mode, signed packaging. | Delivers the mandatory areas with the safety posture the task treats as first-class. No state-changing remote feature. |
| 3. Core plus Run Command | Option 2 plus Run Command and execute mode. | Covers the case where "Runel" means Run Command. Adds the highest-risk feature before the core is proven, plus the execute-mode design. |
| 4. Parity | Everything kept or improved in the module verdicts. | Delays release. Includes features not shown to be needed. |

## Decision

**Option 2.** The MVP is connect and tunnel in an explicit context, with preflight, an audit log, production confirmation, published IAM policies, demo mode and signed installers. Run Command (B1) and Connectivity (B2) are the first releases after it. The 16 acceptance criteria in `docs/07-mvp.md` define done.

Why Run Command waits:
- It is not a mandatory area, unless "Runel" means it (flagged below).
- It is the first feature that changes state on nodes, as root. It needs a visible, expiring execute mode, a resolved-target preview, no-resend semantics and output handling. Those deserve their own design review.
- The MVP's read-only-by-default posture is easier to defend and test without it. The only mutating calls are `StartSession` and `TerminateSession`.

Why safety items are inside the MVP: retrofitting an audit trail and context discipline after features exist is costly, and they are what separates the product from a wrapper around `aws ssm start-session`.

## Consequences

- Users who need fleet-wide commands use the console or CLI until the first post-MVP release.
- The IAM policies for the MVP contain no `ssm:SendCommand`.
- Spikes S1 to S4 (ADR-0001) run before feature work. A failed spike can move the boundary.
- If the owner confirms "Runel" means Run Command, this ADR is superseded by Option 3 and the tunnel module drops to the post-MVP list. If Runel means something else, the scope documents are revised.

## Open points flagged to the owner

1. Meaning of "Runel".
2. Whether to accept deferring Run Command.
3. Whether the 16 acceptance criteria are the right bar.

Addendum (cloudOps focus): the decision above is unchanged. Run Command (B1) is now scheduled as roadmap M8, directly after the MVP, instead of unscheduled. Automation, document browser, multi-account and inventory stay in the backlog. Runel remains unresolved, with the alternatives Tunneling and Run Command. If the owner says Runel means Run Command, a new ADR supersedes this one with Option 3.
