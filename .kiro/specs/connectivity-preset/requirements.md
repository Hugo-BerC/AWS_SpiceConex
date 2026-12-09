# Requirements: Connectivity check preset for Run Command (backlog B2)

Scope: a preset of the Run Command feature (F11, `.kiro/specs/run-command/`) that answers "can this managed node open a TCP connection to host:port", Linux first. Behaviour source: `docs/08-backlog.md` B2, `docs/adr/0015-fixed-script-presets.md` (new), `docs/adr/0014-execute-mode-without-typed-confirmation.md`. AWS facts: `docs/aws/m8-run-command.md`. UI: section 6 of `design.md` and the mock `mock.html` in this folder. Status: proposed, 2026-12-09. Implementation is blocked until the owner approves this phase.

Scope decisions:
- The preset is one more way to create a plan for `AWS-RunShellScript` (key `shell`). Everything after the plan (execute mode, review, Execute button, monitor, cancel, audit) is the Run Command flow without change.
- No new AWS call, no new IAM action, no new resource in `policies/run-command-least-privilege.json` (criterion 5.7). If implementation finds that one is needed, work stops and the owner is asked.
- The script is fixed text shipped in the app. The user supplies only rows of host and port. Rows reach the node as one base64 literal and are decoded by the script on the node. No row text is ever placed in shell code by the app.
- Linux only. Windows and macOS targets are excluded with a reason. Other presets are not part of this spec (ADR-0015 states the rule they must follow).
- Out of scope: UDP, ICMP, HTTP or TLS checks, DNS-only checks, results history, running the check from the app host instead of the node, a free-form script field.

## Requirement 1: Row validation
- WHEN the user submits rows THE SYSTEM SHALL validate every row in the backend boundary and again in the domain constructor, and refuse the whole request on the first invalid row.

Acceptance criteria:
**1.1** A host is accepted when it is an ASCII hostname (labels of letters, digits, `_` and `-`, separated by `.`, not starting with `-` or `.`), an IPv4 literal, or an IPv6 literal (hex digits, `:` and `.`, at least two `:`, at most 45 characters, no `%` zone). The accepted-example test has at least 10 cases (`db.internal.example`, `10.0.0.5`, `localhost`, `a`, a 253-character name, `2001:db8::1`, `::1`, `::ffff:192.0.2.1`, `host_1`, `xn--bcher-kva.example`).
**1.2** A host of 0 or 254 characters is rejected. A host with any whitespace, any control character (0x00 to 0x1F and 0x7F), any non-ASCII character, a leading `-` or `.`, or any of `;` `|` `&` `$` `` ` `` `(` `)` `<` `>` `\` `'` `"` `*` `?` `[` `]` `{` `}` `!` `#` `~` `%` `=` `,` `/` is rejected. A table test has at least 40 rejected strings (each metacharacter alone and inside a valid name, a tab, a newline, a NUL, `é`, a full-width digit, a right-to-left mark). A property test over 1,000 generated strings asserts that a string is accepted only if every character is in the allowed set.
**1.3** A port is accepted from 1 to 65535 as an integer (`u16`, never a string, in the IPC type). The IPC rejects 0, 65536, -1, a float, a string and `null` (6 tests). A boundary test pins 1 and 65535 as accepted.
**1.4** Rows: 1 to 20 are accepted, 0 and 21 are rejected, with 0 AWS calls (3 tests). Duplicate rows are accepted and keep their own index.
**1.5** The domain constructor `ConnectivityRows::new` applies rules 1.1 to 1.4 itself: a test calls it with the 40 rejected hosts without going through the boundary and gets an error for each.
**1.6** Targets follow Run Command criteria 2.3 of `.kiro/specs/run-command/requirements.md`: 1 to 50 IDs, matching the instance ID pattern, present in the loaded fleet of the current generation, 0 AWS calls on rejection (reuse of the same validator, 1 test that the function is the same).

## Requirement 2: Encoding and the fixed script
- WHEN a plan is created THE SYSTEM SHALL build the command text as the fixed script plus one data line that holds the rows as base64, and nothing else.

Acceptance criteria:
**2.1** The payload is the rows as `host<space>port<LF>` lines, encoded with standard base64 with padding and no line breaks. A property test with 256 generated row sets asserts that decoding gives back the same rows.
**2.2** The encoded text matches `^[A-Za-z0-9+/]*={0,2}$`, and its length is at most 6,936 characters for 20 rows of 253 characters (maximum case test). The builder returns an error, not a script, if the check fails (1 test with a forced bad string).
**2.3** The script is one constant of the crate (`include_str!` of a reviewed file) with exactly one data line of the form `DATA='<base64>'`. A test builds the command for 100 random row sets and asserts that the text with the data line removed is byte-identical to the constant, and that the data line has the exact form.
**2.4** The SHA-256 of the constant is pinned in a test. Changing the script without changing the pinned hash fails the test. The review screen shows the script version `connectivity-linux-v1` and that hash (UI test, criterion 6.2).
**2.5** The script has at most 80 lines and at most 8 KiB, so it is inside the Run Command limits of 100 lines and 32 KiB with the data line (test with the 20-row maximum).
**2.6** A static test over the constant fails on the tokens `eval`, `source`, backtick, `$(` applied to the data variable, `xargs`, `curl`, `wget`, `ssh`, `rm `, `sudo`, and on any `bash -c` or `sh -c` whose body is not a single-quoted constant. Every redirection target is `/dev/null`, `/dev/tcp/` with positional arguments only, or a file descriptor.
**2.7** Seeded injection attempts: at least 30 hostile strings (`; id`, `$(id)`, `` `id` ``, `|| true`, `&& id`, a newline then `id`, `"`, `'`, `\`, `${IFS}`, `--help`, `-e /bin/sh`, `%s`, `../../etc/passwd`, `é`, U+202E) are each (a) rejected by the validator with 0 AWS calls, and (b) when forced through the raw encoder that bypasses validation, absent from the command text outside the base64 literal (substring count 0 in the non-data part, the data part is base64 only).
**2.8** A Linux-only test runs the real script with `bash` and a stub `PATH` that holds fake `nc`, `base64` passthrough and `timeout` that record their argv. It feeds the forced hostile rows of 2.7. Expected: no sentinel file is created, every recorded argv word equals the row host or port unchanged, and a row that fails the script's own re-check yields `UNKNOWN` with detail `bad_row` and starts no tool. On other operating systems the test is skipped with an explicit "skipped: needs bash" line, and the Linux CI job runs it.

## Requirement 3: Script behaviour and output protocol
- WHEN the script runs on a node THE SYSTEM SHALL probe each row once, print one protocol line per row, and never guess when a tool is missing.

Acceptance criteria:
**3.1** The script prints as its first line `SCX1|TOOL|<tool>` where `<tool>` is `nc`, `ncat`, `devtcp` or `none`, then one line `SCX1|<index>|<KIND>` or `SCX1|<index>|<KIND>|<detail>` per row, where `<index>` is the zero-based row position, `<KIND>` is one of `OK`, `TIMEOUT`, `REFUSED`, `UNREACHABLE`, `UNKNOWN`, and `<detail>` matches `^[a-z0-9_]{1,16}$`. The script never prints a host. A stub-run test over 5 rows asserts every line matches this grammar.
**3.2** Tool choice order is `nc`, then `ncat`, then bash `/dev/tcp` (which also needs `timeout` and `base64`). If none is usable, or `base64` is missing, the script prints `SCX1|TOOL|none`, makes 0 connection attempts, and exits 0 (stub-run test with an empty tool directory, connection counter 0).
**3.3** Each row has a connect limit of 5 seconds, rows run one after another, so the worst case is 100 seconds plus start-up. A test asserts the constant `5` appears in the script as the only timeout value, and a stub that sleeps 10 seconds gives `TIMEOUT`.
**3.4** Classification uses only the tool's exit status and a closed list of message fragments, with `LC_ALL=C`. For each of the 3 tools there is a recorded fixture for success, refused, timeout, no route or network unreachable, and one unlisted message. Expected kinds: `OK`, `REFUSED`, `TIMEOUT`, `UNREACHABLE`, `UNKNOWN` (15 fixture tests). A name that does not resolve is `UNREACHABLE` with detail `dns`. Any status or message not in the list is `UNKNOWN` with detail `x<exit status>`.
**3.5** The script always exits 0 when it ran to the end, so a Run Command invocation status other than `Success` means the script did not finish (test: stub-run exit status 0 for all 5 outcomes of 3.4).
**3.6** The script changes nothing on the node: no file is written (test: the stub-run directory is read-only and the script still prints its lines), no package is installed, and its only network action is the outbound TCP connect to the listed host and port.
**3.7** Real message texts of `nc`, `ncat` and bash on real distributions are not verified in this spec. The fixtures of 3.4 are marked "recorded from implementation, not from a live node", and the owner checklist (task 14) lists a run on one Linux node per tool. Until then an unrecognised text is `UNKNOWN`, never a guess.

## Requirement 4: Parsing and results
- WHEN the backend reads the output of a node THE SYSTEM SHALL turn it into one result per row and keep the raw output as text.

Acceptance criteria:
**4.1** `parse_connectivity_output(rows, output)` returns exactly one result per row, in row order, each with a kind from `OK`, `TIMEOUT`, `REFUSED`, `UNREACHABLE`, `NO_RESULT`, `UNKNOWN` (6 table tests, one per kind, and a length check of 20 results for 20 rows).
**4.2** The grammar of 3.1 is closed. A line that does not match is ignored for results. A matching line with a kind outside the set (`SCX1|0|PWNED`) gives `UNKNOWN` for that row. A detail that does not match `^[a-z0-9_]{1,16}$` is dropped (3 tests).
**4.3** An index that is not a decimal integer, is negative or is at or above the row count is ignored. Two lines for one index with different kinds give `UNKNOWN` with detail `conflict`. Two identical lines count once (3 tests).
**4.4** A row with no line gives `NO_RESULT`. Output with 3 lines for 5 rows gives 3 results and 2 `NO_RESULT` (test). Empty output gives 20 `NO_RESULT` for 20 rows (test).
**4.5** `SCX1|TOOL|none` gives the run state `tool_missing`: every row is `NO_RESULT` with the text "tool missing", no row is `OK` even if a row line is present (test with a forged `OK` line after `none`), and the UI text names `nc`, `ncat` and `/dev/tcp` as the tools looked for.
**4.6** A node invocation whose status is not `Success` (including `Delayed`, `NotVisibleYet`, `Failed`, `TimedOut`, `DeliveryTimedOut`) gives `NO_RESULT` for every row not reported, and the invocation status is shown verbatim next to the node (3 tests).
**4.7** Output cut at 24,000 characters (the Run Command limit, criterion 4.5 of that spec) shows the truncation notice, and rows after the cut are `NO_RESULT` (test with a 24,000-character output).
**4.8** The raw output is shown as text only. It passes through `core::redact` before it reaches the UI (canary test: a seeded access key shape and a seeded session token in the output are absent from the DTO), and the UI renders it as text children, never as markup (UI test: `<img src=x onerror=alert(1)>` in the output is visible as text and creates 0 elements).
**4.9** `parse_connectivity_output` never panics and always returns `rows.len()` results: a property test over 1,000 generated byte strings, including invalid UTF-8 converted lossily, asserts both.
**4.10** The fixed UI texts say what a result proves: `OK` is "TCP connect succeeded from the node at that time". No text says "secure", "healthy", "allowed" or "reachable from elsewhere". A copy test over the text table checks that none of these words appears. The results are attested by the node, so the UI shows "reported by the node" once per table.

## Requirement 5: Reuse of the Run Command flow
- WHEN the user creates a connectivity plan THE SYSTEM SHALL use the same plan, execute, monitor and cancel path and the same controls as Run Command.

Acceptance criteria:
**5.1** The new command `plan_connectivity_check(node_ids, rows, limits)` returns the same plan display model as `plan_command`, with the added fields `preset = "connectivity-linux-v1"`, `script_sha256` and the decoded rows. With FakeAws, the recorded AWS call sequence of a connectivity plan equals the sequence of a `plan_command` plan: `GetCallerIdentity`, then `DescribeDocument` (1 test comparing the two sequences).
**5.2** `plan_connectivity_check` has no parameter named `commands`, `script`, `document` or `parameters`. A contract test over the generated TypeScript types and the command registration asserts this. The document is always `shell` and the `commands` parameter is built in the backend (1 test on the stored plan).
**5.3** The controls of Run Command apply to the preset, each proven by one test that runs the preset through the same helpers: `ExecuteModeOff`, `ReadOnlyContext` (plan and execute), `PlanExpired` at 300 s, `GenerationChanged`, `PlanNotFound` on second execute, `ContextInvalidated`, `TargetsChanged`, `AuditUnavailable` with 0 `SendCommand`, a network error that gives `OutcomeUnknown` with 1 `SendCommand` (10 tests).
**5.4** `execute_plan` is unchanged and takes only `plan_id`. There is no confirmation step, typed text or dialog for the preset, in any context and for any target count (ADR-0014). The existing contract test of Run Command criterion 3.1 covers the command, and a UI test asserts that the preset review has 0 text inputs for confirmation and opens 0 dialogs on Execute.
**5.5** Targets whose platform is not `Linux` (`Windows`, `macOS`, unknown) are excluded with the new reason code `PresetPlatform`. A plan with 0 remaining targets is refused (4 tests: Windows, macOS, unknown, all excluded).
**5.6** The plan limits and defaults are those of Run Command criterion 2.6 (`MaxConcurrency` 5, `MaxErrors` 0, `TimeoutSeconds` 600, production ceiling 10). A maximum command text (20 rows of 253 characters) is accepted by the Run Command parameter checks of criterion 2.5 (1 test).
**5.7** No new AWS call or permission: the `AwsApi` method list equals the Run Command list of 6 plus the earlier ones (a snapshot test of the trait), `policies/run-command-least-privilege.json` has the same SHA-256 as on `main` (CI test against `git show origin/main:`), `scripts/check-policies.mjs` and `scripts/scan-aws-endpoints.mjs` pass without a changed allowlist, and the `policy-matches-code` test passes unchanged.
**5.8** Audit: `plan_created`, `execute_confirmed`, `command_sent` and `execution_finished` are written as for Run Command, with parameter names and a SHA-256 of the canonical parameters. Rows, hosts and script text are not stored in the audit file or the diagnostic log (canary test: a seeded host `canary-host.example` is absent from both files after a plan, an execute and a poll). No audit schema change.
**5.9** `get_connectivity_result(run_id, node_id)` accepts a `run_id` of a connectivity run created in this session and a target of it, calls `GetCommandInvocation` once, and returns parsed results. 0 `GetCommandInvocation` calls happen during polling. Any other `run_id`, a `run_id` of a non-preset run, or a non-target node returns `Validation` with 0 AWS calls (4 tests).

## Requirement 6: UI, demo mode and docs
- WHEN the user opens Commands THE SYSTEM SHALL offer the connectivity check as a preset next to the custom command form.

Acceptance criteria:
**6.1** The Commands area has a two-option choice "Custom command" and "Connectivity check". The preset form has: node selection (Linux, Online nodes of the loaded fleet), a row editor with a host field and a port field per row, "Add row" (disabled at 20 rows), "Remove row" (disabled at 1 row), limits as in Run Command, and "Create plan". Every field has a visible label. Errors show next to the field and in the live region (component test with 8 assertions).
**6.2** The form and the review contain no field that edits the script. The review shows, as read-only text, the script, the version `connectivity-linux-v1`, its SHA-256, the decoded rows as a table and the label "Fixed script. It cannot be edited." (component test).
**6.3** The results table has one row per check row and one column per node. Each cell shows the kind as a text label with a chip (colour is never the only signal), a `tool missing` banner per node when 4.5 applies, the invocation status verbatim, and a collapsed "Raw output" section with the text (component test over fixtures of all 6 kinds).
**6.4** The mock `.kiro/specs/connectivity-preset/mock.html` exists, is one static file with no network, no external script and a CSP meta that sets `default-src 'none'`, and has buttons for Standard light, Standard dark, Grid, Grid Glow and a production toggle. A script test (`scripts/connectivity-mock.test.mjs` in task 15) asserts those 5 theme and production controls and 0 occurrences of `http:`, `https:`, `src=` and `@import`.
**6.5** Accessibility follows `docs/design/run-command-ui.md` section 9: the results table has `<th scope>` headers and a caption, kind chips carry text, the results announce once in the polite live region ("Results ready: 3 OK, 1 refused, 1 timeout"), the layout works at 900 px width, and the tokens are the existing ones (no new colour). Component tests: 4 assertions plus the existing contrast tests over the token files, unchanged.
**6.6** Demo mode returns scripted outputs from `FakeAws` for 3 nodes and 5 rows: one node with `OK`, `REFUSED`, `TIMEOUT`, `UNREACHABLE` and `UNKNOWN`, one all `OK`, one with `SCX1|TOOL|none`. A demo e2e test runs plan, Execute and results and checks the 3 nodes' cells. Demo mode makes 0 network calls (existing no-network gate).
**6.7** `docs/19-user-guide.md` has a section "Connectivity check" and `docs/20-troubleshooting.md` has entries for `tool missing`, `UNKNOWN`, `NO_RESULT` and a node-side firewall, each with the cause and the next step. `docs/08-backlog.md` B2 is marked done in the implementation PR. The docs hygiene scan passes (exit 0).

## Requirement 7: Decision records
- WHEN a preset sends a script THE SYSTEM SHALL follow the fixed-script rule of ADR-0015.

Acceptance criteria:
**7.1** `docs/adr/0015-fixed-script-presets.md` exists with status, context, options, decision and consequences, and `docs/adr/0014-execute-mode-without-typed-confirmation.md` links to it in its header (file exists, link test in the docs hygiene scan).
**7.2** The ADR rule is testable: a preset registry test asserts every preset has a pinned script hash, a data-line parser, no free-text parameter and a validator for every input field (1 test).
