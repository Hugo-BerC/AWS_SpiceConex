# Troubleshooting

Status: written 2026-12-07 from the code in this repository. Nothing here was reproduced against a real AWS account, plugin or application window. Messages are quoted from the source. Guide: `19-user-guide.md`.

## Preflight findings

The Preflight screen shows one of three findings per tool (AWS CLI, Session Manager plugin). Sessions and tunnels stay disabled until none remain. Fix, then press **Check again**.

| Message | Cause | Action |
|---|---|---|
| "AWS CLI was not found" | `aws` is not on `PATH` and `aws_cli_path` is unset | Install AWS CLI v2: https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html . Open a new terminal to confirm `aws --version`, or set `aws_cli_path` in `settings.toml` |
| "AWS CLI X is older than 2.9.0" | `aws configure export-credentials` needs 2.9.0 or later | Upgrade from the same page |
| "Session Manager plugin was not found" | Plugin missing or not on `PATH` | Install: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html , or set `plugin_path` |
| "Session Manager plugin X is older than 1.2.764.0" | Version below the minimum | Upgrade from the same page |
| "The ... version could not be read" | Tool output did not contain a version number | Run the tool's version command in a terminal. Check that the configured path points to the real program |

The app shows links only. It downloads and installs nothing. Per-platform install steps: `21-preflight-install-guide.md`. An open attempt of an action while preflight fails returns "Preflight failed: ..." before any AWS call or audit record.

## Sign in fails: "uses sso-session ..., which is not defined in your AWS config file"
Symptom: **Select context** or **Sign in** fails, no browser window opens, and the CLI message is `The specified sso-session does not exist: "<name>"`. The profile has a line `sso_session = <name>`, but the config file has no `[sso-session <name>]` section. The app passes the exact profile name to `aws configure export-credentials --profile <name>` and `aws sso login --profile <name>` and forwards `AWS_CONFIG_FILE` from its own environment unchanged. It never writes the AWS config file. Names of the form `spiceconex-<hex>` were written by the legacy SSM-SpiceConex tool's profile setup, which created one `[sso-session spiceconex-<hex>]` section for its generated profiles. If that section was later removed or the profiles were copied to another file, the CLI fails this way for every one of them, in a terminal too. Fix: run `aws configure sso-session` and give it the same name, or `aws configure sso --profile <name>`, or point the profile's `sso_session` line at an existing section. Then sign in again.

## No profiles listed
Symptom: the profile list in the context bar is empty, or a profile you expect is missing. A line under the context bar names the config file the app read, how many profiles it found and each section it skipped with the reason. It shows no values from the file.

| Line under the context bar | Cause | Action |
|---|---|---|
| "No AWS config file was found at <path>" | The app looked at `AWS_CONFIG_FILE` if set, else `<home>/.aws/config`, and nothing is there. A Finder or Dock launch does not see variables set in `.zshrc` | Check the path shown. Put the profiles there, or start the app from a terminal that has `AWS_CONFIG_FILE` |
| "The AWS config file at <path> exists but could not be read" | Permission error, a symlink into a location the OS protects, or a directory in place of the file | Fix the permission or link. On macOS, allow the app access if the file is in a protected folder |
| "The app cannot tell where your AWS config file is" | Neither `AWS_CONFIG_FILE` nor the home directory variable is set for the app | Start the app from a terminal, or set `AWS_CONFIG_FILE` |
| "No profiles found in <path>. The file was read but has no [default] or [profile name] section" | The file has other sections only, or the headers are not in the CLI form | Check the skipped list below the line. Headers must be `[default]` or `[profile name]` |
| A skipped section named "[sso-session x]" | Expected. It holds shared sign-in settings. The profile that uses it (`sso_session = x`) is listed | None |

The parser accepts LF, CRLF and CR line ends, a UTF-8 byte order mark, tabs or extra spaces inside a header, and a comment after a header. Both IAM Identity Center forms are recognised: `sso_session = x` with an `[sso-session x]` section, and the legacy inline form (`sso_start_url`, `sso_region`, `sso_account_id`, `sso_role_name`). The app never reads `~/.aws/credentials`. A profile defined only there (a bare `[name]` header) is not listed, although `aws configure list-profiles` shows it. If such a profile is in the config file by mistake it is reported as skipped (unknown section). To fix it, add a `[profile name]` section to the config file (it can be empty or hold only `region`).

Check what the AWS CLI itself sees on the Mac, in a terminal. None of these commands call AWS or print values from the file:

```sh
echo "$HOME"; echo "${AWS_CONFIG_FILE:-not set}"
ls -ld "${AWS_CONFIG_FILE:-$HOME/.aws/config}"
grep -nE '^[[:space:]]*\[' "${AWS_CONFIG_FILE:-$HOME/.aws/config}"
head -c 3 "${AWS_CONFIG_FILE:-$HOME/.aws/config}" | xxd
aws configure list-profiles
```

`grep` prints the section headers only. `xxd` shows the first three bytes: `ef bb bf` is a byte order mark (accepted since this fix). If `aws configure list-profiles` lists names the app does not, send the `grep` output (headers only) with the line the app shows. Causes that only the owner's Mac can confirm: which of these applies to the real file (launch method, `AWS_CONFIG_FILE`, symlink or protected folder, header form). The tests cover each case with synthetic files on every platform, not on the real file.
## SSO session expired

Symptom: selecting a context returns a "sign in" error. Press **Sign in** for the profile, finish the browser step, select the context again. If the browser cannot open, set `device_code = true` in `settings.toml`. If sign-in keeps failing, run `aws sso login --profile <name>` in a terminal to see the CLI's own message (the app does not parse that output). Profiles that need an MFA prompt are not supported.

## AccessDenied and the denied action

When AWS refuses a call, the error panel shows "Access denied by AWS", the action (for example `ssm:StartSession`) and, when AWS names one, the resource. Both are redacted text from AWS's message.

- Fleet: a denied `ssm:DescribeInstanceInformation` or `ec2:DescribeInstances` degrades the list (readiness "unknown", or no EC2 details) and shows a banner with the action.
- Sessions and tunnels: ask your administrator to allow the action, or use a profile that has it.
- The minimal policies are in `../policies/` (`mvp-least-privilege.json` and per-capability files). They are reviewed against the AWS references but not yet tested in a real account (`release/m5-checklist.md`).
- Tag-scoped policies: the node must carry the tag key and value the policy names.

## Local port busy

"Port busy" means the local port was in use before the app called AWS. Pick another port, or leave the field empty to get a free one. Port 0 is refused. Ports below 1024 may need elevated rights on your OS; the app never asks for elevation. A port free at check time can still be taken before the plugin binds. The tunnel then shows Failed with the plugin's redacted error text.

## Tunnel stays Starting or fails

A tunnel is Ready when the plugin prints that it is waiting for connections. The app gives up after 30 seconds and ends the session. The exact plugin text and behaviour with a real plugin are not verified (spike S4). Check that the node is ready in the fleet, that its SSM Agent supports port forwarding (3.0.222.0 or later is the minimum the app checks), and that the remote host and port are reachable from the node.

## Plugin missing or old

Same as the two plugin rows in Preflight findings. If the plugin is installed but not found, run `session-manager-plugin --version` in a terminal. On Windows and macOS the install location may not be on `PATH` for GUI programs; set `plugin_path` in `settings.toml` to the full path.

## Settings file rejected

`settings.toml` with an unknown key or invalid TOML is renamed `settings.toml.bad`, and defaults load. Copy values back by hand from the `.bad` file. An unsupported `schema_version` is reported as a store error.

## Windows: file permissions (ADR-0011)

On Unix the app creates owner-only directories and files. On Windows it cannot set an access list (the `store` crate forbids unsafe code and no dependency was added). It writes under `%LOCALAPPDATA%\SpiceConex`, whose default permissions allow only your account, SYSTEM and Administrators, and files inherit them. The app shows a warning when the data directory is outside your user profile, because inherited permissions may then include other users. This check is by path prefix and advisory.

To verify: `icacls "%LOCALAPPDATA%\SpiceConex"` and look at the listed principals. The owner records the result in `release/m4-checklist.md`. Another local Administrator or SYSTEM can read the files; the audit file holds account IDs, ARNs and host names but no credentials. See `adr/0011-windows-owner-only-acl.md`.

## Run Command: execute mode is off or the form is disabled
Execute mode is off at every start, after every context change and after 15 minutes (5 in production). Press **Turn on for this context** again. In a read-only context (a pattern in `settings.toml`) the button, planning, Execute and Cancel are refused. Change the pattern or pick another context.

## Run Command: AccessDenied on the plan or on Execute
The plan screen names the denied action, for example `ssm:DescribeDocument` or `ssm:SendCommand`, and the form stays editable. Compare it with `policies/run-command-least-privilege.json`. `SendCommand` needs the node, the node tag condition and the document ARN in separate statements. Whether the account segment of an AWS-owned document ARN is empty in the request is not verified (`aws/m8-run-command.md` section 11). If that is your error, report it in the owner checklist run.

## Run Command: plan refused or voided
- "Targets changed": a node went offline, was removed or changed platform between plan and Execute. Create a new plan and read the new node list.
- "Context invalidated": the account behind the profile is not the account of the context. Select the context again.
- "Plan expired" or "not found": a plan lasts 5 minutes and works once. Create a new one.
- Nodes shown disabled in the form are not Online, not managed, or the platform does not match the document. The reason is in the row.

## Run Command: outcome unknown, not visible yet, monitoring stopped
- Outcome unknown: use **Search for command**. A "not found" result does not prove the command was not sent. Check the Systems Manager console for the `spiceconex:` marker before you create a new plan.
- Not visible yet: AWS can take a few seconds to show an invocation. After 30 s the app reports an error.
- Monitoring stopped: the app stopped polling. The command can still be running. The text never says "timed out" for this case. Open the run again from the list while the app is running, or check the console.
- A cancel shows "Cancel not confirmed": the request failed. The state is unchanged and monitoring goes on. A confirmed cancel is still only a request.
## Connectivity check: tool missing
The node column says "tool missing" and every cell is NO_RESULT. The script found none of `nc`, `ncat` or bash with `/dev/tcp` (which also needs `timeout`), or `base64` is missing. Install `nc` (OpenBSD netcat or nmap `ncat`) and `base64` on the node, or use a node that has them. The app does not install anything and does not guess a result. Also check that the node runs Linux: other platforms are excluded from the plan.
## Connectivity check: UNKNOWN
The node reported a line the app did not recognise, or the script's own check refused a row (detail `bad_row`). Open **Raw output** for the node and read the message. The text is classified from a short list of known messages of `nc`, `ncat` and bash. A message that is not on the list is shown as UNKNOWN with the exit status as detail (`x1`, `x3`). Report the message in the owner checklist (`release/m8-checklist.md`, "Connectivity preset: real node tools") so it can be added in a new script version.
## Connectivity check: NO_RESULT
The node reported nothing for that check. Common causes: the node column says "tool missing"; the invocation did not finish (the status shows Failed, TimedOut, Delayed or DeliveryTimedOut, shown as AWS returns it); the output was cut at 24,000 characters; the node is still running (wait for the run to finish). The rows that the node did report before it stopped are still shown.
## Connectivity check: TIMEOUT or REFUSED and the node firewall
TIMEOUT means no answer within 5 seconds: a security group, network ACL or host firewall drops the packets, the route is missing, or the target is slow. REFUSED means the target answered with a reset: the host is reachable but nothing listens on that port, or a firewall rejects instead of dropping. UNREACHABLE means no route or a name that did not resolve. The check runs from the node, so also look at the node's own firewall (`iptables`, `nftables`, `firewalld`), its route table and its DNS. The labels are a best effort from the message of the tool, and the app never claims more than the label.## Why not reachable? messages
The **Why not reachable?** panel (`19-user-guide.md` section 16) uses a fixed list of sentences. Each has a code, shown here. The panel is evidence from the last fleet load, not a verdict, and it makes no AWS call. A `Problem` says the loaded data is consistent with the node not being reachable. Reload the fleet after you change something, because the panel does not refresh itself. Documentation links in the panel are copyable text.

### Problems
| Code | Message | Action |
|---|---|---|
| `ManagedProblem` | The instance is running but Systems Manager does not list it | Check the three node prerequisites: an instance profile that allows Systems Manager (or Default Host Management Configuration), the SSM Agent installed and running, and outbound HTTPS (443) to the `ssm`, `ssmmessages` and `ec2messages` endpoints. Prerequisites: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-prerequisites.html . Then load the fleet again |
| `Ec2Problem` | The instance is not in the running state | Read the instance state and the transition reason in the evidence. Start the instance if that is intended, then load the fleet again. A stopped instance can still be listed by Systems Manager for a while |
| `PingProblem` | The SSM Agent has lost its connection (`ConnectionLost`) | Check that the instance is running and that the SSM Agent service is running. Check outbound HTTPS to the three endpoints. The app applies no time threshold: read the last ping time and its age. Troubleshooting: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-troubleshooting.html |
| `AgentProblemBoth` | The SSM Agent is older than the minimum for port forwarding and remote-host tunnels | Update the SSM Agent to 3.1.1374.0 or later. Agent guide: https://docs.aws.amazon.com/systems-manager/latest/userguide/ssm-agent.html . Shell sessions are not covered by this check |
| `AgentProblemRemoteHost` | The SSM Agent is older than the minimum for remote-host tunnels | Update the SSM Agent to 3.1.1374.0 or later to tunnel to a remote host. Tunnels to a port on the node are not affected |
| `ProfileProblem` | No instance profile is attached to this instance | Attach an instance profile that allows Systems Manager, or enable Default Host Management Configuration (the app did not check it and it may already supply access). Guide: https://docs.aws.amazon.com/systems-manager/latest/userguide/setup-instance-permissions.html |

### Unknown, Note and Clear
| Code | Message | What it means |
|---|---|---|
| `SsmReadUnknown` | Readiness is not known. `ssm:DescribeInstanceInformation` was denied | Your role lacks that action. Ask for it (see `policies/mvp-least-privilege.json`). Connecting stays possible |
| `SsmReadUnknownWhy` | The app could not read the managed node list | Reason line of the finding above |
| `SsmReadClear` | The Systems Manager node list was read | Nothing to do |
| `ManagedUnknown` | The app cannot tell whether Systems Manager lists this node | The list was not read. Fix `SsmReadUnknown` first |
| `ManagedUnknownWhy` | The managed node list was not read | Reason line of the finding above |
| `ManagedClear` | Systems Manager lists this node | Nothing to do |
| `Ec2Unknown` | No instance state is available for this node | `ec2:DescribeInstances` was denied or did not return the instance. Ask for the action or load the fleet again |
| `Ec2UnknownWhy` | `ec2:DescribeInstances` was denied or did not return this instance | Reason line of the finding above |
| `Ec2Clear` | The instance state is running | Nothing to do |
| `PingUnknown` | The SSM Agent ping status is `Inactive`, which gives no detail | AWS marks the status as deprecated. Look at the other findings |
| `PingUnknownWhy` | AWS marks this status as deprecated and no longer used | Reason line of the finding above |
| `PingClear` | The SSM Agent reports Online | Nothing to do |
| `AgentUnknown` | The SSM Agent version could not be checked | AWS returned no version or one the app cannot read. Check the version on the node |
| `AgentUnknownWhy` | No agent version was returned, or it could not be read as a version number | Reason line of the finding above |
| `AgentClear` | The SSM Agent version meets the tunnel minimums | Covers tunnels only. No minimum is checked for shell sessions |
| `ProfileUnknownAttached` | An instance profile is attached | The app does not read IAM, so it cannot say whether the role allows Systems Manager. Check the role in the AWS console |
| `ProfileUnknownAttachedWhy` | Whether it grants Systems Manager access cannot be determined | Reason line of the finding above |
| `ProfileUnknownNoData` | No instance profile data is available for this instance | The EC2 details or the readiness are not known. Fix `SsmReadUnknown` or `Ec2Unknown` first |
| `ProfileUnknownNoDataWhy` | The instance profile cannot be judged | Reason line of the finding above |
| `HybridNote` | EC2 checks do not apply to hybrid nodes | A `mi-` node has no instance state and no instance profile. The activation and the on-premises network are not visible to the app |
| `StartPermissionUnknown` | Not checked. A denial shows the denied action when you connect | Your role may still lack `ssm:StartSession` on this node. See "AccessDenied and the denied action" above |
| `StartPermissionUnknownWhy` | The app does not read IAM or simulate permissions | Reason line of the finding above |

### Headlines
| Code | Message | What it means |
|---|---|---|
| `HeadlineProblems` | Findings consistent with the node not being reachable were found in the loaded data | Work through the `Problem` rows above, top to bottom |
| `HeadlineNothing` | The loaded data shows no cause. This does not mean the node is reachable | The cause is in something the app does not read. See the next table |
| `HeadlineReady` | The node reports Ready | The node was Ready when the fleet loaded |

### Not checked by this app
These seven items appear under every diagnosis. None is in the data the fleet load returns, so the app says nothing about them.

| Code | Item | Where to look |
|---|---|---|
| `NotCheckedSecurityGroups` | security groups and network ACLs | Outbound 443 must be allowed from the node. Check in the VPC console |
| `NotCheckedRoutes` | route tables and NAT | The node needs a route to the three endpoints, through a NAT gateway, an internet gateway or VPC endpoints |
| `NotCheckedEndpoints` | VPC endpoints for ssm, ssmmessages and ec2messages | Needed in a VPC without internet access. Check in the VPC console |
| `NotCheckedDns` | DNS | The node must resolve the endpoint names. With VPC endpoints, private DNS must be enabled |
| `NotCheckedRole` | contents of the instance profile role | The role must allow Systems Manager, for example through the `AmazonSSMManagedInstanceCore` policy |
| `NotCheckedDhmc` | Default Host Management Configuration | A Systems Manager setting that can supply access without an instance profile. Check in the Systems Manager console |
| `NotCheckedStartPermission` | whether the caller may start sessions | Shown as a denied action when you connect |


## Still stuck

Check the audit log (`19-user-guide.md` section 10) for the outcome and error kind. Do not paste credentials, tokens or real account IDs into an issue. Use `123456789012`-style values.
