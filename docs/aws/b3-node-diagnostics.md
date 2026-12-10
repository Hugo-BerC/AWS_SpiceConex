# AWS contract: node diagnostics (backlog B3)
Status: implemented in `feat/b3-node-diagnostics`, 2026-12-10. Spec: `.kiro/specs/node-diagnostics/`. This feature adds no AWS operation, no request parameter and no IAM action. It reads more fields of the two responses the fleet load already receives. No AWS call was made and no credential was used. Facts were read on 2026-12-10 with the AWS documentation tool from the pages below.
Sources: **API-InstInfo** https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_InstanceInformation.html . **API-Instance** https://docs.aws.amazon.com/AWSEC2/latest/APIReference/API_Instance.html . **API-IamProfile** https://docs.aws.amazon.com/AWSEC2/latest/APIReference/API_IamInstanceProfile.html .
## 1. Fields read
| Field | Response (existing call) | Verified on the page | Used for | Adapter mapping |
|---|---|---|---|---|
| `LastPingDateTime` (Timestamp, optional) | SSM `InstanceInformation` (`ssm:DescribeInstanceInformation`) | Yes, API-InstInfo: "The date and time when the agent last pinged the Systems Manager service." | Ping check evidence and age | `last_ping` Unix seconds, 0 to year 2100, else `None` |
| `PlatformType` (`Windows`, `Linux`, `MacOS`) | SSM `InstanceInformation` | Yes, API-InstInfo | Agent version evidence | `platform_type` text |
| `PingStatus` (`Online`, `ConnectionLost`, `Inactive`) | SSM `InstanceInformation` | Yes. The page says `Inactive` "has been deprecated and is no longer in use" | Ping check (already mapped before B3) | unchanged |
| `AgentVersion` | SSM `InstanceInformation` | Yes (pattern `^[0-9]{1,6}(\.[0-9]{1,6}){2,3}$`, described for Linux managed nodes) | Agent check (already mapped) | unchanged |
| `ResourceType` (`ManagedInstance`, `EC2Instance`) | SSM `InstanceInformation` | Yes | Not used: the node kind comes from the ID prefix (`i-` or `mi-`), as before | not mapped |
| `iamInstanceProfile.arn` | EC2 `Instance` (`ec2:DescribeInstances`) | Yes, API-Instance and API-IamProfile (`arn`, `id`, both optional) | Instance profile check | text after the last `/`, else `None`. The ARN and its account ID are never kept |
| `reason` (SDK name `StateTransitionReason`) | EC2 `Instance` | Yes: "The reason for the most recent state transition. This might be an empty string." The XML element is `reason`. The page also lists `stateReason` (a `StateReason` object) which is not used | EC2 state evidence | `state_reason` text. An empty string is not shown |
| `launchTime` (Timestamp) | EC2 `Instance` | Yes: "The time that the instance was last launched" | EC2 state evidence | `launch_time` Unix seconds, same range rule |
| `instanceState.name` | EC2 `Instance` | Yes (already mapped before B3) | EC2 state check | unchanged |
`IamRole` of `InstanceInformation` is not read: the SSM page says it is returned only for hosts configured through Quick Setup host management or on-premises nodes, and not for unmanaged EC2 instances. Whether a hybrid node shows `IamRole` is sandbox check 5 in `docs/release/b3-checklist.md`.
## 2. No new request parameter, operation or IAM action
`DescribeInstanceInformation` and `DescribeInstances` are called exactly as before (`crates/aws/src/sdk.rs`). `scripts/policy-matches-code.test.mjs` and `scripts/check-policies.mjs` pass unchanged, and no file under `policies/` changed. The two actions are already in `policies/mvp-least-privilege.json`. `ssm:GetConnectionStatus`, `ssm:GetServiceSetting` and `ec2:DescribeVpcEndpoints` are not called (spec decision D1 and D3, backlog B3b).
## 3. Documentation links kept
Each page was read on 2026-12-10 and loads. All four are kept.
| Link | Page title | Used by |
|---|---|---|
| https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-prerequisites.html | Step 1: Complete Session Manager prerequisites | `ManagedProblem`, `SsmReadUnknown` |
| https://docs.aws.amazon.com/systems-manager/latest/userguide/setup-instance-permissions.html | Configure instance permissions required for Systems Manager (names the Default Host Management Configuration) | `ProfileProblem`, `ProfileUnknownAttached`, `ProfileUnknownNoData` |
| https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-troubleshooting.html | Troubleshooting Session Manager | `PingProblem` |
| https://docs.aws.amazon.com/systems-manager/latest/userguide/ssm-agent.html | Working with SSM Agent | `AgentProblemBoth`, `AgentProblemRemoteHost`, `AgentUnknown` |
## 4. Not verified (sandbox checks, do not block the merge)
Listed in `docs/release/b3-checklist.md`: the values of `reason` and `iamInstanceProfile` for stopped, terminated and profile-less instances, `LastPingDateTime` after an agent stop, the real `PingStatus` of a stopped instance that SSM still lists, the agent version text on Windows, and whether a hybrid node shows `IamRole`. The thresholds after which AWS reports `ConnectionLost` are not on the pages read, so the app applies none.