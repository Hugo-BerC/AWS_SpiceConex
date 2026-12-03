---
name: iam-policy-least-privilege
description: Draft, verify or review IAM policies for SpiceConex capabilities against the Service Authorization Reference. Use when adding or changing an AWS API call, editing files in policies/, or reviewing permissions.
---
# IAM least-privilege policies
## Procedure
1. List the exact API calls the capability makes (from the adapter code and the contract in the spec).
2. For each call, find the IAM action, resource types and condition keys in the Service Authorization Reference (SAR) for `ssm`, `ec2`, `sts`, `ssmmessages`. Record the URL.
3. Write `policies/<capability>.json`: one statement per resource family. Where a tag condition is used, put documents and instances in separate statements (the tag key is absent for documents).
4. Scope: tag or ARN scoped where the API supports it, `"Resource": "*"` only where SAR lists no resource type, with the reason stated in `docs/11`.
5. Use placeholders `REGION`, `ACCOUNT_ID`, `TAG_KEY`, `TAG_VALUE`. Never real IDs.
6. Add a row to `docs/11-aws-auth-and-security-model.md` section 7 with action, resource, condition and source.
7. Add a deny-guard note for read-only roles when the capability starts or changes state.
## References
SAR index https://docs.aws.amazon.com/service-authorization/latest/reference/ , `policies/mvp-least-privilege.json`, `docs/11` sections 7 and 9.
## Validation
- JSON parses. Every action is used by code and every code call has an action (set equality, checked by review).
- No `*` action, no `ssm:*`, no `iam:PassRole` without `iam:PassedToService`.
- Items that need a sandbox account (IAM Access Analyzer `ValidatePolicy`, a real test) go in the manual checklist. Agents do not run them (no AWS calls).