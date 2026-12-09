# Security review: B2 Connectivity preset, phase 1 (spec and design)

VERDICT: APPROVED

Scope: `git diff origin/main...HEAD` in `.worktrees/b2-connectivity`. Phase 1 files: `.kiro/specs/connectivity-preset/{requirements,design,tasks}.md` and `mock.html`, `docs/adr/0015-fixed-script-presets.md`, the ADR-0014 header line, backlog B75, `docs/release/m8-checklist.md`. The phase 0 hook is covered by `docs/reviews/b2-phase0-security.md` and is not re-reviewed here.

This is a design review. No implementation exists yet, so the script, encoder, parser and IPC code are not reviewed. The sketch in design section 4 is the only script text. The conditions below apply to phase 2.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule | pass | design 2: domain and parser in `core`, script via `include_str!`, no new crate, no change in `crates/aws`. |
| IPC | pass | design 2, req 5.1, 5.2, 5.9: two new commands. Neither takes script, document or parameters. Validation at the boundary and in `ConnectivityRows::new` (1.5). Tasks require the allowlist and capability tests with the 2 new names. |
| Credentials | n/a | No credential path touched. |
| Redaction | pass | 4.8: raw output goes through `core::redact` with a canary test. 5.8: a canary host is absent from audit and log. Error text carries only the row index and rule name (design 3). |
| Audit | pass | 5.8: the existing four records, no schema change. Audit-first and fail-closed are covered by test 5.3 (`preset_audit_unavailable_sends_zero`). |
| Context | pass | 5.3 lists `GenerationChanged`, `ContextInvalidated`, `TargetsChanged`, `PlanExpired`. The plan path is the same internal routine as `plan_command` (design 5). |
| Processes | pass | The app spawns nothing. The script passes values as separate quoted arguments after `--` (design 4, step 5). |
| IAM | pass | 5.7: the policy file hash is compared with `origin/main`, the `AwsApi` method list is snapshotted, and the policy-matches-code test is unchanged. The one extra read, `GetCommandInvocation` per node, is already in `ssm:GetCommandInvocation` of the existing policy. |
| Supply chain | pass | No dependency. `base64` is used only if already in `Cargo.lock`, otherwise about 20 lines of own code with a round-trip property test (design 2). |
| Hooks and permissions | pass | ADR-0014 gets one addendum line. No confirmation step is added or removed. See finding 9 for the validator change. |

## Focus areas

**Shell injection (fixed script plus one encoded parameter): sound.** Three independent layers.
1. The allowed host set is inert in shell, in `/dev/tcp/<host>/<port>` and in URLs (design 3). The set is letters, digits, `_`, `-`, `.`, and hex digits, `:` and `.` for IPv6. There is no whitespace, quote, `$`, backtick, `/` or `%`, and no leading `-` or `.`.
2. The only app-to-shell channel is one `DATA='<base64>'` line. The base64 alphabet has no quote, backslash, `$`, backtick or space. The builder re-checks the charset and fails closed (2.2). The non-data text must equal the pinned constant (2.3, 2.4).
3. The script decodes the data, re-validates each row with its own patterns, and passes values only as separate arguments (ADR-0015 point 3). A forced-bypass test runs the real script with hostile rows against a stub `PATH` (2.7, 2.8).

Row separators cannot be forged. Host has no whitespace, so `host<space>port<LF>` splits unambiguously. Extra fields land in `port` and fail its decimal re-check.

**Encoding choice: appropriate.** Standard base64 with padding, no line breaks, max 6,936 characters for 20 by 253. That is inside the 100-line and 32 KiB Run Command limits (2.5). Base64 is an encoding for safe transport and gives no confidentiality (finding 3).

**Output handling: adequate.** The grammar is closed. The script never prints a host, unknown kinds map to `UNKNOWN`, bad indexes are ignored, and conflicts and missing rows are handled (4.2 to 4.5). A forged `OK` after `TOOL|none` is ignored. The parser never panics (4.9). Raw output is redacted and rendered as text children, with an `onerror` markup test (4.8). A compromised node can only mislabel its own rows, and the UI says "reported by the node" (4.10).

**No new AWS call or permission: confirmed by design and by tests 5.7.** The document is `AWS-RunShellScript`, class `ArbitraryCode`, unchanged.

**ADR-0014 controls: kept.** Execute mode, read-only refusal, plan expiry, target re-resolution, account check, audit-first, single-attempt send and cancel are inherited through one shared routine and proven by ten preset tests (5.3). No confirmation step is added, as ADR-0014 requires (5.4).

## Findings

1. NON-BLOCKING (condition for phase 2). The sketch needs bash features (`[[ =~ ]]`, `/dev/tcp`), but `AWS-RunShellScript` may run the script with `sh` (dash on Debian and Ubuntu). The design does not say how bash is guaranteed. Fix: begin the script with a bash shebang, or make step 1 test for bash and print `SCX1|TOOL|none` when it is missing. Add a stub-run test under `sh` or `dash`. Under dash the failure should end as `UNKNOWN bad_row` or `none`, never as a started tool. The behaviour of the SSM agent with a shebang is not verified here. Put it on the owner checklist (`docs/release/m8-checklist.md`).
2. NON-BLOCKING. Design 4 step 1 probes `/dev/tcp` by connecting to `127.0.0.1` port 1. That is a network action outside the listed rows, so it contradicts 3.6 ("only network action is the listed host and port"). Fix: either probe without connecting (`command -v timeout` and a bash `/dev/tcp` capability check that makes no connection) or reword 3.6 to allow the loopback probe, and update the 3.2 text "0 connection attempts" accordingly.
3. NON-BLOCKING. Base64 is not confidentiality. Hosts and ports are visible in the SSM command history, in the agent's local files on the node, and probably in CloudTrail (what CloudTrail keeps for `SendCommand` parameters is listed as not verified in doc 11). The audit stores a SHA-256 of the canonical parameters, and hosts and ports are low entropy, so that hash can be reversed by guessing. Fix: say so in the user guide section and in the review text. Optional: for presets, store only the preset id and the script hash in the audit, not the hash of the rows.
4. NON-BLOCKING. Raw output is capped by the 24,000-character AWS limit and redacted, but bidirectional override and other control characters are not stripped. Rendering as text prevents markup, not visual spoofing. Fix: remove C0 controls except LF and TAB, and Unicode bidi controls, before the DTO. Test it next to 4.8.
5. NON-BLOCKING. The review shows decoded rows. Show them by decoding the literal that is actually in the command text, not by re-printing the validated input. That way the review proves that what is sent equals what is shown. One test: decoded display equals the validated rows for all property-test inputs.
6. NON-BLOCKING. Open question 1 (a `preset` field in the audit). Recommendation: add the constant preset id. It is not user text, and it lets a reviewer tell fixed-script runs from custom runs. It is a schema change, so it needs a short ADR note and an owner decision. Flag for the owner: user-visible in the audit file only.
7. NON-BLOCKING. The static token test 2.6 is a denylist and is only a secondary control. The primary control is the pinned hash (2.4). State that in the test comment so nobody extends the denylist as if it were a guarantee. Make sure the Linux CI job that runs 2.8 and 3.x is required for merge, because those tests are skipped elsewhere.
8. NON-BLOCKING. IPv6 is checked by the character set `[0-9A-Fa-f:.]{2,45}` with at least two `:`. This accepts junk such as `:::::`. It is inert, so there is no safety effect. In the domain constructor, additionally parse with `std::net::Ipv6Addr`, and keep the script's pattern as the second check. A host like `1.2.3.4.5` is a valid name by the hostname rule and ends as `UNREACHABLE dns` or `UNKNOWN`. That is acceptable.
9. NON-BLOCKING. `validate-kiro-config.mjs` now accepts `includeMcpJson: true` for `aws-ssm-specialist` and `security-reviewer`. This is a validator relaxation, matched by agent name. It is part of phase 0, and the phase 0 review covers it. It is listed here only so the owner sees that a check was loosened and not only a config fixed.

## Not reviewed

- The script text, encoder, parser, IPC code, UI and demo fakes. They do not exist yet. Phase 2 needs a re-review limited to those paths and to the conditions in findings 1, 2 and 4.
- Behaviour of `nc`, `ncat` and bash on real nodes, and the SSM agent's shell and shebang handling. These are owner checklist items (3.7).
- `cargo deny`, `cargo audit`, `npm audit`. No dependency changed in this diff.
- `mock.html` was read only for its CSP meta (`default-src 'none'`) and for a script element. Its content is a static mock and is not shipped in the app.
- The phase 0 hook and tests (`guard-worktree.*`).
