# Design: Context and IAM Identity Center sign-in (F1, F2)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`ContextService` (core) is the only writer of `Context`. `CredentialSource` port, real adapter in `crates/auth` using `aws configure export-credentials --format process` (30 s timeout, allow-listed env), fake in core. Commands: `list_profiles`, `select_context`, `sign_in`. Events: `context_changed`, `signin_progress`. Audit actions: `context_selected`, `sign_in`. ADRs: 0004, 0007, 0008. Open: error text for expired SSO is spike S3.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.

## Implemented in M2 (backend, layers a to c)
- `core::domain`: `Region::parse`, `ProfileName::from_discovered`, `Context`, `Generation`, `GenerationGate` (shared counter), `ContextPatterns` (user patterns with `*`, no built-ins).
- `core::services::context::ContextService<A, C, S, K>` (generic over `AwsApi`, `CredentialSource`, `AuditSink`, `Clock`): `select_context(profile, region) -> Context`, `sign_in(profile, &CancellationToken)`, `session() -> Session` (refreshes once when under 5 minutes remain), `refresh()`, `current()`, `gate()`, `list_profiles()`. `Session` holds the context and `Arc<Credentials>`, never serialised.
- Validation order: region, profile membership, MFA profile (`Unsupported`), then credentials and STS. Account and ARN come from `sts:GetCallerIdentity`.
- Audit: `context_selected` outcome is written before the context is installed (an audit failure leaves no context). `sign_in` writes the intent first and does not start the child if that fails.
- A different account after a refresh calls `begin()` (new generation, session cleared) and returns `ContextInvalidated`.
- Not done (layer d, backlog B32): commands `list_profiles`, `select_context`, `sign_in` in `crates/app` and the context bar UI.
