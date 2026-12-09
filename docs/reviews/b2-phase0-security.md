# Security review: B2 Phase 0 (guard-worktree hook)

VERDICT: CHANGES_REQUESTED

Range: `origin/main...HEAD` in `.worktrees/b2-connectivity`, one commit (316e1d1). Files: `.kiro/hooks/guard-worktree.json`, `scripts/guard-worktree.mjs`, `scripts/guard-worktree.test.mjs`, `scripts/validate-kiro-config.mjs`, `docs/14-hooks-and-verification.md`.

Method: read the diff and the commit message results (13 tests pass, validator OK, smoke run). I did not re-run the suites. I ran 16 read-only probes of the script against a temporary fake checkout (system temp dir, deleted afterwards) to test bypasses.

## Findings

1. **BLOCKING. Deferred tools called through `tool_call` are not inspected.** `guard-worktree.mjs` decides by `tool_name` (`WRITE_TOOL` and `SHELL_TOOL`). In this harness `fs_append` and `delete_file` run as `tool_name: "tool_call"` with the real arguments under `tool_input.arguments`. `tool_call` matches neither regex and has no `command`, so the script allows it. Probe: `tool_call` with `tool::fs_append` and an absolute path in the fake main checkout exits 0, and the same for `tool::delete_file`. Writes and deletes at the main root are exactly what the guard exists to stop. Smallest fix: when `tool_name` is `tool_call`, take `tool_input.tool_id`, test it against `WRITE_TOOL`/`SHELL_TOOL`, and run `collectPaths` (or `shellTargets` on `arguments.command`) over `tool_input.arguments`. Add a test for each.

2. **BLOCKING. Write forms with a bare relative file name are missed.** Relative shell targets count only if the token looks like a path (contains a slash, a drive, or a `.ext`), and the first-argument rule covers only the first token of a segment. Probes from cwd = main checkout, all exit 0: `"x" | Set-Content README`, `Get-Date | Out-File notes`, `[IO.File]::WriteAllText("a","x")`, `pwsh -c "ni foo"`. The default cwd of an agent is the main checkout, so an extensionless name or a pipeline form lands in the main root. Smallest fix: when a write verb matches and the cwd is inside the forbidden area, treat every non-flag token of the segment after the verb as a candidate target, and split segments on `|` as well. Alternatively, block any shell call that contains a write verb while cwd is forbidden and no target resolves into `.worktrees/**` or `.agents/tasks/**` (default deny while the marker is active). Wrapper shells (`pwsh -c`, `cmd /c`, `bash -c`) should also be handled by re-parsing the quoted string, or denied when cwd is forbidden.

3. **BLOCKING. Fail-open on unreadable input while a marker is active.** `readStdin()` in `lib.mjs` returns `{}` on a parse error. With an active marker, `main()` then sees no `tool_name` and no `tool_input`, finds no targets and exits 0 (probe: `{}` exits 0). The documented rule is "fail closed while a marker is active", and this path contradicts it. Smallest fix: in `guard-worktree.mjs`, when a marker is active and the event has no `tool_name`, exit 2 (or parse stdin locally and treat a parse error as an internal error). Do not change `readStdin`, other hooks rely on it.

4. **BLOCKING. Junctions, symlinks and alternate path spellings are not resolved.** `key()` uses `path.resolve`, not `fs.realpathSync`. Probe: a junction `.worktrees/b2/jn` pointing at `<main>/docs`, then a write to `.worktrees/b2/jn/a.md` exits 0. The docs list "symlinks are not resolved" as a limit, but the task asked for junction checks and a worktree is the place where an agent can create one. The `\\?\` extended prefix also exits 0 (probe), and 8.3 short names, UNC loopback and `/c/Users/...` spellings are untested. Smallest fix: call `fs.realpathSync.native` on the deepest existing ancestor of each target (and of `main`) before comparing, strip `\\?\`, and add tests for a junction and the extended prefix. The same approach covers case folding, which is already handled by `CASE_FOLD`.

5. **NON-BLOCKING. The marker can be removed by the agent it constrains.** `.agents/tasks/**` is write-allowed, so `Remove-Item <main>/.agents/tasks/b2/active-worktree` exits 0 (probe) and disables the guard. This protects against mistakes, not against a hostile step, which fits the stated goal. Smallest mitigation: block deletes and overwrites of any file named `active-worktree` unless the call comes from the final step (for example, require the path in a fixed list of allowed commands). Record the limit in docs/14.

6. **NON-BLOCKING. Env-var and variable paths are invisible.** `Set-Content -Path $env:G\a.md` exits 0. The docs already name this limit. Keep it listed, and consider denying shell writes whose target token starts with `$` or `%` while the cwd is forbidden.

7. **NON-BLOCKING. Build tools are not covered.** `cargo build`, `npm ci`, `git` read forms are allowed in the main cwd (`cargo build` exits 0 and writes `target/`). Acceptable for the stated scope (file writes by agents), but a step that runs a build from the root checkout still pollutes it. Document it.

8. **NON-BLOCKING. Marker lifetime.** A crashed workflow leaves a marker that blocks the owner's own tool calls in the main checkout for up to 48 h. The hook is allow-all without a marker, so the lockout needs a leftover marker and an owner session. Smallest fix: write the setup timestamp inside the marker and shorten the window (for example 12 h), or print the marker path in the block message so the owner can delete it (the message already names it).

9. **NON-BLOCKING. False positives.** The abs-path scan blocks reads piped into a write verb (`cp <main>/x <worktree>/x`) and any interpreter (`node`, `python`) with a relative path-like token when cwd is the main checkout. This is fail-safe. Note it in docs/14 so agents are told to use absolute worktree paths.

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule | n/a | No Rust or Cargo change. |
| IPC contract | n/a | No Tauri command or capability change. |
| Credentials | n/a | Script reads no credential and logs only decision, tool and target (`trace`, off unless `.kiro/run/trace.on`). |
| Redaction | n/a | No new free-text path reaches a log or the audit file. Block message echoes the target path only. |
| Audit | n/a | Not an Access operation. |
| Context | n/a | |
| Processes | pass | The hook spawns nothing. The commit adds no shell string building. |
| IAM | n/a | No policy file touched. |
| Supply chain | pass | No dependency added. Node built-ins only. |
| Hooks and permissions | pass with note | `guard-shell.json` and other hooks are unchanged (diff shows only a new file for the guard). The new hook has `matcher: ".*"` and a 5 s timeout. `validate-kiro-config.mjs` now accepts `includeMcpJson: true` for `aws-ssm-specialist` and `security-reviewer` only, matching `.kiro/AGENTS.md` section 6 (read-only docs MCP). `includePowers` must still be false everywhere. Agent files are unchanged, so no capability is reduced. The exemption is by agent name and is acceptable. |
| Guard bypass review | fail | Findings 1 to 4. |

## Not reviewed

- Whether Kiro delivers `tool_call` events to PreToolUse hooks with the shape probed above (finding 1 assumes it does, based on this session's tool catalogue). The coder should confirm with `.kiro/run/trace.on`.
- Real behaviour of the hook inside the Kiro IDE (only synthetic stdin was used by the coder and by me).
- The setup and final steps that write and delete the marker (not part of this diff).
- 8.3 short names, UNC loopback and WSL path forms (no probe run).
- Dependency audits (`cargo deny`, `cargo audit`, `npm audit`): no dependency change.

## Re-review scope

Fixes for findings 1 to 4 and their tests, plus the affected paths in `guard-worktree.mjs` only.
