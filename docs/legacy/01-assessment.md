# Legacy application assessment

Subject: `SSM-SpiceConex-tool` v1.0.0 (commit `ac64220`), read-only. Paths are relative to the legacy repo root. Evidence was gathered by reading source, docs, CI files and git history. Nothing was executed, and no AWS call was made. AWS facts are checked against official documentation (see [Sources](#sources)).

## 1. What it is

A single-user PySide6 (Qt) desktop app that wraps the AWS CLI, boto3 and the Session Manager plugin. Ten UI pages sit behind one AWS profile and region selector: Terminal, Tunneling, Command, Performance, Connectivity, Flow Logs, Certificates, Route 53, CloudFront, Architecture (plus a Home page, and SRE pages GlobalInventory and DR Dashboard that live in `pyside6_poc/global_inventory.py` and `pyside6_poc/dr_dashboard.py`). `README.md` calls it an "AWS operations cockpit"; the only things that are operations in the strict sense are Terminal, Tunneling, Command and Connectivity. The rest are read-only reporting tools.

Size: about 12.8k lines of non-test Python, 32 test files, 265 tests (`RELEASE_NOTES.md`, `tests/`). `pyside6_poc/main.py` alone is 3,252 lines and 211 KB, so many lines hold several statements separated by `;`.

## 2. Source and architecture

- Layout (`pyproject.toml`): `app/` (config, updater, install), `aws/` (session, auth, SSO, profiles), `models/`, `services/` (AWS logic, no Qt), `terminal/` (terminal launching), `utils/`, `pyside6_poc/` (all UI).
- The shipped UI package is still named `pyside6_poc` ("proof of concept") and is declared as the console script target (`spiceconex = "pyside6_poc.main:main"`). `ARCHITECTURE.md` calls the migration "gradual", states that `main.py` "still exports the moved page/helper names for compatibility" and keeps the previous Tkinter app (`ssm_spiceconex_legacy.py`, 81 KB) in the repo "as a migration reference". Both are dead weight.
- Services are separable from Qt and mostly pure functions over boto3. That is the one good structural decision and the part worth re-specifying.
- Each page reaches into a sibling page's widgets (for example `CommandPage` reads `source.fleet.selected_instances()` and `source.commands.profile.currentText()` in `pyside6_poc/main.py`). Page state is shared through widget references, not through a model. This is why the context-invalidation machinery in `pyside6_poc/tasks.py` (`AwsContext` revision counter) had to be built.
- Async model: one `QThread` plus `Worker` per page task, with a revision check so a stale result is dropped (`pyside6_poc/tasks.py`). The window refuses to close while any thread runs (`MainWindow.closeEvent`). Sound idea, heavy implementation.
- Configuration: `app/config.py` hard-codes `DEFAULT_REGION = "eu-west-1"`, `AWS_REGIONS = ("eu-west-1", "eu-south-2", "eu-central-1")` for the region drop-down (editable), and the update repository. These reflect one organisation's footprint, not a general tool.

## 3. AWS integrations

| Area | API / tool | Evidence |
|---|---|---|
| Identity | `sts:GetCallerIdentity` | `aws/identity.py` |
| Instance list | `ec2:DescribeInstances`, `ssm:DescribeInstanceInformation` (paginated) | `aws/ec2.py` |
| Interactive session | `aws ssm start-session` (CLI + Session Manager plugin) | `services/ssm_commands.py`, `terminal/platform.py` |
| Port forward | `aws ssm start-session --document-name AWS-StartPortForwardingSession` | `services/ssm_commands.py` |
| Run Command | `ssm:SendCommand`, `ssm:GetCommandInvocation` | `services/ssm.py` |
| Connectivity probe | Run Command with a generated shell script using `nc` | `services/connectivity.py` |
| EBS / dashboards | `ec2:DescribeVolumes`, `cloudwatch:GetDashboard`, `cloudwatch:PutDashboard` | `services/ebs.py` |
| Flow Logs | `ec2:DescribeFlowLogs/NetworkInterfaces/Subnets/Vpcs`, `logs:StartQuery/GetQueryResults`, S3 `ListObjectsV2/GetObject` | `services/flow_logs.py` |
| Certificates | ACM, ELBv2 | `services/certificates.py` |
| DNS / CDN | Route 53, CloudFront | `services/route53.py`, `services/cloudfront.py` |
| Architecture graph | EC2, ELBv2, RDS, Lambda, API Gateway v1/v2, Auto Scaling, EFS, ECS, EKS, ElastiCache, DynamoDB, FSx, S3, Route 53, VPC endpoints | `services/discovery/engine.py` |
| Multi-account inventory | AWS Config aggregator (`Select/BatchGetAggregateResourceConfig`, ...), `organizations:ListAccounts` | `services/global_inventory.py` |
| DR dashboard | CloudWatch `GetMetricData`, `PutDashboard` | `services/dr_dashboard.py` |
| SSO profile bootstrap | `sts`, `organizations:ListAccounts` using pasted access keys | `aws/profile_setup.py` |

What is missing, given the product goal: Session Manager to a remote host (`AWS-StartPortForwardingSessionToRemoteHost`), SSH over Session Manager, targeting by tag or resource group, SSM document discovery, Automation, session/command history, Organizations hierarchy, and any non-EC2 managed node (`mi-` IDs from hybrid activations). The instance list is built from EC2 only (`aws/ec2.py`), so hybrid nodes never appear.

## 4. Authentication

- Uses the standard AWS credential chain through a named profile (`aws/session.py: boto3.Session(profile_name=...)`). Profiles are discovered by parsing `~/.aws/config` and `~/.aws/credentials` and by running `aws configure list-profiles` (`aws/profiles.py`). Good: no credential store of its own.
- On an auth error, `aws/operations.py: run_with_sso` runs `aws sso login` once, clears state and retries. `aws/auth.py: is_session_unavailable` decides what counts as an auth failure, partly by **substring matching of exception text** ("expired token", "access denied", ...). That is fragile and locale/version dependent.
- `aws/sso.py` (11 KB) scrapes `aws sso login --no-browser` stdout with regexes to find the authorization URL and the user code, then opens a browser itself on Linux/macOS. It exists because the CLI output format changed across versions (the code comments mention CLI 2.33). The CLI already opens the browser by default and supports `--use-device-code`; the AWS docs state PKCE is the default from CLI 2.22.0 and must be opened on the same device. Parsing CLI output is brittle and was a recurring bug source (git log: "repair SSO login", "delegate Windows SSO browser launch to AWS CLI").
- `aws/profile_setup.py` (**"Configure profiles"**) asks the user to paste an access key ID, secret and optional session token into a dialog, calls `organizations:ListAccounts`, and writes one SSO profile per account into `~/.aws/config`. It is documented as memory-only and never writes the credentials file. Still a poor design: it normalises pasting long-lived secrets into a GUI form, and the same result is available with `aws configure sso` or IAM Identity Center's own profile export. Candidate for removal.
- No assume-role UI, no MFA prompt, no multi-account switch other than choosing another profile. The "account" is implicit in the profile and is not displayed prominently before an action runs (the Run Command confirmation does show profile, region and targets).

## 5. IAM requirements

The legacy repo documents only the Config aggregator permissions (`README.md`, GlobalInventory section). It never lists what the other pages need. From the code, a user needs at least:

- Terminal: `ec2:DescribeInstances`, `ssm:DescribeInstanceInformation` (optional; the code tolerates denial, `aws/ec2.py`), `ssm:StartSession` on the instance and on the session documents, `sts:GetCallerIdentity` is not an IAM-controlled action.
- Tunneling: `ssm:StartSession` on the port-forward document.
- Command: `ssm:SendCommand` (document and instances), `ssm:GetCommandInvocation`, `ssm:ListCommandInvocations` is not used.
- Instance side: an instance profile with `AmazonSSMManagedInstanceCore` or equivalent, and outbound 443 to `ssm`, `ssmmessages`, `ec2messages` endpoints (AWS Session Manager prerequisites).
- Each reporting page needs its own read set (ACM, ELBv2, CloudFront, Route 53, ...), plus `cloudwatch:PutDashboard` for the two "publish dashboard" features, which are the only AWS writes outside SSM.

There is no least-privilege policy template, no read-only vs execution mode, and no permission pre-check. The rebuild should ship a policy document per capability.

## 6. Dependencies and packaging

- `requirements.txt`: boto3, botocore, numpy, pandas, Pillow, PySide6, packaging. **numpy and pandas are used for two small tasks** (read a CSV and compute percentiles in `services/performance.py`; parse a CSV in `services/connectivity.py`). That is roughly 60 to 100 MB of install for a few dozen lines of work. Pillow is imported only by the dead Tkinter file (`ssm_spiceconex_legacy.py`), so it is an unused dependency of the running app.
- No lock file and no hashes; version ranges only (`>=x,<next-major`).
- Distribution is **not a package**. Install is `setup.sh` / `setup.ps1` / `setup.bat` that install Python (via winget or Homebrew), Git, AWS CLI v2 and the Session Manager plugin, then create a venv. Concerns:
  - Downloads executables over HTTPS without checksum or signature verification (`setup.sh`: AWS CLI zip/pkg and plugin `.deb`/`.pkg`; `setup.ps1`: MSI and plugin `.exe` via `Invoke-WebRequest`, then runs elevated). `setup.sh` also pipes the Homebrew installer from `curl` into bash.
  - `setup.bat` runs PowerShell with `-ExecutionPolicy Bypass`.
  - Installs system software and edits the user's persistent PATH from a GUI app's installer.
- Self-updater (`app/updater.py`, 18 KB, plus `app/installation.py`, `app/runtime.py`): turns the install directory into a git checkout that fast-forwards `main` from GitHub after a tag check, builds a new venv, keeps a recovery journal and relaunches. It is carefully written and has about 15 KB of tests, but the whole idea is wrong for this audience: a tool that holds production AWS credentials pulls code from a branch of a personal GitHub repo at runtime, with no signed artifact. Repository and branch are overridable by environment variables (`app/config.py`). OS installers with signed releases replace all of this.
- CI (`.github/workflows/tests.yml`): matrix of 3 OSes by Python 3.10, 3.12 and 3.14, offscreen Qt tests, wheel build. Release workflow creates a GitHub release from a tag; it publishes no installable artifact. README admits macOS/Linux installers were never run.

## 7. Error handling

Good parts:
- Shared client config with explicit timeouts and standard retry mode (`aws/session.py`).
- SSM client has retries disabled for `SendCommand` to avoid duplicate execution; credential recovery re-creates the client and **keeps the command ID** instead of resending (`services/ssm.py`). The comment about the missing idempotency token is correct.
- Error classification (`aws/errors.py`) feeds partial-result warnings.
- Local tracking timeout is reported as "remote status unknown", not as failure, and the command is not cancelled (`services/ssm.py`, `tracking_timed_out`).
- Log redaction of keys, tokens, auth URLs (`utils/redaction.py`) with a 2 MiB x 5 rotating log (`utils/logging.py`).

Weak parts:
- Auth-error detection by substring matching (above).
- Broad `except Exception` in several discovery paths, converted into warnings. The README repeatedly explains that results are "partial" and "do not assert full coverage". That is honest but shows the output cannot be trusted without reading the warnings.
- Errors are shown in modal dialogs; there is no persistent activity or audit view.

## 8. User interface

- Qt widgets with a heavy custom theme: a Dune/Arrakis visual identity (`DESIGN_DIRECTION.md`, `VISUAL_CHANGELOG.md`, `pyside6_poc/theme.py` 15 KB, texture PNGs of 1.7 MB and 160 KB, a 265 KB background skin, a 1.3 MB logo). Branding and artwork rights are undocumented (see `00-hygiene-scan.md`). Visual polish consumed a large share of the change history.
- Navigation: sidebar, 11 pages. Home is a connect screen that loads the EC2 fleet in the Terminal page and then jumps there; context switching clears all page state.
- Fleet list: search, multi-select, SSM status badges, and a useful "SSM ready" notion (see section 10).
- Usability issues: Tunneling cannot save or name a tunnel, forwards only to the instance itself, and offers no free-local-port choice (`Tunneling.open_tunnel`); Command asks the user to pick "Linux" or "Windows" although SSM already reports `PlatformType` for each node; selecting N instances and pressing "Open SSM sessions" opens N terminal windows with no cap or confirmation (`PowerCon.connect_target`).

## 9. Resource discovery

- Fleet: `DescribeInstances` over the whole region, joined with `DescribeInstanceInformation`. One region at a time, one profile at a time.
- Architecture (`services/discovery/engine.py`, 37 KB): walks about 20 services per region and builds a graph, with an interactive Qt scene (`ArchitectureMap`, about 800 lines in `main.py`). The default scoping depends on the author's organisation tag keys. Roughly 1,100 lines of UI plus 650 lines of discovery to produce a diagram that AWS already offers in several forms, and that goes stale the moment it is drawn.
- GlobalInventory (`services/global_inventory.py`): a client for the AWS Config **aggregator** that exports CSV/JSON "to compare against a CMDB export". Needs Config recording and an aggregator already set up, and a Config account with read access.
- DR Dashboard (`services/dr_dashboard.py` 39 KB, `pyside6_poc/dr_dashboard.py` 47 KB): derives CloudWatch metric sets from the discovery graph for a primary/DR region pair, renders HTML/SVG reports and publishes a CloudWatch dashboard. It combines inventory, metrics querying, reporting and a write action in about 86 KB, and its default scoping is again organisation specific.

## 10. Execution mechanisms

- **Interactive session**: build an `aws ssm start-session ...` command string with shell quoting (`services/ssm_commands.py`), then launch it in the user's terminal emulator (`terminal/platform.py`): Windows Terminal or PowerShell with a base64 `-EncodedCommand`, macOS Terminal.app through AppleScript, WSL through `wt.exe`, Linux through gnome-terminal, konsole, xfce4-terminal or xterm. Quoting is handled per shell and is tested (`tests/test_terminal_commands.py`). The approach is pragmatic and gives users their own terminal, scrollback and fonts. Cost: about 7 KB of platform detection and string escaping across five shells, and no knowledge of session state (no session list, no terminate, no reconnect, no audit record).
- **Port forwarding**: same mechanism, document `AWS-StartPortForwardingSession`, ports validated as numeric 0 to 65535. Local port 0 is accepted by validation; its meaning is not handled.
- **Run Command**: one `SendCommand` for up to 50 instance IDs (matches the documented API limit of 50 `InstanceIds`), `MaxConcurrency=min(n,10)`, `MaxErrors=0`, then per-instance `GetCommandInvocation` polling every 1.5 s in a loop that is O(targets) API calls per cycle (`services/ssm.py`). Throttling risk at 50 targets. It uses `Targets` with `InstanceIds` only: no tag or resource-group targeting, although the API allows up to 5 `Targets` key/value entries and thousands of nodes. It does not send `CloudWatchOutputConfig` or `OutputS3BucketName`, so output longer than the API's 24,000 characters for stdout and 8,000 for stderr is silently truncated in the UI. There is no comment/reason field and no history.
- **Connectivity**: generates a shell script (heredoc, `nc` with a timeout) from a CSV and runs it as one Run Command on one source instance (`services/connectivity.py`). Input validation is reasonable: ports checked, destinations beginning with `-` rejected, newlines and `|` replaced, heredoc delimiter quoted. See `04-runel-and-connection-analysis.md`.
- Dead code: `validate_connectivity_command` in `services/ssm.py` (line 152; interpolates host and port into a one-line `python3 -c` and a PowerShell snippet) is referenced nowhere in the repo, not even in tests. It is the unsafer of two connectivity-command implementations and must not be carried over. `models/instance.py: as_legacy_dict` and `aws/cli.py: run_aws_json` are referenced only by the old Tkinter file. `aws/ec2.py: get_instance_volumes` is imported by `pyside6_poc/main.py` (line 20) but never called, and duplicates `services/ebs.py: list_instance_volumes`.

## 11. Security boundaries

Strengths:
- Never stores credentials; uses CLI/SDK profiles (`SECURITY.md`).
- Explicit confirmation dialog for Run Command showing profile, region, targets and the full command.
- Context-change invalidation prevents applying a result from account A to account B (`tasks.py`).
- CSV exports neutralise formula injection (`utils/csv_safety.py`).
- Redacting logger.

Weaknesses:
- Run Command is arbitrary root/SYSTEM shell on up to 50 instances, with a single confirm dialog. No read-only default, no allow-list, no production marker, no approval, no local audit trail (the log is a diagnostic file, not an audit record). SSM itself records the command in its history, but only the SSM side is auditable.
- Command text and command IDs are logged. Infrastructure identifiers are in the log (SECURITY.md admits this).
- Self-updater and installers (section 6) pull and execute unsigned code.
- Access-key entry dialog (section 4).
- The interactive session command is passed to a shell through quoting, not an argument vector, on every platform, because it must run inside a terminal emulator. Quoting bugs here are command-injection bugs. The code is careful and tested, but the design means the correctness of five quoting dialects is a security property.
- Runtime icon download from a GitHub raw URL into `~/.cache` (`pyside6_poc/main.py`, `AwsIconProvider`), outside the AWS trust boundary.

## 12. Testing

265 unit tests with mocked AWS (`tests/`, `tools/run_tests.py` blocks sockets). Good coverage of the Run Command state machine, SSO output parsing, quoting and Config inventory. No test hits AWS, no contract test checks boto3 response shapes against botocore models, no end-to-end test starts a real session, and the UI is tested only via offscreen Qt and `QT_QPA_PLATFORM`. `README.md` and `RELEASE_NOTES.md` say real-AWS and non-Windows installer paths were not validated.

## 13. Performance and API consumption

- Fleet load: `DescribeInstances` and `DescribeInstanceInformation` are paginated, which is fine.
- Command polling: one `GetCommandInvocation` per pending target per cycle (up to 50 calls per 1.5 s) rather than `ListCommandInvocations` once per cycle. Needless API volume.
- Architecture discovery: about 20 services times N regions with `ALL REGIONS`, plus per-listener and per-target-group calls. Serial per region in a single worker thread. Slow and expensive in API calls for large accounts.
- Flow Logs from S3 downloads and parses up to 2,500 objects in the desktop process (`MAX_S3_OBJECTS`), which means S3 GET and data-transfer cost and minutes of local CPU. CloudWatch Logs Insights queries are billed per GB scanned.
- Import time and memory: pandas plus numpy plus Qt in one process.

## 14. Maintainability and technical debt

- Concentration: `pyside6_poc/main.py` (3,252 lines, 211 KB), `ssm_spiceconex_legacy.py` (81 KB, dead), `services/dr_dashboard.py` (39 KB), `services/discovery/engine.py` (37 KB).
- Name drift: package `pyside6_poc`, product "SpiceConex", repo "SSM-SpiceConex-tool", UI title "SpiceConex · Arrakis Operations", class `PowerCon` for the Terminal page, branches named `AWSpowerconnect`, `PowerConn-for-AmazonSpiceOx`, and a log file `ssm-spiceconex.log`. Release notes are in Spanish, the code and README are in English, and the connectivity CSV accepts Spanish and English headers.
- Organisation-specific defaults baked into code (regions, tag keys, aggregator profile name "IB").
- Documents that describe transitional states ("Current migration slice", "POC", "v6 migration scope").
- Dependency weight (pandas/numpy/Pillow).
- Duplicate or dead code listed in section 10.
- Feature sprawl: each page repeats the pattern "list some AWS resources, filter, export to CSV" (Certificates, Route 53, CloudFront, GlobalInventory), around 100 KB of code that re-implements console and Config views.
- No license.

## 15. What is obsolete, duplicated, fragile or unsafe

| Class | Item | Evidence |
|---|---|---|
| Obsolete | Tkinter app kept as a "reference" | `ssm_spiceconex_legacy.py` |
| Obsolete | PoC package name and migration docs | `pyside6_poc/`, `ARCHITECTURE.md` |
| Duplicated | Two EBS volume listers; two connectivity command builders (`services/ssm.py` vs `services/connectivity.py`); `_client_config` aliases "to preserve the helper imported by existing modules" | `aws/ec2.py` vs `services/ebs.py`; `aws/session.py` |
| Duplicated | CSV table/filter/export copied per page | `FilterableTable` and four pages |
| Fragile | SSO login output scraping | `aws/sso.py` |
| Fragile | Auth failure detection by text matching | `aws/auth.py` |
| Fragile | Five shell/terminal quoting dialects | `terminal/platform.py`, `services/ssm_commands.py` |
| Fragile | Percentage of coverage claims that depend on Config recording state | `README.md` GlobalInventory section |
| Unsafe | Runtime self-update from a Git branch | `app/updater.py`, `app/config.py` |
| Unsafe | Unverified downloaded installers executed elevated | `setup.sh`, `setup.ps1` |
| Unsafe | Pasting access keys into a GUI | `aws/profile_setup.py` |
| Unsafe | Bulk root/SYSTEM command execution without a mode or audit | `services/ssm.py`, `CommandPage` |
| Unsafe (minor) | Insights query built by string interpolation of an ENI id taken from an API list (not user text) | `services/flow_logs.py: build_insights_query` |

## Sources

- SSM `SendCommand` API (InstanceIds max 50, Targets max 5, MaxConcurrency default 50): https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_SendCommand.html
- SSM `GetCommandInvocation` (stdout first 24,000 chars, stderr first 8,000, status values): https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_GetCommandInvocation.html
- Session Manager prerequisites: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-prerequisites.html
- Starting sessions, port forwarding, remote host, SSH: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html
- `InstanceInformation` (`PingStatus`, `PlatformType`, `ResourceType`): https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_InstanceInformation.html
- AWS CLI IAM Identity Center sign-in (PKCE default from 2.22.0, `--use-device-code`): https://docs.aws.amazon.com/cli/latest/userguide/cli-configure-sso.html
- VPC Flow Logs, limitations, Athena, Reachability Analyzer, Network Access Analyzer, Network Flow Monitor, CloudWatch Logs Insights samples and pricing: listed in `03-module-verdicts.md`.
