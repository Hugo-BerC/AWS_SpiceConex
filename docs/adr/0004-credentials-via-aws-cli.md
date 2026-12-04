# ADR-0004: Resolve credentials through the AWS CLI

- Status: Proposed. Depends on ADR-0001.
- Date: 2026-12-03

## Context

Contexts are AWS CLI profiles, including IAM Identity Center profiles that use `sso-session`. The AWS SDKs reference (checked 2026-12-03) lists SDK for Rust as "Partial: legacy non-refreshable configuration only" for the IAM Identity Center provider. Legacy configuration has a fixed eight-hour session that does not refresh, while the CLI refreshes `sso-session` tokens. The legacy app's SSO recovery by scraping `aws sso login` output was its most defect-prone code.

## Options

1. **Rust SDK default credential chain.** In-process, no CLI dependency. Risk: SSO refresh gap per documentation. Users would be sent to the browser more often than in their terminal.
2. **Implement the OIDC device flow and token cache in-app** (`aws-sdk-ssooidc`). Full control. Duplicates security-sensitive logic and the cache format.
3. **AWS CLI as credential source.** Run `aws configure export-credentials --profile <p> --format process` (since AWS CLI 2.9.0), parse JSON, keep credentials in memory, refresh before `Expiration`. Use `aws sso login --profile <p>` for sign-in.
4. **Hybrid** (SDK chain for non-SSO, CLI for SSO). Two code paths.

## Decision

**Option 3 for all profile types.** Behaviour:
- Spawn with an argument vector, a timeout (30 s), no TTY, and a minimal environment (inherit `PATH`, `HOME` and `AWS_*` variables the user set, add nothing).
- Parse `AccessKeyId`, `SecretAccessKey`, `SessionToken`, `Expiration` into a zeroising in-memory type. Refresh when less than 5 minutes remain, and on authorization errors once.
- Map failures: non-zero exit with output indicating an expired or missing SSO token produces "Sign in required" (error mapping is validated in spike S3 and tested against recorded CLI outputs). Any other failure is shown redacted.
- Sign-in: spawn `aws sso login --profile <p>` (optionally `--use-device-code`), do not parse its output, re-resolve on exit code 0, kill on cancel.
- `mfa_serial` profiles are detected from the config file and shown as unsupported in MVP (backlog B8).
- Credentials never leave the backend process. The only other consumers are the SDK clients and, for plugin reconnects, the plugin's own profile lookup.

## Consequences

- AWS CLI v2 (2.9.0 or later) is a required runtime dependency. It is already a documented prerequisite for the Session Manager plugin flow and for SSO sign-in.
- Behaviour matches what users get in their terminal for SSO refresh, `credential_process` and role chains.
- A subprocess is spawned per refresh (about one per hour per context). Acceptable.
- Tests use a fake credential source and recorded CLI outputs. No real credentials in tests.
- If the Rust SDK documents full refreshable SSO support and proves it in a spike, the SDK chain can replace this behind the same `CredentialSource` trait with no UI change.
