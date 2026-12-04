---
inclusion: auto
name: aws-best-practices
description: AWS API usage, IAM, Systems Manager and Session Manager rules for this project. Use when writing or reviewing code or policy that calls AWS, SSM, EC2, STS, Identity Center, or when drafting IAM policies.
---
# AWS best practices for SpiceConex
- **No AWS calls in development or tests.** CI and agents run with no credentials. Use fakes and recorded responses. A source scan fails the build on any non-allowlisted AWS endpoint (acceptance criterion 14).
- **Least privilege.** One IAM policy file per capability under `policies/`. Each action is justified by the API call that needs it. Resource scoping uses tags or ARNs where the API supports it and states "`*` required" where it does not. Verify every action against the Service Authorization Reference and API reference.
- **Context first.** Account ID, principal ARN and region come from `sts:GetCallerIdentity` and are shown before any action. Region is validated with `^[a-z]{2}(-[a-z]+)+-[0-9]$`.
- **Credentials.** Temporary only. Resolved through `aws configure export-credentials` (AWS CLI 2.9.0 or later). Held in memory, never persisted, never logged. Refresh once on an authorization error.
- **Pagination and throttling.** Page every list call (`DescribeInstanceInformation`, `DescribeInstances`). Standard retry, at most 3 attempts, for reads. `StartSession` and later `SendCommand` use 1 attempt and are never retried after an ambiguous result.
- **Session Manager.** Plugin 1.2.764.0 or later, agent 3.0.222.0 or later for port forwarding and 3.1.1374.0 or later for remote host mode. Port-forward and SSH sessions are not logged by Session Manager, so the local audit log records start and stop.
- **Error mapping.** `AccessDenied` shows the denied action and resource from the service message, redacted.
- **Cost.** Report read call counts to the user. No polling faster than the manual refresh or a 60 s optional timer.
Full model: #[[file:docs/11-aws-auth-and-security-model.md]]