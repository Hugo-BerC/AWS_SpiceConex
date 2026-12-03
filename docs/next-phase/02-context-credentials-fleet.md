# 02 Context, credentials, fleet
Context: repo c:\Users\hberm\Desktop\AWS_SpiceConex, branch named below, MIT, Kiro harness in .kiro/ (read .kiro/steering/autonomous-execution.md first). Design record: docs/05 to docs/14 and docs/adr/. Use no AWS credentials and make no AWS calls. Do not edit C:\Users\hberm\.kiro\settings\mcp.json. Clean up any background process you start. Commit in small conventional commits. Do not push to main, do not merge, do not publish.
Branch: `feat/context-fleet`. Requires prompt 01 merged or its branch as base.
Goal: specs `context-and-sign-in` and `fleet-view`.
Steps:
1. Run `aws-integration` for `fleet-view` (capability: DescribeInstanceInformation and DescribeInstances paging), producing the contract and policy check.
2. Run `feature-implementation` for `context-and-sign-in` (tasks 1 to 9, area both), then for `fleet-view` (tasks 1 to 7, area both).
3. Use `FakeAws` and `FakeCredentials` only. The `export-credentials` adapter is tested with recorded CLI output.
4. Run `quality-validation` for both specs.
Done when: every criterion in both specs has a named passing test, canary tests pass, verdicts APPROVED, specs' tasks ticked.