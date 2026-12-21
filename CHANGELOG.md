# Changelog
All notable changes to SpiceConex are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses [Semantic Versioning](https://semver.org/). Pre-1.0 releases may change settings files only with a `schema_version` migration.

## [Unreleased]

### Fixed
- Terminal on macOS: Option combinations type their characters again (Spanish layout: pipe, at sign, hash, backslash). Option was a Meta key since 0.1.0; word editing (Option+B, F, D, Backspace, Left, Right) is now sent explicitly

## [0.1.0] - 2026-12-18

First stable release from main. Unsigned on Windows; ad-hoc signed and not notarized on macOS (first open: right-click > Open); Linux untested.

### Added
- Single instance: a second launch no longer starts a second backend, it prints that SpiceConex is already running and exits. The audit log is also locked, so two processes can never append to one chain
- Degraded start: a broken audit log no longer stops the app. A persistent banner shows the reason, sessions, tunnels, commands, automation and writes are refused, read-only screens keep working, and **Archive audit log and start a new one** renames the folder (never deletes) and starts a chain whose first record is `audit_reset`
- Sessions and tunnels show the instance Name tag as the main label (ID as tooltip)
- Performance tab: EBS sizing advice per volume (p99 and max IOPS and MiB/s over 14 days, keep, reduce, increase or migrate gp2 to gp3 with headroom). Read-only estimate, new command `get_volume_sizing`
- Skins: Cyberpunk 2077 and NeoTokyo
### Changed
- Cyberpunk: the perspective floor grid is the main background motif
- Layout: Sessions list toggle in its own column, Tunnels form as a grid with segmented presets, Inventory as header card, search, collapsible Browse by type and tabs
- Fleet detail: the redundant EBS performance dashboard button is gone (the Performance tab has it)
### Fixed
- Terminal line wrap: the size sent to the remote shell was lost when the terminal fitted before its resize listener existed, so the shell stayed at 80x24 and long lines overwrote themselves. The terminal now reports its real size at start, on window and list-collapse resize, on tab show and after font load (never 0x0), and a size sent while the session is still starting is applied to the PTY
- Terminal shortcuts: Ctrl+R (reverse search) was blocked by the no-reload handler. Inside the terminal every key now goes to the shell. App shortcuts use Cmd on macOS and Ctrl+Shift on Windows and Linux while the terminal has focus. Option acts as Meta on macOS. Ctrl+Shift+C copies on Windows and Linux
- Terminal latency: output was forwarded every 100 ms, so each typed key echoed late. It is forwarded every 8 ms, and keystrokes are sent at once, in order
- Sessions and Tunnels: Ended sessions leave the list and close their tab, Failed ones stay until closed. The sidebar badges count only Starting, Active and Ready runs (the UI counted every registry entry)
- Tables are no longer clipped in the Cyberpunk skin (wide tables scroll inside their frame in every skin)
- Production banner text stays white in every skin

## [0.1.0-beta.2] - 2026-12-17

### Added
- Inventory: each query or global search opens its result in its own tab, with close (X, middle-click, Cmd/Ctrl+W) and its own table, detail and CSV export (#50).
- Tunnels: "Open in browser" on a Ready tunnel opens `http://localhost:<local port>/` in the default browser (#50).

### Changed
- Matrix and Cyberpunk skins: distinct colours for labels, values, headings, accents and states, labelled field grid in detail views, real glow and a perspective grid in Cyberpunk, a fading rain trail in Matrix (#50).
- macOS: the build has an ad-hoc signature, so macOS no longer reports the app as damaged. It is still not notarized: open it the first time with right-click > Open (#49).

### Fixed
- Right-click no longer offers Reload, and F5, Ctrl+R and Cmd+R no longer reload the window, which lost the current tabs and filters (#51).
- Release workflow: licence of the CloudWatch CBOR codec, installer smoke test command count and DMG mount, Windows tool install (#45 to #48).
### Added
- Containers area: ECS clusters, services (deployments, load balancers, network, latest events) and task health (healthy, unhealthy, unknown, pending, stopped recently), with services below their desired count, with unhealthy tasks or with a failed deployment highlighted; EKS clusters, node groups, Fargate profiles and add-ons with health issues (read-only, AWS APIs only, no Kubernetes API). Search, status and problems-only filters.
- Navigation by area. Disk performance: Disks panel in Fleet, create and delete a CloudWatch dashboard per instance (`PutDashboard`, `DeleteDashboards`, audited), CSV import with recommended volume settings.

- Storage area: EFS and FSx file systems (read-only), with search, service and type filters and a detail panel (mount targets, access points, volumes, SVMs) (`DescribeFileSystems` for both services, `DescribeMountTargets`, `DescribeAccessPoints`, `DescribeVolumes`, `DescribeStorageVirtualMachines`).
- Network area: Route 53 hosted zones with records and VPCs (private by default), Route 53 Profiles, Resolver rules and endpoints (read-only; 
oute53, 
oute53profiles, 
oute53resolver list calls).

- Databases area: RDS instances and Aurora clusters (read-only), with search, engine filter, detail panel and a tunnel prefill (`DescribeDBInstances`, `DescribeDBClusters`).

## [0.1.0-beta.1] - 2026-12-16
Beta. Unsigned installers (macOS not notarized). Tested on macOS and Windows by the owner, Linux untested.
### Added
- Areas since the release candidate (M9 to M20): Run Command and Automation runbooks with plan review and history, Commands history as a tab, Storage (EFS, FSx, EBS, S3), Network (Route 53, CloudFront, ACM), Containers (ECS, EKS), Databases, Inventory through an AWS Config aggregator, Disk performance dashboards, metrics for the services where they help, sidebar groups, drill-down screens with Back, five skins, Create config file for AWS CLI profiles, Help with shortcuts.
- Inventory: global search over all resource types (name, ID, ARN, IP, tag value) with type chips, copy ID and ARN.
- Tunnels: Test connection and Test HTTP buttons, copyable `nc` and `curl` commands, last plugin lines in the Detail column and in the log.
- Sessions: the session list collapses to a rail (Cmd/Ctrl+B) and the terminal refits.
- Databases: separate RDS and Aurora pages, DynamoDB moved here from Storage.
- Notices can be dismissed (Help > Show dismissed notices restores them). Safety signals (PRODUCTION, DEMO MODE, execute mode) cannot be dismissed.
### Changed
- The principal ARN is no longer shown permanently in the context bar. It is the hover text of the account value, in Help > Diagnostics (with a copy button) and in confirmations.
- Command history detail: summary card, progress bar, key/value grid, one status badge per node.
- Tunnels page uses the full width and wraps cells. A stopped tunnel leaves the Running tunnels table. A failed one stays with an X to remove it.
### Fixed
- Inventory rows showed only empty lines (the table wrapper collapsed to zero width) and resource names were missing. Names now fall back to the Name tag, then the resource ID.
- A tunnel was marked Ready only after the app connected to the local port, which opened a data stream through the plugin to the remote port. Ready now follows the plugin's "waiting for connections" line.
- S3 URIs and ARNs in command parameter values were shown as `[REDACTED]`.
### Known limitations
- Unsigned installers. macOS: run `xattr -d com.apple.quarantine <app>` after copying the app. Windows: SmartScreen warns.
- Linux is untested. The WebKitGTK terminal rendering is unverified.## [0.1.0-rc.1] - 2026-12-10
First release candidate. Not published. The installers built by CI are unsigned until the owner adds the signing secrets. No platform is claimed as supported until the owner has run `docs/release/v0.1.0-rc.1-checklist.md`.

### Added
- Context: profile and region selection, identity check with `sts:GetCallerIdentity`, always-visible context bar, user-defined PRODUCTION and read-only markers, data cleared on every context change.
- Credentials from the AWS CLI (`aws configure export-credentials`) and sign-in with `aws sso login`. Credentials stay in memory and never reach the UI.
- Fleet: SSM managed nodes (EC2 and hybrid) joined with EC2 details, unmanaged instances, tri-state readiness, search and tag filter, pagination of more than 1,000 nodes.
- Node reachability diagnosis ("Why not reachable?") built from fleet data, an Inspect operation (B3).
- Interactive sessions in embedded terminals (xterm.js, PTY) with a registry, terminate and quit confirmation.
- Tunnels: node port and remote host, busy-port check before any AWS call, real Ready state, saved favourites.
- Production confirmation by button press with the account, region and targets rendered by the backend (ADR-0013).
- Preflight for AWS CLI (2.9.0 or later) and Session Manager plugin (1.2.764.0 or later) with install guide. It downloads nothing.
- Hash-chained local audit log and a redacted diagnostic log, with canary tests for secret shapes.
- Published least-privilege IAM policies in `policies/`, denied-action display.
- Demo mode with a fake AWS backend, banner and separate data directory.
- Run Command (execute mode, plan then execute, cancel, output) and a connectivity check preset (M8, B2). Both are beyond the original MVP boundary and are untested against AWS.
- UI themes (Grid, Grid Glow), accessibility pass (focus trap, Escape, focus return), user guide, troubleshooting and install guides.
- CI on Windows, macOS and Linux: format, clippy, tests, `cargo deny`, `cargo audit`, `npm audit`, dependency-rule check, AWS-endpoint scan, docs hygiene scan, secret scan, Playwright end-to-end in demo mode, network-denied proof on Linux.
- Build-only `release` workflow (manual start, no tag trigger, no publish step): unsigned installers for Windows (NSIS), macOS (dmg, arm64) and Linux (deb, rpm, AppImage), `SHA256SUMS`, CycloneDX SBOMs for Rust and npm, `THIRD_PARTY_NOTICES`, installer smoke test. Signing runs only in the `release` environment.
- `scripts/release-version.mjs` checks that Cargo, Tauri and npm versions agree.

### Changed
- Production confirmation no longer asks for typed account digits (ADR-0013).

### Fixed
- Several CI portability and end-to-end stability fixes (B60 blank window under frozen prototypes, B66 cold-runner font lookup, Linux runner disk space).
- `serde_json` updated to 1.0.157 for RUSTSEC-2026-0649 and RUSTSEC-2026-0650.

### Security
- No AWS API write calls other than `ssm:StartSession`, `ssm:TerminateSession` and, in execute mode, Run Command calls.
- Known gaps: artifacts are unsigned, no build provenance attestation (backlog B67), real-plugin contract test not automated, spikes S1 to S4 not run against real AWS.

[Unreleased]: https://github.com/Hugo-BerC/AWS_SpiceConex/compare/v0.1.0-beta.1...HEAD
[0.1.0-beta.1]: https://github.com/Hugo-BerC/AWS_SpiceConex/releases/tag/v0.1.0-beta.1
[0.1.0-rc.1]: https://github.com/Hugo-BerC/AWS_SpiceConex/releases/tag/v0.1.0-rc.1
