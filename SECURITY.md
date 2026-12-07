# Security policy

Status: 2026-12-04. SpiceConex is pre-release. No version is published and none is supported yet.

## Reporting a vulnerability

Do not open a public issue. Use GitHub's private vulnerability reporting on this repository (Security tab, "Report a vulnerability"). Whether that feature is enabled has not been verified; if it is not available, contact the repository owner through the profile listed on the repository and ask for a private channel before sharing details.

Include: affected commit or version, operating system, steps to reproduce, and the impact you see. Use placeholder account IDs (`123456789012`). Never send real credentials, tokens or session data. No response time is promised yet. A fixed disclosure timeline will be added before the first release.

## Threat model summary

Full model: `docs/11-aws-auth-and-security-model.md`. In short:

| Threat | Control |
|---|---|
| Acting in the wrong account, role or region | One explicit context. Account and principal come from `sts:GetCallerIdentity`. Always visible. Production confirmation rendered by the backend |
| Credential theft from the app | Credentials come from the AWS CLI, stay in backend memory in a wrapper that has no `Debug` or `Serialize` and zeroes on drop, and are never sent to the UI |
| Hostile text from AWS or a remote shell | The UI is untrusted. Fixed command list, text-only rendering, strict CSP, no remote content |
| Impact on many nodes | Read-only by default, confirmation above 3 nodes and in production, read-only contexts refuse access operations |
| Over-broad IAM | Published least-privilege policies in `policies/` |
| No evidence of what happened | Local hash-chained audit written before the AWS call (fail closed) |
| Secret leakage through logs and errors | One redaction function for all free text, canary tests |
| Supply chain | Locked dependencies, `cargo deny`, `cargo audit`, `npm audit`, `npm ci --ignore-scripts`, no runtime code download |

Out of scope: an attacker who already controls your operating system account or the machine's memory. The audit file is evidence for you, not a tamper-proof record.

## What the app never does

Each line is a design rule. Tests exist for most of them (`docs/reviews/m5-canary-paths.md`). None has been run against a real AWS account or a real Session Manager plugin.

- Never stores, asks for or exports AWS keys. It never writes your AWS CLI files and never reads the CLI's SSO token cache.
- Never puts a credential, session token or stream URL in the UI, a log, the audit file, a command line argument or an error message.
- Never passes the `StartSession` response to the plugin as an argument; it goes through an environment variable.
- Never spawns anything except the AWS CLI and the Session Manager plugin, with an argument list and a cleaned environment. No shell strings.
- Never calls an AWS API that changes state, other than starting and ending Session Manager sessions.
- Never sends telemetry and never downloads or runs code at run time. Preflight shows install links only.
- Never exposes a command that runs an arbitrary process, path or AWS operation to the UI.
- Never logs terminal contents.
- Never requests elevated rights.

Known limits: the CSP allows inline styles because xterm.js creates style elements (`docs/08-backlog.md` B49). On Windows, owner-only file permissions rely on the default permissions of the per-user data directory (`docs/adr/0011-windows-owner-only-acl.md`). Behaviour with the real plugin, the real windows and a screen reader is unverified and listed in `docs/release/`.
