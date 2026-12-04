# M2 manual checklist (owner, real account)
Not part of CI. Run in a sandbox account with the MVP policy (`policies/mvp-least-privilege.json`, `ReadFleet` statement). Record exit codes and messages, never credentials. Complements `docs/release/spikes-checklist.md`.

- [ ] export-credentials, IAM Identity Center profile with a valid session: `aws configure export-credentials --profile <p> --format process` exits 0 and the app shows account ID, principal ARN and region from STS.
- [ ] export-credentials, role-chain profile (`role_arn` with `source_profile`): same result, principal ARN is the assumed role.
- [ ] export-credentials, `credential_process` profile: same result.
- [ ] Expired SSO session: the app reports "Sign in required". Record exit code and stderr (expected 255 with `SSO Token` in stderr, S3).
- [ ] `aws sso login` from the app: browser opens, exit 0 re-resolves without restarting the app. Cancel while waiting: the child ends within 2 s.
- [ ] Profile with `mfa_serial`: listed as unsupported with an explanation, no resolution attempted.
- [ ] Credential refresh: with a session under 5 minutes from expiry, one refresh happens and the context stays valid.
- [ ] Account change after refresh (profile re-pointed to another account): context is cleared with `ContextInvalidated`.
- [ ] STS `GetCallerIdentity` succeeds without any IAM permission for the role.
- [ ] Fleet pagination in an account with more than 50 managed nodes (ideally more than 100): all nodes are listed, SSM call count is `ceil(n / 50)`.
- [ ] Unmanaged running EC2 instance appears as "Not managed" with the cause checklist. A hybrid `mi-` node appears without EC2 fields.
- [ ] AccessDenied: remove `ssm:DescribeInstanceInformation` from the role. Rows show Unknown and the banner names the action. Repeat for `ec2:DescribeInstances`.
- [ ] Throttling or network loss during a fleet load: reads retry at most 3 times and the error is shown with retry.
- [ ] Audit file: rotation at 5 MiB, fsync per record, chain verifies on Windows, macOS and Linux. Alter one byte and confirm the reported position.
- [ ] Diagnostic log: 5 files of 5 MiB, no secrets (search for the key ID prefix `ASIA`/`AKIA` and the session token).
- [ ] IAM: the `ReadFleet` actions are the only ones used (check CloudTrail for the session). Run IAM Access Analyzer `ValidatePolicy` on `policies/mvp-least-privilege.json`.
- [ ] File permissions (B34): after a run, check the settings, audit and log files. On Linux and macOS expect modes 0600 (directories 0700). On Windows expect an ACL limited to your user. Record what you find, not file contents.
- [ ] Audit tail (B36): delete the last record of an audit file and confirm whether erify_audit notices. Today it does not (B36); record the result.
