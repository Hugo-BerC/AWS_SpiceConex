# fix-profiles security review

Range: `origin/main...HEAD` (one commit, 24 files). Verdict: **APPROVED**. No blocking finding.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule | pass | `core` gains only types and a default trait method in `ports.rs` (no fs, no adapter import). File reading stays in `crates/auth/src/export.rs`. Commit records `check-deps` ok. No `Cargo.toml` change in the diff. |
| IPC | pass | `list_profiles` takes no input. It returns `ProfileListDto`. The state is a fixed five-value string from an enum (`dto.rs`). Reasons are `SkipReason::text()` constants. `select_context` still validates by membership in the discovered list. No change to capabilities, CSP or the command list. |
| Credentials | pass | The parser keeps key names only, lower-cased, and never a value (`profiles.rs` `entries[*i].1.push(key...)`). Test `report_keeps_no_values_and_bounds_its_size` seeds `AKIACANARY...` and a fake secret and checks the dump. `~/.aws/credentials` is not read. No `set_var`. Profile kind is derived from key names, not secret-bearing values. |
| Redaction | pass | `source_path` and each skipped `header` pass `redact` in `ProfileListDto::from`. Test `profile_list_dto_redacts_path_and_headers_and_uses_fixed_reasons` is a canary on both new free-text fields. Skip reasons are not free text. |
| Audit | n/a | Inspect-class read, no Access operation. |
| Context | n/a | No context mutation. Profile names pass through the existing membership check. |
| Processes | pass | No spawn change. The CLI child already honoured `AWS_CONFIG_FILE`. |
| IAM | n/a | No AWS call, no policy change. |
| Supply chain | pass | No new dependency. Commit records `cargo deny`, `cargo audit` (1 allowed chrono warning, existing), eslint, tsc, vitest and scans ok. |
| Hooks and permissions | pass | No `.kiro` change in the diff. |

## Trust-boundary points checked

- Path resolution (`cli.rs resolve_config_path`): `AWS_CONFIG_FILE`, then home. Empty values count as unset. `~` and `~/` expansion only, `~user` is not expanded, which matches the CLI. The environment belongs to the user's own process, so it is not an external trust boundary. The path is only read, never written or executed, and is shown as text.
- Parsing: bounded output (50 skipped sections, 64-character headers, 128-character profile names, control characters rejected or stripped). Invalid UTF-8 is read lossily. Malformed input skips a section and cannot panic: indexing uses `find(']')` on byte offsets of ASCII characters, which is safe.
- UI (`ProfileDiscovery.tsx`): rendered as React text, no HTML injection.
- Troubleshooting commands in `docs/20-troubleshooting.md`: `echo $HOME`, `ls -ld`, `grep` limited to lines starting with `[`, `head -c 3 | xxd`, `aws configure list-profiles`. None prints a value from the file and none calls AWS. Caveat: a header line can contain arbitrary text, so the user should look before sharing it. The doc already asks for headers only. The requested diagnostic lives in this doc, not under `docs/release/`.

## Non-blocking findings (backlog)

1. The config file is read whole with `tokio::fs::read` and has no size limit. Impact is low: the path is user-controlled, and only a pathological `AWS_CONFIG_FILE` such as a device or FIFO would hang or exhaust memory. Smallest fix: open, check `metadata().is_file()` and a cap such as 1 MiB, report `Unreadable` above it.
2. The number of profiles returned is not capped (skipped sections are). Smallest fix: cap at a few thousand. Cosmetic risk only.
3. The displayed path contains the OS user name. This is local, to the same user, so it is accepted, and it is the intended feature. `redact` removes only secret shapes. Keep it out of "Copy diagnostics" unless the user opts in.
4. A skipped header is user text. `redact` covers key shapes but not arbitrary sensitive words. Accepted: the headers come from the user's own file and are shown only to that user.

## Not reviewed

I did not re-run the suites and I read the coder's recorded results from the commit body. I did not read the owner's real `~/.aws/config`. The root cause on the owner's Mac is unconfirmed (the commit says so). I reviewed the UI diff (`App.tsx`, `ContextBar.tsx`, state, styles, tests) only for rendering and data flow, not visual layout. The macOS launch-from-Finder environment behaviour was not tested.

## Re-review of HEAD 4a8730d (round 2)

Range: `origin/main...HEAD`, code-relevant commits `a35f01f` and `4a8730d`, plus the first review commit. Verdict: **APPROVED**. No blocking finding.

- `4a8730d` changes `docs/20-troubleshooting.md` text and adds one parser test (`profiles.rs`: a bare `[name]` header in the config is `UnknownSection`). No production code changed, so the checklist results above hold.
- The new doc text says the app never reads the shared credentials file. This matches the code: `read_report` opens only the resolved config path, and `parse_config` keeps lower-cased key names, never values.
- Path flow re-checked: `resolve_config_path` (env `AWS_CONFIG_FILE`, `~` expansion, `HOME` or `USERPROFILE`) is read-only. The result is displayed through `redact` in `ProfileListDto::from`. Skip reasons are fixed strings from `SkipReason::text()`.
- The four non-blocking findings above stay in the backlog (no file size cap or `is_file` check, no cap on profile count, OS user name visible in the path, user text in skipped headers). None is a new exposure or a rule break.
- Not reviewed: the recorded test results in the commit bodies were read, not re-run. The owner's real Mac and AWS config were not inspected. The requested diagnostic is in `docs/20-troubleshooting.md`, not `docs/release/`.
