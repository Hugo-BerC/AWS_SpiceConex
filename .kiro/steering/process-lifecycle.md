---
inclusion: auto
name: process-lifecycle
description: Work lifecycle for agents and rules for starting, tracking and cleaning up background processes and local child processes. Use when starting dev servers, watchers, builds or long-running commands, and when planning phased work.
---
# Process lifecycle
## Work lifecycle (one feature)
1. **Spec**: `.kiro/specs/<name>/` has requirements with measurable criteria, design that cites the ADRs, and tasks. Owner: `architect`.
2. **Implement**: one task at a time on a branch, by the agent that owns the paths (see `docs/13-agent-and-skill-design.md`). Commit per task.
3. **Validate**: `qa-engineer` runs the gates and maps criteria to tests.
4. **Review**: `security-reviewer`, independent of the author, writes `docs/reviews/<spec>-review.md` and a verdict. Fix blocking findings once, backlog the rest.
5. **Release**: `release-devsecops` prepares. The owner publishes.
## Background processes
- Prefer single-run commands (`cargo test`, `npm test -- --run`). Never use watch mode or a dev server in a verification step.
- If a process must stay up (dev server, stub plugin, mock backend), start it through the job tool, record `{pid, command, startedAt, scope}` in `.kiro/run/<name>.pid.json` with `scope: "turn"` for processes that should die when the turn ends, and stop it yourself when done.
- The `cleanup-agent-processes` hook stops only entries whose `scope` is `turn` and whose recorded pid still runs the recorded command. It never kills by name or by port.
- Local child processes the app starts (Session Manager plugin) are owned by `exec` and stopped by `stop` and `stop_all` (docs/10 section 5), not by hooks.
- Before ending a task, list what you started and confirm each is stopped. State it in the final message.