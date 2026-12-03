# 04 Audit, preflight, production safety, IAM policies, demo mode
Context: repo c:\Users\hberm\Desktop\AWS_SpiceConex, branch named below, MIT, Kiro harness in .kiro/ (read .kiro/steering/autonomous-execution.md first). Design record: docs/05 to docs/14 and docs/adr/. Use no AWS credentials and make no AWS calls. Do not edit C:\Users\hberm\.kiro\settings\mcp.json. Clean up any background process you start. Commit in small conventional commits. Do not push to main, do not merge, do not publish.
Branch: `feat/safety-and-demo`.
Goal: specs `audit-and-redaction`, `preflight`, `production-safety`, `iam-policies-and-denied-actions`, `demo-mode`.
Order: `audit-and-redaction` first (sessions and tunnels depend on audit-first), then `production-safety`, `preflight`, `iam-policies-and-denied-actions`, `demo-mode`.
Use `feature-implementation` per spec. The IAM spec uses `aws-integration` for the policy split. IAM Access Analyzer and sandbox runs stay in the manual checklist.
Done when: all five specs' criteria pass, the canary mutation check is recorded in the QA report, policy action sets equal code calls (0 extra, 0 missing), verdicts APPROVED.