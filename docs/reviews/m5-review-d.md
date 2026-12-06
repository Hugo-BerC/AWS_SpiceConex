# Security review: M5 layers d and e

Range: `git diff origin/main...HEAD` in `.worktrees/m5`. Layer d and e code is commit `cce4645`. Layers a to c were read only where they touch dependencies or controls. The reviewer is not the author.

Verdict: **APPROVED**. No blocking finding. Five non-blocking findings are at the end.

Method: static read of the diff, ADR-0012, the workflow, the harness scripts, and the results recorded in commit messages and `docs/reviews/m5-smoke.md`. No suite was re-run. No AWS call and no credential read.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule | pass | `crates/app/examples/e2e_host.rs` imports only `app`, `spice_core`, `serde_json`, `tokio`. The only manifest edits are `proptest` in `[dev-dependencies]` of `core`, `store`, `exec` (layer b). |
| IPC closed list | pass | The host accepts only names in `COMMAND_NAMES` (`handle`). `info` and `close` are harness ops. The page shim forwards only `invoke` and event listen and unlisten, so the page cannot send an `op`. `tauri.conf.json`, `capabilities/` and `tests/ipc_allowlist.rs` have no diff. ADR-0012 states that the Tauri window, capability ACLs and WebView CSP injection are not covered by this e2e. |
| Demo only | pass | The host refuses to start without `SPICECONEX_DEMO=1` or `--demo`, needs an absolute `--data-dir`, calls `build_state(true, ...)` and exits if `is_demo()` is false. It is a Cargo example, so the Tauri bundler does not ship it. It reads stdin and opens no port. |
| Credentials | pass | `tests/e2e/host.mjs` passes an explicit environment with no `AWS_*` variable. The CI job sets none. `contract_child_environment_carries_no_credential_variables` seeds `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`, `AWS_PROFILE` and an unlisted variable in the parent and asserts the stub inherits only `HTTPS_PROXY`. |
| Token in env, not argv | pass | `contract_argv_is_six_positions_in_the_documented_order` and `contract_response_travels_only_in_the_environment`. A commented-out assertion on `c.args[5]` in `exec::plugin` tests was restored, so a control got stronger. |
| Redaction and canaries | pass | `contract_early_exit_gives_code_and_redacted_stderr_before_the_exit_event` seeds an access-key shape in stderr. Layer c adds `redact` in DTOs and the audit service (see F4). |
| Audit-first, fail closed | pass | The `core::services::audit` change only redacts free-text fields before `sink.append`. Intent-before-call ordering is untouched. `e2e_audit_files_only_under_demo_dir` asserts the expected actions are in the demo audit directory, that no real `audit/` directory exists, and that the chain verifies. |
| Context and production confirmation | pass | `e2e_production_context_requires_typed_last_4_digits` checks the full account, Confirm disabled for wrong digits, enabled for `9012`. `e2e_more_than_3_nodes_requires_confirmation_with_count` checks targets, account and region. Production is set through `settings.toml`, not a command. |
| Untrusted text as text | pass | `e2e_hostile_node_name_renders_as_text` injects `<img onerror>`, `<script>` and an OSC 52 sequence and asserts no element, no script, no browser dialog. |
| CSP not weakened | pass | The test reads the CSP from `tauri.conf.json` at run time and fails on any `securitypolicyviolation` or console error. `--strict-style` is a B49 probe and is not in CI. |
| Processes | pass | `spawnSync` and `spawn` with `shell:false` and argument vectors. `wrapArgv` rejects empty or non-string arguments. |
| IAM | n/a | No AWS call, nothing under `policies/` changed. |
| Supply chain | pass | See below. |
| `.kiro` guards | pass | Nothing under `.kiro/` changed. |

## CI workflow

- Top-level `permissions: contents: read` is unchanged. No `secrets.*`. No `pull_request_target`. `persist-credentials: false`.
- The diff adds no `uses:`. Existing actions are pinned to 40-character SHAs, and `scripts/check-workflows.mjs` enforces the pin, the permissions block and the three-OS matrix.
- Matrix is windows, macos and ubuntu with `fail-fast: false`. The e2e steps run on all three. The namespace steps are gated on `runner.os == 'Linux'`.
- The only privileged command is `sudo -n unshare --net -- setpriv --reuid --regid --init-groups -- <argv>`. `-n` fails instead of prompting. The program runs as the caller's uid and has less network access, not more.

## Network-block harness (B54)

`run-no-network.mjs` returns 3 off Linux. `netdeny-probe.mjs` fails if a non-loopback interface exists, then requires a connect to 192.0.2.1 (RFC 5737) to fail with `ENETUNREACH` in under 2 s, so it cannot pass without the harness. On Windows and macOS the backend is not network-denied. Isolation there rests on demo fakes and on the browser leg, where `e2e_no_non_loopback_request` rejects every foreign request and also requires app-origin traffic so an empty log cannot pass.

## New dependencies

- Layers d and e: none. `Cargo.lock` and `ui/package-lock.json` are not in `cce4645`. `ui/package.json` gains the `e2e` script. Playwright has been a devDependency since spike S2.
- Layer b: `proptest` 1.12.0, dev-dependency only, MIT OR Apache-2.0, with 13 transitive dev-only crates. Not in installers or SBOM. Justified in `docs/reviews/m5-dependencies.md`. Recorded `cargo deny` and `cargo audit` are clean apart from the existing B48 `chrono` warning. CI keeps `npm ci --ignore-scripts`.

## Plugin contract tests

`crates/exec/tests/plugin_contract.rs` covers argv positions, the China partition endpoint, token in env only, clean child environment, early exit with redacted stderr, and a silent plugin not reported as waiting. Its header says the stub proves nothing about the real plugin, which the nightly run and spikes S1 and S4 cover.

## ADR-0012

Sound. It argues the rejected options (`tauri-driver` has no macOS support, mocked IPC proves nothing new, an HTTP bridge adds a listener against ADR-0007), states its limits and gives a revisit trigger.

## Not reviewed

- CI results on macOS and Linux after the push, including the namespace legs.
- Layer a to c code beyond the files cited.
- The real Tauri window, plugin and AWS (owner checklist).
- Suite behaviour (not re-run, by instruction).

## Non-blocking findings (backlog)

- **F1.** The Linux namespace legs are unproven in CI. `sudo` may reset `PATH` through `secure_path`, so `run-no-network.mjs node ...` could fail to find `node`. Smallest fix: resolve the program to an absolute path in `run()` before wrapping. Do not weaken the step if it fails.
- **F2.** Network denial is Linux only (B55). Accepted and documented.
- **F3.** `ci.yml` has no trailing newline. Cosmetic.
- **F4.** Layer c redacts `profile`, `principal_arn`, node fields and tags before the UI. A 40-or-more-character base64-like run, such as a long role session name, will display redacted. This is a user-visible change for the owner to accept. Consider a test that a typical long SSO principal ARN is not mangled.
- **F5.** In `--strict-style` mode `run.mjs` resets `failed = false`, so that mode cannot fail. It is a probe only. Keep it out of CI.

## Delivery note

The requested paths `.agents/tasks/m5/review-d.md` and `gate-d.json` are blocked for this agent by its permission profile (writes allowed under `docs/reviews/` only). This report and `docs/reviews/m5-d-verdict.json` are the equivalent. The parent session or an authorised agent must copy the verdict to `gate-d.json`.
