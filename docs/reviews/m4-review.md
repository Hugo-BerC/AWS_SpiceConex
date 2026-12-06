# M4 independent security review

Branch `feat/m4-safety-preflight-iam-demo`, diff `main...HEAD` (5 commits, 168 files). Reviewer did not author the change. Verification evidence was taken from FEAT-001/002/003 findings and commit messages. No suite was re-run. No background process was started.

**Verdict: APPROVED.** No blocking finding.

## Checklist

| Item | Result | Evidence |
|---|---|---|
| Closed command list (18) | pass | `crates/app/src/command_names.rs` has 18 names. `shell.rs` registers exactly 18 handlers. `capabilities/default.json` grants `core:default` plus the 18 `allow-*` permissions. `build.rs` builds the app manifest from the same list. `tests/ipc_allowlist.rs` checks handlers, capability, a single capability file and no plugin dependency. |
| CSP and capabilities | pass | `tauri.conf.json`: default/script `'self'`, `object-src 'none'`, `frame-ancestors 'none'`, `base-uri/form-action 'none'`, `connect-src ipc:`, `freezePrototype`, `withGlobalTauri` false. No shell, fs, http or opener permission. `style-src 'unsafe-inline'` is needed by xterm.js (B49, non-blocking). |
| Hostile text | pass | UI has no `dangerouslySetInnerHTML` or `innerHTML`. `App.test.tsx` renders HTML, `ESC[2J` and OSC 52 text in nodes, errors and principal ARN and asserts literal text. xterm options set `linkHandler: null`, no web-links or clipboard addon, `allowProposedApi: false`. |
| No secret type in DTOs | pass | `crates/app/src/dto.rs` and `compose`/`state` expose no `Secret`, `Credentials` or `StartSession` response in serializable types. Canary tests extended. |
| Production confirmation (MVP 7) | pass | Prompt built by the backend (`ConfirmationPrompt::new`). The UI returns token and text only (`ConfirmDialog.tsx`). Tests cover wrong, empty and None text, more than 3 nodes, unknown and stale tokens. |
| Read-only context | pass | `ConfirmationRequirement::ensure_allowed` runs before `ctx.session()`, any AWS call, audit or spawn. Tests assert 0 audit records and 0 AWS calls, and that read-only wins over production. |
| StartSession and TerminateSession not retried | pass | `crates/aws/src/sdk.rs`: `SESSION_ATTEMPTS = 1`, reads use 3. The 1 ms backoff applies only to the test client. |
| Preflight (MVP 11) | pass | Minimums 2.9.0 and 1.2.764.0. A shared connect gate runs before AWS, audit and spawn for open and confirm. `scan-preflight-no-download.mjs` is in place. |
| AccessDenied and policies (MVP 13) | pass | `aws::errors::denied()` parses action and resource with a redacted fallback. `policies/sessions-` and `tunnels-least-privilege.json` have no wildcard action and correct tag conditions. `check-policies.mjs` and the union-equals-code tests exist. `docs/reviews/iam-policy-action-review.md` is the SAR review. Three unverified items stay on the owner checklist. |
| Demo mode | pass | `demo.rs` composes only fakes. Source scan forbids adapter use. A separate audit directory is enforced and tested (`demo_mode.rs`, real dir never created). DEMO banner has a UI test. The fakes ship in release by design. |
| Audit and ADRs | pass | The N1 stop exception is in ADR-0009 with compensating controls and a test. B41 is ADR-0011 (exception, no new dependency or unsafe code, owner `icacls` check). |
| Supply chain | pass (by evidence) | Tauri with `default-features = false`, no plugin, `m4-dependencies.md` justifies additions. `cargo deny`/`audit`, `npm audit` and `--ignore-scripts` reported clean. `chrono` advisory tracked as B48. |
| `docs/release/m4-checklist.md` | pass | Exists in the worktree with S4, ACL, Access Analyzer, sandbox, demo and real-window items. |
| Spec criteria | pass | All four specs mark each criterion Met or Not met with evidence. Demo 1.1 is marked "Met structurally" and the OS-level check is left to the owner (B54). |
| Background processes | pass | None of stub-plugin, cargo, rustc, node, vite or session-manager is running. Worktree is clean. |

## Backlog (non-blocking)

1. The ADR-0011 data-directory warning is implemented in `paths.rs` and `startup.rs`. Confirm in the real window that it reaches the UI (owner checklist covers it).
2. B49: `style-src 'unsafe-inline'`. Revisit when xterm.js allows nonces.
3. B51: pattern settings apply only after restart, so the banner can lag a saved change. Document it in the UI.
4. B52: `stop` doubles as sign-in cancel and `stop_all` has a `quit` flag. This is within the closed list, but keep it documented in docs/10 section 6.
5. B54: add an OS-level network deny harness for demo mode.
6. The confirm dialog prints the expected last 4 digits in its label. The full account ID is shown anyway, so this is no weaker. Consider removing it for a stronger typed check.
7. `core:default` is granted wholesale. Consider narrowing to the event and window permissions the UI uses.
8. The demo clock is a real clock, so stop takes 5 s in the demo test.

## Not reviewed

Real window, WebView CSP behaviour, real plugin and AWS behaviour, CI on three OSes, Linux apt step, and full line-by-line reading of the 17k-line diff. Sampling covered IPC, CSP, capabilities, DTOs, gates, retry, policies, demo, ADRs, docs and UI rendering.
