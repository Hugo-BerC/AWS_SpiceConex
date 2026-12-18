# User guide

Status: written 2026-12-07 against the code in this repository. No installer has been published (`16-packaging-distribution.md`), and no real AWS account, Session Manager plugin, SSO sign-in or application window has been used to check this guide. Where a step depends on one of those, the text says "not verified". Problems: `20-troubleshooting.md`. Manual checks for the owner: `release/m6-checklist.md` and, for Run Command (section 14), `release/m8-checklist.md`.

Examples use the placeholder account `123456789012` and region `us-east-1`.

## 1. Install

No release has been published. Unsigned installer builds can be produced by the manual `release` workflow or locally (`../release/README.md`). They are development builds, not release candidates. Only the Windows installer has been tried (`16-packaging-distribution.md` section 11, `reviews/m7-windows-smoke.md`). Otherwise build from source (see `../CONTRIBUTING.md`).

Installer files are named `SpiceConex_<version>_<os>_<arch>_UNSIGNED.<ext>` and come with `SHA256SUMS`, two SBOM files and `THIRD_PARTY_NOTICES`. Check them before you run anything: put the files in one folder and run `node scripts/make-checksums.mjs --verify <folder>` from a checkout of this repository, or compare the SHA-256 of the installer with its line in `SHA256SUMS` by hand (`Get-FileHash` on Windows, `shasum -a 256` on macOS, `sha256sum` on Linux). A checksum shows the file is the one that was built. It does not show who built it.

| Platform     | Package                     | How to install                                                                                                                                   | What to expect                                                                                                                                                                  |
| ------------ | --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Windows x64  | `.exe` (NSIS)               | Double-click, or `SpiceConex_..._setup.exe /S` for a silent install. It installs for the current user only and asks for no administrator rights. | An unsigned installer makes SmartScreen show "Windows protected your PC". Choose "More info", then "Run anyway", only after the checksum matched.                               |
| macOS        | `.dmg`                      | Open it and drag SpiceConex to Applications.                                                                                                     | Not tested. An unsigned, un-notarised app is blocked by Gatekeeper on first start. Control-click the app and choose Open, or allow it in System Settings, Privacy and Security. |
| Linux x86_64 | `.deb`, `.rpm`, `.AppImage` | `sudo dpkg -i` or `sudo rpm -i` for the packages (a system install needs root, the app itself does not). `chmod +x` and run for the AppImage.    | Not tested. The app needs the WebKitGTK 4.1 library. Signed builds also ship a `.asc` signature file.                                                                           |

A signed build shows the publisher name on Windows and macOS. Today every build is unsigned and says so in `RELEASE_NOTES_UNSIGNED.txt`.

Requirements on your machine:

| Tool                   | Minimum   | Official instructions                                                                                         |
| ---------------------- | --------- | ------------------------------------------------------------------------------------------------------------- |
| AWS CLI v2             | 2.9.0     | https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html                                 |
| Session Manager plugin | 1.2.764.0 | https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html |

The app never installs or downloads either tool. It only shows these two links. Per-platform steps (Windows, macOS, Linux) collected from the official pages are in `21-preflight-install-guide.md`.

You also need an AWS CLI named profile (IAM Identity Center, role, `credential_process` or static keys already in your AWS CLI files) and the IAM permissions in `../policies/` (`policies/README.md`). The app has no field to type keys and never writes your AWS CLI files.

## 2. Preflight

Open the **Preflight** screen. It runs `aws --version` and the plugin's version command and shows both versions, or "not found".

- Both tools present and at or above the minimum: "Preflight OK. Sessions and tunnels are enabled."
- A tool missing, older than the minimum, or with an unreadable version: a finding appears with the install link and a **Copy link** button. Sessions and tunnels stay disabled until you fix it and press **Check again**.
- The app also warns when the node's SSM Agent is older than 3.0.222.0 for a port-forward tunnel (the check is in `crates/core/src/domain/preflight.rs`; the effect on a real node is not verified).

Settings **AWS CLI path** and **plugin path** exist in `settings.toml` (section 11). The settings screen does not edit them.

## 3. Sign in

1. Choose a profile in the context bar and press **Sign in**. The app runs `aws sso login --profile <name>` as a child process. It does not read the output.
2. Finish the sign-in in your browser. **Cancel sign-in** ends the child.
3. When you select a context (next section) after an expired token, the app shows a "sign in" error. Sign in, then select again.

`device_code = true` in `settings.toml` adds `--use-device-code`. Not verified against a real Identity Center instance.

## 4. Context

The window follows your operating system's light or dark setting (there is no switch in the app). On the left a rail lists **Fleet**, **Sessions** and **Tunnels** at the top and **Preflight** and **Settings** at the bottom. **Sessions** and **Tunnels** show a count when something is running. States (ready, not ready, unknown, starting, failed, ended) appear as a coloured chip with a symbol and the state in words.

The bar at the top is always visible. Row 1 shows profile, account ID (full), region and principal ARN. Row 2 has the switcher. It shows profile, account ID (full), region and principal ARN. Choose a profile, type a region such as `us-east-1`, press **Select context**.

The profile list is the output of `aws configure list-profiles`, sorted alphabetically (case-insensitive) with `default` first. Each entry is the exact name after `profile ` in a `[profile NAME]` header (`[sso-session]` blocks are not profiles). The app does not read the config file itself. The kind (sso, role, process, static, mfa-unsupported) comes from `aws configure get` for each profile. Below the switcher the full name of the chosen profile is shown with its kind and a **Copy name** button. The Profile box is typeable: type any part of a name (case does not matter) and the list narrows as you type. Arrow keys move through it, Enter chooses, Escape closes the list and keeps the previous choice. It is also a plain dropdown: click the box or the chevron at its right to see every profile without typing. The **Region** box works the same way, over a built-in list of commercial AWS Region codes with their names (typing matches the code or the name). When you choose a profile, the Region box switches to that profile's own `region` setting (read with `aws configure get region --profile <name>`), or to `eu-west-1` when the profile has none. You can still change it before **Select context**. The Inventory aggregator region is filled the same way. Switching between profiles never starts a sign-in by itself: profiles with the same SSO start URL share the CLI's sign-in, so **Sign in required** appears only when the CLI reports a missing or expired token. Typing an exact code and leaving the box also chooses it. The backend still validates the code. When the AWS CLI reports a missing or expired IAM Identity Center token (exit code 253 or 255), the app shows **Sign in required** with the CLI's message, in which profile and sso-session names appear in full. Press **Sign in**, then **Select context** again. If the AWS CLI is missing, the list fails with an error instead of falling back to the file.

- The backend resolves credentials with the AWS CLI, then asks AWS who you are (`sts:GetCallerIdentity`). The account and ARN shown come from that answer, not from the profile file.
- Changing the context clears the fleet, the selection and any pending dialog.
- A context matching a **production pattern** shows a red banner with the text "PRODUCTION" and warning marks, and a red edge on the context bar. A context matching a **read-only pattern** shows "READ-ONLY context" and sessions and tunnels are disabled. Colour is never the only signal.
- No pattern is built in. With none set, a compact line at the right of the switcher row (a warning mark and the text "No production or read-only pattern set") says nothing will be marked production. **Settings** opens the patterns and **Dismiss** hides it for good. Patterns are in Settings (section 11).

## 5. Fleet

**Fleet** > **Load fleet** lists Systems Manager managed nodes (EC2 and hybrid `mi-` nodes) joined with EC2 details, plus running EC2 instances that are not managed ("not managed").

- Readiness is one of ready, not ready with a cause, or unknown. Unknown appears when AWS denies `ssm:DescribeInstanceInformation`; a banner names the denied action.
- **Search** filters by ID, name or tag (`key=value`).
- One toolbar row above the table holds **Load fleet**, **Search**, **Open N sessions** and the node count.
- Tick **Select** boxes, then **Open N sessions**.
- Names, tags and errors from AWS are shown as text only.
- For a node that is not Ready, **Why not reachable?** shows which loaded facts are consistent with that (section 16).

**Instance detail.** Click a row (anywhere but its check box) and a details drawer opens to the right of the table. Drag its left edge, or focus the edge and use the arrow keys, to make it wider or narrower; the width is remembered. **Close details** closes it. Below 1100 px the drawer goes under the table. A hybrid `mi-` node shows its basic facts and tags. For an EC2 instance the drawer has nine tabs, each loaded when you first open it, with its own loading, error and access-denied message, and one line per load in the Log panel (Cmd+K or Ctrl+K):

- **Summary**: name, instance ID, state, type, platform, architecture, launch time, availability zone, tenancy, AMI, SSM readiness and agent version, and the tag count.
- **Tags**: a key and value table with a search box. Long values wrap.
- **Metrics**: see section 25.
- **AMI**: image ID, name, description, owner, creation date, platform details and deprecation time. A deprecated image and a deregistered or not visible image are flagged.
- **Storage**: root device, every EBS volume (volume ID, device, size, type, IOPS, throughput, encrypted, KMS key, delete on termination, state) and instance store volumes of the image mapping.
- **Security**: security groups with inbound and outbound rules (rules open to the internet are marked), instance profile (name and ARN, no IAM call is made), key pair, IMDS settings (tokens required or optional, hop limit) and an EBS encryption summary.
- **Network**: VPC, subnet with its CIDR, private and public IPs and DNS, Elastic IPs, network interfaces with their IPs and groups, source/destination check.
- **Monitoring**: detailed monitoring on or off, instance and system status checks, scheduled events.
- **Performance**: see section 17.
- Copy buttons copy IDs. A refused call (for example `ec2:DescribeSecurityGroups`) shows its own message in that tab and the other tabs keep working. Changing the context clears the panel.
- Read-only. Needs `ec2:DescribeInstances`, `DescribeImages`, `DescribeVolumes`, `DescribeSecurityGroups`, `DescribeSubnets`, `DescribeAddresses` and `DescribeInstanceStatus` on your own role.

## Sidebar groups

The group headings of the left rail (Connect, Remote execution, Databases, ...) are buttons. Click, Enter or Space collapses or expands the group, the chevron shows the state, and the choice is saved in the settings file. Any group can be collapsed, also the one of the open screen. A collapsed group that holds the open screen keeps the active marker on its heading and shows the screen name next to it. Opening a screen from another screen (for example **Open AWS-RunPatchBaseline in Commands**) expands its group again. Network, Storage and Containers have one entry per service, each with its own page: Route 53, CloudFront and ACM; EFS, FSx, EBS, S3 and DynamoDB; ECS and EKS.## 6. Sessions

**Open N sessions** starts an interactive shell per selected node. The Sessions screen lists the sessions on the left (node, account and region, state, **Stop**) and shows the selected session's terminal (xterm.js, backed by a pseudo-terminal) on the right, with one tab per session above it. Switching screens and back restarts the terminal view and its earlier output is not shown (backlog B64). The app calls `ssm:StartSession`, passes the response to the plugin through an environment variable, and records the session in a registry. **Stop** ends it (`ssm:TerminateSession`, then the local process; it never stops the EC2 instance) and the session's tab closes once it has ended. Each tab also has an **X** (Close session) that does the same, with no confirmation. On a session that already ended or failed, **X** only removes the tab. The registry and audit entries stay. Closing the app with sessions running lists them and offers **Stop all and quit** or **Cancel**.

- A confirmation is required for more than 3 nodes (button) and for any node in a production context (section 8).
- The session reason field exists in the backend but the window sends none today (`ui/src/App.tsx`).
- Terminal output is untrusted text. It is not parsed or logged.
- A real session against the real plugin has not been run by the project. Tests use fakes and a stub plugin.

## 7. Tunnels

**Tunnels** opens a port-forward through a node.

| Field       | Meaning                                                                          |
| ----------- | -------------------------------------------------------------------------------- |
| Node        | A fleet node                                                                     |
| Mode        | **Port on the node**, or **Remote host behind the node** (needs host name or IP) |
| Remote port | 1 to 65535                                                                       |
| Local port  | 1 to 65535, or empty to pick a free one. Port 0 is refused                       |

- **SSH preset (22)** and **RDP preset (3389)** fill the form (port on the node, free local port). Press **Start tunnel** as usual, with the same production confirmation. When the tunnel is Ready the row shows text to copy: for SSH, type a user name (letters, digits, dot, dash, underscore, up to 32) to get `ssh -p <localPort> <user>@127.0.0.1`; for RDP, `127.0.0.1:<localPort>` and `mstsc /v:127.0.0.1:<localPort>`. The app only shows and copies this text and never starts ssh or mstsc.
- A busy local port is refused before any AWS call.
- State is Starting, then Ready when the plugin reports it is waiting for connections, or Failed with redacted error text. How a real plugin prints that line is not verified (spike S4, `release/spikes-checklist.md`).
- Port forwarding is not logged by Session Manager. The app's audit log records it (section 9).
- **Save favourite** keeps the definition in `favourites.toml` (no credentials). **Start** and **Delete** act on it.
- Same confirmation rules as sessions.

## 8. Production confirmation

For a production context (or more than 3 nodes) the backend builds a dialog. It shows account ID, region, principal ARN, the pattern that marked it production, the operation, ports and targets. You can only confirm or cancel.

- Production: read the account, region and targets, then press **Confirm**. Nothing opens until you press it. Focus starts on **Cancel**, so Enter alone does not confirm. There is no field to type (ADR-0013).
- More than 3 nodes outside production: a button that names the count.
- The production dialog has a red top edge, a PRODUCTION tag and a red **Confirm** button.
- Keyboard: focus moves into the dialog, Tab stays inside, **Escape** cancels and focus returns to the control that opened it. Checked in a simulated browser only (`reviews/m6-accessibility.md`); a real window and a screen reader are not yet checked.

## 9. Demo mode

Start the app with the environment variable `SPICECONEX_DEMO=1`. The real window on Windows renders in demo mode (backlog B60, fixed). The macOS and Linux windows have not been run yet (`docs/release/b60-checklist.md`), so the behaviour below is proven by tests, the browser e2e and one Windows smoke run. The window shows a "DEMO MODE" banner. It uses a synthetic fleet of 1000 nodes, a scripted terminal and fake credentials. No AWS call is made and no process is spawned. Demo settings, favourites and audit records live in a `demo` folder inside the data directory, apart from real ones.

## 10. Audit log

The app writes `audit/audit-<date>-<number>.jsonl` in the data directory (section 12), one JSON record per line, chained by hashes, rotated at 5 MiB.

- It records context selection, sign-in, session and tunnel start and end, and terminate, with account, region, principal, targets, outcome and error kind. It never holds credentials, tokens, terminal data, command text or parameter values.
- For sessions and tunnels the intent is written before the AWS call. If the write fails nothing starts.
- A backend command `verify_audit` checks the chain. The window has no button for it today.
- **Only one SpiceConex runs at a time.** A second launch prints that SpiceConex is already running and exits, because two processes appending to one audit chain would break it.
- **Audit log unavailable.** If the chain is broken at start (for example after two copies ran at once), the app still opens, shows a red banner Audit log unavailable: <reason> that cannot be dismissed, and refuses everything that opens a session or tunnel, runs a command or automation, or writes. Read-only screens keep working. Choose **Archive audit log and start a new one** and confirm: the folder udit in the data directory is renamed to udit.broken-<UTC time> (never deleted), a new chain starts with an `audit_reset` record that names the archived folder and the reason, and everything works again. The data directory is ~/Library/Application Support/SpiceConex (macOS), %LOCALAPPDATA%\SpiceConex (Windows, the same place as section 12) and ~/.local/share/SpiceConex (Linux).
- It is local evidence, not tamper-proof. CloudTrail is the AWS-side record.

## 11. Settings

The **Settings** screen edits production patterns and read-only patterns (one per line, matched against profile name or account ID, `*` is the only wildcard). Save writes `settings.toml` atomically. Other keys are edited in the file by hand:

| Key                                         | Default               | Meaning                                     |
| ------------------------------------------- | --------------------- | ------------------------------------------- |
| `production_patterns`, `read_only_patterns` | empty                 | Markers                                     |
| `device_code`                               | false                 | Use `--use-device-code` at sign-in          |
| `aws_cli_path`, `plugin_path`               | unset (search `PATH`) | Explicit tool paths                         |
| `refresh_minutes`                           | 5                     | Refresh credentials with fewer minutes left |
| `update_notice`                             | false                 | Opt-in notice (no update mechanism exists)  |

Unknown keys make the file invalid: it is renamed `settings.toml.bad` and defaults load.
**Appearance.** Seven skins: Standard, Grid, Grid Glow, **Cyberpunk 2077** (black with acid yellow, cyan and hot red, slashed panels, hazard stripes and scan lines), **NeoTokyo** (night city in electric blue and red with light trails and capsule badges) and the two below, **Matrix** (phosphor green on black with a slow digital rain behind the content and faint scanlines) and **Cyberpunk** (black with a silver grid and a perspective floor grid over the lower half of the window, ice-blue glow on headings, focus and hover, magenta for the active item and the selected row, amber for warnings). In Matrix and Cyberpunk, detail views use the labelled field grid of Grid Glow: labels on the left in a dimmer colour, values on the right, and headings, warnings and errors each in their own colour. The Matrix rain has a near-white head and a trail fading through three greens. The layout is the same in every skin, and the production, demo and read-only cues keep their colours. **Reduce motion** stops the Matrix rain and the animations of Matrix and Cyberpunk. The system setting "reduce motion" does the same. The rain also pauses while the window is hidden. The choice is kept in the app's local storage, like the skin.

## 12. Where files live

Data directory: `%LOCALAPPDATA%\SpiceConex` (Windows), `~/Library/Application Support/SpiceConex` (macOS), `$XDG_DATA_HOME/SpiceConex` or `~/.local/share/SpiceConex` (Linux). Contents: `settings.toml`, `favourites.toml`, `audit/`, `demo/`. A diagnostic log writer exists in `crates/store` but the application does not wire it yet (not verified beyond reading the code).

Windows: the app relies on the default permissions of the per-user directory instead of setting its own (ADR-0011). Details in `20-troubleshooting.md`.

## 13. Uninstall

Windows: use "Apps, Installed apps" in Settings, or run `uninstall.exe` from the install folder (`/S` for a silent removal). macOS: drag SpiceConex from Applications to the Bin. Linux: `sudo apt remove` or `sudo rpm -e` for the packages, or delete the AppImage. Uninstalling removes the program files only. Your settings, favourites and audit log stay in the data directory in section 12, because the audit log is evidence. To remove them too, delete that directory by hand. To remove a source build, delete the build output. The app does not change your AWS CLI files, so nothing there needs cleanup. Sessions still running on AWS end by timeout or from the Session Manager console (what happens to a session after the plugin is killed is not verified).

## 14. Run Command (execute mode)

Run Command runs shell commands as root (Linux) or SYSTEM (Windows) on managed nodes through Systems Manager `SendCommand`. It is the only feature that changes state on a node. Status: implemented and tested against fakes only. No real AWS account, no real window on macOS or Linux and no real nodes were used (owner checklist: `release/m8-checklist.md`). Decision record: `adr/0014-execute-mode-without-typed-confirmation.md`. AWS facts: `aws/m8-run-command.md`.

You need the published policy `policies/run-command-least-privilege.json` (replace `REGION`, `ACCOUNT_ID`, `TAG_KEY`, `TAG_VALUE`). Without it, the first call shows the denied action and the form stays editable. The app does not probe permissions in advance.

**Steps.**

1. Select a context. Open **Commands**. If the fleet is not loaded for this context yet, the screen loads it (the same list as Fleet).
   The node list shows every node of the fleet with name, ID, platform and ping status. A node that cannot be a target stays in the list, disabled, with the reason: not managed by SSM, SSM status unknown (`ssm:DescribeInstanceInformation` was refused), not Online, or Linux only for the connectivity check. A counts line says how many nodes are selectable, and a notice appears when SSM manages none of them. The Log panel (Cmd+K or Ctrl+K) gets one `picker` line per list with its source and counts.
2. The bar shows **Execute mode: OFF**. Press **Turn on for this context**. The bar shows the time left as text (15 minutes, 5 in a production context). Mode is off at every start, after every context change and when the timer ends. It is never saved to a file.
3. In the plan form pick the document (**shell** for Linux or **PowerShell** for Windows), tick 1 to 50 nodes that are Online, and type the commands (1 to 100 lines, 32 KiB at most). Concurrency (default 5, at most 50, at most 10 in production), errors allowed before sending stops (default 0) and delivery timeout (default 600 s) are whole numbers. Percentages and tag targets are not offered. The node table has the columns Name, ID, Platform, SSM status and Tags, a filter (name, ID, platform or tag), a header box that ticks every selectable node the filter shows, and the selected count.
4. Press **Create plan**. The review screen shows account, region, principal, the document with its numeric version and hash, every parameter, the full script, the exact nodes, nodes left out with the reason, the limits and the effect class. Read it. Nothing has run yet. A plan expires after 5 minutes and works once.
5. Press **Execute on N nodes**. This button is the action. There is no typed text and no second dialog, in production or not, for any number of nodes (ADR-0014). Before sending, the app checks the account again and reads the nodes again. If the account or the set of nodes changed, the plan is voided and you create a new one.
6. The run screen polls AWS (first after 3 s, then at most every 15 s) and shows each status exactly as AWS returns it. **Open output** reads one node's output on demand: the first 24,000 characters of stdout and 8,000 of stderr, shown as text. The app keeps no output on disk.
7. **Cancel command** and **Cancel selected nodes** send a cancel request. It is a request: AWS gives no guarantee that the command or process stops. The state shows CANCEL REQUESTED until AWS reports a final state. Cancel still works after execute mode ended. It is refused in a read-only context.
8. **Stop monitoring** (or leaving the screen) only stops the app from polling. The text says the command may still be running. The app never cancels a command by itself, also not when you switch context.

**Unknown outcome.** If the send fails with a network error or timeout, the state is Outcome unknown. The app does not retry, because `SendCommand` has no idempotency token and a retry could run the command twice. Press **Search for command**: the app looks through the recent commands for the plan's marker `spiceconex:<8 hex characters>` in the `Comment`. "Not found" does not prove the command was not sent. There is no resend. Create a new plan if you want to run it again.

**What is recorded.** The audit log (section 10) gets `execute_mode_changed`, `plan_created`, `execute_confirmed` (the Execute press, written before the call), `command_sent`, `cancel_requested` and `execution_finished`. It holds the account, region, node IDs, document and version, parameter names, a SHA-256 of the parameters and the command ID. It holds no script text, no parameter value and no output. AWS CloudTrail records the API request itself. What CloudTrail stores for the request parameters is not verified, so assume the script text can appear there.

**Limits of the safety net.** The only human check between a plan and a command is your reading of the review and one click. Check the PRODUCTION label, the account ID and the node list before you press Execute. Monitor and cancel permissions cannot be limited to your own commands by IAM, so a principal with the policy can read and cancel any command in the account and Region.

**Patch baseline.** Choose **Patch baseline** in "What to run" to run `AWS-RunPatchBaseline`, a Run Command document (Automation does not list it). Operation **Scan** only reports missing patches and is shown as read only. **Install** installs patches and can reboot, and the review says so. **Reboot option** is RebootIfNeeded or NoReboot (default NoReboot). Optional text: install override list and baseline override. Same plan, review and single Execute button, same execute mode and limits. Every picker and review shows the Name tag next to the instance ID, and the target filter finds a node by name or ID.

**Any SSM document.** Choose **Any SSM document** in "What to run" to run any Run Command document the account can see (ADR-0014 amendment 2), for example `AWS-ConfigureAWSPackage` or `AWS-UpdateSSMAgent`. Pick the owner (Amazon, owned by me, shared with me, public, third party or all), then type in **Search documents** to filter the loaded list. The list is read with `ListDocuments` only, one page after the other with a count of what is loaded, and kept for the session per context and owner, so switching owner back or leaving the screen calls AWS again only after **Reload list**. Search runs in the app, not against AWS. Only the document you select is described, once. If AWS throttles the reads, the app retries with backoff (up to 5 attempts per call) and then shows "request throttled" with a **Retry** that continues from the page it stopped at; the documents already loaded stay usable. The Log panel shows each list and describe call with its time. The form is built from its parameters: allowed values become a list, Boolean a true or false list, lists are one item per line, MapList and StringMap are JSON, patterns and required fields are checked as you type. A blank field takes the document default on the node. Nodes whose platform the document does not support are disabled with the reason. The version (default, latest or a number) is resolved to a number when you plan. The review shows the effect class; a document outside the reviewed list is "UNKNOWN effect. Treat as destructive". Same execute mode, review, single Execute button and audit records (parameter names and a SHA-256, never values).

## 15. Connectivity check

The connectivity check answers one question: can a managed Linux node open a TCP connection to a host and port. It runs on the node, so it sees the node's firewall, routes and DNS. It is a preset of Run Command (section 14): the same execute mode, the same review screen, the same single **Execute** button, the same audit records (ADR-0014, ADR-0015). No new AWS permission is needed. The document is `AWS-RunShellScript`, covered by `policies/run-command-least-privilege.json`.

**Steps.**

1. Turn on execute mode (section 14, steps 1 and 2). Open **Commands** and choose **Connectivity check** under **What to run**.
2. Tick 1 to 50 nodes. Only Online Linux nodes can be ticked. A Windows or macOS node, or a node without a platform, is shown disabled with the reason "preset is Linux only".
3. Enter 1 to 20 checks. Each check is a **Host** and a **Port**. A host is a name made of letters, digits, dot, dash and underscore, an IPv4 address or an IPv6 address. A name with non-ASCII letters must be entered in its punycode form (`xn--...`). A port is a whole number from 1 to 65535. Errors are shown next to the field. The limits are those of Run Command.
4. Press **Create plan**. The review shows the preset name and version (`connectivity-linux-v1`), the SHA-256 of the fixed script, the script itself as read-only text, and the rows decoded from the command text that will be sent. The text "Fixed script. It cannot be edited." is shown, because you cannot change it. The review has no confirmation field.
5. Press **Execute on N nodes**. The run screen shows each node's status as AWS returns it. When a node finishes, the results table fills in: one row per check, one column per node, one word per cell.

**Results.** Every cell is one of these words, never only a colour. The table says "reported by the node", because the node reports them.

| Word        | Meaning                                                                                            |
| ----------- | -------------------------------------------------------------------------------------------------- |
| OK          | TCP connect succeeded from the node at that time                                                   |
| TIMEOUT     | No answer within 5 seconds (filtered, dropped or slow)                                             |
| REFUSED     | The target answered with a reset: nothing listening, or a firewall that rejects                    |
| UNREACHABLE | No route, network not reachable, or the name did not resolve (detail `dns`)                        |
| NO_RESULT   | The node reported nothing for this check                                                           |
| UNKNOWN     | The node reported something the app could not classify. The raw output is below the table, as text |

If the node has none of `nc`, `ncat` or bash with `/dev/tcp` (plus `timeout` and `base64`), the column shows "tool missing" and every cell is NO_RESULT. The app does not guess. **Raw output** under the table is collapsed by default and is plain text.

**What the check does not tell you.** It does not say that a service is healthy, secure or allowed. It says what one TCP connect attempt did from that node at that moment. The messages of `nc`, `ncat` and bash were classified from recorded examples, not from a live node, so a message the app does not know is shown as UNKNOWN.

**Privacy.** The hosts and ports are sent to the node as a base64 text. Base64 is an encoding and gives no confidentiality: the hosts and ports can be read in the Systems Manager command history and in CloudTrail request data, and on the node in the agent's files. The app's audit log records only that a connectivity check was planned and run (the preset id `connectivity-linux-v1`, the node IDs, the command ID and a SHA-256 of the parameters). It records no host and no port.

**Cost of a check.** Each check waits at most 5 seconds and checks run one after another on a node, so 20 checks can take up to 100 seconds per node. Raise the delivery timeout only if the command does not start in time.

## 16. Why a node is not reachable

For a node that is not Ready or is Unknown, the Fleet table shows a **Why not reachable?** button in the readiness cell. It opens a list of checks under the row. At 1500 px and wider the same list also appears in the inspector for the focused node. The button is the keyboard path: it reports expanded or collapsed, and works with Enter and Space.

**The result is evidence, not a verdict.** The app reads no new data for this. It uses what the last fleet load returned (`ssm:DescribeInstanceInformation` and `ec2:DescribeInstances`), makes 0 AWS calls when you open the list and writes nothing to the audit log. A finding says that the loaded data is consistent with the node not being reachable. It never names a single cause. The panel states when the fleet was loaded, and ages are measured against that time. **Refresh fleet** reloads the fleet. The panel closes when the fleet reloads or the context changes.

**The 8 checks**, always in this order. A check is absent for a node it does not apply to.

| Check              | What it looks at                                                                                                                                                                              |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ssm_read`         | Whether the managed node list was readable. If `ssm:DescribeInstanceInformation` was denied, readiness is Unknown and connecting stays possible                                               |
| `managed_listing`  | Whether Systems Manager lists the node. A running EC2 instance that it does not list is a Problem                                                                                             |
| `ec2_state`        | The EC2 instance state. Anything other than `running` is a Problem, with the transition reason and launch time when AWS returned them. Not shown for hybrid `mi-` nodes                       |
| `ping`             | The SSM Agent ping status. `ConnectionLost` is a Problem with the last ping time and its age at load time. No threshold is applied. `Inactive` is Unknown, because AWS marks it as deprecated |
| `agent_version`    | The agent version against the tunnel minimums (3.0.222.0 for port forwarding, 3.1.1374.0 for remote-host mode). No minimum is checked for shell sessions                                      |
| `instance_profile` | For a running EC2 instance that is not managed: whether an instance profile is attached. It does not read what the role allows                                                                |
| `hybrid_scope`     | For a `mi-` node: a note that EC2 checks do not apply                                                                                                                                         |
| `start_permission` | Always Unknown: whether your role may start a session on this node is not checked. A denial shows the denied action when you connect                                                          |

**The 4 statuses.** Each has a word and an icon, never colour alone.

| Status  | Meaning                                                                                |
| ------- | -------------------------------------------------------------------------------------- |
| Problem | The loaded data shows a condition that is consistent with the node not being reachable |
| Clear   | Checked, nothing found                                                                 |
| Unknown | Cannot be decided from the loaded data. The reason is shown under the message          |
| Note    | Context only                                                                           |

The headline is one of: the number of findings consistent with the node not being reachable, "The loaded data shows no cause. This does not mean the node is reachable", or "The node reports Ready".

**Not checked by this app**, shown under every diagnosis (7 items): security groups and network ACLs, route tables and NAT, VPC endpoints for ssm, ssmmessages and ec2messages, DNS, contents of the instance profile role, Default Host Management Configuration, and whether the caller may start sessions. None of them is in the data the fleet load returns. A later optional step (backlog B3b) may read some of them.

Documentation links are shown as copyable text. The app does not open them. Instance profile names, transition reasons and agent versions come from AWS, are redacted and cut at 200 characters, and are shown as text only.

Every message code has a row in `20-troubleshooting.md` with the action to take. In demo mode (section 9) eight scenario nodes named `demo-stopped`, `demo-ping-3d`, `demo-no-profile`, `demo-profile`, `demo-agent-old`, `demo-agent-no-remote-host`, `demo-hybrid-lost` and `demo-inactive` show every status. They replace the last eight of the 1,000 demo nodes.

## 17. Disk performance

The left rail is grouped by area: Connect (Fleet, Sessions, Tunnels), Remote execution (Commands), Performance (Disk performance), then Preflight and Settings.

**Disks panel.** In Fleet, select one EC2 instance. A Disks panel lists its EBS volumes: volume ID, device, type, size, IOPS, throughput and state.

- **Create performance dashboard** creates (or replaces) the CloudWatch dashboard `SpiceConex-<instance-id>` in the selected account and region, with read and write IOPS and read and write throughput in MiB/s per volume, and the provisioned IOPS and throughput as a reference line. The console link appears as text with a **Copy link** button. Open it in your browser.
- **Delete dashboard** deletes only that dashboard.
- Both are writes to the account. Each is recorded in the audit log. A read-only context disables them. A production context asks you to confirm once, naming account, region and dashboard.
- Needs `ec2:DescribeVolumes`, `cloudwatch:PutDashboard` and `cloudwatch:DeleteDashboards` on your own role. The app does not check them. A denied call shows the denied action.

**Import CSV.** In the console, open the graph, choose Download .csv, then open Performance > Disk performance and choose the file. The app shows the minimum, average, maximum, P95, P99, the ceiling (maximum plus 10%) and the microbursts above P99 for IOPS and MiB/s, and suggests a volume type, IOPS and throughput. Files up to 5 MiB are read. Headers, separators, timestamps and units are detected. If the headers are not recognised, column 2 is read as IOPS and column 3 as bytes per second, as in the legacy app. In demo mode, **Use sample CSV** loads a synthetic day.

**Performance tab.** The instance detail has no separate dashboard button: open its **Performance** tab, where **Create performance dashboard** writes the dashboard for all the instance's volumes. The widgets follow the legacy tool (IOPS and throughput while the volume is active, 60 s Sum) and add read and write split, queue length and burst balance.

**Performance tab (instance detail).** In the instance detail, the **Performance** tab has three parts.

- **EBS sizing advice (estimate).** Per volume, from 14 days of CloudWatch data (5-minute averages): p99 and maximum IOPS and MiB/s next to the current or baseline values of the volume type, and a suggestion with about 20% headroom: keep, reduce or increase to N IOPS and M MiB/s, or migrate gp2 to gp3 with X IOPS and Y MiB/s. Read-only: the app never changes a volume. Needs cloudwatch:GetMetricData.
- **Disk dashboard.** The panel above lists the volumes and shows a preview of the dashboard before you create it: the name `SpiceConex-<instance-id>`, the title of every widget and a **Copy console link** button. Per volume the dashboard has read and write IOPS (and IOPS while the volume was active), throughput in MiB/s (and while active), queue length with idle time, and the burst balance (gp2, st1, sc1) or the throughput percentage (io1, io2). One more widget searches the CloudWatch agent metric `disk_used_percent` of the instance and stays empty when the agent is not installed. Create and delete are the writes described above.
- **Compute Optimizer.** Finding (Overprovisioned, Underprovisioned, Optimized), finding reasons, current type and utilisation, lookback period, last refresh and up to three options with instance type, performance risk, projected utilisation and estimated monthly savings. The EBS volume recommendations follow. If the account has not opted in to Compute Optimizer, the tab says so. If there is no recommendation yet (a new instance needs about 30 hours), it says that. Read-only. Needs `compute-optimizer:GetEC2InstanceRecommendations` and `GetEBSVolumeRecommendations`.## 18. Databases
  The **Databases** area of the left rail lists the RDS DB instances and Aurora DB clusters of the selected profile and region. Switching context clears the list.

- The table shows identifier, type, engine and version, status, class, Multi-AZ, endpoint and port. Aurora instances appear under their cluster (as members with a Writer or Reader role), not as separate rows. Search matches identifier, engine, status, endpoint, tags and member names. The Engine list filters by engine.
- Select an identifier to open the detail panel: storage type and size, IOPS and throughput where present, writer and reader endpoint, availability zone, VPC, subnet group, security groups, parameter group, backup retention, maintenance window, deletion protection, encryption, public accessibility and tags.
- **Copy endpoint** copies the endpoint host name. **Tunnel to this endpoint** (clusters also offer the reader endpoint) opens the Tunnels screen with mode Remote host behind the node, the host and the port filled in. Choose the node to go through and press Start tunnel. The usual confirmations apply.
- Read-only. Needs `rds:DescribeDBInstances` and `rds:DescribeDBClusters` on your own role. If one is denied, the screen shows which one and still lists the other. In demo mode a few sample databases are shown.

## 19. Storage

The **Storage** area of the left rail has five entries: **EFS** and **FSx** (file systems of the selected profile and region, one page each), **EBS**, **S3** and **DynamoDB**. Switching context clears them.

- The table shows ID, name, service, type (EFS, WINDOWS, LUSTRE, ONTAP or OPENZFS), lifecycle, size, throughput, encryption and creation time. Search matches ID, name, type, lifecycle, DNS name and tags. The Type list filters the table.
- Select an ID to open the detail panel. For EFS it shows performance mode, throughput mode and provisioned throughput, size, encryption, tags, the mount targets (subnet, availability zone, IP address, state) and the access points. For FSx it shows storage capacity and type, throughput capacity, deployment type, DNS name, VPC and subnets, encryption, tags and the properties of the type (for example the Active Directory of Windows File Server, the mount name of Lustre, the management endpoint of ONTAP). ONTAP and OpenZFS also list their volumes, and ONTAP its storage virtual machines.
- **Copy DNS name** copies the file system DNS name.
- **EBS.** Every volume of the region (`ec2:DescribeVolumes`, all pages): ID, Name tag, type, size, IOPS, throughput, state, availability zone, encryption and the attached instances with their Name tags from the fleet (loaded when the page opens). Filters: **Attached**, **Unattached**, **gp2** (with the hint that gp2 can be changed to gp3 in place) and **Problems** (error or impaired state, unattached, gp2, not encrypted), an **Instance** list, and a search that also finds the instance name. The header box ticks every volume that matches the filters, not only the visible rows, and the toolbar shows how many match and how many are selected. **Select attached to instance** ticks the volumes of one instance. **Create performance dashboard** opens a preview with every dashboard it will write (name, volumes, widgets) and nothing is written until you press **Create**. A dashboard holds 20 volumes: a larger selection is split into `SpiceConex-EBS-<instance or filter>-<n>` parts, or choose **One dashboard per instance**. It is the only write of the page: audited per dashboard and refused in a read-only context. Select a volume ID for its detail and Metrics tab.
- **S3.** The buckets of the account (`s3:ListAllMyBuckets`; no object is listed) with their region when AWS returns it. Select a bucket: the app reads, in the bucket's own region, versioning and MFA delete, default encryption, Block Public Access, whether the policy makes the bucket public, Object Lock, lifecycle rule count, replication, access logging and tags. "Not configured" means AWS said so; a refused read is a message. A public policy, Block Public Access not fully on and versioning off are listed as problems. The Metrics tab shows the daily bucket size per storage class and the object count over at least 14 days.
- **DynamoDB.** The tables of the region (`dynamodb:ListTables`, then `DescribeTable` for up to 200): status, items, size, on-demand or provisioned capacity, table class, indexes and deletion protection. The detail adds keys, global and local secondary indexes, stream, encryption, global table replicas, TTL, point-in-time recovery and tags. Deletion protection off and a table or index that is not ACTIVE are problems.
- Read-only. Needs the `Describe*` actions of `elasticfilesystem` and `fsx` on your own role. If a list is denied, the screen says which call and still shows the other service. If a detail call is denied, that part is replaced by a message. In demo mode one example of each type is shown.

## 20. Network (Route 53)

The **Network** area of the left rail has three entries, each with its own page: **Route 53** (hosted zones, Profiles and Resolver), **CloudFront** and **ACM**. Switching context clears them.

- **Hosted zones.** Route 53 is a global service, so zones do not depend on the region of the context. The list shows name, ID, private flag, record count and comment. It shows private zones by default. The Zone type list switches to public or all zones, and Search matches name, ID and comment. Select a zone name to open its detail: associated VPCs (private zones) and the records with name, type, TTL, values, alias target, routing policy (weighted, latency, failover, geolocation, multivalue) and set identifier. Search records by name or value, and filter them by record type.
- **Profiles and Resolver.** These are regional and use the context region. Route 53 Profiles show status, associated VPCs and associated resources (private hosted zones, resolver rules, DNS Firewall rule groups). Resolver rules show domain, rule type (FORWARD, SYSTEM or RECURSIVE), target IPs and ports, resolver endpoint, owner, share status and associated VPCs. Resolver endpoints show direction, status, VPC and IP addresses.
- Read-only. If a call is denied or the service is not available in the region, only that list shows a message and the rest keeps working. In demo mode there are three zones, records of each type, one profile, forward, system and recursive rules and two endpoints.

**CloudFront.** The **CloudFront** page lists the distributions of the account (a global service): ID, domain name, aliases, status, enabled, origins with their type (S3, custom, VPC), viewer protocol policy, price class, WAF web ACL, certificate (ACM ARN or the default), HTTP version and last modified. Select an ID for the detail. Search matches ID, domain, alias and origin. **Problems only** keeps distributions that are disabled or not deployed. Needs `cloudfront:ListDistributions`.
**ACM.** The **ACM** page lists the certificates of the context region with all statuses and key types. **Also show us-east-1** adds the region where CloudFront certificates live. Columns: domain, status, type (Amazon issued, imported, private), key algorithm, in use, expiry with days left, renewal eligibility and status. Certificates that expire within 30 days, or are pending validation or failed, are marked, and **Problems only** keeps them. The detail adds the names (SANs), what uses the certificate and the validation method and status of each domain. Needs `acm:ListCertificates` and `acm:DescribeCertificate`. A denied region shows its own message.## 21. Containers (ECS and EKS)
The **Containers** area of the left rail has an **ECS** entry and an **EKS** entry, each with its own page. It is read-only and uses AWS APIs only: no Kubernetes API, no kubeconfig and no kubectl. Both parts use the region of the context. Switching context clears them.

- **ECS clusters.** The list shows status, active services, running and pending tasks, registered container instances, capacity providers, Container Insights setting and tags. Search matches name, tags and capacity providers. The status list filters the table.
- **ECS services.** Select a cluster name to list its services: status, launch type or capacity provider strategy, desired, running and pending counts and task definition. A service that has fewer running tasks than desired, is not ACTIVE or has a failed deployment is highlighted and its row says why. Tick **Problems only** to show only those. Select a service name for its detail: deployments with rollout state and reason, load balancers and target groups, subnets, security groups, public IP, the latest 10 events and the tasks.
- **Task health.** The service detail shows badges for healthy, unhealthy, unknown, pending and recently stopped tasks, and a table with task ID, last and desired status, health, per-container status, health and exit code, stopped reason, start and stop time, availability zone, private IP and task definition revision. Unhealthy tasks are highlighted and listed as a problem of the service. The service list itself does not load tasks, so unhealthy tasks only show in the detail. ECS keeps stopped tasks for about an hour, so "stopped recently" covers that window. At most 300 tasks per service are read.
- **EKS clusters.** The list shows status, Kubernetes version, platform version, public and private endpoint access, VPC and the number of health issues. Search matches name, version and tags. **Problems only** shows clusters that are not ACTIVE or report health issues. Select a cluster name for the endpoint (text only), subnets, security groups, enabled log types, tags, health issues, node groups (instance types, capacity type, desired, minimum and maximum size, AMI type, release version, health issues), Fargate profiles (selectors, subnets) and add-ons (version, status, health issues).
- If a call is denied, only that list shows a message and the rest keeps working. In demo mode there is a healthy ECS cluster, a degraded service with an unhealthy, a pending and a stopped task and a failed deployment, and an EKS cluster with two node groups, a Fargate profile and two add-ons.

## 22. Inventory (AWS Config aggregator)

The **Inventory** area lists the resources that AWS Config has recorded across accounts, through a configuration aggregator and Config advanced query. It is read-only.

- **Its own account.** The aggregator lives in the AWS Config delegated administrator account (or whichever account you created the aggregator in), which is usually not the account of the context bar. Inventory therefore has its own **Aggregator profile** and **Aggregator region**, and its own header with profile, account ID, region, principal ARN and the number of AWS calls. Press **Use account**. The main context bar is not changed, and changing the main context does not clear Inventory. Changing the Inventory account clears everything below it.
- **Finding the delegated admin profile.** In the management account, the AWS Config console page **Aggregators**, or `aws organizations list-delegated-administrators --service-principal config.amazonaws.com` run by an administrator, names the delegated administrator account. Pick the profile whose account ID matches (the Inventory header shows the account after **Use account**) and the region where the aggregator was created. If the list of aggregators is empty, the profile or the region is not the aggregator's.
- **Steps.** The step strip shows where you are: Aggregator account, Aggregator, Resource type, Account (optional). Each box is typeable like the Profile box. The **Aggregator** list shows each aggregator with its source (organization or a number of accounts) and regions. **Resource type** lists only the types the aggregator has discovered, with their counts. **Account** and **Resource region** list the accounts and regions that have that type, with counts; leave them on **All** for everything. **Row limit** caps how many rows are kept (default 5000, 100 to 20000). Press **Run query**.
- **Results.** The query that ran is shown under **Query** (read-only; the app builds it, you cannot type SQL). Rows load 100 at a time; **Load more** fetches the next page until the row limit. The count line says how many are loaded and how many Config discovered. Search filters the loaded rows, a column header sorts (again to reverse, a third time to clear). **Columns** adds configuration fields (for example `instanceType` or `state.name`), taken from the loaded rows; adding or removing a column makes no AWS call. **Copy CSV** and **Download CSV** export the rows as shown. Every **Run query** and global search opens its result in a new tab above the table, titled with the resource type or search text, the account (last four digits) and region, and the row count. Each tab keeps its own search, chips, columns, sort, scroll, loaded pages and open configuration item, and the CSV buttons act on the shown tab. Up to 10 tabs stay open; an eleventh closes the oldest with a notice. Close a tab with its X, a middle-click, or Cmd/Ctrl+W. Changing the aggregator account or the aggregator closes all tabs.
- **Configuration item.** Select a row (click, or Enter on a focused row; arrow keys move between rows) to open its configuration item: tabs for Metadata, Tags, Configuration, Supplementary, Relationships and Raw. Nodes expand and collapse one by one or with **Expand all** and **Collapse all**; search highlights matching keys and values. **Copy JSON** and **Download JSON** export it. If Config refuses the item (denied, not discovered, too large), the panel says why and shows the data from the query instead.
- Errors appear at the step that made the call (for example "aggregator not found" or a denied action) and the earlier steps keep working. In demo mode there are two aggregators, six resource types and 330 EC2 instances in three accounts.

## 23. Automation (runbooks)

The **Automation** screen in the **Remote execution** area runs SSM Automation runbooks with the same execute-mode controls as Run Command. Status: implemented and tested against fakes only. Decision record: `adr/0018-automation-runbooks.md`.

**Steps.**

1. Select a context. Open **Automation**. The execute-mode bar is the same switch as on **Commands**: off at start and after every context change, 15 minutes (5 in production), refused in a read-only context.
2. **Runbooks** lists Automation documents. Choose **Owner**: Owned by me, Amazon, Shared with me, Public, Third party or All. Shared with me sends the `Owner` filter `Private` (AWS has no `Shared` value) and leaves out your own documents. Every page is read, and the count line says how many runbooks were loaded. **Search by name (AWS)** searches all pages; **Filter loaded list** narrows what is loaded as you type. The Log panel shows the filters sent and the AWS error code of a failed list.
   AWS-RunPatchBaseline is a Run Command document, not a runbook. When the search or filter contains `patch`, a notice says so and **Open AWS-RunPatchBaseline in Commands** opens Commands with the patch baseline form. The Automation patch runbooks (for example AWS-PatchInstanceWithRollback and AWS-PatchAsgInstance) are listed under Amazon.
3. Select a runbook. The form shows owner, version, schema, platforms, the description and one input per parameter, built from the document: a list for allowed values, true or false for Boolean, a whole number for Integer, a text area with one item per line for StringList, a JSON text area for MapList (array of objects) and StringMap (object). Instance ID parameters have a fleet picker that lists every instance with its platform and SSM state (a runbook may act on an instance SSM does not manage); the fleet is loaded when the screen opens. Each input shows the type, description, default and allowed pattern, and an error as you type. Leave a field blank to use the document default.
4. **AutomationAssumeRole** comes first when the runbook declares it. That is the role the runbook steps assume. When it is empty, the form says the steps run with your own permissions (the principal of the context bar).
5. **Version**: default, latest or a number. Press **Plan runbook**. The backend resolves the version to a number and checks every value again.
6. The review shows account, region, principal, runbook name, owner, numeric version and hash, Mode Auto, the role, every parameter value in full (defaults marked "applied by AWS"), the effect text and the client token. The plan expires after 5 minutes and works once. **Execute runbook** is the action: no dialog, no typed text.
7. The execution screen reads AWS after 3 s, then at most every 15 s: status exactly as AWS returns it, start and end, who started it, the failure message, the execution outputs and the step timeline (name, action, status, times, failure message, outputs). **Stop monitoring** only stops the polling: the execution may still be running. **Cancel execution** sends `StopAutomationExecution` (Cancel). It is a request with no guarantee; the screen shows **Cancel requested** until AWS reports a final status.
8. **Recent executions** lists the executions of this account and Region with filters for status, runbook name prefix and **Problems only** (Failed, TimedOut, Cancelled, CompletedWithFailure, Rejected). A child execution shows **child of** its parent; both open in the execution screen.

**Network errors.** If the start fails with a network error, the app repeats it once with the same client token, so AWS does not start a second execution. If the repeat also fails, the outcome is unknown: open **Recent executions** to check. Nothing else is repeated.

**Not offered.** Interactive mode, rate control (`Targets`, `MaxConcurrency`, `MaxErrors`), other accounts and Regions (`TargetLocations`), and approval or change-calendar runbooks as a separate flow. A runbook reaches instances only through its own parameters.

**What is recorded.** The audit log gets `plan_created`, `execute_confirmed` (before the call), `command_sent` with the execution ID, `cancel_requested` and `execution_finished` with the final status. It holds the runbook name and numeric version, parameter names and a SHA-256 of the values, never the values, outputs or failure text. CloudTrail records the request with its parameters.

**Errors.** A denied or failed call shows its message in the panel that made it (list, form, review, execution or recent executions); the rest keeps working. In demo mode there are four runbooks (one with `AutomationAssumeRole` and an instance ID, one with allowed values), a successful execution, a failed one with a failed step, a child execution and one in progress that advances as it is read.

## 24. Create config file (AWS CLI profiles for every account)

**Create config file** in the context bar, next to **Sign in**, writes one AWS CLI profile per account of your AWS Organization, ready for `aws sso login --profile <name>`. Decision record: `adr/0019-create-config-file.md`.

**Steps.**

1. Press **Create config file**. Fill in the role name (the IAM Identity Center permission set, for example `AWSAdministratorAccess`), the SSO start URL (`https://<name>.awsapps.com/start`), the default region and the SSO region (the Region of IAM Identity Center); both dropdowns start on `eu-west-1`. Then the Organizations account ID (the management account or a delegated administrator account, 12 digits) and the profile name for that account, which is its account name in Organizations.
2. Press **Sign in and list accounts**. The app writes the profile of the Organizations account if it is missing or different (after a backup, see below), runs `aws sso login --profile <it>` and your browser opens. Approve there. Then the app lists the accounts with `organizations:ListAccounts`. **Cancel sign-in** stops the CLI. The app lists your accounts using the Organizations account profile; you sign in to it with SSO in the browser. No access keys are typed or stored by SpiceConex.
3. The preview lists one profile per account, named exactly as the account is named in Organizations (spaces become `-`; when two accounts share a name, the second gets `-<account id>`). Each row is marked **+ new**, **~ update** (with the keys that change), **= unchanged**, **! conflict** (a profile with that name uses `sso_session` or belongs to another account; it is never written) or **- skipped** (the account is not active, for example SUSPENDED; tick **Include accounts that are not active** to add them). The target file is shown. New and changed rows are ticked; untick what you do not want.
4. Press **Write N profiles**. Each profile gets `sso_start_url`, `sso_region`, `sso_account_id`, `sso_role_name`, `region` and `output = json` (the inline form, no `[sso-session]` section). The profile list refreshes when it is done.

**Backup and restore.** Before any write the app copies the config file to `<config>.spiceconex-backup-<UTC timestamp>`, for example `~/.aws/config.spiceconex-backup-20261215T093000Z`, and shows the path. To undo, close the app and copy the backup over the config file (macOS and Linux: `cp ~/.aws/config.spiceconex-backup-<timestamp> ~/.aws/config`; Windows: `copy %USERPROFILE%\.aws\config.spiceconex-backup-<timestamp> %USERPROFILE%\.aws\config`). If there was no config file, no backup is made.

**What it changes.** Only the selected profiles, and only through `aws configure set <key> <value> --profile <name>`. The app does not edit the file itself, never deletes a profile and does not touch profiles you did not select. It writes the file the AWS CLI uses (`AWS_CONFIG_FILE` when set, else `~/.aws/config`). Each key is one CLI call, so a large organization takes a moment. The audit log gets `config_written` with the profile names, the count, the backup path and the start URL host.

**When listing is denied.** If the role in the Organizations account cannot list accounts, the dialog says so: use the management account or a delegated administrator account. Or tick **Enter the accounts by hand** and paste one account per line, the 12-digit ID then the name (`111111111111 shared-services`). That makes no AWS call.

**Demo mode** lists six synthetic accounts (one suspended) and writes to a file in the temporary directory, never to your AWS config.
**History.** Commands has two tabs, **Run** and **History**. History lists the Run Command commands of the account and Region from `ListCommands`, newest first, one page per call (**Load more** reads the next): time, document, status, targets, success, failed and timed-out counts, origin and comment. Filters: document name, status, date range (UTC days) and origin. "Started from SpiceConex" keeps the commands whose comment carries the marker `spiceconex:<plan id>`; AWS does not say who sent a command, so the Requester column shows SpiceConex or Other from that marker. Patch baseline and connectivity runs are labelled. Press a document name to open the command: its parameters (as AWS returns them, secure strings masked by AWS) and its nodes from `ListCommandInvocations`. **Show output** reads one node with `GetCommandInvocation`: status, details, response code, stdout (first 24,000 characters) and stderr (first 8,000), with a notice when the API cut them. For `AWS-RunPatchBaseline` a patch summary (installed, missing, failed, reboot) is shown when the output prints those counts. **Run again** fills the Run tab with the same document, parameters and nodes; you plan, review and execute there as usual, nothing is sent from the history. A run of this session has **Open this command in History** on its monitor. History only reads.

## 26. Drill-down screens

ECS, EKS, Databases, EFS, FSx, EBS, S3, DynamoDB, Route 53 hosted zones, CloudFront, ACM, Inventory and the Commands history show one level at a time across the full width. Press a resource to enter it: the list is replaced by its detail. The header row has **Back**, **Refresh** and a breadcrumb (for example Clusters › prod-apps › payments). Back, Esc (outside a text field) and a breadcrumb segment return to the level above with its search, filters, sort and scroll position as you left them. Refresh reads the level on screen again. Filters belong to the list level only, and each level scrolls in its own area. The Fleet details drawer is unchanged.

## 25. Metrics

Resource details have a **Metrics** tab next to **Details** (the instance detail has it as its last tab). It reads CloudWatch with one `GetMetricData` call per tab and range and changes nothing.

- **Range.** 1 h, 6 h (default), 24 h or 7 d, with one point per 1, 5, 5 or 30 minutes. S3 storage metrics are daily, so S3 always shows at least 14 days. **Refresh** reads again.
- **Charts.** A grid of cards, one per metric, with the title and unit, a line and area chart (minimum and maximum on the y axis, three gridlines, start, middle and end times in UTC, a hover value), and a compact row with the latest value, minimum, maximum and average per series. A gap in the data breaks the line and a lone point is a dot. Values are shown in their unit (percent, bytes, ms, IOPS, count). A grey placeholder shows while loading. A metric that has several series (for example one per DynamoDB operation or S3 storage class) shows up to four lines. Metrics that only exist in some cases are hidden when AWS has no data for them: replica lag on a primary, CloudWatch agent memory and disk on an instance without the agent, burst balance on gp3.
- **Open in CloudWatch.** The console URL that searches the resource's metrics is shown as text with a copy button. Open it in your browser.
- **What is charted.** EC2: CPU, network in and out, status check failed, EBS read and write ops, CloudWatch agent `mem_used_percent` and `disk_used_percent`. RDS and Aurora: CPU, connections, freeable memory, free storage, read and write IOPS and latency, replica lag. EFS: percent IO limit, burst credit balance, client connections, metered IO bytes. FSx: data read and write bytes, free storage capacity. ECS service: CPU and memory utilisation. CloudFront (read in us-east-1): requests, 4xx and 5xx error rate, bytes downloaded. ACM: days to expiry. EBS volume: read and write ops and bytes, queue length, idle time, burst balance. DynamoDB: consumed read and write capacity, read and write throttle events, throttled requests, successful request latency and system errors per operation, and user errors for the whole region. S3: bucket size per storage class and number of objects. EKS and Route 53 health checks have no Metrics tab: EKS needs Container Insights, and the app does not list health checks.
- **Errors.** A refused `cloudwatch:GetMetricData` or a range without data is a message in the tab only. In demo mode every chart has a synthetic series.

## 27. Beta changes (0.1.0-beta.1)

- **Tunnels.** Ready means the plugin printed "waiting for connections". Press Test connection (TCP) or Test HTTP on a running tunnel. **Open in browser** on a Ready tunnel opens `http://localhost:<local port>/` in your default browser; the app builds that address itself from the tunnel, so it never opens another host or https. For `nc` use two arguments: `nc -vz localhost 8081` (`localhost:8081` is a URL form for curl). Connection refused after a successful test means nothing listens on the remote port of the node. The last plugin lines are in the Detail column and in the log (Cmd/Ctrl+K). A stopped tunnel leaves the table. A failed one stays until you press X.
- **Inventory.** The Global search box searches name, resource ID, ARN, IP address and tag value across all resource types of the aggregator (2 to 64 letters, digits, space and `. : / - _ @ =`). Chips filter the result by type. Rows show the name, else the Name tag, else the resource ID. ID and ARN buttons copy.
- **Sessions.** The chevron at the edge of the session list, or Cmd+B (macOS) / Ctrl+B (Windows and Linux, outside the terminal), collapses the list to a rail of state dots. The choice is kept.
- **Terminal keys.** The terminal behaves like a native one: every key reaches the remote shell while the terminal has focus (Ctrl+A/E/K/U/W/Y/R/S/L/C/D/Z/\, Ctrl+arrows, Home/End, PageUp/PageDown, Tab, Esc, Option or Alt+B/F/D/Backspace/.). The terminal is resized to its window, to the session list collapse and to the font load, and the remote shell gets the same size, so long lines wrap correctly. Pasting uses bracketed paste.

  | Action                         | macOS | Windows and Linux, terminal focused | Windows and Linux, elsewhere |
  | ------------------------------ | ----- | ----------------------------------- | ---------------------------- |
  | Show or hide the Log panel     | Cmd+K | Ctrl+Shift+K                        | Ctrl+K                       |
  | Collapse the session list      | Cmd+B | Ctrl+Shift+B                        | Ctrl+B                       |
  | Close the active Inventory tab | Cmd+W | Ctrl+Shift+W                        | Ctrl+W                       |
  | Show or hide Help              | Cmd+/ | Ctrl+Shift+/                        | Ctrl+/                       |
  | Copy the selection             | Cmd+C | Ctrl+Shift+C                        | Ctrl+C                       |
  | Paste                          | Cmd+V | Ctrl+Shift+V                        | Ctrl+V                       |

  On macOS, Ctrl+K, Ctrl+B and Ctrl+W go to the shell and only Cmd shortcuts belong to the app. Ctrl+C always sends an interrupt (SIGINT) to the remote shell. Option acts as Meta, so Option+B and Option+F move by word. Cmd+R reloads nothing (reload is disabled), and Ctrl+R is reverse search in the shell.

- **Databases.** RDS, Aurora (engines `aurora*`) and DynamoDB are separate entries. Storage no longer has DynamoDB.
- **Notices.** The X on a notice hides it until its text changes or the app restarts. Help > Show dismissed notices brings them back. PRODUCTION, DEMO MODE and execute mode cannot be dismissed.
- **Principal.** Hover the account value in the context bar, or open Help > Diagnostics.
- **Known limitations.** Unsigned installers (macOS: `xattr -d com.apple.quarantine`). Linux untested.
