
# Functional scope

Status: proposed, 2026-12-03. Release tags: **MVP** (see `07-mvp.md`), **Next** (first releases after MVP, `08-backlog.md`), **Removed** (no successor). Requirement IDs C, R, E refer to `docs/legacy/04-runel-and-connection-analysis.md`.

## 1. Scope map

| ID | Capability | Release | Legacy | Notes |
|---|---|---|---|---|
| F1 | Context: profile, region, account, principal | MVP | X1, X2, X3 | Always visible. One context object. |
| F2 | Sign-in with IAM Identity Center | MVP | X4 (replaced) | App starts `aws sso login`, CLI handles the browser. No output scraping. |
| F3 | Fleet view (SSM managed nodes joined with EC2) | MVP | M1 (improved) | Includes hybrid `mi-` nodes and unmanaged EC2 instances with a reason hint. |
| F4 | Interactive sessions in embedded terminals | MVP | M1 (improved) | Session registry, terminate, reason text. |
| F5 | Tunnels (port forwarding), the Runel interpretation | MVP | M2 (improved) | To the node or to a remote host. Registry, state, stop, favourites. |
| F6 | Preflight: AWS CLI, Session Manager plugin, agent versions | MVP | X10 (replaced) | Detect and guide. No download or install. |
| F7 | Audit log (local, append-only) | MVP | X6 (improved) | Separate from the diagnostic log. |
| F8 | Production marker and confirmation | MVP | new (C9) | User-defined patterns. |
| F9 | Published IAM policies per capability, denied action shown | MVP | new (C11) | Documentation plus error mapping. |
| F10 | Demo mode (fake AWS backend) | MVP | X11 | Tests and screenshots. |
| F11 | Run Command with explicit execute mode | Next (v0.2), first after MVP, scheduled as roadmap M8 | M3 (improved) | First state-changing feature. |
| F12 | Connectivity preset on Run Command | Next (v0.3) | M5 (improved) | "Can this host reach X:port". |
| F13 | "Why is this node not reachable" diagnostics | Done (backlog B3, 2026-12-10) | new | Read-only checks over data the fleet load already holds. No new AWS call. Network-side checks are backlog B3b. |
| F14 | Multi-region and multi-profile fleet | Next | M1, M11 | After single-context is solid. |
| F15 | SSH over SSM helper, RDP tunnel preset | Backlog | new (C7) | Evaluate. |
| F16 | Signed auto-update | Backlog | X9 (replaced) | MVP only offers an opt-in "new version available" notice. |
| F17 | VPC Flow Logs | **Removed** | M6 | ADR-0002. |
| F18 | Performance (CSV and dashboard) | **Removed** | M4 | CloudWatch does it. |
| F19 | Certificates, Route 53, CloudFront | **Removed** | M7, M8, M9 | Console views. |
| F20 | Architecture diagrams, DR dashboard | **Removed** | M10, M12 | Native tools. |
| F21 | Global inventory | Deferred | M11 | Re-evaluate after F14. |
| F22 | Key-paste profile bootstrap, git self-update, installers, Dune theme, Tkinter app | **Removed** | X5, X9, X10, X12 | Security or rights reasons. |

## 2. MVP functional requirements

### F1 Context
- The app lists profiles from the AWS shared config and credentials files (respecting `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`).
- The user selects a profile and a region. Region is validated against the pattern `^[a-z]{2}(-[a-z]+)+-[0-9]$` and defaults to the profile's region.
- On selection, the app calls `sts:GetCallerIdentity` and shows the full account ID (copyable), the principal ARN and the region.
- Switching context clears the fleet and selections and cancels in-flight reads. Already running sessions and tunnels keep running and keep their own context badge.
- Credentials are resolved by the AWS CLI (ADR-0004), held in memory, refreshed before expiry, never persisted.
- Environment-variable credentials without a named profile are not supported in MVP.

### F2 Sign-in
- When credential resolution fails because an SSO session is missing or expired, the UI shows "Sign in" for that profile. The app runs `aws sso login --profile <p>` as a child process, shows "Waiting for sign-in in your browser", supports cancel, and re-resolves on exit code 0.
- A setting selects `--use-device-code` for machines without a local browser.
- Profiles that require an interactive MFA code (`mfa_serial`) are shown as unsupported with an explanation (backlog).

### F3 Fleet
- Source of truth: `ssm:DescribeInstanceInformation` (all pages), which includes `ResourceType` `EC2Instance` and `ManagedInstance`. EC2 details (`Name` tag, state, private IP, tags) come from `ec2:DescribeInstances`, left-joined by instance ID in batches. Running EC2 instances not present in the SSM result are listed as "Not managed" with a short cause checklist (F13 automates it as "Why not reachable?", user guide section 16).
- Readiness is tri-state: **Ready** (managed, `PingStatus` Online), **Not ready** (with cause: ConnectionLost, stopped instance, not managed), **Unknown** (SSM read denied). Unknown rows keep actions enabled.
- Columns: name, ID, platform, private IP, state, ping status, last ping, agent version, tags (chosen keys).
- Search by name, ID, IP, tag value. Tag filter by key and value. Sorting. No auto-refresh faster than the user's manual refresh and a 60 s optional timer.
- Reads are paginated, retried with bounded backoff (standard SDK retry, max 3 attempts), and show a visible API call count for the refresh.

### F4 Sessions
- Connect to one or several selected Ready or Unknown nodes. Confirmation when more than 3 are selected, or when the context is marked production.
- Each session is an embedded terminal tab backed by a pseudo-terminal running the Session Manager plugin (ADR-0005). Optional "reason" text (max 256 characters, matches the `StartSession` limit) is sent with the request.
- Registry entry: session ID, target, context, start time, state (starting, active, ended, failed), exit reason. Terminate calls `ssm:TerminateSession` and then stops the local process.
- "Copy equivalent CLI command" for each session. There is no external-terminal launcher.
- Failures show the redacted error and, for `AccessDenied`, the denied action (F9).

### F5 Tunnels (Runel interpretation)
- Modes: `AWS-StartPortForwardingSession` (to a port on the node) and `AWS-StartPortForwardingSessionToRemoteHost` (host, remote port, local port).
- Local port: user value (1 to 65535) or "pick a free port". The app checks that the port is free on `127.0.0.1` before starting and rejects port 0. Ports below 1024 produce a warning about privileges.
- A tunnel is shown **Ready** only when the plugin reports it is waiting for connections. Before that it is Starting. If the plugin exits first it is Failed with the redacted stderr.
- Tunnel definitions can be saved as named favourites per profile and region (config directory, no credentials). Running tunnels appear in the registry with Stop. On app exit, running tunnels and sessions are listed and the user chooses to stop them or cancel the exit.
- UI note: port-forward and SSH sessions are not logged by Session Manager. The audit log records start and stop.
- Agent version warnings: below 3.0.222.0 for port forwarding, below 3.1.1374.0 for remote host mode.

### F6 Preflight
- At startup and before the first connect: `aws --version` (require 2.9.0 or later, because `aws configure export-credentials` was added in 2.9.0) and `session-manager-plugin --version` (require 1.2.764.0 or later, the minimum AWS states). Show install links. Do not download or run installers.
- Result is cached for the process lifetime and refreshed on demand.

### F7 Audit and logging
- Audit log: JSON Lines, one record per action, append-only, in the user data directory, with time, context (account, region, profile, principal ARN), action, target, session ID, local port, outcome. No command content, no tokens.
- Diagnostic log: separate, leveled, redacted, size-rotated.
- Both logs pass through one redaction function with seeded-canary tests.

### F8 Production marker
- The user configures patterns on profile name or account ID. A match shows a persistent coloured banner and requires a confirmation dialog listing context and target before a session or tunnel starts.

### F9 IAM and errors
- The repo publishes minimal IAM policy documents per capability: read fleet, start session (shell), port forward, terminate own sessions.
- On `AccessDenied`, show the AWS-supplied message with the denied action and resource, redacted of secrets.

### F10 Demo mode
- A fake AWS backend implements the same internal ports as the real one, with synthetic data using documentation-reserved ranges only (RFC 5737 and 2001:db8::/32 addresses, `123456789012`-style placeholder accounts that are clearly fake).

## 3. Non-functional scope

| Area | Requirement |
|---|---|
| Security | Credentials only in the privileged backend process. The UI layer gets no credential, no session token. Session tokens passed to the plugin by environment variable, never on the command line. Process arguments built as argument vectors, never shell strings. |
| Privilege model | The UI layer can call only a fixed list of backend commands. |
| Platforms | Windows 10 and 11, macOS (current and previous major), Linux x64 with a common desktop. ARM64 for macOS and Linux if the CI can build it. |
| Performance targets | Fleet of 500 nodes listed in 5 s on a normal connection. UI stays responsive during reads. Terminal throughput adequate for `tail -f` of a busy log. |
| Resources | Targets to measure in the stack spike (installer size, idle memory). |
| Reliability | No data loss on crash: the audit file is appended with flush per record. A crash leaves child processes terminated (the plugin ends when its PTY closes). |
| Accessibility | Keyboard navigable lists and dialogs. Colour is never the only status signal. |
| Privacy | No telemetry. Optional update notice is opt-in, off by default. |
| Licensing | MIT. Only dependencies with MIT-compatible licences. No bundled AWS icons or third-party artwork without a documented licence. |
| Testing | No AWS calls in CI. Unit tests with the fake backend and recorded SDK responses. Contract test for the plugin launch protocol. |

## 4. Explicitly out of scope for the product (not just MVP)

- Re-implementing console pages for services other than SSM and EC2 as needed for connection.
- Flow log analytics, certificate, DNS or CDN views, architecture diagrams, DR reports, performance sizing.
- Storing or pasting access keys, writing credentials files.
- Telemetry and runtime code download.
