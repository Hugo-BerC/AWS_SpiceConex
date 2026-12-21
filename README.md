# AWS SpiceConex

[![Release](https://img.shields.io/github/v/release/Hugo-BerC/AWS_SpiceConex?sort=semver&label=release)](https://github.com/Hugo-BerC/AWS_SpiceConex/releases/latest)
[![CI](https://github.com/Hugo-BerC/AWS_SpiceConex/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Hugo-BerC/AWS_SpiceConex/actions/workflows/ci.yml)
[![Audit](https://github.com/Hugo-BerC/AWS_SpiceConex/actions/workflows/audit.yml/badge.svg?branch=main)](https://github.com/Hugo-BerC/AWS_SpiceConex/actions/workflows/audit.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-1.100-000000?logo=rust)
![React + TypeScript](https://img.shields.io/badge/React-TypeScript-3178C6?logo=typescript&logoColor=white)
![AWS SDK for Rust](https://img.shields.io/badge/AWS%20SDK-Rust-FF9900?logo=amazonwebservices&logoColor=white)

A desktop operations console for cloud engineers, system administrators and SREs. It gets you onto an AWS instance, or through it to a private port, in the right account and region, and it shows the AWS resources around it. Every session, tunnel and command is recorded in a local audit log.

**Version 0.1.1.** Tested by the maintainer on macOS and Windows against a real AWS account. Linux builds are produced but untested.

## Contents

- [Features](#features)
- [Safety model](#safety-model)
- [Install](#install)
- [Quick start](#quick-start)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Skins](#skins)
- [Permissions](#permissions)
- [Build from source](#build-from-source)
- [Documentation](#documentation)
- [Security](#security)
- [Contributing](#contributing)
- [License](#license)

## Features

| Area                 | What you get                                                                                                                                                                                                                                                                                                                                          |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Context**          | Profile list from `aws configure list-profiles` with search, region picker (the profile's region, else `eu-west-1`), IAM Identity Center sign-in through `aws sso login`, account and region always visible, production and read-only markers from your own patterns. **Create config file** generates one SSO profile per AWS Organizations account. |
| **Fleet**            | Systems Manager managed nodes (EC2 and hybrid) joined with EC2 data, tri-state readiness (ready, not ready with a cause, unknown). Instance detail with Summary, AMI, Storage, Security, Network, Monitoring, Metrics, Performance and Tags.                                                                                                          |
| **Sessions**         | Session Manager shells in embedded terminals (xterm.js on a real PTY): correct resize, shell shortcuts, Option as Meta on macOS. Tabs named after the instance.                                                                                                                                                                                       |
| **Tunnels**          | Port forwarding to a node port or to a remote host behind it, SSH and RDP presets, favourites, Ready only when the plugin listens, Test connection and Open in browser.                                                                                                                                                                               |
| **Remote execution** | Run Command with any SSM Command document, presets for shell, PowerShell, connectivity check and `AWS-RunPatchBaseline`, history with per-node output. Automation runbooks with a parameter form and a step timeline. Both behind a time-limited execute mode with a plan review.                                                                     |
| **Databases**        | RDS, Aurora and DynamoDB, with metrics.                                                                                                                                                                                                                                                                                                               |
| **Storage**          | EBS (with sizing advice for IOPS and throughput), S3, EFS and FSx, with metrics.                                                                                                                                                                                                                                                                      |
| **Network**          | Route 53 (zones, records, Profiles, Resolver), CloudFront and ACM (expiry and validation warnings).                                                                                                                                                                                                                                                   |
| **Containers**       | ECS clusters, services and task health; EKS clusters, node groups, Fargate profiles and add-ons (AWS API only, no kubeconfig changes).                                                                                                                                                                                                                |
| **Inventory**        | AWS Config aggregator search across accounts and regions: global search by name, ID, ARN, IP or tag, results in tabs, the full configuration item, CSV export.                                                                                                                                                                                        |
| **Performance**      | EBS performance dashboards in CloudWatch, Compute Optimizer recommendations.                                                                                                                                                                                                                                                                          |
| **Diagnostics**      | Preflight for the AWS CLI and the Session Manager plugin, a live log panel, Help with every shortcut, a demo mode with a synthetic fleet.                                                                                                                                                                                                             |

## Safety model

- **Read-only by default.** Without execute mode the app changes no AWS state except starting and ending Session Manager sessions. The other writes are explicit actions: CloudWatch dashboards, Run Command and Automation (execute mode, plan review, one Execute button) and the AWS CLI config file (Create config file, with a backup first).
- **Credentials stay with the AWS CLI.** The app resolves them with `aws configure export-credentials`, keeps them in memory, never writes them and never sends them to the UI. There is no field to type keys.
- **One visible context.** Account, region and profile are always on screen. Switching context clears the data. Production contexts get a banner and a confirmation before any session or tunnel.
- **Local audit log.** Hash-chained JSON Lines, owner-only, one writer at a time. A broken chain opens the app in a degraded mode where sessions, tunnels and execution are disabled until you archive the log.
- **No telemetry, no runtime downloads, no remote content in the window.**

Details: [docs/11-aws-auth-and-security-model.md](docs/11-aws-auth-and-security-model.md).

## Install

Download the installer for your system from the [latest release](https://github.com/Hugo-BerC/AWS_SpiceConex/releases/latest) and check it against the `SHA256SUMS-<os>` file of the same release.

| System                | File                        | First start                                                                                                                                                                         |
| --------------------- | --------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS (Apple Silicon) | `.dmg`                      | The app has an ad-hoc signature and is not notarized. Copy it to Applications, then right-click it and choose **Open** (or System Settings > Privacy & Security > **Open Anyway**). |
| Windows (x64)         | NSIS `.exe`                 | Unsigned. In SmartScreen choose **More info > Run anyway**.                                                                                                                         |
| Linux (x64)           | `.deb`, `.rpm`, `.AppImage` | Untested.                                                                                                                                                                           |

### Requirements

| Tool                   | Minimum   | Install guide                                                                                                                                       |
| ---------------------- | --------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| AWS CLI v2             | 2.9.0     | [Installing the AWS CLI](https://docs.aws.amazon.com/cli/latest/userguide/getting-started-install.html)                                             |
| Session Manager plugin | 1.2.764.0 | [Install the Session Manager plugin](https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-install-plugin.html) |

Preflight checks both at start and links to these pages. The app never installs them. Managed nodes need the SSM Agent and an instance profile that allows Session Manager.

## Quick start

1. Open the app. Preflight should show the AWS CLI and the plugin.
2. Pick a profile (type to search) and a region, then press **Sign in** if the profile uses IAM Identity Center. The browser opens for approval.
3. Press **Select context**. The account and region appear in the bar.
4. Open **Fleet**, select a node and press **Connect** for a shell, or go to **Tunnels** to forward a port.

To try it without AWS, start it in demo mode with the environment variable `SPICECONEX_DEMO=1`. It uses a synthetic fleet and makes no network calls.

Full guide: [docs/19-user-guide.md](docs/19-user-guide.md). Problems: [docs/20-troubleshooting.md](docs/20-troubleshooting.md).

## Keyboard shortcuts

| Action                              | macOS   | Windows and Linux                       |
| ----------------------------------- | ------- | --------------------------------------- |
| Show or hide the log panel          | `Cmd+K` | `Ctrl+K` (`Ctrl+Shift+K` in a terminal) |
| Show or hide Help                   | `Cmd+/` | `Ctrl+/` (`Ctrl+Shift+/` in a terminal) |
| Collapse or expand the session list | `Cmd+B` | `Ctrl+B` (`Ctrl+Shift+B` in a terminal) |
| Close the active Inventory tab      | `Cmd+W` | `Ctrl+W`                                |
| Close a dialog, panel or list       | `Esc`   | `Esc`                                   |

In a terminal every other key goes to the remote shell, including `Ctrl+R`, `Ctrl+A`, `Ctrl+E`, `Ctrl+W` and `Option`/`Alt` word movement. Help in the app lists the shortcuts for your platform.

## Skins

Settings > Appearance: **Standard**, **Grid**, **Grid Glow**, **Matrix**, **Cyberpunk**, **Cyberpunk 2077** and **NeoTokyo**. Every skin keeps the same layout and readable contrast. **Reduce motion** stops all animation.

## Permissions

The app calls only the AWS APIs its screens need. Users bring their own permissions. Sample least-privilege IAM policies for the connection features are in [`policies/`](policies/README.md):

| File                               | Covers                      |
| ---------------------------------- | --------------------------- |
| `mvp-least-privilege.json`         | Fleet, sessions and tunnels |
| `sessions-least-privilege.json`    | Shell sessions only         |
| `tunnels-least-privilege.json`     | Port forwarding only        |
| `run-command-least-privilege.json` | Run Command                 |

The read-only areas (databases, storage, network, containers, inventory, performance) need the matching `Describe*`, `List*` and `Get*` actions. A denied call shows the action in that panel and the rest of the app keeps working.

## Build from source

Prerequisites: Rust (the version pinned in `rust-toolchain.toml`), Node.js 24 (as in CI), and the [Tauri 2 system dependencies](https://v2.tauri.app/start/prerequisites/) for your OS.

```bash
cd ui
npm ci --ignore-scripts
npm run build
cd ..
cargo build -p app --features tauri/custom-protocol
SPICECONEX_DEMO=1 ./target/debug/app   # demo mode
./target/debug/app                     # real mode
```

Checks before a pull request:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd ui && npm run lint && npm run typecheck && npm test
```

Installers are built by the `release` workflow (`.github/workflows/release.yml`, started by hand). Local packaging: [release/README.md](release/README.md).

## Architecture

A privileged Rust backend and an unprivileged webview UI. The UI calls a fixed list of commands and never sees credentials or session tokens. The backend is a Cargo workspace:

| Crate          | Role                                                                 |
| -------------- | -------------------------------------------------------------------- |
| `crates/core`  | Domain, services, ports, redaction. No I/O.                          |
| `crates/aws`   | AWS SDK for Rust adapters (SSM, EC2, CloudWatch, Config and others). |
| `crates/auth`  | Credentials through the AWS CLI, profiles, sign-in.                  |
| `crates/exec`  | Processes and PTYs: the Session Manager plugin and CLI helpers.      |
| `crates/store` | Settings, favourites, audit log, diagnostic log.                     |
| `crates/app`   | Tauri shell, IPC commands with input validation, wiring.             |
| `ui/`          | React, strict TypeScript, Vite, xterm.js.                            |

Adapters depend only on `core`. Details: [docs/10-architecture.md](docs/10-architecture.md) and the decision records in [docs/adr/](docs/adr/).

## Documentation

| Topic                | Documents                                                                                                                                                                 |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Using the app        | [User guide](docs/19-user-guide.md), [Troubleshooting](docs/20-troubleshooting.md), [Preflight install guide](docs/21-preflight-install-guide.md)                         |
| Product              | [Vision](docs/05-product-vision.md), [Functional scope](docs/06-functional-scope.md), [MVP](docs/07-mvp.md), [Backlog](docs/08-backlog.md), [Roadmap](docs/17-roadmap.md) |
| Technical            | [Stack](docs/09-technology-stack.md), [Architecture](docs/10-architecture.md), [Security model](docs/11-aws-auth-and-security-model.md), [ADRs](docs/adr/)                |
| Quality and delivery | [Testing](docs/15-testing-strategy.md), [Packaging](docs/16-packaging-distribution.md), [Changelog](CHANGELOG.md)                                                         |

## Security

The app runs as the user and requests no elevation. Report vulnerabilities privately as described in [SECURITY.md](SECURITY.md). Do not open a public issue for a security problem.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). Changes follow the specs in `.kiro/specs/` and the rules in `.kiro/steering/`. Every change comes with tests, and CI makes no AWS calls.

## Origin

Written from scratch. An earlier internal tool served only as a functional reference. No code, artwork or history from it is included.

## License

[MIT](LICENSE).
