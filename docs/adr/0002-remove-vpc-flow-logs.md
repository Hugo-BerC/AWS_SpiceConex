# ADR-0002: Remove VPC Flow Logs analysis, with no replacement

- Status: Proposed. Owner sign-off requested.
- Date: 2026-12-03
- Details and evidence: `docs/legacy/03-module-verdicts.md` (M6)

## Context

The legacy Flow Logs page lets a user choose a VPC and ENI and a UTC range, then either runs a CloudWatch Logs Insights query or downloads up to 2,500 gzip objects from S3 and aggregates them locally. It labels traffic direction and "service port" from an ephemeral-port heuristic, merges client and server halves, draws a map and exports PNG and CSV. It is about 330 lines of service code plus about 230 lines of UI and 20 private-IP fixtures.

The question is whether it provides operational value that AWS-native tools do not.

## Options

| Option | Assessment |
|---|---|
| 1. Keep as is (port to the new stack) | Perpetuates incomplete analysis presented as fact, desktop-side S3 downloads, no Parquet, hand-built log parsing. |
| 2. Improve (Athena or Parquet, cost guard, caveats banner) | Large build to compete with Logs Insights and Athena on their own data. Needs flow logs to exist in the right format first. |
| 3. Replace with a thin Reachability Analyzer action | Answers the real question ("what blocks A to B") from configuration. Per-run charge. Not tied to the mandatory connect and tunnel areas. |
| 4. Remove, no replacement | Native tools already cover the need. |

## Decision

**Option 4: remove it and build nothing in its place.** Option 3 stays in the backlog as an evaluate item (B13), gated on user evidence from B3 diagnostics.

Reasons:
- Narrow, infrequent need (security group or network ACL debugging, a few times a quarter per engineer, estimated).
- Native tools do it better where the data and permissions already live: CloudWatch Logs Insights (sample queries for flow logs), Athena over S3 (including Parquet, with a CloudFormation setup from the VPC console), Reachability Analyzer, Network Access Analyzer, CloudWatch Network Flow Monitor.
- The data is incomplete by design. AWS documents that flow logs do not capture traffic such as DNS to the Amazon resolver, instance metadata, DHCP, ARP and Time Sync, and records can be skipped. A page showing "accepted" and "rejected" without that context misleads.
- The legacy inferences are unreliable. A fixed ephemeral range of 32768 to 65535 does not match Linux defaults (32768 to 60999) or Windows (49152 to 65535), and NAT and load balancers change ports. Both ranges are stated from general knowledge and not checked against official docs.
- It requires flow logs enabled beforehand, in a format that cannot be edited after creation, and enabling them costs money (vended-log and storage charges).
- Maintenance is ongoing: record versions, destinations (CloudWatch Logs, S3, Firehose), Hive layouts, Parquet.
- It does not serve either mandatory area.

## Consequences

- About 560 lines of legacy code and its fixtures have no successor, and no code from the module is carried over.
- Users who need flow log analysis use CloudWatch Logs Insights or Athena. The README's "What SpiceConex is not" section names these tools.
- The vision and scope documents list Flow Logs under removed features. Backlog item B21 records the rejection.
- Revisit only if a concrete, repeated user request shows a need that Logs Insights, Athena and Reachability Analyzer do not meet, and if the cost model is clear.
- Open point flagged to the owner: this removes a feature the owner may value. The decision can be reversed in the backlog without architecture changes, since nothing in the MVP depends on it.

## Sources

- https://docs.aws.amazon.com/vpc/latest/userguide/flow-logs.html
- https://docs.aws.amazon.com/vpc/latest/userguide/flow-logs-limitations.html
- https://docs.aws.amazon.com/vpc/latest/userguide/flow-logs-athena.html
- https://docs.aws.amazon.com/AmazonCloudWatch/latest/logs/CWL_QuerySyntax-examples.html
- https://docs.aws.amazon.com/vpc/latest/reachability/what-is-reachability-analyzer.html
- https://docs.aws.amazon.com/vpc/latest/network-access-analyzer/what-is-network-access-analyzer.html
- https://docs.aws.amazon.com/AmazonCloudWatch/latest/monitoring/CloudWatch-NetworkFlowMonitor.html
