# M3 security review

Verdict: APPROVED. No blocking findings. Reviewer: security-reviewer (independent of the author).

Note: the reviewer could not write this file (permission rule). The orchestrator wrote it from the reviewer's findings summary; the reviewer's full report may be requested again.

## Non-blocking findings

- N1 `crates/core/src/services/session.rs`: stop writes its audit intent best effort so a session can still be ended when the audit file fails. Record this exception to fail-closed in ADR-0009.
- N2 `crates/store/src/fsutil.rs`: owner-only modes are enforced on Unix only. Windows relies on the inherited user-directory ACL (B41). The owner verifies through `docs/release/m3-checklist.md`.
- N3 `crates/core/src/domain/validate.rs`: `validate_remote_host` accepts any non-whitespace characters. It is an API parameter, not a shell string, so there is no injection. Consider a stricter character set.
- N4 `policies/sessions-least-privilege.json`: need for the shell document ARN and the account segment of AWS-owned document ARNs remain unverified (docs/11 section 10). Check in the owner sandbox test.
