# 07 Owner actions and recommendations
Items agents cannot or must not do (autonomous-execution interrupt list).
| Item | Why | Needed for |
|---|---|---|
| Install the Rust toolchain (rustup, stable, pinned in `rust-toolchain.toml` later) | `cargo` and `rustc` are missing on this machine | prompts 01 to 05 |
| Install `uv` and approve the AWS Documentation MCP server | Optional. Config in `docs/12-kiro-capabilities.md` section 5. Pin an exact version. Adds a network egress to AWS docs | Faster AWS reference lookups |
| Install the workspace permissions file | Kiro denies agents writing `~/.kiro/workspace-roots/<hash>/permissions.yaml`. Source: `.agents/tasks/phase1/permissions.workspace.yaml` (untracked) | Extra shell and credential guard for the main session |
| Run spikes S3 and S4 and the real-account checklist | Need a real AWS profile, plugin and sandbox account | prompt 03, release |
| Provide code-signing certificates as CI secrets | External cost and secrets | signed installers |
| Review and merge PRs, publish releases | Owner-only | all |
| Answer: does "Runel" mean tunnels? | ADR-0003 assumption. If it means Run Command, ADR-0003 and the MVP change | before prompt 03 |
| Confirm the key-shaped strings in `docs/legacy/00-hygiene-scan.md` were never live | Hygiene | before public repo |