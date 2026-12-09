# M8 phase 4 security review: IPC and UI (Run Command)

VERDICT: APPROVED

Scope: `git diff origin/main...HEAD` in `.worktrees/m8`, phase 4 paths: `crates/app` (`api.rs`, `commands.rs`, `command_names.rs`, `shell.rs`, `state.rs`, `exec_dto.rs`, `capabilities/default.json`, `tests/ipc_allowlist.rs`, `tests/exec_commands.rs`), `ui/src` (`api.ts`, `state.ts`, `App.tsx`, `components/commands/*`, generated types), and the core service paths they call (`services/remote_exec.rs`). Reviewer is not the author.

D2 (no typed text, no dialog, one Execute button in the review screen, ADR-0014) is recorded as an accepted owner decision, not a finding. Residual risk: one click runs arbitrary code as root or SYSTEM on up to 50 nodes, also in production. The controls that remain are mode off by default, per-context and expiring (15 min, 5 min in production), read-only refusal, single-use plan with a 5-minute expiry, target re-resolution, account re-check, fail-closed audit intent, and a single send attempt.

## Checklist

| Item | Result | Evidence |
|---|---|---|
| Fixed command allowlist | pass | `command_names.rs` lists 26 names (8 new). `shell.rs` registers the same 8 handlers. `capabilities/default.json` grants 8 matching `allow-*` entries and no shell, fs, http, opener or process permission. `tests/ipc_allowlist.rs` checks the list, the handlers, the manifest and the capability file against `EXPECTED` (ran: 6 passed). No resend or arbitrary-operation command exists. |
| Execute takes only an ID | pass | `commands.rs` `execute_plan(state, plan_id)`. The test `execute_plan_takes_only_the_plan_id_and_there_is_no_resend` asserts the signature and that no mode, plan, execute or cancel command has a token, typed or confirm parameter. |
| Boundary validation | pass | `api.rs` `plan_command` runs `DocumentKey::parse` (`shell` or `powershell`, never a name), `validate_exec_targets` (at most 50, node-id regex), `validate_commands` (100 lines, 32 KiB), concurrency 1..50, max errors at most 50, timeout 30..2,592,000. `PlanId::parse` guards `execute_plan`, `poll_command`, `find_command`, `get_invocation_output` and `cancel_command`. Node IDs are validated again. The service repeats the checks and also requires targets to be in the loaded fleet and the document to be Active, a Command document with a numeric version. No tag, percentage, free document name or free AWS operation is accepted. `exec_commands.rs` covers the rows without an AWS call. |
| Capabilities and CSP | pass | `tauri.conf.json` and `ui/index.html` are not in the diff, so the CSP, `freezePrototype` and window settings are unchanged. The capability change only adds the 8 commands. |
| Read-only and production rules | pass | `services/remote_exec.rs`: `set_execute_mode`, `plan_command`, `execute_plan` (checked before and after the plan is taken) and `cancel_command` all return `read_only_context`. `require_mode` runs in plan and execute. `sync()` turns the mode off on a context change or expiry, drops runs, and audits the change. Production: TTL 5 min, concurrency ceiling 10 (`ExecLimits::new` gets `ctx.production`), `PRODUCTION` text label in `PlanReview.tsx`. Test: `a_read_only_context_refuses_mode_plan_execute_and_cancel`, `execute_mode_is_off_at_start_and_after_a_context_change`. |
| Audit | pass | `execute_plan`: `record_intent` (fail closed with `?`) before `send_command`, outcome after, a failed outcome write only warns. `plan_created`, `execute_mode_changed`, `cancel_requested` and `command_sent` are recorded. An ambiguous send is `OutcomeUnknown`, not retried. |
| Context and stale results | pass | Plan stores the generation. `execute_plan` rejects a different generation. Poll and send results are dropped when `session.is_current()` is false. UI: `exec: initialExec` on context change and `Commands` is keyed by `generation`. |
| Text-only rendering | pass | No `dangerouslySetInnerHTML`, `innerHTML`, `eval`, `href` or `window.open` in `ui/src/components/commands`. Output, script, node names and AWS statuses are React text children in `<pre>` or text elements (`OutputPanel.tsx`, `PlanReview.tsx`). The vitest case "output is text only: markup and a hostile node name create no element" passes (29 of 29 in `components/commands`). Copy is a user action on already redacted text. |
| Redaction | pass | `exec_dto.rs` redacts AWS-sourced strings again (principal, owner, version, node names, statuses, command ID, notice, denied action, stdout, stderr). Plan view redacts parameter values and sets `redacted`. `exec_commands.rs` `canary_secrets_in_script_and_output_reach_no_payload_and_no_file` covers script, output and files. |
| UI state holds no secrets | pass | `state.ts` `ExecUi` holds display DTOs, the plan ID, a timestamp and the form (the user's own script text, memory only, no storage API used: no `localStorage` or `sessionStorage` in the new code). No credential, token, `StartSession` response or confirmation token type is in the generated types. |
| Credentials, processes, dependency rule | n/a | No change to `auth`, `exec` or credentials in this phase. No process is spawned by the new commands. |
| Supply chain | n/a | No `ui/package.json` or lockfile change in phase 4 paths. Not run here: `cargo deny`, `cargo audit`, `npm audit`. |
| Hooks and `.kiro` guards | pass | No `.kiro/hooks` or permission file in the diff. |

Executed: `cargo test -p app --test ipc_allowlist --test exec_commands` (6 and 9 passed), `npx vitest run src/components/commands` (29 passed).

## Findings (non-blocking, for `docs/08-backlog.md`)

1. `exec_dto.rs`: `document_hash` is deliberately not redacted because a 64-hex hash matches the secret-shape rule. The value comes from AWS `DescribeDocument` and is rendered as text, so the risk is cosmetic only. Smallest fix: check it with a `^[0-9a-f]{64}$` match and replace anything else with a placeholder.
2. `exec_dto.rs`: `comment`, `cancel_text`, `delivery_timeout_text` and `cloudtrail_note` are not redacted. They are built by the backend from fixed text and the plan ID. No action needed unless they ever include AWS text.
3. `cancel_command` is refused in a read-only context. This is conservative, but a user who switches to a read-only context loses the run anyway (runs are dropped on a context change), so nothing can be cancelled from the UI after a switch. Owner may want to know; no change requested.

## Not reviewed

Phase 5 docs and the owner checklist, the `crates/aws` SDK adapter and IAM policy (earlier phases), the real-window smoke screenshots, CSS and accessibility details beyond the tests, `cargo deny`, `cargo audit`, `npm audit`, and CI results on the three operating systems.
