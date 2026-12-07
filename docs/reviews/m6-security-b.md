# M6 security review, layer b (documentation)

Reviewer: security reviewer agent, independent of the author. Scope: `git diff origin/main...HEAD`, documentation files only (SECURITY.md, CONTRIBUTING.md, README.md, docs/19-user-guide.md, docs/20-troubleshooting.md, docs/08-backlog.md, docs/release/m6-checklist.md). The UI change (layer a) has its own review in `m6-security-a.md`. Suites were not re-run. I relied on the author's recorded results in commit 68e3dbd (relative-reference check: 50 refs, 0 broken; scan for 12-digit IDs, AKIA/ASIA and personal paths: only `123456789012`).

## Verdict

APPROVED. No blocking finding. Three non-blocking findings go to the backlog.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| SECURITY.md reporting is truthful | pass | Uses GitHub private reporting and says plainly that its availability is unverified, with a fallback. Promises no response time. README points to it. Pre-release status stated. |
| Threat-model summary matches docs/11 | pass | The eight rows map one to one to the docs/11 section 1 table. The out-of-scope sentence matches. The audit-is-not-tamper-proof statement matches docs/11 section 8 item 6. |
| "Never stores or asks for keys, never writes CLI files, never reads SSO cache" | pass | No `.aws`, `sso/cache` or `cli/cache` access in `crates/**/*.rs` (grep). Matches docs/11 section 2 rule 3. |
| "Response goes by environment variable, not argument" | pass | `crates/exec/src/plugin.rs`: `RESPONSE_VAR`, `response_env: Zeroizing<String>`, doc comment "never appears in an argument". |
| "Only the AWS CLI and the plugin are spawned, argument lists, no shell" | pass | `Command::new` / `CommandBuilder::new` only in `auth/export.rs`, `exec/host.rs`, `exec/pty.rs`, `exec/tool_probe.rs`. No `cmd`, `powershell` or `sh -c` found. |
| "No state-changing AWS call except start and end sessions" | pass | SDK calls in `crates/aws/src/sdk.rs`: `start_session`, `terminate_session`, `get_caller_identity`, `describe_instance_information`, `describe_instances`. |
| "No telemetry, no runtime code download, no updater" | pass | No telemetry or updater hits in crates. `ipc_allowlist.rs` lists "updater" among refused items. |
| "Never exposes a command that runs an arbitrary process, path or operation" | pass (by reference) | Not re-derived. Relies on the `ipc_allowlist` test and the M5 reviews. |
| "Never requests elevated rights" | pass, weak evidence | Grep finds no `requireAdministrator` or `runas`. No installer or manifest exists yet, so the claim holds for the current build only (finding F2). |
| Known limits: CSP inline styles | pass | `crates/app/tauri.conf.json:26` has `'unsafe-inline'` for style-src. B49 exists in the backlog. |
| Known limits: Windows ACL | pass | ADR-0011 exists. The troubleshooting section matches `store/paths.rs` (advisory path-prefix warning, `LOCALAPPDATA`). |
| User guide and troubleshooting true of the code | pass | Spot checks found: `SPICECONEX_DEMO` (`startup::demo_requested`, `e2e_host.rs`), settings keys `update_notice` and `refresh_minutes` (`app/api.rs`), "Preflight failed" (`core/preflight.rs:246`), agent minimum 3.0.222 (`preflight.rs:342`), "Access denied by AWS" (`ui/DeniedNotice.tsx:32`), `.bad` rename (`store/settings.rs`), 5 MiB audit rotation (`store/audit.rs:15`). |
| Unverified items are labelled, not asserted | pass | Real plugin, S4, real window, screen reader, SSO device code and SSM Agent effect are each marked "not verified". Matches `docs/release/m6-checklist.md`. |
| Internal identifiers, real-looking account IDs, key shapes | pass | Grep of the new docs for 12-digit runs, AKIA/ASIA, `C:\Users`, the author's user name and email shapes: only `123456789012`. |
| Corporate names from the legacy hygiene scan | pass | The scan file deliberately does not name the strings, so no literal match is possible. I read the new documents in full and found no employer, organisation nickname or organisation-prefixed tag. Layer d must add the mechanical check (it needs the owner's list of strings). |
| Links | pass (author evidence) | Author's check: 50 refs, 0 broken. I confirmed that ADR-0011, `m5-canary-paths.md`, `docs/release/` and B49 exist. The author reports 2 pre-existing broken refs in docs/15 and docs/17 (backlog B-M6-1). |
| Dependency, IPC, IAM, audit, hooks lines | n/a | No code, dependency, policy or `.kiro` change in layer b. |

## Findings (non-blocking)

- F1. `docs/08-backlog.md`: the new row `B-M6-1` is appended after a blank line, so it renders outside the table, and its ID breaks the `B<number>` scheme. Fix: remove the blank line and number it B59. Not security relevant.
- F2. SECURITY.md "Never requests elevated rights" is true of the current build only. Add "no installer manifest exists yet" or re-check at M7 packaging (Windows manifest `asInvoker`, no setuid).
- F3. SECURITY.md says "Tests exist for most of them" and cites `m5-canary-paths.md`. That is accurate but not per line. Optional: add a line-to-test map when SECURITY.md is next edited.

## Not reviewed

Running the doc scanner (layer d is not part of this diff). Whether GitHub private vulnerability reporting is enabled (needs the repository settings, owner action). The accuracy of external AWS install links against the live AWS pages (layer c). Any behaviour with a real plugin, account or window.
