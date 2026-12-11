# Product vision

Status: proposed, 2026-12-03. Inputs: `docs/legacy/01` to `04`. Open items for the owner are listed at the end.

## One sentence

AWS SpiceConex gets an engineer onto an instance, or through it to a private port, in the right account and region, with the least privilege, the clearest feedback and an audit trail.

## The problem

Reaching a node through AWS Systems Manager (SSM) Session Manager is a daily task for cloud engineers, sysadmins and SREs. The AWS CLI does it, but the surrounding work is manual and error-prone:

- Pick the right profile and region, and notice when an IAM Identity Center session expired.
- Find the instance ID. Learn whether the node is reachable by SSM at all, and if not, why.
- Remember the document name and the parameters for port forwarding, including forwarding to a database behind the node.
- Keep several terminals and tunnels open with no list of what is running, no way to stop them from one place, and no record of what was opened.

The AWS Console covers some of this, but it is browser-bound, has no tunnel manager and no local terminal integration. SpiceConex does not compete with it.

## Who it is for

| User | Typical task | What they need from the app |
|---|---|---|
| SRE or on-call engineer | Reach a node fast during an incident, tunnel to an internal service | Few clicks, clear readiness state, no surprises about which account they are in |
| Cloud engineer | Work across several accounts and roles daily | Explicit context, quick switching, SSO handled |
| Sysadmin | Manage a mixed EC2 and hybrid fleet | See every managed node, understand why some are not reachable |
| Security or audit reviewer (secondary) | Know what was opened, when and by whom | Local audit log, minimal published IAM policies |

## Product principles

1. **Two jobs, done well.** Connect to nodes (interactive sessions) and tunnel through them. Everything else must justify itself against frequency of use, AWS-native alternatives, cost, security exposure and maintenance (see `08-backlog.md`).
2. **Never wrong about context.** Profile, account ID, region and role are always visible. One context object feeds every action. A production marker is user-defined.
3. **Reuse AWS authentication; never hold long-lived secrets.** Credentials come from the user's AWS CLI configuration. They stay in memory, are never written by the app, never shown in the UI, and never sent to the UI layer.
4. **Read-only by default, with a visible line before anything changes state.** MVP has no remote state-changing feature beyond opening a session. Future execution features sit behind an explicit, time-limited mode.
5. **Own the processes you start.** The app keeps a handle on every session and tunnel, so it can show real state, stop them, and record them. This is the main technical advantage over launching external terminals (legacy behaviour).
6. **Honest about what it knows.** Tri-state readiness (ready, not ready with a cause, unknown). A tunnel is "ready" only when the plugin says it is listening. Where AWS gives no log (port forwarding is not logged by Session Manager), the app says so and records its own entry.
7. **Small surface, boring dependencies.** No telemetry, no runtime code download, no self-update from source control, no embedded copy of the AWS Console.
8. **Useful offline in tests.** A demo mode with a fake AWS backend powers tests and screenshots. CI makes no AWS calls.

## What the product is not

- Not a re-implementation of the AWS Console, a CMDB, a diagram tool, a log analytics tool or a reporting tool. Since ADR-0016 (2026-12-11) it does show a few read-only resource views next to the connect workflow (disk performance, storage, databases, Route 53, containers). They list resources and properties and change nothing.
- Not a credential manager. It does not store, paste-in or export keys.
- Not a general SSH client. SSH over SSM is a possible later mode, not the core.
- Not a multi-cloud tool.

## Product shape

A desktop app with four areas:

1. **Context bar** (always visible): profile, account, region, principal, production marker, sign-in state.
2. **Fleet**: SSM managed nodes (EC2 and hybrid) joined with EC2 details, search, tag filter, readiness and reasons.
3. **Sessions**: embedded terminal tabs with a registry of open sessions, each with a stop action.
4. **Tunnels**: named, saved port-forward definitions (to the node or to a remote host behind it), with running state and stop. This is the working interpretation of "Runel" (see below).

Supporting: preflight check (AWS CLI and Session Manager plugin versions), audit log, settings, demo mode.

Read-only modules added by ADR-0016, grouped by area in `17-roadmap.md` (M9 to M14): Performance (disk analysis from a CSV or metrics), Databases (RDS, Aurora), Storage (EFS, FSx), Network and DNS (Route 53 zones, profiles, Resolver rules), Containers (ECS, EKS). Each keeps the context bar and clears its data on a context switch.

## "Runel" is unresolved

The term does not exist in the legacy repository (`docs/legacy/04-runel-and-connection-analysis.md`). The working interpretation is **Tunneling** (Spanish "tunel", one key from "Runel"). The module is called **Tunnels** in the product. If Runel meant something else, the owner must say what, and `06-functional-scope.md` and `07-mvp.md` change. The affected alternatives are Run Command (scheduled as the first release after the MVP, roadmap M8, under the cloudOps focus) and Connectivity (planned after that). Runel stays unresolved until the owner answers.

## Success measures

These are targets to confirm during the MVP, not claims.

- From launch with a valid SSO session to an open shell in no more than 3 user actions (select node, press Connect, confirm if production).
- 100% of sessions and tunnels started by the app appear in the registry and the audit log, including those that fail to start.
- No credential, token or session token appears in the UI, logs, audit log, process arguments or crash output (checked by automated tests with seeded canary values).
- Idle memory and installer size materially below an Electron equivalent (measure in the first spike, `09-technology-stack.md`).
- Zero AWS API write calls other than `ssm:StartSession`, `ssm:TerminateSession` in MVP.

## Open items for the owner

1. What "Runel" refers to (see above).
2. Whether the key-shaped and account-ID-shaped strings in `docs/legacy/00-hygiene-scan.md` are synthetic.
3. Sign-off on the three decisions in `docs/adr/`: technology stack (ADR-0001), VPC Flow Logs removal (ADR-0002), MVP boundary (ADR-0003).
