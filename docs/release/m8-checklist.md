# M8 checklist (Run Command)
Status: implemented on branch `feat/m8-run-command`, owner items open. Everything below the gate table is for the owner. No agent used an AWS account, a credential or a real node for M8. Run Command is not claimed as tested against AWS until the owner has run section "Sandbox run" and recorded the result here.
Spec: `.kiro/specs/run-command/`. Decision: `docs/adr/0014-execute-mode-without-typed-confirmation.md`. AWS contract: `docs/aws/m8-run-command.md`. Policy: `policies/run-command-least-privilege.json`. User guide: `docs/19-user-guide.md` section 14. Criteria map: `docs/reviews/m5-criteria-map.md` section 4.

## Safety rules for the run
- Use a sandbox account with no production data and nodes that you can lose. Run Command executes as root or SYSTEM.
- Use an Identity Center permission set (or role) that has only the published Run Command policy, plus the MVP policy `policies/mvp-least-privilege.json` for the fleet read and sessions. Replace `REGION`, `ACCOUNT_ID`, `TAG_KEY`, `TAG_VALUE` and tag two test nodes with the tag.
- Run only harmless commands such as `uptime`, `hostname` or `echo spiceconex-m8`. Do not paste secrets into a script: script text can reach CloudTrail request data (not verified, item 10 below).
- Costs: the calls themselves are free. Test nodes cost what they cost. Stop them afterwards.
- Record results in the table at the end. Do not paste account IDs, ARNs or tokens into the repository or an issue. Use `123456789012`-style values.

## Sandbox run
- [ ] Preflight shows AWS CLI 2.9.0 or later and the plugin (`docs/21-preflight-install-guide.md`). Sign in with `aws sso login`, select the context, load the fleet, and see at least two Ready Linux nodes tagged with `TAG_KEY`.
- [ ] Commands screen: execute mode is OFF after start and after selecting the context again. Plan is refused with the reason. Turn it on: the countdown shows 15 minutes as text. In a context matching a production pattern it shows 5 minutes and a PRODUCTION label.
- [ ] **Plan against `AWS-RunShellScript`.** `DescribeDocument` succeeds with the published policy. The review shows a numeric version and a hash, the script, the two nodes and the limits. This also checks contract item 3 (account segment of an AWS-owned document ARN).
- [ ] **Execute** on 2 nodes with `uptime`. One press, no dialog and no typed text. The run reaches Success on both nodes. Open output of one node: the text matches the node. Compare the command in the Systems Manager console: document version, `Comment` `spiceconex:<8 hex>`, `MaxConcurrency` 5, `MaxErrors` 0, `TimeoutSeconds` 600.
- [ ] Record the exact `Status` and `StatusDetails` strings seen for Pending, In Progress, Success (contract section 7.4 and item 6). Add any string the app shows as unknown to the backlog.
- [ ] **Cancel.** Send `sleep 120`, press Cancel command. The state shows CANCEL REQUESTED, then a final state from AWS. Record whether `Cancelling` appears and the final status (item 6 and 9). Cancel again on the finished command and record the AWS error (item 9).
- [ ] **Failure paths.** Plan with a node that is stopped or offline: it is listed as excluded with the reason. Run `exit 1`: the node shows Failed and the error counter is 1. Remove `ssm:SendCommand` from a copy of the policy: the plan or Execute screen shows `ssm:SendCommand` as the denied action and the form stays editable.
- [ ] **Voided plan.** Create a plan, stop one target node in the console, wait until its ping status is not Online (this can take minutes), press Execute: the plan is voided with "targets changed" and no command appears in the console.
- [ ] **Account check.** Not testable without a second account profile that shares the context name. Skip unless the owner has one. Unit tests cover it.
- [ ] **Read-only context.** Add a read-only pattern for the profile in `settings.toml`: turn-on, plan, Execute and Cancel are refused and no AWS call is made (CloudTrail shows none).
- [ ] **Context switch.** Start `sleep 60`, switch context. The run is gone from the UI and no `CancelCommand` is in CloudTrail. The command ID is in the audit file.
- [ ] **Audit and CloudTrail.** `verify_audit` (Settings, audit) reports ok. The audit file has `execute_mode_changed`, `plan_created`, `execute_confirmed`, `command_sent`, `cancel_requested` and `execution_finished` and no script text, parameter value or output. Look up `SendCommand` in CloudTrail and record whether the script text is in the request parameters (item 10). Copy no values into the repository.
- [ ] **PowerShell.** If a Windows node is available, run `hostname` with the PowerShell document and record the platform filter result (item 5).
- [ ] **Unknown outcome** (only possible by cutting the network between Execute and the response, for example by disabling the adapter right after the press). If you try it: the state is Outcome unknown, **Search for command** finds the command by its marker, no second command was created.

## Contract items to confirm (`docs/aws/m8-run-command.md` section 11)
Each item stays "not verified" until a line is added here with the observed result.
1. `DocumentHash` mismatch behaviour. The app always sends the hash it read in the plan.
2. Tag targets are not offered in M8. Confirm that the tag condition on the instance statement allows `SendCommand` to tagged nodes and denies untagged ones (send to an untagged node by ID: expect AccessDenied naming `ssm:SendCommand`).
3. `iam:PassRole` is not needed when no `ServiceRoleArn` is sent, and the account segment of AWS-owned document ARNs.
4. Step names for `PluginName` in the two documents, and their execution-timeout parameter.
5. `PlatformTypes` values other than Windows and Linux.
6. Exact status strings on the wire, `Cancelling`, stdout rule for non-final states.
7. Rounding of percentages (the app offers none, so this is informational).
8. `ListCommands` order, empty pages with tokens, rate limits for polling.
9. Propagation time for `InvocationDoesNotExist`, and `CancelCommand` on a finished or repeated cancel.
10. What CloudTrail records for `SendCommand` request parameters.

## Known limits to accept or change
- Monitor and cancel actions (`ssm:ListCommands`, `ssm:ListCommandInvocations`, `ssm:GetCommandInvocation`, `ssm:CancelCommand`) cannot be scoped by resource. A principal with the policy can read and cancel any command in the account and Region. The app only uses IDs it created. IAM does not enforce that. Decide whether to accept it or to split the principal.
- Execute has no typed or separate confirmation (owner decision D2, ADR-0014). The only check is the review and one click. Revisit triggers are in the ADR.
- B1 gate waived (D1): this checklist is the replacement for "MVP shipped" evidence. The first release must not claim Run Command as tested before this list is done.
- Windows is the only operating system with a real window run of the demo flow (`docs/design/run-command/real-window-*.png`). The copy buttons use `navigator.clipboard`: check them on macOS and Linux WebViews.

## Criteria without an automated test
These criteria of `.kiro/specs/run-command/requirements.md` have no unit test that proves them in full. The map points here.

| Criterion | What is missing | How to check |
|---|---|---|
| 8.3 | The generation check is a CI step, not a test | `cargo test -p app dto` then `git diff --exit-code -- ui/src/generated` (CI runs the diff step) |
| 8.4 | No test diffs the CSP and capability against `main` | `git diff origin/main -- crates/app/tauri.conf.json crates/app/capabilities`: only the 8 command names differ. The strict-settings tests pass |
| 9.2 | The 20 s operation timeout is not asserted, the attempt counts are | Read `crates/aws/src/sdk.rs` (`operation_timeout(Duration::from_secs(20))`) |
| 9.5 | The independent IAM review file is written by the reviewer | `docs/reviews/m8-iam-review.md` with verdict APPROVED |
| 10.4 | No automated accessibility engine runs on the four screens | Component tests cover names and live regions. Run a screen reader pass in a real window (`docs/release/m6-checklist.md` Accessibility) |
| 10.5 | No test checks the review at 900 px width | Real window at 900 px: no horizontal scroll of the review in the four themes |
| 11.1 | Gate results are recorded below, not asserted by a test | Rerun the gate table on the final commit |
| 11.2 | CI on three operating systems is a `gh` check | `gh pr checks <number>` after the push |
| 11.3 | Dependency justification is a PR line | The PR text names why: no new dependency and no new crate feature were added in phases 2 to 5 (verify with `git diff origin/main -- Cargo.lock ui/package-lock.json`) |
| 11.4 | README claim check | `README.md` makes no claim that Run Command was tested against a real account |

## Gate results (Windows host, 2026-12-09, M8 phase 5)
| Gate | Result |
|---|---|
| `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | pass |
| `cargo test --workspace -- --test-threads=1` | pass, 516 tests. A first run failed once on a Windows file lock and once on `canary_favourite_and_remote_host_and_reason_absent_from_audit_unredacted_free_text` (argv capture timing) while another build ran at the same time. Both passed on rerun without a code change (flake, B74) |
| `git diff --exit-code -- ui/src/generated` | pass |
| `cargo deny check`, `cargo audit` | pass |
| ui `lint`, `typecheck`, `test` (198 tests), `npm audit --audit-level=high` | pass |
| `node --test "scripts/*.test.mjs" tests/smoke/*.test.mjs` | pass |
| `check-deps`, `scan-aws-endpoints`, `check-workflows`, `scan-docs-hygiene`, `scan-secrets` | pass |
| `check-criteria-map.mjs --final` | pass, 253 rows over 173 criteria |
| `cd ui && npm run e2e` | pass (run before the docs commit, no code change since) |
| Real-window demo smoke `tests/smoke/window-run-command.mjs` | ok, no uncaught exception, screenshots in `docs/design/run-command/`, app stopped |
| `npm run format:check` | not a CI gate. Files differ on this Windows checkout (CRLF, pre-existing) |

## Owner results
| Date | Item | Result | Notes |
|---|---|---|---|
| | Sandbox run | | |
## Connectivity preset: real node tools (B2)
Owner items for `.kiro/specs/connectivity-preset/` criterion 3.7. Not run by any agent. Use the sandbox rules above and the same permission set (the preset needs no extra permission).
- On one Linux node per tool (OpenBSD `nc`, `ncat` from nmap, and a node with neither but with bash `/dev/tcp`), run a connectivity check with 5 rows: an open port, a closed port on a reachable host, a filtered port (security group drops), an unroutable address and a name that does not resolve.
- Record, per tool, the kind the app showed for each row and the raw output. Any row shown as `UNKNOWN` is a message fragment to add to the script's list (new script version, new pinned hash).
- Run once on a node without `nc`, `ncat` and bash `/dev/tcp` and confirm the node shows "tool missing" and every row is `NO_RESULT`.
- Confirm that no file was written on the node by the check.
- Shell: run the check on a node where `AWS-RunShellScript` runs the text under `dash` (Debian or Ubuntu `/bin/sh`) and on one where it runs under bash. The script is POSIX `sh` and must print the same lines under both.
- `ncat`: confirm that `ncat -z -w 5 -- <host> <port>` is accepted by the installed `ncat` (the flag set is not verified) and that refused, timed out and no-route messages are classified as the user guide table says.
- `/dev/tcp`: confirm that the probe `bash -c 'exec 3<>"/dev/tcp/$1/$2"' _ 127.0.0.1 no_such_service` fails with a resolver error and no connection on a bash that has network redirections, and prints "No such file or directory" on a bash built without them (the node then shows "tool missing").
- Confirm that the hosts and ports of a check are visible in the Systems Manager command history (the app says so in the user guide).