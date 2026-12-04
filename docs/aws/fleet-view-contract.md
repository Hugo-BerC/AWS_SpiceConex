# AWS contract: fleet view and identity

Status: proposed, 2026-12-04. Spec: `.kiro/specs/fleet-view`. Adapter: `crates/aws` (`SdkAws`). Port: `core::ports::AwsApi`. No AWS call was made to write this page. Action tables were read on 2026-12-04 through the AWS documentation server from the Service Authorization Reference (SAR): SSM https://docs.aws.amazon.com/service-authorization/latest/reference/list_ssm.html , EC2 https://docs.aws.amazon.com/service-authorization/latest/reference/list_ec2.html , STS https://docs.aws.amazon.com/service-authorization/latest/reference/list_sts.html .

## Operations

| Port method | SDK call | IAM action | Resource (SAR) | Condition keys (SAR) | Source |
|---|---|---|---|---|---|
| `caller_identity` | `sts:GetCallerIdentity` | none required. SAR lists `sts:GetCallerIdentity` (Read) with no resource type and no condition key. `docs/11` section 7.1 records that IAM policy cannot deny it | none | none | SAR-STS; https://docs.aws.amazon.com/STS/latest/APIReference/API_GetCallerIdentity.html |
| `describe_instance_information` | `ssm:DescribeInstanceInformation` | `ssm:DescribeInstanceInformation` (Read) | none listed, so `*` | none | SAR-SSM; https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_DescribeInstanceInformation.html |
| `describe_instances` | `ec2:DescribeInstances` | `ec2:DescribeInstances` (List) | none listed, so `*` | `ec2:Region` only | SAR-EC2; https://docs.aws.amazon.com/AWSEC2/latest/APIReference/API_DescribeInstances.html |

Policy: `policies/mvp-least-privilege.json`, statement `ReadFleet`, contains exactly `ssm:DescribeInstanceInformation` and `ec2:DescribeInstances`. `scripts/policy-matches-code.test.mjs` compares the policy with the actions the `aws` crate calls (0 extra, 0 missing). `StartSession` and `TerminateSession` are not part of this capability and are not implemented in M2.

## Input and paging

- SSM: `MaxResults` 50 (the API maximum, not re-verified in this pass), `NextToken` passed back until absent. The port returns one page per call. The service loops, so a 1,000-node fleet costs 20 calls.
- EC2: `InstanceIds` in batches of at most 100 (design constant, `docs/10` section 5). The adapter rejects more than 100 ids with `Validation`. If the response carries `NextToken` the adapter follows it.
- Each call builds an SDK client from the `Scope` credentials, so a refreshed credential is used at once and an old generation never reuses a client.

## Retries and timeouts

Standard retry mode, maximum 3 attempts (`RetryConfig::standard().with_max_attempts(3)`), only for these read calls. Operation timeout 20 s, attempt timeout 10 s, connect timeout 5 s. No write operation exists in this adapter, so no no-retry client is needed yet. Later `StartSession` and `TerminateSession` must use a separate client with one attempt.

## Error mapping

| SDK condition | `AppError` | Notes |
|---|---|---|
| Error code `AccessDenied`, `AccessDeniedException`, `UnauthorizedOperation`, `AuthFailure` is not included | `AccessDenied` | `detail_redacted` starts with `action=<iam action>` (the action the adapter was calling), then the redacted service message |
| `Throttling`, `ThrottlingException`, `RequestLimitExceeded`, `TooManyRequestsException` | `Throttled` | after the SDK exhausted 3 attempts |
| `ExpiredToken`, `ExpiredTokenException`, `InvalidClientTokenId`, `UnrecognizedClientException` | `CredentialError` | the service refreshes credentials once (ADR-0004) |
| dispatch failure, timeout, response error | `Network` | |
| other service error | `Internal`, recoverable | redacted message |

All text goes through `core::redact` inside the `AppError` constructors.

## Not verified

1. The `MaxResults` range of `DescribeInstanceInformation` was taken from the API reference as known, not re-read today.
2. Error code strings above come from SDK conventions. They are exercised with recorded responses, not with a live account (manual checklist `docs/release/m2-checklist.md`).
3. Whether `UnauthorizedOperation` (EC2) carries the denied action in its message is not relied on. The action is known from the call.

- EC2 listing (M2 layer c): `describe_instances` with no IDs lists every instance in the region (paged by `NextToken`) with the same IAM action `ec2:DescribeInstances`. `FleetService` uses it once per load, then fetches IDs missing from the listing in batches of at most 100. Covered by `describe_instances_without_ids_lists_the_region`.
