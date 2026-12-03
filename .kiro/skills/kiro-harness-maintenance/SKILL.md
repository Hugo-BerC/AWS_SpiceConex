---
name: kiro-harness-maintenance
description: Add, change or validate Kiro agents, skills, steering, hooks, specs and workflows in this repo using the verified formats. Use when editing anything under .kiro/ or when Kiro is upgraded.
---
# Kiro harness maintenance
Formats are in `docs/12-kiro-capabilities.md`. Design is in `docs/13-agent-and-skill-design.md`.
## Procedure: add or change an agent
1. Check `docs/13` for an existing role that covers it. Add an agent only when purpose, paths and tools differ from every existing one. Record the justification in `docs/13`.
2. File `.kiro/agents/<name>.md`, front matter with `name`, `description`, `tools` (tags), `includeMcpJson: false`, `includePowers: false`, `resources` (steering `file://` and `skill://`), `permissions.rules` (write scope).
3. List at least one substantive skill in `resources`.
## Procedure: skill, hook, workflow
- Skill: `.kiro/skills/<name>/SKILL.md`, name equals the directory, sections Procedure, References, Validation.
- Hook: JSON `{version:"v1", hooks:[...]}` in `.kiro/hooks/<id>.json`, command `node .kiro/hooks/scripts/<x>.mjs`. Idempotent, fast (typically under 5 s), and any file it writes must not retrigger it without a no-change check.
- Workflow: `.kiro/workflows/<name>.workflow.json`. Agents must exist. A step with `artifacts` needs an agent with write tools. Reference the autonomy steering in each prompt.
## References
`docs/12-kiro-capabilities.md`, https://kiro.dev/docs/hooks/ , https://kiro.dev/docs/skills/
## Validation
`node .kiro/hooks/scripts/validate-kiro-config.mjs --all` prints `OK` and exits 0. Then check the hook trace (`docs/14-hooks-and-verification.md`) to confirm hooks still fire after a Kiro upgrade.