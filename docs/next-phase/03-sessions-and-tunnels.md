# 03 Sessions and tunnels
Context: repo c:\Users\hberm\Desktop\AWS_SpiceConex, branch named below, MIT, Kiro harness in .kiro/ (read .kiro/steering/autonomous-execution.md first). Design record: docs/05 to docs/14 and docs/adr/. Use no AWS credentials and make no AWS calls. Do not edit C:\Users\hberm\.kiro\settings\mcp.json. Clean up any background process you start. Commit in small conventional commits. Do not push to main, do not merge, do not publish.
Branch: `feat/sessions-tunnels`. Requires 02 and the S1 result. S4 (readiness line) is a manual spike: if the owner has not recorded it in `docs/adr/0001-technology-stack.md`, implement against the stub plugin and mark the real-line task blocked.
Goal: specs `sessions` and `tunnels`.
Steps:
1. Run `aws-integration` for the tunnel documents contract (`AWS-StartPortForwardingSession` and `...ToRemoteHost`).
2. Run `feature-implementation` for `sessions` then `tunnels` (area both).
3. Verify: token in env not argv, audit fail closed, stale-generation terminate, bounded terminal buffer, early plugin exit, busy port, port 0.
4. Run `quality-validation` and `security-review` for the branch.
Done when: sessions criteria 1.1 to 3.5 and tunnels criteria 1.1 to 3.3 pass, review verdict APPROVED, no process left running.