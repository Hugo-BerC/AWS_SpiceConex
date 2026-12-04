# Security review: M2 (context, credentials, fleet, audit, redaction)

Reviewer: security-reviewer (not the author). Range: `2db3af4...HEAD` (10 commits, 69 files). Focus: credentials, audit, redaction. Evidence: diff read, FEAT-001/002/003 findings and commit messages. Suites were not re-run.

**Verdict**: APPROVED. No blocking finding. Six non-blocking items went to `docs/08-backlog.md` (B34 to B39).

## Checklist

| Item | Result | Evidence |
|---|---|---|
| Dependency rule | pass | `scripts/check-deps.mjs` now also scans `crates/core/src` (B25). `core` has no `aws-sdk-*`, `tauri`, `tokio::process`, `std::fs`. Adapters do not import each other. FEAT-001/002/003 gates report it green. |
| IPC | n/a | No Tauri command or UI in M2 (`crates/app/src/lib.rs` only hosts tests). |
| Credentials types | pass | `core/src/secret.rs`: no `Debug`, no `Serialize`, zeroise on drop. `Credentials` (`ports.rs`) has no derives. `Session` is not `Serialize` and not `Debug`. No `set_var` anywhere in the diff. |
| Child env and argv | pass | `auth/src/export.rs:37` `env_clear()` then `child_env()` allow-list (`auth/src/cli.rs`, matches docs/11 s2 rule 6, case-insensitive). `RUST_LOG` is not allowed. Argument vectors only, `stdin` null, `kill_on_drop`, 30 s timeout, cancel via token. `find_in_path` skips relative and empty entries. No `--debug`. No shell. |
| Expired SSO mapping | pass | Exit 255 plus "SSO Token" mark gives `SignInRequired` (spike S3). Stderr goes through `AppError::new`. |
| Redaction | pass | `AppError::new` redacts `detail` in every constructor. `DiagnosticLog::log` redacts, strips CR/LF. SDK errors (`aws/src/errors.rs`) pass through the constructors. `redact` has four named rules. Canary suite (`app/tests/canary.rs`) scans diagnostic log, audit files, UI-shaped state, argv log and error text. The mutation test drops each rule and expects a leak. A control test proves the scan sees argv content. |
| Audit | pass | `AuditEntry` is a typed allow-list (no free text). Sign-in writes intent before the call and fails closed (`context.rs sign_in`). Context selection writes success before the session is installed, so an audit failure aborts the selection. `FileAuditSink`: hash chain, `sync_all` per record, directory sync on create or rotate, partial-line repair on open, partial write rolled back, any I/O failure becomes `AuditUnavailable`. `verify_chain` returns the first bad index. |
| Context and generation | pass | `begin()` cancels the token, drops the session, advances the generation. `establish` and `refresh` re-check cancellation and generation after each await and again under the lock. Account change on refresh invalidates the context. `FleetService::load` returns `None` when stale. |
| Processes | pass | Only `auth` spawns (aws). No shell string building. `exec` change is limited to the stub plugin test binary. |
| AWS calls and retry | pass | `SdkAws` calls STS `GetCallerIdentity`, SSM `DescribeInstanceInformation`, EC2 `DescribeInstances` only. Standard retry, max 3, timeouts set. Port has no `StartSession` or `TerminateSession`. Per-call config, no cached client outliving credentials. |
| IAM | pass | `policies/mvp-least-privilege.json` is unchanged. `ReadFleet` covers exactly `ssm:DescribeInstanceInformation` and `ec2:DescribeInstances`. `scripts/policy-matches-code.test.mjs` compares `ACTIONS_USED` and the SDK calls with the policy. `docs/aws/fleet-view-contract.md` records the SAR check. No wildcard action. |
| Supply chain | pass (by evidence) | New deps are justified in `docs/reviews/m2-pr-body.md`. `cargo deny` and `cargo audit` reported clean in FEAT-001/002/003. `Cargo.lock` committed. No install scripts. I did not re-run them. |
| Hooks and permissions | pass | The diff touches no `.kiro/hooks`, agents or permissions. Spec edits only tick tasks. |

## Non-blocking findings (backlog)

1. **Owner-only files not enforced (B34).** docs/11 s3 and s8.6 say settings, audit and logs are owner-only. `store` creates directories and files with default modes (`create_dir_all`, `OpenOptions`, `atomic_write`). On Unix the audit file can be world-readable under a normal umask. It holds account IDs, ARNs and targets, not secrets. Set 0700 and 0600 (and a user-only ACL on Windows) before the app writes to real directories in M3.
2. **Secret residue in memory (B35).** `auth/src/export.rs` copies key material into `serde_json::Value` and `Output.stdout`, and `aws/src/sdk.rs` clones the token into `SdkCredentials`. None is zeroised. Best effort is acceptable for the stated threat model. Parse into `Zeroizing` buffers and say so in docs/11 s2 rule 5.
3. **Audit chain limits (B36).** Deleting the tail, or whole files, is not detected. `FileAuditSink::open` does not verify the chain, and a bad record in the last file fails open with `AuditUnavailable` (fail closed, good) but an older tampered file is found only by `verify`. Docs already say the log is not tamper-proof. Consider a head anchor (last hash kept elsewhere) and a verify at start.
4. **Hash serialisation fallback (B37).** `compute_hash` uses `unwrap_or_default()` on JSON encoding. It cannot fail for the current struct. Return a `Result` so a future field cannot silently hash an empty string.
5. **Redaction gaps and public error fields (B38).** The access-key rule needs a non-alphanumeric character before `AKIA` or `ASIA`, so a key glued to text is caught only if the base64 rule applies (40+ characters). `AppError.user_message` and the other fields are `pub` and are not redacted, which is safe only while callers pass constants. Add a canary for a key glued to text and make the fields private or add a constructor lint.
6. **Backlog table corruption (B39).** The B26 row in `docs/08-backlog.md` has a broken continuation line (`ust-toolchain.toml pin ...`). Fix the markdown.

Best-effort audit of failures (`audit_failure*` ignores errors) is a deliberate choice for Inspect class and is not a finding. It must not be copied to Access operations in M3.

## Not reviewed

Suites, `cargo deny`, `cargo audit` and CI results on macOS and Linux (author evidence only, `ci-check` confirms after push). Real AWS behaviour (manual checklist `docs/release/m2-checklist.md`). The UI and Tauri layer (not in M2). Windows ACLs and fsync semantics on real disks.
