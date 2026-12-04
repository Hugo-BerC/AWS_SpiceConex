# Design: Context and IAM Identity Center sign-in (F1, F2)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`ContextService` (core) is the only writer of `Context`. `CredentialSource` port, real adapter in `crates/auth` using `aws configure export-credentials --format process` (30 s timeout, allow-listed env), fake in core. Commands: `list_profiles`, `select_context`, `sign_in`. Events: `context_changed`, `signin_progress`. Audit actions: `context_selected`, `sign_in`. ADRs: 0004, 0007, 0008. Open: error text for expired SSO is spike S3.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
