# Design: Audit log, diagnostic log and redaction (F7)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`core::redact` (pure), `AuditSink` port, `crates/store::{audit,diagnostic}`. Typed structs with allow-listed fields. Location from OS directories. Command `verify_audit`. ADR-0010, docs/10 section 8.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.

## Implemented in M2 (layers a to c)
- `core::redact`: `redact`, `redact_with(rules, s)`, `rules_without(name)`, `RULES` (`access_key_id`, `secret_key_value`, `authorization`, `base64_run`).
- `core::domain::audit`: `AuditEntry` (allow-listed fields), `AuditRecord::seal`, `compute_hash`, `verify_chain` (first bad index).
- `core::services::audit::AuditService<S, K>`: `record_intent` (fail closed, `AuditUnavailable`), `record_outcome`, `verify`.
- `store`: `FileAuditSink`, `DiagnosticLog`, `sdk_filter`, `FileSettingsStore`.
- Canary and mutation suites: `crates/app/tests/canary.rs` and `canary_mutation.rs`.
