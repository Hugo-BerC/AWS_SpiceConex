# Agent structure

How work flows through the Kiro harness: the orchestrator, the seven custom agents, their skills and the six workflows. Source of truth: `.kiro/agents/`, `.kiro/skills/`, `.kiro/workflows/`. Update this file when any of them changes.

## 1. Orchestration overview

```mermaid
flowchart TB
    OWNER(["👤 Project owner<br/><i>scope, merge, release</i>"])

    subgraph ORCH["🎛️ Orchestrator (top-level Kiro session)"]
        direction TB
        O1["Plans, delegates, tracks<br/>Launches workflows<br/>Never writes app code"]
        POL["📜 Steering: autonomous-execution + security<br/><i>always included</i>"]
    end

    subgraph WF["🔁 Workflows (.kiro/workflows)"]
        direction LR
        W1["feature-implementation"]
        W2["aws-integration"]
        W3["adr"]
        W4["security-review"]
        W5["quality-validation"]
        W6["release-preparation"]
    end

    subgraph DESIGN["🧭 Design"]
        A1["<b>architect</b><br/>ADRs, specs, docs, .kiro"]
        A2["<b>aws-ssm-specialist</b><br/>API contracts, IAM policy"]
    end

    subgraph BUILD["🛠️ Build"]
        A3["<b>rust-backend</b><br/>crates: core, aws, auth, exec, store, app"]
        A4["<b>desktop-ui</b><br/>React, TypeScript, xterm.js"]
        A7["<b>release-devsecops</b><br/>CI, packaging, SBOM"]
    end

    subgraph VERIFY["🔍 Independent verification"]
        A5["<b>qa-engineer</b><br/>tests, canaries, traceability"]
        A6["<b>security-reviewer</b><br/>verdict only, never source"]
    end

    OWNER <--> ORCH
    ORCH --> WF
    WF --> DESIGN
    WF --> BUILD
    WF --> VERIFY
    DESIGN -. "contracts" .-> BUILD
    BUILD -. "changes" .-> VERIFY
    VERIFY -. "findings" .-> BUILD

    classDef orch fill:#1f2937,stroke:#60a5fa,color:#f9fafb,stroke-width:2px
    classDef design fill:#312e81,stroke:#a5b4fc,color:#eef2ff
    classDef build fill:#064e3b,stroke:#6ee7b7,color:#ecfdf5
    classDef verify fill:#7c2d12,stroke:#fdba74,color:#fff7ed
    classDef wf fill:#374151,stroke:#9ca3af,color:#f3f4f6
    class O1,POL orch
    class A1,A2 design
    class A3,A4,A7 build
    class A5,A6 verify
    class W1,W2,W3,W4,W5,W6 wf
```

## 2. Which agents each workflow runs

```mermaid
flowchart LR
    subgraph feature-implementation
        direction LR
        f1[rust-backend] --> f2[desktop-ui] --> f3[qa-engineer] --> f4["rust-backend<br/>desktop-ui<br/><i>fix round</i>"] --> f5[security-reviewer]
    end
    subgraph aws-integration
        direction LR
        i1[aws-ssm-specialist] --> i2[rust-backend] --> i3[security-reviewer]
    end
    subgraph adr
        direction LR
        d1[architect] --> d2[security-reviewer]
    end
    subgraph release-preparation
        direction LR
        r1[release-devsecops] --> r2[security-reviewer]
    end
    subgraph quality-validation
        direction LR
        q1[qa-engineer]
    end
    subgraph security-review
        direction LR
        s1[security-reviewer]
    end
```

Review rule: the author of a change never approves it. At most two review rounds, then the rest goes to the backlog.

## 3. Skills per agent

```mermaid
flowchart LR
    architect --- adr-authoring & spec-authoring & docs-authoring & kiro-harness-maintenance
    aws-ssm-specialist --- ssm-session-and-tunnel-integration & iam-policy-least-privilege
    rust-backend --- rust-core-adapter-implementation & tauri-ipc-command-design & credential-and-redaction-review & ssm-session-and-tunnel-integration
    desktop-ui --- desktop-ui-implementation & tauri-ipc-command-design
    qa-engineer --- test-strategy-and-canaries
    security-reviewer --- security-review-checklist & credential-and-redaction-review & iam-policy-least-privilege
    release-devsecops --- release-and-ci-pipeline & docs-authoring
```

## 4. Agent reference

| Agent | Role | Writes | Never |
|---|---|---|---|
| `architect` | Boundaries, ADRs, specs, harness maintenance | `docs/`, `.kiro/` | Application code |
| `aws-ssm-specialist` | Exact API calls, error mapping, readiness rules, IAM policy files | `docs/`, `policies/` | Rust or UI code |
| `rust-backend` | Cargo workspace and Tauri commands | `crates/` | UI code, IAM policy sign-off |
| `desktop-ui` | UI, UX, accessibility | `ui/` | Backend code |
| `qa-engineer` | Tests, canary tests, traceability, gate runs | tests, QA reports | Source it tests; real AWS calls (denied in its profile) |
| `security-reviewer` | Independent review and verdict | `docs/reviews/` | Source code; approving its own work |
| `release-devsecops` | CI, packaging, checksums, SBOM, release checklist | `.github/`, `packaging/`, release docs | Publishing a release |

## 5. Shared guardrails

- Every agent loads `autonomous-execution.md` and `security.md`. The owner is interrupted only for the cases listed in the autonomy policy: external cost, real AWS changes, confidential data, PR merge or release.
- No agent loads MCP or Powers by default (`includeMcpJson: false`, `includePowers: false`).
- Hooks (`.kiro/hooks`) are deterministic: `guard-shell`, `format-on-save`, `validate-kiro-config`, `cleanup-agent-processes`.
- Diagrams render in GitHub and in Kiro's Markdown preview (Mermaid).

## 6. MCP: AWS Documentation

Server: `awslabs.aws-documentation-mcp-server` (AWS Labs, read-only documentation search and reading, no AWS credentials). Template: `.kiro/mcp.aws-docs.example.json`. Only `aws-ssm-specialist` and `security-reviewer` load MCP (`includeMcpJson: true`); the other agents keep it off.

Kiro blocks agent writes to `.kiro/settings/`, so the owner installs it once (needs `uv`: https://docs.astral.sh/uv/):

    Copy-Item .kiro\mcp.aws-docs.example.json .kiro\settings\mcp.json

`@latest` is unpinned. Pin a reviewed version after the first run (supply-chain rule in `security.md`). The managed AWS MCP server of Agent Toolkit for AWS is not used: it makes real authenticated AWS API calls.
