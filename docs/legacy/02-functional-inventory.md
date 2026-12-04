# Legacy functional inventory

Legacy repo `SSM-SpiceConex-tool` v1.0.0, read-only. Paths are relative to its root. "Page" means a class in `pyside6_poc/main.py` unless another file is named. Frequency of use is an estimate from the workflow each module serves, since the legacy app has no telemetry.

## Cross-cutting capabilities

| ID | Capability | What it does | Evidence |
|---|---|---|---|
| X1 | Profile discovery | Lists profiles from `~/.aws/config`, `~/.aws/credentials` and `aws configure list-profiles`. Case-insensitive search box. | `aws/profiles.py`, `HomePage.load_profiles` |
| X2 | Context selection | One profile plus one region (editable drop-down seeded with three hard-coded regions). Changing it clears every page's data and drops in-flight results. | `app/config.py`, `pyside6_poc/tasks.py` (`AwsContext`) |
| X3 | Session validation | `sts:GetCallerIdentity`, shows ARN and masked account (last 4 digits). | `aws/identity.py`, `HomePage.validate_profile` |
| X4 | SSO recovery | On an auth error, runs `aws sso login` once (parses CLI output on Linux/macOS), then retries the single failed request. | `aws/operations.py`, `aws/sso.py`, `aws/auth.py` |
| X5 | Profile bootstrap | Dialog that takes pasted access keys, lists Organizations accounts, writes SSO profiles to `~/.aws/config` with backup. | `aws/profile_setup.py`, `AWSProfileSetupDialog` |
| X6 | Logging | Rotating redacted log (2 MiB x 5), log viewer (Ctrl+L). | `utils/logging.py`, `utils/redaction.py`, `LogViewer` |
| X7 | Task isolation | One background task per page, stale-result discard, window refuses to close while tasks run. | `pyside6_poc/tasks.py`, `MainWindow.closeEvent` |
| X8 | CSV export | Formula-injection-safe CSV export for tables. | `utils/csv_safety.py`, `FilterableTable` |
| X9 | Self-update | Checks GitHub tags, fast-forwards the git checkout, builds a new venv, relaunches, journals for recovery. | `app/updater.py`, `app/runtime.py`, `app/installation.py` |
| X10 | Installers | `setup.sh`, `setup.ps1`, `setup.bat` install Python, Git, AWS CLI v2, Session Manager plugin, venv, launcher. | `setup.*`, `README.md` |
| X11 | Demo mode | `--demo` runs with synthetic instances and no AWS calls. | `pyside6_poc/main.py: demo_instances` |
| X12 | Theming | Dune-themed UI, textures, logos. | `pyside6_poc/theme.py`, `DESIGN_DIRECTION.md` |

## Modules

### M1 Terminal (class `PowerCon`) , mandatory area: instance connection
- Loads the EC2 fleet for the selected profile and region and joins it with SSM `DescribeInstanceInformation`. Row shows name, ID, private IP, platform, state, SSM ping status, last ping, agent version.
- States: `session_ready` = running and SSM-managed and `PingStatus == Online`. `ssm_managed = None` when SSM inventory is denied, in which case actions stay enabled and AWS decides (`models/instance.py`).
- Fleet search by name, ID or platform; metrics strip (instances, SSM-ready, selected, region).
- Multi-select, then "Open SSM sessions" opens one native terminal window or tab per instance running `aws ssm start-session --target ID --profile P --region R`.
- Limits: EC2 only (no `mi-` hybrid nodes), one region at a time, no session list, no reconnect, no SSH, no remote-host forwarding, no cap on windows opened.
- Evidence: `aws/ec2.py`, `models/instance.py`, `services/ssm_commands.py`, `terminal/platform.py`.

### M2 Tunneling (class `Tunneling`) , mandatory area candidate (see `04-...`)
- Pick one target from the loaded fleet, enter local and remote port, open a terminal running `aws ssm start-session ... --document-name AWS-StartPortForwardingSession --parameters portNumber=R,localPortNumber=L`.
- Ports validated numeric, 0 to 65535 (port 0 accepted).
- Forwards only to a port on the instance itself. No remote host, no saved tunnels, no status or stop control, no conflict check for a busy local port.
- Evidence: `Tunneling` class, `services/ssm_commands.py: build_port_forward_command, validate_port`. The Tkinter version used the Spanish word "tunel" in its docstring and error text (`ssm_spiceconex_legacy.py` lines 689 and 732).

### M3 Command (class `CommandPage`) , Run Command
- Choose "Linux" or "Windows", type a script, confirm (dialog shows profile, region, document, target IDs and command), submit one `SendCommand` to `AWS-RunShellScript` or `AWS-RunPowerShellScript` for up to 50 instance IDs, poll each invocation, show status, stdout and stderr per instance with the command ID.
- Safeguards: confirmation, 50-target cap, no automatic resend after credential expiry, local timeout reported as "remote status unknown", no automatic cancel.
- Limits: no tag or resource-group targets, no other documents, no parameters, no history, no S3 or CloudWatch output (UI sees only the first 24,000 stdout and 8,000 stderr characters per the API), OS chosen by hand.
- Evidence: `services/ssm.py`, `CommandPage`, `tests/test_ssm_commands.py`, `tests/test_operation_safety.py`.

### M4 Performance (`pyside6_poc/performance_page.py`, `services/performance.py`, `services/ebs.py`)
- Lists EBS volumes attached to the selected instance (device, ID, IOPS, throughput, size, type).
- Publishes a CloudWatch dashboard with metric-math widgets per volume, after confirmation, name checked first (no atomic create-only API).
- Loads a user CSV (timestamp, IOPS, bytes/s) and computes min/max/avg, P95, P99, +10% ceiling and "microburst" intervals above P99 with numpy and pandas.
- The CSV is exported by hand from somewhere else. The app does not fetch the metrics itself.

### M5 Connectivity (`ConnectivityPage`, `services/connectivity.py`)
- Loads a CSV of service, destination, port, scope (accepts Spanish and English headers, TCP only), picks one managed Linux instance as the source, generates one shell script that runs `nc -vz -w` per row, runs it through one Run Command, parses `service|destination|port|scope|status|ms|detail` lines back into OK / TIMEOUT / REFUSED / UNREACHABLE / KO / NO_RESULT / UNKNOWN, draws a small graphics map, exports results.
- Tests "can this instance open TCP to X:port", from inside the OS, so it sees security groups, NACLs, routes, DNS and host firewall together. Needs `nc` or `ncat` on the source.
- Evidence: `services/connectivity.py`, `tests/test_connectivity.py`.

### M6 Flow Logs (`FlowLogsPage`, `services/flow_logs.py`)
- Discovers VPCs, ENIs and existing flow logs. For a chosen VPC and ENI and a UTC time range, either runs a CloudWatch Logs Insights query (parse `@message` with a regex built from the flow log format, aggregate by source, destination, ports, protocol, action) or streams gzip text objects from S3 (max 2,500 objects, no Parquet) and aggregates locally.
- Post-processes rows: direction (inbound/outbound/internal/transit) from the ENI IPs and VPC CIDRs, merges client/server halves by an ephemeral port range heuristic (32768 to 65535), draws a map, exports PNG and CSV.
- Requires flow logs already enabled on that VPC with the fields source, destination, ports, protocol, action and log-status. Verdict in `03-module-verdicts.md`.

### M7 Certificates (`CertificatesPage`, `services/certificates.py`)
- ACM certificates (status, expiry bucket, in-use-by) correlated with ALB/NLB listeners and rules, host-name match helper, CSV export. Per profile and region; can scan several profiles.

### M8 Route 53 (`Route53Page`, `services/route53.py`)
- Lists **private** hosted zones, then records of one zone with filters and CSV export.

### M9 CloudFront (`CloudFrontPage`, `services/cloudfront.py`)
- Lists distributions with origins, WAF, protocol and config columns; filter and CSV export.

### M10 Architecture (`ArchitecturePage`, `services/discovery/*`)
- Walks about 20 services in one or all enabled regions, builds a resource graph with relationships, scopes it by an organisation-specific application tag, shows an inventory table and an interactive map with AWS icons (downloaded at runtime), exports CSV and PNG.

### M11 GlobalInventory (`pyside6_poc/global_inventory.py`, `services/global_inventory.py`)
- Reads an existing AWS Config **aggregator** (needs a profile in the aggregator account): resource counts, identifiers, batch details, Name tags via advanced query, optional Organizations account names, source-status and coverage report, cancel, JSON and CSV export with Excel-friendly separators. Written to compare against a CMDB export.

### M12 DR Dashboard (`pyside6_poc/dr_dashboard.py`, `services/dr_dashboard.py`)
- From Architecture discovery, pairs resources in a source and a DR region (API Gateway pairs first), prepares CloudWatch metrics for supported types, queries them, exports HTML/CSV/PNG/JSON and can publish a `{profile}-Disaster_Recovery` CloudWatch dashboard (create or replace).

### M13 Home, sidebar, update button
- Connect flow (validate, load fleet, jump to Terminal), profile configure button, update check, connection status badges.

## Tooling that is not a module
`tools/run_tests.py` (offline test runner), `.github/workflows/*.yml` (CI and release), `run.sh`, `ssm_spiceconex.py` (entry point), `ssm_spiceconex_legacy.py` (old Tkinter app, unused).
