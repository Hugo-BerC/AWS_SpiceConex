# Security review: B2 Phase 0 (guard-worktree hook), round 2
VERDICT: APPROVED
Range: `origin/main...HEAD` in `.worktrees/b2-connectivity`, commits 316e1d1, 334bff7 (round 1 report) and 9735a84 (fixes). Round 1 (CHANGES_REQUESTED) is in git history at 334bff7.
Method: read the diff and the recorded results in the commit messages (17/17 tests pass, validator OK, smoke on real paths). I did not re-run the suites. I ran 25 read-only probes of `guard-worktree.mjs` against a fake checkout in the system temp dir (marker present, junction created, directory deleted afterwards). Nothing was written to the owner's checkout.

## Round 1 blocking findings: status
1. **Fixed.** `tool_call` is unwrapped (`tool_id`, `arguments`). Probes: `tool::fs_append` and `tool::delete_file` on the main root exit 2, the same call into the worktree exits 0, and `arguments.file` is also caught.
2. **Fixed.** With cwd = main, every non-flag token after a write verb is a target, and segments split on `|`. Probes: `echo hi > README`, `"x" | Out-File -FilePath README`, `cmd /c "echo hi>README"`, `copy a b` exit 2. From a worktree cwd, `..\..\a.md` and `..\..\docs\a` exit 2.
3. **Fixed.** `{}` and garbage stdin with a marker exit 2. Without a marker the hook allows (recorded in the commit's tests).
4. **Fixed.** A junction `.worktrees/w/jn` pointing at `<main>/docs` exits 2. `\\?\` handling and `realpath.native` are in `real()`. A forward-slash spelling of the main path exits 2.

## Findings (all non-blocking)
1. **NON-BLOCKING. Download and extract tools are not write verbs.** With cwd = main, exit 0 for `curl -o foo URL`, `Invoke-WebRequest -OutFile foo`, `tar -xf a.tar`, `Expand-Archive a.zip -DestinationPath out`, `unzip a.zip`. Smallest fix: add `curl|wget|iwr|invoke-webrequest|irm|invoke-restmethod|tar|unzip|expand-archive|7z|git-less` to `WRITE_VERBS`. Backlog together with B75.
2. **NON-BLOCKING. Two path spellings are not resolved.** A UNC loopback path (`\\localhost\c$\...\main\a.md`) and an MSYS path (`/c/<user>/.../main/a.md`) exit 0. Kiro's tools here are PowerShell and Windows paths, so exposure is low. Smallest fix: map `\\localhost\X$\` and `\\127.0.0.1\X$\` to `X:\`, and `/x/` to `X:\` on win32, before `key()`.
3. **NON-BLOCKING. A `tool_call` with a missing or unknown `tool_id` is allowed.** Probe: `tool_call` with only `arguments.path` in main exits 0. Smallest fix: when a marker is active and `tool_name` is `tool_call`, run `collectPaths` on `arguments` whatever the `tool_id`, or block if `tool_id` is empty.
4. **NON-BLOCKING. Variable paths are invisible from a worktree cwd.** `Set-Content -Path $env:G\a.md x` with cwd in the worktree exits 0. The `$`/`%` denial applies only when cwd is the main checkout. Already listed in the limits of docs/14.
5. **NON-BLOCKING. Marker removable by the constrained agent, and build tools unchecked.** `.agents/tasks/**` is writable, so the marker can be deleted. `cargo build` and `npm ci` from the main cwd exit 0. Both are documented in docs/14 and tracked in B75.
6. **NON-BLOCKING. Fail-closed has one deliberate gap.** If the marker is absent or older than 12 h, everything is allowed. This matches the owner-work requirement. A long workflow (over 12 h) silently loses protection. The setup step could touch the marker periodically, or the final step should be the only deleter.

## Checklist
| Line | Result | Evidence |
|---|---|---|
| Dependency rule | n/a | No Rust or Cargo change. |
| IPC contract | n/a | No Tauri command or capability change. |
| Credentials | n/a | The script reads no credential. `trace` logs decision, tool and target only, and is off unless `.kiro/run/trace.on` exists. |
| Redaction | n/a | No new free-text path. The block message echoes the target path only. |
| Audit | n/a | Not an Access operation. |
| Context | n/a | |
| Processes | pass | The hook spawns nothing. No shell string building. |
| IAM | n/a | No policy file touched. |
| Supply chain | pass | No dependency. Node built-ins only. |
| Hooks and permissions | pass | `guard-shell.json`, `format-on-save.json`, `validate-kiro-config.json`, `cleanup-agent-processes.json` are not in the diff. The new hook has matcher `.*` and a 5 s timeout. The validator change allows `includeMcpJson: true` only for `aws-ssm-specialist` and `security-reviewer`, keeps `includePowers: false` everywhere, and leaves agent files unchanged. This is a narrow, named exemption, not a weakening of the rule for other agents. |
| Guard bypass review | pass | Round 1 blockers 1 to 4 closed and probed. Remaining items above are low exposure. |

## Behaviour change for the owner
None while no marker exists. With a stale marker (under 12 h) the owner's own writes in the main checkout are blocked, and the message names the marker file to delete.

## Not reviewed
- Real Kiro IDE delivery of `tool_call` events and the exact hook stdin shape (only synthetic stdin).
- The setup and final steps that create and delete the marker (not in this diff).
- 8.3 short names (no probe).
- Dependency audits: no dependency change.
- The content of `guard-worktree.test.mjs` beyond the commit-message counts.
