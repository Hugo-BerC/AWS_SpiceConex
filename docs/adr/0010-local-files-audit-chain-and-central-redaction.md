# ADR-0010: Local files, a hash-chained audit log that fails closed, and one redaction function

- Status: Proposed. Depends on ADR-0001, ADR-0006.
- Date: 2026-12-03
- Details: `docs/10-architecture.md` section 8, `docs/11-aws-auth-and-security-model.md` section 8

## Context

The app needs to persist settings, favourites and an audit trail. The audit trail has to be useful to a reviewer and honest about its limits: a file on the user's own machine cannot be protected from that user. The legacy app logged raw output and had no audit trail.

## Options

Persistence: (a) SQLite, (b) plain files (TOML settings, JSON Lines audit), (c) OS keychain. Credentials are never persisted, so (c) has nothing to store.

Audit integrity: (a) plain append-only JSONL, (b) JSONL where each record carries the SHA-256 of the previous record, (c) forward records to a remote sink.

Redaction: (a) per-call-site care, (b) one function that every log and audit sink calls, plus typed secrets.

## Decision

- **Plain files**, no database. Settings and favourites: TOML, written atomically (write temp file, flush, rename). Audit: JSON Lines.
- **Hash chain** (b). Each audit record has `seq`, `prev_hash` and `hash` (SHA-256 over the canonical record without `hash`). Rotation by size starts a new file whose first record references the last hash of the previous file. This detects edits and deletions in the middle of the log. It does not stop the owner from truncating the tail or replacing the whole file. CloudTrail remains the authoritative record of AWS-side actions. Remote forwarding (c) is a backlog item, not the MVP.
- **Fail closed for Access and Execute operations**: the audit record "intent" is written and flushed before the AWS call. If that write fails, the operation does not start. Outcome records that fail to write raise a visible warning and a diagnostic log entry.
- **One redaction function** in `core`, used by the diagnostic log, the audit writer and the error mapper, plus the `Secret<T>` type. Both sinks accept only structured, allow-listed fields. Raw SDK request or response bodies, child-process stdout of sessions and terminal bytes are never logged.
- File permissions: owner-only (mode 0600 on Unix, current-user ACL on Windows) for the audit and diagnostic files.

## Consequences

- No query engine. Audit review is by file viewer or `jq`. Acceptable for MVP volumes (tens to hundreds of records a day).
- The chain needs a verification command (`verify_audit`) and a visible "chain broken at record N" message.
- Redaction is pattern-based and can miss unknown secret shapes. The allow-list of logged fields is the primary control, the scrubber is the second.
