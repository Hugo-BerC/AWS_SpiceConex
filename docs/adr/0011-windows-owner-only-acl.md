# ADR-0011: Windows owner-only files rely on the per-user data directory ACL (exception to B34)

- Status: Accepted (autonomous-execution policy, 2026-12). Depends on ADR-0006, ADR-0010.
- Date: 2026-12-04
- Details: backlog B34 and B41, `crates/store/src/fsutil.rs`, `docs/release/m4-checklist.md`

## Context
ADR-0010 requires owner-only settings, audit and diagnostic files. On Unix the `store` crate sets 0700 directories and 0600 files (B34, resolved in M3). On Windows `std` cannot set an ACL, and `store` forbids unsafe code (ADR-0006). B41 asks for a decision.

## Options
1. **Add a dependency** (`windows-acl`, or `windows-sys` with our own unsafe wrapper). A wrapper needs `unsafe` in a crate that forbids it, or an extra crate with its own unsafe code and a small maintainer base. It adds Windows-only attack surface to the component that writes the audit trail.
2. **Shell out to `icacls`.** Breaks the closed process list (ADR-0007: only `aws` and the plugin are spawned) and parses localized output.
3. **Exception, with compensating controls** (this decision).

## Decision
Option 3. No new dependency and no unsafe code.
- On Windows the app writes only under the per-user data directory (`%LOCALAPPDATA%`). The default ACL of that directory grants full control to the owner, SYSTEM and Administrators only. Files created below it inherit that ACL.
- `store` returns a warning (shown in the UI and the diagnostic log) when the resolved data directory is not under the user profile, because inheritance can then grant other principals access. The check is by path prefix and is advisory.
- The owner verifies with `icacls` and records the principals in `docs/release/m4-checklist.md`.
- The residual risk is stated: another local Administrator or SYSTEM can read the files, which the threat model already excludes (docs/11 section 1: an attacker who controls the user's account or machine).
- The audit file holds no credentials, tokens or terminal data (ADR-0010), so disclosure is limited to account IDs, ARNs and host names.

## Revisit trigger
A maintained, safe-Rust (or std-only) way to set a DACL becomes available, or a security review finds a case where the data directory sits outside the user profile in normal use.

## Consequences
- Windows and Unix differ: Unix is enforced and tested, Windows is inherited and verified by the owner.
- A warning appears for a relocated data directory. The check is implemented when the data-directory resolver is added (layer c of M4, `compose`).
- B41 is resolved by this ADR. The `icacls` check stays on the manual checklist.
