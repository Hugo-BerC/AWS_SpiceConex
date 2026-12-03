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
