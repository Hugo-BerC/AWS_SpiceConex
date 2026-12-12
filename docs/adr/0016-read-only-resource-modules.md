# ADR-0016: Read-only resource modules widen the product scope

- Status: Accepted (owner decision, 2026-12-11, in force when the PR merges). Supersedes the rejections of B17, B20 and the "performance dashboards, console clones or inventory" line of the product rules, for the modules named below only. ADR-0002 (VPC Flow Logs) stays in force.
- Date: 2026-12-11
- Amendment 2026-12-11 (owner decision, M9): CloudWatch `PutDashboard` and `DeleteDashboards` are allowed writes for the Disk performance module only. See decision 7.
- Details: `docs/17-roadmap.md` (M9 to M14), `docs/evaluations/`, `docs/08-backlog.md` (B78 to B83)

## Context

The product was scoped as "connect and tunnel" (ADR-0003). The owner now asks for read-only views that cloud administrators use daily and that the legacy app partly had: a disk performance analysis, storage, databases, DNS and containers. The owner works as a cloud administrator, brings his own permissions, and wants working features, not further security verification.

## Decision

1. The product adds these read-only modules: Disk performance (CSV analysis, later metric fetch), Storage (EFS, FSx), Databases (RDS, Aurora), Route 53 (private hosted zones and records, Profiles and Resolver rules), Containers (ECS, EKS).
2. Every module calls only `Describe*`, `List*` and `Get*` operations. The MVP rule "no AWS state change except starting and ending sessions" holds. The legacy "publish CloudWatch dashboard" write is not rebuilt.
3. Every module follows the existing rules: the context bar is always visible, a context change clears the module's data, AWS text is rendered as text, errors go through `core::redact`, demo mode has fake data for it.
4. IAM policy work, permission analysis and policy files are out of scope for these modules. Users bring their own permissions. A denied call shows the existing denied-action notice. `policies/` is not changed by this decision.
5. Testing stays normal: unit tests for the pure logic and component tests for the screen, per feature. The owner tests against a real account and reports failures.
6. Other rejections stay: Flow Logs (ADR-0002), compliance and reporting (B19), Organizations (B18), diagram and discovery graph, multi-service global inventory, CMDB export.

7. Amendment (M9): the Disk performance module may call `cloudwatch:PutDashboard` and `cloudwatch:DeleteDashboards`, and only for a dashboard named `SpiceConex-<instance-id>` made by the app. Each call writes an audit record (action `dashboard_create` or `dashboard_delete`, class `change`) with the intent first and the outcome after. A read-only context refuses both. A production context asks for one confirmation click that names account, region and dashboard. Both calls make one attempt and are never retried. This replaces the text of decision 2 and of the last consequence for this module; decision 2 stays in force for every other module.
## Consequences

- The vision statement "Not a re-implementation of the AWS Console" is narrowed: the app shows a few resource lists with their properties because they sit next to the connect workflow. It does not aim to cover the console.
- Each module adds an AWS SDK crate (listed in its evaluation note). Each crate is a new dependency and goes through the usual `cargo deny` and `cargo audit` gate.
- The "no performance dashboards" rule is replaced for B79 only: the app computes a baseline from data the user supplies or fetches read-only. It publishes nothing.
