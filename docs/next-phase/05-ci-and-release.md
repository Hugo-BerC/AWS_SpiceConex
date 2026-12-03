# 05 CI and release preparation
Context: repo c:\Users\hberm\Desktop\AWS_SpiceConex, branch named below, MIT, Kiro harness in .kiro/ (read .kiro/steering/autonomous-execution.md first). Design record: docs/05 to docs/14 and docs/adr/. Use no AWS credentials and make no AWS calls. Do not edit C:\Users\hberm\.kiro\settings\mcp.json. Clean up any background process you start. Commit in small conventional commits. Do not push to main, do not merge, do not publish.
Branch: `chore/ci-release`.
Goal: spec `release-packaging`.
Steps:
1. Agent `release-devsecops`: CI workflow with the 3-OS matrix and the gates in `.kiro/steering/release-management.md`, pinned actions, minimal permissions, AWS endpoint scan, secret scan, SBOM and checksum scripts, dry-run bundle.
2. Run `security-review` on the workflows.
3. Run `release-preparation` with version `0.1.0-rc.1` only when prompts 01 to 04 are merged. It must stop before tagging.
Owner steps (not for agents): provide signing certificates as CI secrets, publish. Signing may incur external cost: stop and report before any paid action.
Done when: CI definition parses and lints, scans fail on seeded violations, checklist file exists, verdict APPROVED.