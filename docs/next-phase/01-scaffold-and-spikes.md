# 01 Scaffold and spikes
Context: repo c:\Users\hberm\Desktop\AWS_SpiceConex, branch named below, MIT, Kiro harness in .kiro/ (read .kiro/steering/autonomous-execution.md first). Design record: docs/05 to docs/14 and docs/adr/. Use no AWS credentials and make no AWS calls. Do not edit C:\Users\hberm\.kiro\settings\mcp.json. Clean up any background process you start. Commit in small conventional commits. Do not push to main, do not merge, do not publish.
Branch: `feat/scaffold` from `docs/discovery-and-foundation` (or main once the owner merges it).
Goal: implement spec `.kiro/specs/stack-spikes-and-scaffold`.
Steps:
1. Check `cargo --version` and `node --version`. If cargo is missing, stop and report (see 07-owner-actions.md). Do not install a toolchain without the owner's decision on version pinning unless rustup is present.
2. Run workflow `feature-implementation` with spec_name `stack-spikes-and-scaffold`, task_ids `1,2,6`, area `both`.
3. Run spikes S1 and S2 with a stub plugin as task 3 and 4 describe. Record results per OS in `docs/adr/0001-technology-stack.md` (append a "Spike results" section, do not rewrite the decision).
4. S3 and S4 need a real AWS CLI profile and plugin: write `docs/release/spikes-checklist.md` (task 5) for the owner. Do not run them.
5. Add the dependency-rule script and wire it into `cargo deny`-adjacent CI skeleton.
Done when: criteria 1.1 and 1.2 pass with stub evidence, 2.1 to 2.3 pass, security-reviewer verdict APPROVED, all tasks 1 to 7 ticked or marked blocked with reason.