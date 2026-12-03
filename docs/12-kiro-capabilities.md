# Kiro capabilities (verified)
Status: verified 2026-12-03 against the installed app and the official docs. This file is the source for every config format used under `.kiro/`. If Kiro is upgraded, re-run `node .kiro/hooks/scripts/validate-kiro-config.mjs --all` and re-check the "Evidence" column.
## 1. Installed environment
| Item | Value | How checked |
|---|---|---|
| Kiro IDE | 1.5.11, `Kiro.exe` under `%LOCALAPPDATA%\Programs\Kiro` | `resources/app/package.json` |
| Agent extension | `kiro.kiro-agent` 1.1.1122 | `extensions/kiro.kiro-agent/package.json` |
| User-level state | `~/.kiro/settings/{cli.json,permissions.yaml}`, `~/.kiro/agents/agent_config.json.example` only. No user MCP file, no user steering, no user skills, no installed Powers (`~/.kiro/powers/registries` empty, no `installed.json`) | directory listing |
| Local toolchain | Node 24, Python 3.14, PowerShell 7, Git, `gh`. **Missing:** `cargo`/`rustc`, `uv`/`uvx`, `aws` | `Get-Command` |
| Workspace permissions | A proposed workspace `permissions.yaml` exists at `.agents/tasks/phase1/permissions.workspace.yaml`. Kiro hard-denies agents writing the install target, so it is **not installed**. User-level `permissions.yaml` is untouched | file read |
Consequences: no Rust hook can run today (hooks degrade to a visible skip), uvx-based MCP servers cannot start, and AWS Powers that need credentials must stay uninstalled (task rule: no AWS credentials, no AWS calls).
## 2. Capability matrix
"Bundle" means the format was read from the installed `dist/extension.js` (authoritative for 1.5.11). "Docs" means the official page.
| Capability | Supported | Location and format | Evidence |
|---|---|---|---|
| Steering | Yes | `.kiro/steering/*.md` (workspace), `~/.kiro/steering/` (global, workspace wins). Front matter `inclusion: always \| fileMatch \| manual \| auto`, `fileMatchPattern` (string or list), `name`, `description` (needed for `auto`). `#[[file:relative/path]]` pulls a file in. **Custom agents do not get steering automatically**; list it in the agent's `resources` | Bundle (`Van` schema, steering prompt), [Steering](https://kiro.dev/docs/steering/) |
| Hooks | Yes (v1 JSON) | `.kiro/hooks/<id>.json`: `{ "version": "v1", "hooks": [{ name, description?, trigger, matcher?, action:{type:"command"\|"agent", command\|prompt}, timeout?, enabled?, confirm? }] }`. Triggers: `UserPromptSubmit, Stop, PreToolUse, PermissionRequest, PostToolUse, PreTaskExec, PostTaskExec, PostFileSave, PostFileCreate, PostFileDelete, SessionStart, PreCompact, PostCompact` (+ `SubagentStop` in CLI V3). Command hooks get JSON on stdin (`hook_event_name, cwd, session_id, tool_name, tool_input, file_path`). Exit 0 = stdout added to context; exit 2 blocks PreToolUse and UserPromptSubmit; other codes are non-blocking errors. Default timeout 60 s. Legacy `.kiro.hook` files are deprecated | Bundle (`o6e`, `UDa`, `Ydu`, hooks prompt), [Hooks](https://kiro.dev/docs/hooks/), [Hook types](https://kiro.dev/docs/hooks/types/) |
| Specs | Yes | `.kiro/specs/<name>/requirements.md` (or `bugfix.md`), `design.md`, `tasks.md`. Task list uses `- [ ]` items, run in dependency waves | [Specs](https://kiro.dev/docs/specs/) |
| Custom agents | Yes | `.kiro/agents/<id>.md` with YAML front matter and the system prompt as body (JSON form `.kiro/agents/*.json` also accepted). Front-matter keys accepted by the parser: `name, description, tools, excludedTools, model, effortLevel, includeMcpJson, includePowers, mcpServers, resources, permissions, welcomeMessage, hooks`. `tools` takes tags `read, write, shell, web, spec, subagent, context, @builtin, @mcp, @powers` or `*`. `resources` entries are `file://<path or glob>`, `skill://<path or glob>`, or knowledge-base objects. `permissions.rules[]` has `capability, match, exclude, effect(allow\|deny\|ask\|evaluate)` | Bundle (`xQr`, custom-agent-creator prompt), [Custom agents](https://kiro.dev/docs/custom-agents/) |
| Skills | Yes | `.kiro/skills/<name>/SKILL.md` (+ optional `references/`, `scripts/`). Name: `^[a-z0-9]([a-z0-9-]*[a-z0-9])?$`, 1 to 64 chars, no `--`. Description 1 to 1024 chars. Progressive disclosure: only name and description load at startup. Agents reach a skill with `skill://` resources. Also invocable as `/name` | Bundle (`B4e`, `Bya`), [Skills](https://kiro.dev/docs/skills/) |
| Powers | Yes | Installable bundles (`POWER.md`, `mcp.json`, `steering/`) from a registry (`https://prod.download.desktop.kiro.dev/powers/default_registry.json`, 170 entries). Install target `~/.kiro/powers/installed/<name>`. Agents see them only with `includePowers: true` or `@powers` | Bundle, registry fetched 2026-12-03 |
| MCP | Yes | Workspace `.kiro/settings/mcp.json`, user `~/.kiro/settings/mcp.json`; workspace wins. `{ "mcpServers": { name: { command, args, env, disabled, autoApprove, disabledTools } } }` (remote: `url, headers, oauth`). `${VAR}` expansion in `env`. Agent `mcpServers` override both | [MCP configuration](https://kiro.dev/docs/mcp/configuration/) |
| Permissions | Yes | Capability rules (`fs_read, fs_write, shell, web_fetch, web_search, mcp, subagent, skill, power, context, diagnostics`) with `match` and `exclude` globs. Priority `deny > ask > allow > evaluate`. User file `~/.kiro/settings/permissions.yaml`; per-workspace file under `~/.kiro/workspace-roots/<hash>/`. Agent files carry their own `permissions.rules` | [Permissions](https://kiro.dev/docs/permissions/), bundle |
| Workflows | Yes (setting `kiroAgent.workflows.enabled`) | `.kiro/workflows/<name>.workflow.json` or `.workflow.yaml`. Schema: `{name, description?, inputs{}, modelId?, effortLevel?, steps[]}`. Node types `step` (`id, agent, prompt, artifacts?, captureOutput?, completion?`), `repeat` (`steps, maxIterations, onMaxIterations, stopCondition\|stopWhen`), `sequence`, `parallel` (`branches, joinPolicy`), `watch`, `include`. Templates `{{input}}`, `{{step.output}}`, `{{artifacts.key}}`, `{{previous.output}}`. Limits: nesting 8, 50 step nodes. A step with `artifacts` needs an agent that can write files. No nested workflows. Step agents are workspace custom agents, shared agents (`semantic_reviewer`) or bundled `wf-*` agents; built-in sub-agents are refused | Bundle (`wf-workflow-creator` prompt, `WorkflowAgentNotAStepAgentError`) |
| Sub-agents | Yes | Built-in: `general-task-execution`, `custom-agent-creator`, context-gatherer. Custom agents run as sub-agents through `invoke_sub_agent` | Bundle |
Not verified and not relied on: the `~/.kiro/workspace-roots/<hash>/permissions.yaml` merge order with agent-level `permissions` (documented only as "both scopes"); Windows hook shell (commands here are written to run identically under `cmd`, PowerShell and sh: `node <script>`).
## 3. Bundled agents and recipes (reuse, do not rebuild)
Found in the installed bundle: `coder`, `planner`, `orchestrator`, `validation`, `functional_task_alignment`, `semantic_reviewer`, `wf-coder`, `wf-planner`, `wf-design`, `wf-design-reviewer`, `wf-code-reviewer`, `wf-review-aggregator`, `wf-auto-researcher`, `wf-pr-submitter`, `wf-pr-responder`, `wf-workflow-creator`. Recipes: `bundled://feature-pipeline`, `bundled://investigate`.
Decision: the project does **not** recreate a generic coder, planner or code reviewer. `wf-coder` and `semantic_reviewer` stay the generic implementation and general-review agents. Custom agents exist only where this project's domain rules (credential handling, IPC allowlist, AWS call surface, release gates) are not something a generic agent knows. `bundled://feature-pipeline` was not adopted: it rewrites the remaining steps at run time (`replace_remaining`), so it cannot be combined with `include`, and its output cannot be checked against this repo's acceptance criteria in advance. Revisit after the first two features.
## 4. Official AWS capabilities
Source of the list: the Kiro default registry (fetched 2026-12-03), then each publisher's repository. Registry tier "Official" means published through the Kiro registry. It is not a security audit.
| Capability | Publisher and source | Needs AWS credentials | Use here | Decision |
|---|---|---|---|---|
| Power `aws-core` (+ `aws-agents`, `aws-data-analytics`) | AWS, [aws/agent-toolkit-for-aws](https://github.com/aws/agent-toolkit-for-aws), `plugins/aws-core` | Yes for API calls and script execution. Not for documentation search or skills | Bundles the AWS MCP Server (remote, `https://aws-mcp.us-east-1.api.aws/mcp`, started through `uvx mcp-proxy-for-aws-cli`) and skills | **Not installed.** `uv` is missing and the task forbids credentials and AWS calls. Documentation search alone is wanted, and a smaller server gives that (next row) |
| MCP `awslabs.aws-documentation-mcp-server` | AWS Labs, [awslabs/mcp](https://github.com/awslabs/mcp) (stdio, run with `uvx`) | No | Read-only lookup of SSM, STS, EC2 and IAM API references while writing adapters and policies | **Recommended, not enabled.** Needs `uv`. Config in section 5 |
| MCP "AWS Knowledge MCP Server" (remote, AWS-hosted) | AWS Labs README lists it as fully managed and remote | Not stated in the page read | Same use as above | Not enabled. Unauthenticated remote egress from the workspace needs an owner decision |
| Power `iam-policy-autopilot-power` | AWS, [awslabs/iam-policy-autopilot](https://github.com/awslabs/iam-policy-autopilot) | Registry says `awsCredentials` | Generates IAM policy from code | Not installed. Overlaps the `iam-policy-least-privilege` skill, which checks policy against the API reference by hand (acceptance criterion 13) |
| Powers `aws-devops-agent`, `aws-security-agent`, `aws-observability`, `aws-infrastructure-as-code`, `aws-sam`, `aws-transform`, `migration-to-aws` | AWS (registry) | Yes | Operate or deploy AWS workloads | Not applicable. SpiceConex deploys nothing to AWS and the task forbids real AWS calls |
| Other registry security tools (`snyk-*`, `sonarqube`, `ggshield`, `aikido-*`, `chainguard`) | Third parties, API keys or OAuth | Not AWS | Dependency and secret scanning | Not installed. Overlaps `cargo deny`, `cargo audit`, `npm audit` and a secret scan in CI (doc 10, ADR-0001). Third-party data egress |
No official AWS **custom agent** product was found in the registry or the bundle. The AWS entries are Powers, MCP servers and skills. None was invented. All AWS reuse is by skill and MCP server, never by an "AWS agent".
Provenance and security notes:
- Powers run MCP servers and steering with the user's privileges. Install only after reading `POWER.md` and `mcp.json`, pin versions (`@latest` in vendor snippets is a supply-chain risk, pin an exact version), and use `autoApprove: []`.
- `uvx` downloads and executes a PyPI package on every cold start. Pin `==x.y.z` and review the package page first.
- Any server that holds AWS credentials is out of scope for the sandbox where this repo is built. Task rule: no AWS credentials, no AWS calls.
## 5. MCP decision
No workspace `.kiro/settings/mcp.json` is created. Justification: no MCP server is both needed and runnable now. The user-level file (`C:\Users\hberm\.kiro\settings\mcp.json`) was not touched.
Recommended addition when `uv` is installed and the owner agrees. Add to `.kiro/settings/mcp.json`, replacing `X.Y.Z` with a reviewed version:
```json
{
  "mcpServers": {
    "aws-docs": {
      "command": "uvx",
      "args": ["awslabs.aws-documentation-mcp-server@X.Y.Z"],
      "env": { "FASTMCP_LOG_LEVEL": "ERROR" },
      "autoApprove": [],
      "disabled": false
    }
  }
}
```
Agents that may use it must list `@aws-docs` in `tools`. Today no agent does. Also recorded as a follow-up in `docs/next-phase/`.
## 6. Source links
- Hooks: https://kiro.dev/docs/hooks/ , https://kiro.dev/docs/hooks/types/ , https://kiro.dev/docs/hooks/actions/
- Steering: https://kiro.dev/docs/steering/
- Skills: https://kiro.dev/docs/skills/
- Specs: https://kiro.dev/docs/specs/
- Custom agents: https://kiro.dev/docs/custom-agents/
- MCP configuration: https://kiro.dev/docs/mcp/configuration/
- Permissions: https://kiro.dev/docs/permissions/
- Powers registry: https://prod.download.desktop.kiro.dev/powers/default_registry.json
- Agent Toolkit for AWS: https://github.com/aws/agent-toolkit-for-aws
- AWS Labs MCP servers: https://github.com/awslabs/mcp
