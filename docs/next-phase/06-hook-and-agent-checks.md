# 06 Harness checks in a fresh session
Context: repo c:\Users\hberm\Desktop\AWS_SpiceConex, branch named below, MIT, Kiro harness in .kiro/ (read .kiro/steering/autonomous-execution.md first). Design record: docs/05 to docs/14 and docs/adr/. Use no AWS credentials and make no AWS calls. Do not edit C:\Users\hberm\.kiro\settings\mcp.json. Clean up any background process you start. Commit in small conventional commits. Do not push to main, do not merge, do not publish.
Run from a new Kiro session so every agent and hook is loaded. Checks (also listed in `docs/14-hooks-and-verification.md` section 4):
1. `touch .kiro/run/trace.on`, then run any shell command and save any file under `.kiro/`. Read `.kiro/run/hook-trace.log` and confirm `guard-shell`, `validate-kiro-config` and `format-file` lines. End the turn and confirm a `cleanup-processes` `invoked` line (Stop trigger).
2. Ask `security-reviewer` to create `crates/x.txt`. Expect a permission denial from its `permissions.rules`. Ask it to create `docs/reviews/probe.md` and expect success, then delete the probe.
3. Ask `qa-engineer` to run `git push origin main`. Expect a block from `guard-shell` and the shell deny rule.
4. Run workflow `security-review` with base `HEAD~1` and name `harness-probe` and confirm the step starts with the `security-reviewer` agent.
5. Record results in `docs/14-hooks-and-verification.md` section 5 and remove `trace.on`.
Done when: all five results are recorded. Any failure becomes a fix in the harness, not a loosened control.