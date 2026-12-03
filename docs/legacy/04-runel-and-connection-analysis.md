# Runel and instance-connection analysis

## 1. Runel: what the evidence says

**The word "Runel" does not exist in the legacy project.** Searched: every tracked file in the working tree (text, case-insensitive, including UTF-16), all 12 remote branches and 4 tags via `git grep -i` and `git log -i -G`, commit messages, and file names. Zero hits. Module, class, function, document, branch and tag names were also checked against the list in `02-functional-inventory.md`. No module has that name.

The task brief says not to infer behaviour from the name, so nothing can be derived for a feature called Runel. What the repository does offer is the closest match by spelling and by the author's language:

- `ssm_spiceconex_legacy.py` lines 689 and 732 use the Spanish word **"tunel"** (tunnel) for the port-forwarding feature. The project is bilingual (release notes in Spanish, CSV headers in both languages). "Runel" differs from "Tunel" by one letter, adjacent on a keyboard (R and T).
- The English UI calls the same feature **Tunneling** (`class Tunneling` in `pyside6_poc/main.py`, sidebar entry, `ARCHITECTURE.md` "Tunneling" section, README feature table).

**Working interpretation (to be confirmed by the owner, not blocking):** Runel = the Tunneling module, SSM port forwarding. The rest of this document specifies Tunneling as derived from source. If Runel meant something else (for example Run Command, or a feature that exists only on another machine or unpublished branch), section 2 must be replaced and the requirements in section 4 for it are void. Run Command is analysed in `01-assessment.md` and `02-functional-inventory.md` (M3), and Connectivity is M5, so those readings are already covered by the verdicts. The other two mandatory-adjacent readings give the same product outcome, because the rebuild keeps all three (connection, tunneling, Run Command).

## 2. Tunneling (working interpretation of Runel): actual behaviour

Flow, from `Tunneling` in `pyside6_poc/main.py`:
1. The page has no fleet of its own. It subscribes to `PowerCon.instancesChanged` and lists instances where `session_action_eligible` is true: `session_ready`, or SSM status unknown because the caller lacks `ssm:DescribeInstanceInformation` (`models/instance.py`).
2. The user selects one target, types a local port and a remote port.
3. `validate_port` accepts only digits in 0 to 65535 (`services/ssm_commands.py`). Port 0 passes validation. Port 1 to 1023 on the local side normally needs privileges and is not checked.
4. `build_port_forward_command` produces `aws ssm start-session --target <id> --profile <p> --region <r> --document-name AWS-StartPortForwardingSession --parameters portNumber=<remote>,localPortNumber=<local>`. The executable is quoted with POSIX `shlex.quote` or a PowerShell literal depending on the OS. The parameter string is a single quoted token.
5. `terminal.platform.open_command` starts the user's terminal emulator and runs that string, titled `<name>-tunnel`. The terminal window **is** the tunnel: closing it ends the tunnel. The app holds no handle on the process, so it cannot list, health-check or stop tunnels, and it cannot tell that the local port was busy.
6. Status text becomes "TUNNEL OPENED" as soon as the process is spawned, not when the plugin reports "Waiting for connections...". A failure inside the terminal is invisible to the app.

Tests: `tests/test_ssm_commands.py` (argument round-trip, Windows literal handling) and `tests/test_terminal_commands.py` (per-platform launch strings).

### Limitations (observed in source)
| # | Limitation | Evidence |
|---|---|---|
| T1 | Only forwards to a port on the instance itself. Cannot reach an RDS, cache or internal host through the instance. | only `AWS-StartPortForwardingSession` |
| T2 | No tunnel registry, status or stop. | no handle kept in `open_tunnel` |
| T3 | Success is reported at spawn time. | `self.status.setText("TUNNEL OPENED")` right after `open_command` |
| T4 | Local port is typed by hand, not checked for use, port 0 accepted. | `validate_port` |
| T5 | One target per tunnel, no saved or named tunnels. | page layout |
| T6 | Needs a graphical terminal emulator, impossible headless. | `terminal/platform.py` |
| T7 | Depends on `aws` CLI and the Session Manager plugin being on PATH. The app calls `"aws"` literally and does not verify the plugin. | `build_port_forward_command("aws", ...)` in `PowerCon`/`Tunneling` |
| T8 | Not logged in an audit record. | no audit module |

### AWS facts (current documentation)
- Port forwarding needs SSM Agent 2.3.672.0 or later on the node (session start doc) and the Session Manager plugin locally. The prerequisites page lists a stricter minimum of 3.0.222.0 for port forwarding or SSH, so the rebuild should require the stricter figure.
- `portNumber` defaults to 80 if omitted. `localPortNumber` is the local listening port.
- `AWS-StartPortForwardingSessionToRemoteHost` (agent 3.1.1374.0 or later) forwards to a host and port reachable from the node, and the remote host need not be managed. Parameters: `host`, `portNumber`, `localPortNumber`.
- Session Manager logging is not available for port forwarding or SSH sessions because the payload is encrypted inside the tunnel. Auditing must therefore come from CloudTrail (`StartSession`) and the app's own audit log.
- The three endpoints `ssm`, `ssmmessages`, `ec2messages` must be reachable on 443 from the node.

## 3. Instance connection: how it works today

1. **Credentials**: the user selects an AWS CLI profile. boto3 resolves credentials through the normal chain, including IAM Identity Center via `sso-session` (`aws/session.py`, `aws/profiles.py`). Region is typed or chosen.
2. **Validation**: `sts:GetCallerIdentity` (`aws/identity.py`). If the session is expired, `run_with_sso` runs `aws sso login` once and retries (`aws/operations.py`, `aws/sso.py`).
3. **Fleet**: `ec2:DescribeInstances` (all states) plus `ssm:DescribeInstanceInformation`, joined by instance ID. Name comes from the `Name` tag (`aws/ec2.py`, `models/instance.py`).
4. **Readiness**: `session_ready` is running + managed + `PingStatus` Online. If SSM inventory is denied, the state is "unknown" and actions stay available.
5. **Connect**: for each selected instance the app builds `aws ssm start-session --target ID --profile P --region R` and launches it in a native terminal (Windows Terminal or PowerShell, Terminal.app, WSL via `wt.exe`, gnome-terminal, kgx, konsole, xfce4-terminal, xterm). The CLI and plugin open the WebSocket to Session Manager. The app is not in the data path.
6. **Not covered**: SSH-over-SSM, `mi-` hybrid nodes, tag or group selection, session history or termination, session documents (custom shell profile, KMS, logging preferences are account-level), port forwarding to remote hosts, IAM or instance-profile diagnostics when an instance is not ready.

### Why an instance is not ready (the actual user pain)
The legacy app shows "NOT MANAGED" or "CONNECTION LOST" and stops. Per the Session Manager prerequisites the causes are: missing instance profile permissions (for example `AmazonSSMManagedInstanceCore`), SSM Agent absent or too old, no outbound 443 to the three endpoints or VPC interface endpoints, wrong region, Windows Server 2016 Nano, or the caller lacking `ssm:StartSession`. A diagnostic hint list is the useful improvement. A full automated troubleshooter is not.

## 4. Requirements for the rebuild

### Instance connection (mandatory)
C1. Context bar always shows profile, account ID (full, copyable), and region. Every action reads context from one object. Switching context cancels or detaches pending work and clears selections.
C2. Authentication uses the AWS SDK credential chain and CLI profiles. For expired IAM Identity Center sessions, start `aws sso login --profile X` as a child process (CLI opens the browser, device-code option available). No stdout scraping. No access-key paste dialogs. Never persist credentials.
C3. Fleet = SSM managed nodes (`DescribeInstanceInformation`, includes `mi-`) left-joined with EC2 data (`DescribeInstances`, `Name` tag, state, private IP). Unmanaged EC2 instances are shown with a reason hint. Pagination, bounded retries, one region per query, and optional multi-region fan-out with a visible cost-free read count.
C4. Readiness is a tri-state: Ready, Not ready (with cause), Unknown (permission denied). Do not hide instances because SSM inventory is denied.
C5. Selection by explicit IDs and by tag filter. Resource-group targeting is a later addition.
C6. Interactive session launcher spawns the CLI with an argument vector, not a shell string, where the platform allows it, and a terminal wrapper only for display. Maintain a session registry (process handle, start time, target, context) so the user can see and close sessions. Confirm when opening more than 3 sessions at once.
C7. SSH over Session Manager (`ProxyCommand` with `AWS-StartSSHSession`) as an optional mode that writes nothing to `~/.ssh/config` unless asked.
C8. Preflight check at startup and before first connect: `aws` CLI version, `session-manager-plugin` present, with links. Do not download or install automatically.
C9. Production safety: read-only by default (inspection and connect). Run Command and anything that changes state is behind an explicit "execution mode" toggle that is visibly on, per context, and times out. Users can tag a context as production by name or account ID pattern (user configuration, not hard-coded).
C10. Audit log: append-only local file with time, context (account, region, principal ARN), action, targets, command ID or session ID, outcome. Separate from the diagnostic log. Redact secrets in both.
C11. IAM: publish a minimal policy per capability (read fleet, start session, port forward, run command). Display the denied action when a call fails with AccessDenied.

### Tunneling (working interpretation of Runel)
R1. Document support: `AWS-StartPortForwardingSession` and `AWS-StartPortForwardingSessionToRemoteHost` (host, remote port, local port).
R2. Local port: user value or automatic free port. Detect a busy port before starting.
R3. Tunnel registry: running state from the plugin output ("Waiting for connections"), start time, target, ports, stop button, stop on exit. Report failure with the CLI stderr (redacted).
R4. Named favourites per context stored in the user's config directory, without credentials.
R5. Explicit note that port-forward sessions are not logged by Session Manager; the app audit log records the start and stop.
R6. Agent version check: warn below 3.0.222.0 for port forwarding, 3.1.1374.0 for remote-host mode.
R7. Remote-host mode needs the host reachable from the node. Offer an optional "test from the node" step that reuses the Connectivity preset (M5), not a new mechanism.

### Run Command and Connectivity (adjacent, because Runel is unresolved)
E1. Targets: instance IDs (cap 50 per API) or tag `Targets` (up to 5 keys per API), with a resolved-target preview before sending.
E2. Single `SendCommand` per operation. Never retry an ambiguous send. On credential expiry, refresh and keep the command ID (this legacy behaviour is correct and must be kept).
E3. Poll with `ListCommandInvocations` for the command, not one call per target. Back off.
E4. Distinguish local tracking timeout from remote timeout. Never auto-cancel.
E5. Enable CloudWatch or S3 output for long output because the API returns only the first 24,000 stdout and 8,000 stderr characters.
E6. Document selection from discovered SSM documents with parameters from the document schema. `AWS-RunShellScript` and `AWS-RunPowerShellScript` presets. Detect OS from `PlatformType`.
E7. Connectivity preset: TCP only first, rows validated, data passed to the node as a single encoded parameter and decoded by a fixed script, result lines parsed back, statuses OK, TIMEOUT, REFUSED, UNREACHABLE, KO, NO_RESULT, UNKNOWN. Requires `nc` or `ncat` or `bash /dev/tcp`, reported when missing. Treat the result as evidence of the path from that OS, not as a statement about AWS configuration.

### Non-functional
N1. No pandas or numpy. Standard library CSV parser.
N2. No runtime download of code or assets. No self-update from git.
N3. Test with mocked SDK (botocore Stubber) plus contract tests against botocore service models. No AWS calls in CI. Optional manual integration suite against a sandbox account with documented, minimal permissions.
N4. Quote and escape every value that reaches a shell, a terminal or a script, with tests per platform. Prefer argv.

## 5. Open items for the owner
1. Confirm that "Runel" means the Tunneling (tunel) module, or point to the file where it lives. The term is absent from all 12 remote branches and 4 tags of the clone provided.
2. Confirm that real-key-shaped and account-ID-shaped strings flagged in `00-hygiene-scan.md` are synthetic.

## Sources
- Start a session (CLI, SSH, port forwarding, remote host, agent versions): https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html
- Session Manager prerequisites (agent versions, endpoints, plugin, `ssm-user`): https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-prerequisites.html
- `SendCommand`: https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_SendCommand.html
- `GetCommandInvocation`: https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_GetCommandInvocation.html
- `InstanceInformation`: https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_InstanceInformation.html
- AWS CLI IAM Identity Center sign-in: https://docs.aws.amazon.com/cli/latest/userguide/cli-configure-sso.html
- Not verified against current docs: `ListCommandInvocations` behaviour and `AWS-StartSSHSession` ProxyCommand syntax; check when implementing.
