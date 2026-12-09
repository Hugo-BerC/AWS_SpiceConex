# M3 manual checklist (owner, real plugin, sandbox account)

Not part of CI. Nothing here has been run by an agent. Every automated M3 test ran against the stub plugin (`tests/contract/stub-plugin`) and fakes, so no behaviour is claimed as verified against the real Session Manager plugin. Use a sandbox account with `policies/sessions-least-privilege.json` and `policies/tunnels-least-privilege.json`. Record exit codes, line text and messages, never credentials or tokens. Complements `docs/release/spikes-checklist.md` and `m2-checklist.md`.

## Spike S4 (blocks the real-line tasks)

- [ ] Real plugin, `AWS-StartPortForwardingSession`: record the exact "waiting for connections" line. Compare with `WAITING_LINE` in `crates/core/src/domain/tunnel.rs` (re-exported by `crates/exec/src/plugin_output.rs`). If it differs, change that constant only, then record S4 as passed in `docs/adr/0001-technology-stack.md`.
- [ ] Same for `AWS-StartPortForwardingSessionToRemoteHost`.
- [ ] Busy local port with the real plugin: record whether it exits before printing the line, and its stderr text.
- [ ] Line absent or changed: confirm the connect probe alone marks the tunnel Ready (probe fallback).
- [ ] Re-run `cargo test -p exec --test spike_s4_port_forward` against the real plugin path and record the result. The CI result with the stub is not evidence.

## Sessions

- [ ] Shell session on a Ready node: the shell is interactive, resize works, Ctrl+C reaches the remote shell.
- [ ] Argv check while the plugin runs: the process arguments contain no `TokenValue` or `StreamUrl` (Task Manager, `ps`, or Process Explorer command line). The response must be only in the environment.
- [ ] `StartSession` `Reason` appears in CloudTrail with the prefix `SpiceConex <version>; `.
- [ ] Stop: `TerminateSession` is in CloudTrail, the plugin process is gone within 5 s, the registry shows Ended.
- [ ] Kill the app while a session is open: record whether the server-side session stays open and for how long (doc 11 section 10, item 4).
- [ ] Plugin missing or too old: preflight blocks the action and no `StartSession` call appears in CloudTrail.
- [ ] Context switch during `StartSession`: one `TerminateSession` call and no plugin process.
- [ ] Read-only context pattern: no `StartSession` call in CloudTrail.
- [ ] Production context: the confirmation names account, region and targets and asks for no typed text (ADR-0013). Cancel starts nothing.
- [ ] Reconnect after a short network drop: record whether the plugin needs the profile credentials (doc 11 section 10, item 4, S1).

## Tunnels

- [ ] Node-port tunnel and remote-host tunnel both carry traffic to the target (use a test listener on the node).
- [ ] State is Starting until the real line, then Ready.
- [ ] Busy local port is rejected before any `StartSession` call in CloudTrail. Port 0 is rejected.
- [ ] Plugin exits early (stop the SSM Agent on the node): state Failed, stderr shown redacted, audit record with outcome failure.
- [ ] No Ready within 30 s: Failed(timeout) and one `TerminateSession` call.
- [ ] Stop: `TerminateSession` in CloudTrail and the plugin process is gone.
- [ ] Port forwarding is not in Session Manager logs. Confirm the app audit file holds the tunnel records.

## IAM

- [ ] Run IAM Access Analyzer `ValidatePolicy` on both policy files.
- [ ] Sandbox test with only these policies: shell, both tunnel documents, terminate and reconnect work. Record any extra action that is demanded (`ssm:SendCommand`, the `SSM-SessionManagerRunShell` document, `kms:GenerateDataKey`). These are the open items in doc 11 section 10, items 1 to 3.
- [ ] CloudTrail shows only the actions listed in `docs/aws/m3-start-terminate-session.md`.

## Files and processes

- [ ] Windows owner-only ACL (B41): run `icacls` on the settings, audit, `audit.head`, favourites and diagnostic files and record the principals. On Linux and macOS expect 0600 files and 0700 directories.
- [ ] Audit chain verifies on Windows, macOS and Linux after a session and a tunnel. Delete the last record and confirm `open` reports it (B36).
- [ ] After quitting with stop-all, no `session-manager-plugin` process remains.
- [ ] Search the diagnostic log and audit file for `ASIA`, `AKIA`, the session token and `StreamUrl`. Expect nothing.
