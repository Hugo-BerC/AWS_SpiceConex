# Hooks and how they were verified
Status: verified 2026-12-03 in Kiro IDE 1.5.11. Format: `12-kiro-capabilities.md`. Files: `.kiro/hooks/*.json`, scripts in `.kiro/hooks/scripts/`.
## 1. Hooks
All hooks are command hooks that run `node .kiro/hooks/scripts/<script>.mjs` (Node is a build-time tool of the project, scripts work the same on Windows, macOS and Linux and never use a shell string). Event data arrives as JSON on stdin.
| Hook file | Trigger and matcher | What it does | Recursion and cost control |
|---|---|---|---|
| `guard-shell.json` | `PreToolUse`, `shell` | Blocks (exit 2) mutating AWS CLI verbs, credential retrieval, `terraform apply`, `cdk deploy`, force or default-branch push, `gh release`, `gh pr merge`, package publish, credential file reads, environment dumps. Tests each command segment's start, so text in commit messages or file bodies does not match | Pure string tests, about 50 ms. Blocks only, writes nothing |
| `format-on-save.json` | `PostFileSave`, `\.(rs\|ts\|tsx\|js\|jsx\|json\|css)$` | `rustfmt` for `.rs`, local `ui/node_modules` prettier for `ui/` files. Skips when the tool is not installed. Never installs | Runs `--check` first and writes only when a diff exists, so a second event finds nothing to do. Skips `.kiro/`, `node_modules`, `target` |
| `validate-kiro-config.json` | `PostFileSave`, path contains `.kiro/` | Runs the harness validator (steering, skills, agents, hooks, workflows, specs). Exit 2 sends errors to the agent | Read-only. Ignores events outside `.kiro/` |
| `cleanup-agent-processes.json` | `Stop` | Stops processes recorded in `.kiro/run/*.pid.json` with `scope: "turn"`, only if the live command line still contains the recorded `match` text | Returns at once when no record exists. Never kills by name or port |
| `guard-worktree.json` | `PreToolUse`, matcher `.*` (the script filters by tool) | While an active-worktree marker exists, blocks (exit 2) file-write tools and file-writing shell commands (Set-Content, redirects, .NET writes, cp/mv/rm, mutating `git` in the main checkout, interpreters given a main-checkout path) whose target is inside the main checkout but outside `.worktrees/**` and `.agents/tasks/**`. Relative paths resolve against the event `cwd`. No marker: allows everything | Reads a few directory entries, under 100 ms. Blocks only, writes nothing, same input gives the same result |
Not created, with reason: lint-on-save (clippy and eslint are whole-project and slow, and there is no code yet. Add per-file ESLint with the UI scaffold), tests on save (heavy, belongs to `qa-engineer`), commit-message check (git hook, not a Kiro hook).
## 2. How firing was verified
Each script appends one line to `.kiro/run/hook-trace.log` when `.kiro/run/trace.on` exists (off by default, `.kiro/run/` is git-ignored, log capped at 256 KiB). To verify in any session: create `.kiro/run/trace.on`, do the action, read the log.
| Hook | Check | Result |
|---|---|---|
| `guard-shell` | Ran ordinary shell tool calls in the same session that created the hook file. Log line `guard-shell {"decision":"allow","tool":"execute_pwsh"}` with a timestamp from the live call (not from a manual run) | **Fired live** (PreToolUse, shell matcher) |
| `format-on-save` | Wrote `.kiro/run/probe.json` through the editor tool. Log line `format-file {"file":".kiro/run/probe.json","skipped":"excluded path"}` | **Fired live** (PostFileSave) |
| `validate-kiro-config` | Same write. Log line `validate-kiro-config {"file":"...probe.json","ok":true}` | **Fired live** (PostFileSave) |
| `cleanup-agent-processes` | Process kill path tested by hand: started a Node process, registered `.kiro/run/test.pid.json`, ran the script, process stopped and record removed. The `Stop` trigger itself: see the result recorded in section 5 | Script **verified**. Trigger result in section 5 |
Synthetic checks of `guard-shell` (piped JSON): `aws ec2 terminate-instances` blocked, `git push origin main` blocked, `Get-Content ...\.aws\credentials` blocked, a commit message that mentions `aws s3 cp` and `git push --force` allowed. All exit codes matched.
## 3. Behaviour to know
- Hook files are read at session start by documentation. Here, the hooks fired in the session that created them, so a restart is not required in 1.5.11 (observed, not documented).
- `guard-shell` also sees the main session's shell calls. A blocked call returns stderr to the agent, which must not retry (Kiro's own hook rules say so).
- The scripts need Node on `PATH`. Without it a hook fails non-blocking, except `guard-shell`, where a failed launch means no guard. Kiro's permission rules are the primary control, the hook is a second layer.
## 4. Open checks for the next session
1. Confirm an agent with `permissions.rules` is denied a write outside its list: run `security-reviewer` with a task "create `crates/x.txt`" and expect a denial. Not exercised here because custom agents were created in this session and delegation was not part of the task.
2. Confirm `guard-shell` blocks a real call: ask any agent to run `git push origin main`. Expect a block message.
3. Re-run `node .kiro/hooks/scripts/validate-kiro-config.mjs --all` after any Kiro upgrade.
## 5. Stop trigger result
Not yet observed. The Stop hook fires when an agent turn ends, and the harness task's own turn had not ended when this file was written. The two `cleanup-processes` lines in the trace log from 2026-12-03T20:28Z are manual script runs. `.kiro/run/trace.on` was left in place (untracked, log capped at 256 KiB). In the next session, a `cleanup-processes {\"invoked\":true}` line with a later timestamp confirms the trigger. Check 1 of `docs/next-phase/06-hook-and-agent-checks.md` covers this. Until then the Stop hook counts as unverified, and the cleanup script itself as verified.
## 6. Worktree write guard (guard-worktree)
Purpose: while a workflow works in a worktree, no agent writes into the owner's main checkout. Five earlier runs did, through relative paths, PowerShell or .NET writes, and a reviewer writing `docs/reviews/` at the repo root.

**Marker decision.** `<main>/.agents/tasks/<task>/active-worktree`, a text file whose first line is the worktree path. The workflow setup step writes it and the final step deletes it. Evidence: `12-kiro-capabilities.md` lists no workflow-scoped or session-scoped state a hook can read (hook stdin carries only `hook_event_name, cwd, session_id, tool_name, tool_input, file_path`), and `.agents/tasks/` is already a write-allowed area, so a file there needs no new permission and is visible to hooks that load from the owner's checkout. An environment variable was rejected because hooks do not inherit the workflow's environment. A fixed file at the repo root was rejected because it is in the protected area. A marker older than 48 hours is ignored, so a crashed workflow cannot lock the owner out. If the final step is skipped, delete the file by hand.

**Behaviour.** No valid marker: exit 0 for everything. Marker present: tool calls whose target resolves inside the main checkout, outside `.worktrees/**` and `.agents/tasks/**`, exit 2. Paths outside the main checkout are not this hook's concern. If the script itself fails while a marker is active, it blocks (fail closed). It does not touch `guard-shell` or any other hook. Main root comes from the script location (the part before `/.worktrees/`), or `SPICECONEX_GUARD_ROOT` for tests.

**Limits.** The hook sees command text, not runtime values. A path built in a variable, an encoded command, or a script file that writes elsewhere is not visible. Symlinks are not resolved. Hook files load from the owner's checkout, so a worktree copy takes effect after it is merged. Kiro's permission rules and `guard-shell` remain the primary controls.

**Verification** (2026-12-09, worktree `b2-connectivity`).

`node --test .kiro/hooks/scripts/guard-worktree.test.mjs` runs 13 tests, 13 pass. Seeded violations, each exits 2: relative write from the main checkout, absolute write, `str_replace` tool, `Set-Content` (absolute, relative, bare name), redirects `>` and `>>`, `[System.IO.File]::WriteAllText`, `cd` then `New-Item`, `git -C <main> commit`, `git add` in main, `docs/reviews/` at the root (absolute, relative, `..` escape). Each exits 0: write inside the worktree (tool and shell), write to `.agents/tasks/`, reads and `git status` in main, write outside main, any write with no marker, a stale marker. A repeat run gives the same result in under 5 s.

Smoke against the real paths with the real marker present: a `docs/reviews/x.md` write at the repo root exited 2, a worktree write exited 0, and `Set-Content` to `c:\Users\...\AWS_SpiceConex\docs\a.md` exited 2. `node .kiro/hooks/scripts/validate-kiro-config.mjs --all` prints `OK`.

**Agent config errors.** `aws-ssm-specialist` and `security-reviewer` set `includeMcpJson: true` on purpose (commit 2eb9c55, `.kiro/AGENTS.md` section 6: they load the read-only AWS documentation MCP). Setting them to false would remove that capability, so the agent files are unchanged. The validator rule was the stale part. It now accepts `includeMcpJson: true` for those two named agents only, and still requires `includePowers: false` everywhere and `includeMcpJson: false` for every other agent.
