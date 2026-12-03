# Agent and skill design
Status: implemented 2026-12-03 in `.kiro/`. Formats: `12-kiro-capabilities.md`. Autonomy rules: `.kiro/steering/autonomous-execution.md` (referenced by every agent and workflow).
## 1. How the number of agents was decided
The product has five real kinds of work with different paths, tools and risks: design records, AWS contracts and IAM, Rust backend, React UI, and delivery (CI and release). Two more concerns must stay independent of the authors: quality validation and security review. That gives seven agents. A role becomes an agent only if it has its own writable paths, its own skills and a reason not to be done by another agent.
| Candidate | Decision | Reason |
|---|---|---|
| architect | **Agent** | Owns ADRs, specs, docs and the harness. No code paths |
| AWS/SSM specialist | **Agent** | Owns AWS contracts and `policies/`. Facts must come from AWS references, a different discipline from writing Rust |
| networking specialist | **Not created** | Networking (F12 connectivity, F13 diagnostics) is after the MVP and is a handful of read-only EC2 and SSM calls. The AWS specialist covers it. Create one when two networking specs exist (VPC endpoints, route and security-group analysis) and they need their own skill |
| security/IAM reviewer | **Agent** (`security-reviewer`) | Independent of authors. Can write only `docs/reviews/**` |
| backend | **Agent** (`rust-backend`) | Owns `crates/**` |
| desktop/frontend and UX | **One agent** (`desktop-ui`) | UX decisions here are small and tied to component code (context bar, readiness, dialogs). A separate UX agent would share every path and skill. UX rules live in the `desktop-ui-implementation` skill and `docs/ux/` |
| QA | **Agent** (`qa-engineer`) | Writes tests and QA reports only. Cannot edit source, so it cannot "fix" a defect by changing code |
| release/DevSecOps | **Agent** (`release-devsecops`) | Owns `.github/**`, scripts, packaging. Never publishes |
| docs | **Not created** | A docs agent would overlap with the architect on `docs/` and add no tools. `docs-authoring` is a shared skill used by the architect and the release agent |
| generic coder, planner, code reviewer | **Reuse bundled** `wf-coder`, `wf-planner`, `semantic_reviewer` | Not rebuilt. Workflows use `semantic_reviewer` for general correctness where useful |
No official AWS custom agent exists to reuse (see `12-kiro-capabilities.md` section 4). AWS knowledge is carried by skills that cite AWS references.
## 2. Separation of implementation and review
- Authors: `rust-backend`, `desktop-ui`, `aws-ssm-specialist` (policies), `release-devsecops` (CI), `architect` (docs).
- Validators: `qa-engineer` (tests, cannot edit source) and `security-reviewer` (reports only, cannot edit source).
- A security-relevant change is not approved by its author. Workflows put `security-reviewer` after every implementation step.
- Overlap that remains on purpose: `rust-backend` and `desktop-ui` write unit tests for their own code. `qa-engineer` adds independent contract, canary, negative and traceability tests. `qa-engineer` never edits non-test files.
## 3. Permissions model
Each agent file carries `permissions.rules` (verified field, `12-kiro-capabilities.md`):
1. `shell` deny: mutating AWS CLI verbs, credential retrieval, `terraform apply`, `cdk deploy`, `gh release`, `gh pr merge`, force and default-branch pushes, `git reset --hard`, package publication, `printenv`, `sudo`.
2. `fs_read` deny: AWS credential files, SSO and CLI caches, `.ssh`, `.env*`, key files.
3. `fs_write` deny on credential-type paths.
4. `fs_write` deny on `**` with `exclude` = the agent's writable paths. Everything outside the list is denied.
Effect priority is deny, then ask, then allow, so these rules hold even if a user preset allows everything. They do not grant anything the user's own permissions deny, and they do not touch the protected install target of the workspace permissions file. Routine work (read, edit own paths, run builds, tests, git commit) stays unprompted subject to the user-level policy. Rule patterns are workspace-relative globs with a `**/` prefix. The match semantics of `exclude` for fs rules are documented but were not exercised against a live deny in this session (see `14-hooks-and-verification.md` section 4).
The hook `guard-shell` repeats the shell denials for every agent and for the main session.
## 4. Agents
Tool tags: R read, W write, S shell, Web web. No agent has MCP or Powers (`includeMcpJson: false`, `includePowers: false`).
### architect
- **Purpose:** keep the design decidable and consistent. Decide, record, split into tasks.
- **Responsibilities:** ADRs, specs, docs consistency, harness maintenance.
- **Expertise:** software architecture, threat modelling at design level, requirements.
- **Tools:** R W S Web. **Writable:** `docs/**`, `.kiro/**`, `README.md`, `CONTRIBUTING.md`.
- **Inputs/outputs:** owner requests and findings in; ADRs, specs, tasks out.
- **Skills:** `adr-authoring`, `spec-authoring`, `docs-authoring`, `kiro-harness-maintenance`.
- **Boundaries:** no code, `policies/` or CI. Security-relevant ADRs go to `security-reviewer`.
- **Done when:** validator prints OK, criteria measurable and mapped, committed.
### aws-ssm-specialist
- **Purpose:** exact AWS calls and exact permissions, from official references.
- **Responsibilities:** call contracts, `policies/*.json`, docs/11 IAM table, readiness rules, fixtures.
- **Expertise:** Systems Manager, EC2, STS, IAM, Identity Center, AWS CLI profiles.
- **Tools:** R W S Web. **Writable:** `policies/**`, `docs/11-aws-auth-and-security-model.md`, `docs/aws/**`, `crates/aws/tests/fixtures/**`.
- **Skills:** `ssm-session-and-tunnel-integration`, `iam-policy-least-privilege`.
- **Boundaries:** no Rust or UI source. No AWS calls or credentials.
- **Done when:** policy action set equals contract action set, sources linked, committed.
### rust-backend
- **Purpose:** implement the Cargo workspace per spec and ADR.
- **Responsibilities:** domain, services, ports, fakes, adapters, command handlers, tests for own code.
- **Expertise:** Rust, tokio, AWS SDK for Rust, portable-pty, Tauri 2.
- **Tools:** R W S Web. **Writable:** `crates/**`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/**`.
- **Skills:** `rust-core-adapter-implementation`, `tauri-ipc-command-design`, `credential-and-redaction-review`, `ssm-session-and-tunnel-integration`.
- **Boundaries:** no `ui/`, `policies/`, `.github/`. New AWS calls need a contract first.
- **Done when:** fmt, clippy `-D warnings`, tests pass or the missing toolchain is reported, dependency rule holds.
### desktop-ui
- **Purpose:** the UI and its UX inside the product rules.
- **Responsibilities:** screens, components, xterm.js, accessibility, untrusted-text rendering, UX notes.
- **Expertise:** React, TypeScript strict, Vite, xterm.js, Testing Library, WCAG.
- **Tools:** R W S Web. **Writable:** `ui/**`, `docs/ux/**`.
- **Skills:** `desktop-ui-implementation`, `tauri-ipc-command-design`.
- **Boundaries:** no new backend commands. Generated types only.
- **Done when:** lint, tests, build pass; hostile-text and context-switch tests exist.
### qa-engineer
- **Purpose:** independent proof that criteria are met.
- **Responsibilities:** traceability table, contract, canary and negative tests, full gate run.
- **Expertise:** test design, fakes, flaky-test diagnosis.
- **Tools:** R W S. No web. **Writable:** `**/tests/**`, `*.test.ts(x)`, `testdata/**`, `docs/reviews/*-qa.md`, `scripts/qa/**`.
- **Skills:** `test-strategy-and-canaries`.
- **Boundaries:** never edits non-test source, never skips a test.
- **Done when:** each criterion has a test or a finding, canary mutation check recorded, suite result recorded.
### security-reviewer
- **Purpose:** independent security verdict.
- **Responsibilities:** diff and spec review, IAM verification, dependency checks, verdict JSON.
- **Expertise:** appsec, credentials, AWS IAM and Session Manager, Tauri security, supply chain.
- **Tools:** R W S Web. **Writable:** `docs/reviews/**` only.
- **Skills:** `security-review-checklist`, `credential-and-redaction-review`, `iam-policy-least-privilege`.
- **Boundaries:** does not fix, does not review its own work, at most two rounds.
- **Done when:** every checklist line evidenced, verdict file valid, scope limits stated.
### release-devsecops
- **Purpose:** gated, signed, reproducible builds. Prepare, never publish.
- **Responsibilities:** CI, `deny.toml`, scripts, version bump, changelog, SBOM, checksums, checklist.
- **Expertise:** GitHub Actions, cargo and npm supply chain, Tauri bundling and signing.
- **Tools:** R W S Web. **Writable:** `.github/**`, `scripts/**`, `deny.toml`, `CHANGELOG.md`, `docs/release/**`, `crates/app/tauri.conf.json`, `rust-toolchain.toml`, `.nvmrc`.
- **Skills:** `release-and-ci-pipeline`, `docs-authoring`.
- **Boundaries:** no `gh release`, tag publication or merge. CSP and capability edits go through `rust-backend` and `security-reviewer`.
- **Done when:** workflows parse and are pinned, all release gates present, checklist written.
## 5. Skills
All skills have Procedure, References and Validation sections. `validate-kiro-config.mjs` rejects a skill that lacks them or is under 800 characters.
| Skill | Used by | Substance |
|---|---|---|
| `adr-authoring` | architect | When an ADR is required, numbering, headings, supersession, consistency checks |
| `spec-authoring` | architect | Requirement and criterion format, design contents, task format with requirement IDs, coverage rule enforced by the validator |
| `docs-authoring` | architect, release | Style, sources, terminology, identifier hygiene, link validation |
| `kiro-harness-maintenance` | architect | Adding agents, skills, hooks, workflows; validator; post-upgrade check |
| `ssm-session-and-tunnel-integration` | aws-ssm-specialist, rust-backend | StartSession contract, documents, readiness, launch order, stale generation, tunnel readiness |
| `iam-policy-least-privilege` | aws-ssm-specialist, security-reviewer | Derive actions from calls, SAR lookup, statement shape, placeholders, set-equality check |
| `credential-and-redaction-review` | rust-backend, security-reviewer | Secret types, child process hygiene, redaction routing, review grep list, canary expectations |
| `rust-core-adapter-implementation` | rust-backend | Dependency rule, ports and fakes, error type, test-first order, commands to run |
| `tauri-ipc-command-design` | rust-backend, desktop-ui | Contract table, boundary validation, capabilities, CSP, generated types |
| `desktop-ui-implementation` | desktop-ui | Context bar, production signalling, untrusted text, xterm.js, accessibility tests |
| `test-strategy-and-canaries` | qa-engineer | Traceability table, fakes, stub plugin contract test, canary and mutation check |
| `security-review-checklist` | security-reviewer | Checklist, finding classes, verdict JSON shape |
| `release-and-ci-pipeline` | release-devsecops | CI matrix and jobs, release preparation steps, owner-only publication |
## 6. Workflows (`.kiro/workflows/`)
Multi-agent only where a second agent adds a check the first cannot give.
| Workflow | Agents | Why multi-agent |
|---|---|---|
| `feature-implementation` | rust-backend, desktop-ui, qa-engineer, security-reviewer | Author, independent test validation, independent security verdict, one bounded fix loop |
| `adr` | architect, security-reviewer | Security-relevant ADRs get an independent read before acceptance |
| `aws-integration` | aws-ssm-specialist, rust-backend, security-reviewer | Contract and policy by the specialist, implementation by backend, policy-equals-code check by reviewer (MVP criterion 13) |
| `security-review` | security-reviewer | Single agent. A callable recipe, not a team |
| `quality-validation` | qa-engineer | Single agent. A callable recipe |
| `release-preparation` | release-devsecops, security-reviewer | Supply-chain and secrets review of the release changes before the owner publishes |
## 7. Known limits
- Kiro does not document how `permissions` in an agent file merge with the per-workspace permissions file. The deny-first priority is documented for rules in general.
- The agent `permissions.rules` `exclude` semantics for fs rules was taken from the documentation. Section 4 of `14-hooks-and-verification.md` lists the check to run in the next session.
- A networking agent is deferred (section 1).
