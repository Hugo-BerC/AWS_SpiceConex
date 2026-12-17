# AWS SpiceConex

A desktop tool for cloud engineers, system administrators and SREs. It gets you onto an AWS instance, or through it to a private port, in the right account and region, with an audit trail.

Status: **beta (0.1.0-beta.2)**. Installers are built by CI and are **unsigned** for Windows; the macOS build has an ad-hoc signature but is not notarized (first open: right-click > Open, or Privacy & Security > Open Anyway; see `docs/release/beta1-checklist.md`). Tested by the owner on macOS and Windows with a real AWS account. Linux is untested. Expect rough edges and report them with a screenshot and the Cmd/Ctrl+K log.

## What it will do (MVP)

- Pick an AWS CLI profile and region. Account, region and principal stay visible. Production contexts are marked.
- Sign in with IAM Identity Center through the AWS CLI.
- List the Systems Manager fleet (EC2 and hybrid) with honest readiness: ready, not ready with a cause, or unknown.
- Open interactive Session Manager shells in embedded terminals, with a registry and a stop action.
- Open and stop port-forward tunnels, to the node or to a host behind it.
- Check prerequisites, keep a local audit log, and ship minimal IAM policies and a demo mode.

Read-only by default. The only AWS state it changes is starting and ending Session Manager sessions. It has no telemetry, never stores credentials, and does not try to replace the AWS Console.

## Stack

Tauri 2, Rust Cargo workspace, React with strict TypeScript and Vite, xterm.js, portable-pty, AWS SDK for Rust. Credentials come from the AWS CLI. Sessions use the Session Manager plugin. Reasons and trade-offs: `docs/09-technology-stack.md` and `docs/adr/`.

## Requirements (when released)

- AWS CLI v2, 2.9.0 or later
- Session Manager plugin, 1.2.764.0 or later

The app detects these and links to the official install pages. It does not install them.

## Repository map

| Path | Content |
|---|---|
| `docs/` | Design record, ADRs, legacy analysis, roadmap. Start with `docs/OWNER-SUMMARY.md` |
| `crates/`, `ui/` | Application source (placeholders only today) |
| `tests/`, `fixtures/` | Cross-crate tests and synthetic test data |
| `policies/` | Least-privilege IAM policy for the MVP |
| `packaging/`, `.github/workflows/`, `release/` | Installers, CI and release assets |
| `.kiro/` | Shared Kiro agents, skills, steering, hooks and specs |

Layout details: `docs/14-repository-structure.md`.

## Documentation

- Product: `docs/05-product-vision.md`, `docs/06-functional-scope.md`, `docs/07-mvp.md`, `docs/08-backlog.md`
- Technical: `docs/09-technology-stack.md`, `docs/10-architecture.md`, `docs/11-aws-auth-and-security-model.md`
- Quality and delivery: `docs/15-testing-strategy.md`, `docs/16-packaging-distribution.md`, `docs/17-roadmap.md`
- Using the app: `docs/19-user-guide.md`, `docs/20-troubleshooting.md`

## Security

The app runs as the user, requests no elevation, and makes AWS calls only for the actions listed in `docs/11-aws-auth-and-security-model.md`. Report vulnerabilities privately to the repository owner. See `SECURITY.md` for reporting and the threat model summary.

## Contributing

Read `CONTRIBUTING.md`. Work follows the specs in `.kiro/specs/` and the rules in `.kiro/steering/`.

## Origin

Rebuilt from scratch. A legacy tool served only as a read-only functional reference. No legacy code, artwork or history is included.

## License

MIT. See `LICENSE`.
