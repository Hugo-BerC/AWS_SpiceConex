# Module verdicts

Scale: KEEP (retain purpose), IMPROVE (retain purpose, new implementation), REPLACE (solve the problem a better way), REMOVE (drop), DEFER (possible later). "Keep" and "Improve" refer to the product capability, not the legacy code. No legacy code is carried over (`00-hygiene-scan.md`).

Criteria: usefulness, frequency, AWS-native alternative, UX, complexity, maintenance, API use, AWS cost, security, enterprise fit. Frequency is an estimate.

## Summary

| Module | Verdict | One-line reason |
|---|---|---|
| M1 Terminal / instance connection | **IMPROVE** (mandatory) | Daily use. Keep SSM-readiness logic, add hybrid nodes, tags, session list, remote host, SSH. |
| M2 Tunneling | **IMPROVE** (mandatory candidate) | Port forwarding is the second most used connection feature. Add remote-host target, free local port, tunnel list and stop. |
| M3 Command | **IMPROVE**, behind an explicit execute mode | Useful, risky. Keep the no-resend and unknown-status semantics. Add tag targets, document choice, output to CloudWatch or S3, history. |
| M4 Performance | **REMOVE** | CSV percentile calculator and a dashboard writer. CloudWatch does both natively. |
| M5 Connectivity | **IMPROVE** (as part of Run Command) | Unique in-OS TCP test. Reduce to a Run Command preset. Drop pandas and the map. |
| M6 Flow Logs | **REMOVE** (no replacement) | See below. |
| M7 Certificates | **REMOVE** | ACM already renews, notifies and exposes expiry in Config, Security Hub and CloudWatch. |
| M8 Route 53 | **REMOVE** | Console table plus CSV. |
| M9 CloudFront | **REMOVE** | Same. |
| M10 Architecture | **REMOVE** | Large, stale-on-arrival diagram. Use Resource Explorer, Application Composer or Config. |
| M11 GlobalInventory | **DEFER** | Valid multi-account need, but depends on a Config aggregator. Re-evaluate against Resource Explorer and SSM Inventory. |
| M12 DR Dashboard | **REMOVE** | Inventory plus metrics plus reporting plus a write action in 86 KB. |
| X1 Profile discovery | **KEEP** | Needed. |
| X2 Context (profile, region) | **IMPROVE** | Make account and region explicit and always visible. |
| X3 Session validation | **KEEP** | `GetCallerIdentity` on connect. |
| X4 SSO recovery by CLI scraping | **REPLACE** | Call `aws sso login` and let the CLI open the browser, or use the SDK token provider. |
| X5 Profile bootstrap with pasted keys | **REMOVE** | Use `aws configure sso`. |
| X6 Logging with redaction | **IMPROVE** | Keep redaction. Add a separate audit log. |
| X7 Task isolation, stale-result discard | **KEEP** (idea) | Needed for any multi-context UI. |
| X8 CSV export with formula safety | **KEEP** (idea) | Only for features that remain. |
| X9 Git-based self-update | **REMOVE** | Replace with signed releases and the OS or an app-store updater. |
| X10 Bootstrap installers | **REPLACE** | Signed installers, detect and guide for AWS CLI and plugin. |
| X11 Demo mode | **KEEP** (idea) | Valuable for tests and screenshots. |
| X12 Dune theming | **REMOVE** | Unclear rights, no operational value. |
| Tkinter legacy app | **REMOVE** | Dead. |

## Detail

### M1 Terminal: IMPROVE
Operational value is high and daily. The readiness model (running + SSM-managed + ping Online, with an "unknown" state when `DescribeInstanceInformation` is denied) is correct and worth keeping. AWS `InstanceInformation.PingStatus` has values `Online`, `ConnectionLost` and `Inactive` (deprecated), and `ResourceType` distinguishes `EC2Instance` from `ManagedInstance`. The legacy list starts from EC2 and so hides `mi-` nodes. Start from SSM and left-join EC2. See `04-...` for requirements. Cost: describe calls are free of charge. Security: argument-vector process launch where possible instead of quoting strings for five shells.

### M2 Tunneling: IMPROVE
Keep `AWS-StartPortForwardingSession` and add `AWS-StartPortForwardingSessionToRemoteHost` (needs SSM Agent 3.1.1374.0 or later and the host need not be managed), which is how people reach RDS and internal services. Add free-port selection, a visible list of running tunnels with stop, and name them.

### M3 Command: IMPROVE
Value: fleet-wide one-off diagnostics. Risk: arbitrary root shell. Keep: confirmation with context, no-resend after credential expiry, "local tracking stopped is not remote failure". Change: per-instance polling to `ListCommandInvocations`, tag targets (`Targets`, up to 5 keys per API), choice of document and parameters, send output to CloudWatch Logs or S3 for long output, store a local audit entry, require an explicit mode switch to execute. AWS has `Run Command` in the console already, so the value is in doing it from the same context as sessions and tunnels.

### M4 Performance: REMOVE
Two unrelated jobs. (a) Percentile and microburst calculation from a CSV the user must export from CloudWatch by hand (so it never touches AWS), done with pandas and numpy; CloudWatch computes percentile statistics (p95, p99) and metric math itself. (b) Publishing a dashboard, which is a write action with a TOCTOU gap that the legacy README admits, and costs money (dashboards beyond the free three are billed hourly per CloudWatch pricing). Frequency: occasional, one-off sizing exercises. No replacement.

### M5 Connectivity: IMPROVE (fold into Command)
This is the only feature that answers "can this host really reach that endpoint" including host firewall and DNS. Reachability Analyzer cannot, because it analyses configuration between AWS resources, not the OS. Keep the idea as a Run Command preset: input rows, one script, one command ID, parsed results, honest `UNKNOWN` and `NO_RESULT`. Drop CSV header aliases in two languages, pandas, and the graph. Re-implement the script with a safe quoting scheme (pass data as a base64 parameter, not through a heredoc with `|` replacement). Linux only at first.

### M6 Flow Logs: REMOVE, no replacement

What it does: browse existing flow logs, run one canned aggregation per ENI over a time range, label direction, collapse ephemeral ports, draw a map (`services/flow_logs.py`, 330+ lines; `FlowLogsPage` and `FlowLogMap`, about 230 lines in `main.py`; 20 private-IP fixtures in `tests/test_flow_logs.py`).

Operational value is narrow. It answers "which source IPs talked to this ENI and were accepted or rejected". That is a security-group or network-ACL debugging question that happens a few times a quarter for a given engineer and is already served by:

| Need | AWS-native option | Why it is better than the legacy page |
|---|---|---|
| Ad hoc query on flow logs delivered to CloudWatch Logs | **CloudWatch Logs Insights**. The CloudWatch Logs docs ship sample queries for VPC flow logs (top talkers, traffic by subnet with `isIpv4InSubnet`, UDP users, skipped records, one record per connection for an ENI). Flow logs in the default format are auto-discovered as fields, so no regex is needed. | Runs where the data and permissions already are. Supports saved queries, any field the user enabled (version 3 to 12 fields such as `pkt-srcaddr`, `traffic-path`, tags, ECS and EKS fields), cross-account observability. The legacy page parses with a hand-built regex and supports only a fixed grouping. |
| Large-volume or long-range queries | **Athena** over S3 flow logs. VPC console can generate a CloudFormation template that creates the table and predefined queries. Parquet and Hive partitions are supported. | Legacy S3 mode downloads up to 2,500 gzip objects to the desktop, cannot read Parquet, and pays S3 GET and egress. Athena scans in place and is billed per data scanned. |
| "Can A reach B, and what blocks it?" | **Reachability Analyzer**. Config-based hop-by-hop path analysis. Names the blocking security group, NACL, route table or load balancer. Billed per analysis run. | Answers the real question without needing traffic or flow logs, and without waiting for logs to exist. Flow logs only show what happened, not why it is blocked. |
| "What unintended paths exist?" (posture) | **Network Access Analyzer**. Define scopes (segmentation, internet exposure), get findings. Billed per ENI analysed. | Proactive and policy-based. |
| Network performance and AWS-vs-workload fault | **CloudWatch Network Flow Monitor**. Agent-based, reports packet loss and latency and a network health indicator. | Different data (TCP performance), not available from flow logs. |

Further reasons to remove:
- **It only works if flow logs are already enabled** in the right format. Enabling them costs money (vended log ingestion and storage under CloudWatch pricing), and a flow log's configuration and format cannot be changed after creation (VPC Flow Logs limitations). The legacy page enforces a minimum field set and fails otherwise.
- **Incomplete data presented as analysis.** Flow logs do not capture DNS traffic to the Amazon resolver, instance metadata, Time Sync, DHCP, ARP and some NLB and endpoint traffic (VPC Flow Logs limitations). Records can be skipped (`SKIPDATA`). The legacy page filters `log-status = OK` only and shows "accepted/rejected" tables without saying what is missing.
- **Heuristics in the output.** Direction and "service port" are inferred from an ephemeral range of 32768 to 65535. Linux default is 32768 to 60999, Windows is 49152 to 65535, and NAT and load balancers break the assumption. The merged rows can be wrong while looking authoritative.
- **Cost and API behaviour.** Logs Insights charges per GB scanned (CloudWatch pricing), the app caps nothing except 10,000 result rows, and the user may run a wide time range without a cost estimate.
- **Maintenance.** Format parsing, S3 layout (Hive vs non-Hive), Parquet, new record versions and multiple destination types (S3, CloudWatch Logs, Firehose) each need code. AWS keeps adding fields.

Recommendation: remove the module and do not build a Flow Logs replacement in v1. If a networking feature is wanted later (DEFER, below), a thin "Troubleshoot reachability" action that creates a Reachability Analyzer path for two selected resources and shows the explanation is a better fit, because it uses a managed analysis rather than re-implementing log analytics, and it is a short call sequence (`CreateNetworkInsightsPath`, `StartNetworkInsightsAnalysis`, `DescribeNetworkInsightsAnalyses`). It carries a per-run charge, so it must be explicit and opt-in. Even that is not recommended for the first release. A deep link to the AWS console pages above costs nothing.

### M7 Certificates: REMOVE
Frequency: occasional audit. ACM renews DNS-validated certificates automatically and emails otherwise, and renewal eligibility is visible in ACM. Expiry monitoring belongs in alarms (ACM publishes `DaysToExpiry` to CloudWatch) and Config or Security Hub rules. The ALB-correlation logic (host-name match against rules) is clever but makes about 4 API calls per listener per load balancer per region, and it is a console view.

### M8 Route 53 and M9 CloudFront: REMOVE
Table plus filter plus CSV of data the console shows. Private-zone-only scope in Route 53 is an unexplained limitation.

### M10 Architecture: REMOVE
About 1,750 lines to discover about 20 services and render a diagram. Relationships come from API fields (a good principle), but the output is a snapshot, scoping depends on an organisation tag convention, region walking is serial, and it fetches icons from GitHub at run time (the icon repository's license is CC BY-ND 2.0, so the icons must not be vendored or modified). AWS Resource Explorer (enabled by default in accounts since 2025-10-06 according to its docs), AWS Config and Application Composer cover search, inventory and diagrams. If a visual map is wanted later, treat it as a separate product.

### M11 GlobalInventory: DEFER
The need (multi-account inventory with evidence) is real in enterprises. The implementation depends on a Config aggregator in the user's own organisation, shows partial coverage honestly, and duplicates Config's own advanced query and Resource Explorer's multi-account search. Revisit after the SSM-based fleet view exists: SSM Inventory and a cross-account fleet view are a more natural first multi-account feature for this app.

### M12 DR Dashboard: REMOVE
Mixes discovery, metric selection, reporting and a destructive "create or replace" CloudWatch dashboard write. Narrow audience, organisation-specific scoping, 86 KB. CloudWatch cross-region dashboards and Resilience Hub are the native tools.

### X-items
- **X4 SSO**: parsing CLI stdout for URLs and codes is the most defect-prone code in the repo (the git log shows repeated SSO repair commits, for example d7a8b11 and 9270497). Run `aws sso login --profile P` as a child process and let it open the browser, with `--use-device-code` as an option. Show "waiting for sign-in".
- **X5 Key-paste bootstrap**: remove. It trains users to paste long-lived keys into a GUI and duplicates `aws configure sso`.
- **X9 Updater**: remove. Executing code fetched from a git branch at run time in a tool that holds production credentials is the wrong trust model. Ship signed artifacts with an update check that only notifies.
- **X10 Installers**: replace with packaged installers and a startup check that detects `aws` and `session-manager-plugin`, shows the vendor install link, and verifies versions. Do not download and run elevated installers without a checksum.
- **X12 Theming**: remove. Artwork provenance is undocumented.

## Net effect
From 12 modules and 12 cross-cutting items, the rebuild keeps or improves 3 modules plus Connectivity folded into Command, and about 6 supporting capabilities. Architecture, DR, GlobalInventory, Certificates, Route 53, CloudFront, Flow Logs, Performance, the updater, the installers, the Tkinter app and the theme have no successor in v1. By file size that is most of the legacy code base.

## Sources
- VPC Flow Logs overview, pricing note, Athena integration, limitations: https://docs.aws.amazon.com/vpc/latest/userguide/flow-logs.html , https://docs.aws.amazon.com/vpc/latest/userguide/flow-logs-athena.html , https://docs.aws.amazon.com/vpc/latest/userguide/flow-logs-limitations.html
- CloudWatch Logs Insights sample queries (VPC flow logs section): https://docs.aws.amazon.com/AmazonCloudWatch/latest/logs/CWL_QuerySyntax-examples.html
- Reachability Analyzer: https://docs.aws.amazon.com/vpc/latest/reachability/what-is-reachability-analyzer.html
- Network Access Analyzer: https://docs.aws.amazon.com/vpc/latest/network-access-analyzer/what-is-network-access-analyzer.html
- Network Flow Monitor: https://docs.aws.amazon.com/AmazonCloudWatch/latest/monitoring/CloudWatch-NetworkFlowMonitor.html
- CloudWatch pricing (vended logs, Logs Insights, dashboards, free tier of 3 dashboards): https://aws.amazon.com/cloudwatch/pricing/
- ACM managed renewal: https://docs.aws.amazon.com/acm/latest/userguide/managed-renewal.html
- Resource Explorer: https://docs.aws.amazon.com/resource-explorer/latest/userguide/welcome.html
- Session Manager port forwarding and remote host: https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html
- AWS CLI SSO sign-in: https://docs.aws.amazon.com/cli/latest/userguide/cli-configure-sso.html
- Not verified against official docs (stated from general knowledge and marked as such): ACM `DaysToExpiry` CloudWatch metric; Linux and Windows default ephemeral port ranges; Resilience Hub and Application Composer scope.
