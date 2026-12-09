# Recommended MVP

Status: proposed, 2026-12-03. Decision record: `docs/adr/0003-mvp-boundary.md`. Detailed behaviour: `06-functional-scope.md` section 2.

## Boundary in one paragraph

The MVP is **connect and tunnel, in a known context, with an audit trail**: select a profile and region, sign in with IAM Identity Center, see the SSM fleet with honest readiness, open interactive sessions in embedded terminals, open and stop tunnels (including to a remote host), with preflight checks, a local audit log, a production confirmation, published IAM policies and a demo mode. It contains no state-changing feature other than starting and ending sessions. Run Command is the first release after the MVP (cloudOps focus, roadmap M8). Status 2026-12-09: M8 is implemented on branch `feat/m8-run-command` against fakes, and still outside the MVP boundary below (see the note after the Out table). Connectivity, multi-region and multi-account views, SSH helpers and auto-update come later.

## In

| # | Item | Scope IDs |
|---|---|---|
| 1 | Profile list, region, identity check, context bar | F1 |
| 2 | IAM Identity Center sign-in via `aws sso login` | F2 |
| 3 | Fleet: SSM nodes (EC2 and hybrid) joined with EC2, unmanaged EC2 with hint, tri-state readiness, search, tag filter | F3 |
| 4 | Sessions: embedded terminal, registry, terminate, reason, copy CLI command | F4 |
| 5 | Tunnels: node port and remote host, free-port pick, busy-port check, real ready state, stop, favourites | F5 |
| 6 | Preflight for AWS CLI and plugin, agent version warnings | F6 |
| 7 | Audit log and diagnostic log with redaction | F7 |
| 8 | Production marker and confirmation | F8 |
| 9 | Minimal IAM policies, denied-action display | F9 |
| 10 | Demo mode | F10 |
| 11 | Signed installers for Windows, macOS and Linux built in CI, plus checksums | stack doc |

## Out (and why)

| Item | Reason it is not in the MVP |
|---|---|
| Run Command, Connectivity preset | First state-changing, root-level feature. Needs the execute-mode design (timeout, per-context switch, resolved target preview, output handling). Neither is a mandatory area. Run Command is the first release after the MVP and is scheduled (roadmap M8). Connectivity follows later. |
| Automation runbooks, document browser | Overlaps the console. Evaluate after Run Command. |
| SSH over SSM, RDP preset | Valuable but not needed to prove the core. The tunnel mode covers SSH and RDP manually. |
| Multi-region and multi-profile fleet | Needs a "context set" concept and rate-limit handling. Single context first. |
| Organizations, policy comparison, compliance, inventory, reports | Not connection tasks. Mostly rejected (`08-backlog.md`). |
| MFA-prompt profiles | Needs an interactive prompt design. Identity Center is the common enterprise path. |
| Auto-install update | Needs signing infrastructure proven first. MVP has an opt-in notice only. |
| Bundling the Session Manager plugin | Version coupling. Detect and guide in MVP. Revisit. |
| External terminal launcher | Fragile per-OS matrix in the legacy app. Replaced by embedded terminals plus "copy CLI command". |

Note on Run Command (M8, 2026-12-09): the first release after the MVP, started before the MVP release by owner decision D1 (ADR-0014). It adds execute mode and `SendCommand` for `AWS-RunShellScript` and `AWS-RunPowerShellScript` only, with a plan review and one Execute button and no typed or separate confirmation (owner decision D2). The MVP acceptance criteria below are unchanged, and the MVP still contains no Execute operation: the `execute_*` and `plan_command` commands exist behind execute mode, which is off at start. Spec `.kiro/specs/run-command/`, user guide section 14, owner checklist `release/m8-checklist.md`.

## Acceptance criteria

1. With a fake backend, selecting a profile and region shows account ID, principal ARN and region in the context bar, and all fleet data is cleared on every context change.
2. An expired-SSO error produces a "Sign in" action. It runs `aws sso login --profile <p>` as a child process, never parses its output, and after exit code 0 the fleet loads without restarting the app. Cancel kills the child.
3. The fleet lists `mi-` nodes and EC2 nodes, shows unmanaged running EC2 instances as "Not managed", and shows "Unknown" (actions enabled) when `DescribeInstanceInformation` returns AccessDenied.
4. Fleet loading handles more than one page of results (tested with a stubbed paginated response of 1,000 nodes).
5. Opening a session for a Ready node starts the plugin in a PTY, passes the session token by environment variable (not in the process arguments, verified by test), shows an interactive terminal, and creates a registry entry and an audit record.
6. Terminate on a session calls `TerminateSession`, stops the local process, and updates the registry. Closing the terminal tab does the same.
7. Selecting more than 3 nodes, or any node in a production context, requires a confirmation that names the account, region and targets.
8. A tunnel to a node port and a tunnel to a remote host both start. The state is Starting until the plugin's "waiting for connections" line, then Ready. A busy local port is rejected before any AWS call. Port 0 is rejected.
9. A tunnel whose plugin exits early shows Failed with redacted stderr and an audit record with outcome failure.
10. Quitting with sessions or tunnels running lists them and offers stop-all or cancel.
11. Preflight reports missing or too-old AWS CLI (below 2.9.0) and plugin (below 1.2.764.0) with install links, and does not download anything.
12. Seeded canary secrets (access key ID shaped, secret, session token, StartSession token) appear in none of: diagnostic log, audit log, UI state, process arguments, error dialogs.
13. An `AccessDenied` response shows the denied action. Each published IAM policy has been checked, by review against the API reference, to cover exactly the calls its capability makes.
14. CI runs unit, component and contract tests on Windows, macOS and Linux with no AWS credentials and no network calls to AWS. A source scan fails the build on any non-allowlisted AWS endpoint use in tests.
15. Release artifacts are signed, have published checksums, and an SBOM is attached.
16. Spike S1 to S4 in `docs/adr/0001-technology-stack.md` have passed on all three operating systems before feature work starts.

## Sequencing (no dates)

1. Spikes S1 to S4 (stack validation).
2. Core: context, credentials, fleet, fake backend, audit and redaction.
3. Sessions, then Tunnels.
4. Preflight, production marker, IAM policies, packaging.

## Owner decision requested

The boundary excludes Run Command from the MVP. If the owner reads "Runel" as Run Command, the boundary changes and ADR-0003 must be revised.
