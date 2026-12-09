# ADR-0015: Run Command presets use a fixed script and one encoded data parameter
- Status: Accepted (owner approved phase 1 of B2 on 2026-12-09, including the audit field below; in force when the PR merges). Extends ADR-0014 (Run Command without a confirmation step) and ADR-0009. Depends on ADR-0006, ADR-0007, ADR-0010.
- Date: 2026-12-09
- Details: `.kiro/specs/connectivity-preset/`, `docs/08-backlog.md` B2
## Context
Backlog B2 asks for a "can this node reach host:port" check. It runs on the node, because Reachability Analyzer analyses AWS configuration and not the node's firewall or DNS. The way to run code on a node is Run Command (ADR-0014) with `AWS-RunShellScript`, which runs arbitrary text as root. A preset is a Run Command plan whose script the app writes instead of the user. The user's input is a few typed values (host, port). The risk is that those values reach shell code and become commands.
## Options
1. **Build the script by string interpolation of validated values.** Short. Relies on every quoting rule being right in every shell and locale. One missed character class is code execution as root on up to 50 nodes.
2. **Escape the values (quote, backslash).** Same reliance, plus per-shell escaping code to test.
3. **Fixed script, data as one encoded parameter (chosen).** The script text never changes between runs. The values travel as one base64 literal in a single-quoted assignment. The script decodes them as data, checks each value again, and passes them as separate arguments. The app has no code path that places a user value into shell syntax.
4. **A new SSM document with typed parameters.** Cleaner on the node, but needs `ssm:CreateDocument`, a change of AWS state and a policy change. Rejected: it breaks the "no new permission" rule of the owner for B2.
5. **Run the probe from the app host.** No node script. Answers a different question (reachability from the laptop). Rejected.
## Decision
A preset is allowed only when all of these hold. They are tested (`.kiro/specs/connectivity-preset/requirements.md`, criteria 2.x, 5.x, 7.2).
1. **Fixed text.** The script is a reviewed file of the repository loaded at build time. It has an id with a version and a pinned SHA-256. A change needs a new version, a new hash, review, and an update of the fixture tests.
2. **Data only through one literal.** Inputs are validated at the boundary and again in the domain constructor against a closed character set (for hosts: ASCII letters, digits, `_`, `-`, `.` or an IP literal). They are serialised to a canonical text and base64-encoded. The command text is the fixed script with exactly one `DATA='<base64>'` line. The builder checks the base64 character set before it builds.
3. **The script treats the data as untrusted.** It decodes, re-validates every field, and passes values only as separate quoted arguments. No `eval`, no `source`, no second parse, no value in a command string.
4. **No script input from the user.** The IPC command of a preset has no parameter that carries script text, document name or Run Command parameters. The preset path creates the same stored plan as `plan_command`, with document key `shell`.
5. **Same controls, no new ones skipped.** Execute mode, read-only refusal, plan review, plan expiry, target re-resolution, account check, audit-first, single-attempt send and cancel all apply. ADR-0014 applies as written: no confirmation step and no typed text. The review shows the full script, its version and hash, and the decoded inputs.
6. **No new AWS call or permission.** A preset uses `AWS-RunShellScript` and the existing six Run Command actions. If a preset would need another call or action, work stops and the owner decides.
7. **Parsed output, closed grammar.** The script prints a line grammar that never contains an input value. The parser accepts a closed set of kinds, maps everything else to `UNKNOWN` or `NO_RESULT`, never guesses when a tool is missing, and returns the raw output only as redacted text.
8. **Per platform.** A preset targets one platform family. Targets of another family are excluded with a reason. Another platform needs its own script, hash and fixtures.
## Consequences
- The injection surface is the base64 literal and the script's own re-validation, both of which have seeded-attack tests. The app cannot produce a command from user text by any path other than the encoder.
- Hosts are restricted to ASCII. International names must be entered as punycode.
- Message texts of node tools are not verified against real nodes. The script classifies from a closed fragment list and reports everything else as `UNKNOWN`. Real-node verification is an owner checklist item (`docs/release/m8-checklist.md`).
- A node that has been compromised can report false results. The UI states that results are reported by the node.
- Each new preset costs a script, a pinned hash, a parser and fixtures. That is intended friction.
- Affected: `.kiro/specs/connectivity-preset/`, `docs/10-architecture.md` section 6 (two commands added in phase 2), `docs/19-user-guide.md`, `docs/20-troubleshooting.md`.
- **Revisit triggers.** A preset that needs a value that cannot be expressed in the closed character set; a node tool whose behaviour makes the classification table unmaintainable; the owner choosing a per-installation custom document (option 4) after a policy review.
## Addendum from implementation (phase 2)
- **Audit.** Plan and run records of a preset carry the constant preset id in the `exec` block (`preset`). The writer accepts only an id from the preset registry, so no user text can enter the field. The schema change is additive and skipped when empty, so earlier records keep their hash. The owner approved it.
- **Base64 is not confidentiality.** The rows are encoded to keep them inert in shell code, not to hide them. They are visible in Systems Manager command history, CloudTrail request data and on the node. The user guide says so. The audit file holds no host and no port.
- **Host rule.** Labels of letters, digits, `_` and `-` separated by `.` with no empty label and no label that starts or ends with `-`, or an IPv6 literal that `std::net::Ipv6Addr` parses. The script checks a looser subset of the same characters as a second line of defence.
- **Output.** The raw output is shown without control characters (other than line feed and tab) and without Unicode bidirectional controls, as text children only.
- **Review.** The review decodes the rows from the command text itself and a test requires that they equal the validated rows.
- **Shell.** The script is POSIX `sh` and also runs under dash. Bash is used only through `bash -c` for the `/dev/tcp` path, after `command -v bash`.
