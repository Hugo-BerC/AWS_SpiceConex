---
name: credential-and-redaction-review
description: Review or implement code that touches AWS credentials, session tokens, logs, the audit file or error text in SpiceConex. Use for crates/auth, crates/store, core::redact, and any code that formats text for users or logs.
---
# Credential handling and redaction
## Rules (docs/11 sections 2, 3, 8)
- Credentials come from `aws configure export-credentials --profile <p> --format process`, parsed into `Secret<T>` (no Debug, no Serialize, zeroize on drop), refreshed under 5 minutes of life, dropped on context change and exit.
- CLI helpers run with an argument vector, a 30 s timeout, no TTY, an allow-listed environment, stdout read through a pipe only, never `--debug`.
- The backend never sets `AWS_*` credential variables in its own environment.
- All free text for logs, audit, UI and errors passes through `core::redact`. Sinks accept typed structs with allow-listed fields.
## Procedure: implement
1. Define the type so that leaking is a compile error (no `Debug`, `Display`, `Serialize`).
2. Add the new free-text path to the redaction tests as a canary case before writing the code.
3. Route through `redact`. If a field must show a value, add it to the allow-list with a reason.
## Procedure: review a diff
1. Grep the diff for `format!`, `println!`, `dbg!`, `tracing::`, `Debug` derives, `serde::Serialize` on types that hold secrets, `Command::new`, `env(`, `set_var`.
2. Trace each secret from creation to drop. Confirm no copy into a `String` that outlives the call.
3. Check error paths: error text includes stderr or SDK messages, so confirm redaction runs before display.
4. Check the UI event payload types contain no secret type.
## References
`docs/11-aws-auth-and-security-model.md`, ADR-0004, ADR-0010.
## Validation
- Canary test seeds an access key ID shape, secret, session token, `TokenValue`, `StreamUrl`, and asserts absence from diagnostic log, audit file, UI state, argv, error dialogs on all three OSes.
- Removing a redaction rule makes the canary test fail (mutation check).
- Review report lists each secret type and where it dies.