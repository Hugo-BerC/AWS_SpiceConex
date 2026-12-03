# Requirements: Audit log, diagnostic log and redaction (F7)

Scope: MVP item 7; criterion 12. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Audit log

- THE SYSTEM SHALL append hash-chained JSON Lines records and fail closed for Access actions.

Acceptance criteria:

**1.1** Each record has `seq`, `prev_hash`, `hash`, `ts`, `context`, `action`, `outcome`. `verify_audit` returns OK for 1,000 records (test).

**1.2** Altering 1 byte of record 500 makes `verify_audit` report position 500 (test).

**1.3** A write failure (read-only directory) returns `AuditUnavailable` to the caller (test).

**1.4** Records are flushed and fsynced per record. A simulated crash after 10 appends leaves 10 valid records (test).

## Requirement 2: Redaction

- THE SYSTEM SHALL pass all free text through one redaction function.

Acceptance criteria:

**2.1** The function replaces access key IDs (`AKIA` or `ASIA` plus 16 characters), `SecretAccessKey`, `SessionToken`, `TokenValue`, `StreamUrl`, `Authorization` values and base64-like runs of 40 or more characters (1 test per class).

**2.2** Canary test across diagnostic log, audit file, UI state, argv and error dialogs finds 0 seeded values on 3 of 3 OSes.

**2.3** Removing one rule makes the canary test fail (mutation check recorded in the QA report).

## Requirement 3: Diagnostic log

- THE SYSTEM SHALL keep a levelled, rotated, redacted diagnostic log.

Acceptance criteria:

**3.1** Rotation keeps 5 files of at most 5 MiB (test with small limits).

**3.2** Release builds ignore `RUST_LOG` for SDK crates and never log request or response bodies (test).

**3.3** Audit records never contain terminal data, command text or parameter values (schema test with allow-listed fields).

